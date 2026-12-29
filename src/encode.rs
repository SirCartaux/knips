//! Bildkompression: JPEG XL, WebP, PNG. Alles rechnet im Hintergrund, verlustfrei heißt bitgenau.
use std::ffi::{c_int, c_void};
use std::ptr::null;

/// Rohbild: RGBA mit 8 Bit, Alpha nicht vormultipliziert, dazu das Farbprofil des Bildschirms.
#[derive(Clone, Default)]
pub struct Pix { pub w: usize, pub h: usize, pub px: Vec<u8>, pub alpha: bool, pub icc: Vec<u8> }

impl Pix {
    /// Erkennt, ob Alpha überhaupt gebraucht wird, und entfernt es sonst.
    pub fn settle(mut self) -> Pix { self.alpha = self.px.chunks_exact(4).any(|p| p[3] != 255); self }
    pub fn rgb(&self) -> Vec<u8> { self.px.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect() }
    pub fn crop(&self, x: usize, y: usize, w: usize, h: usize) -> Pix {
        let (x, y) = (x.min(self.w), y.min(self.h)); let (w, h) = (w.min(self.w - x), h.min(self.h - y));
        let mut px = Vec::with_capacity(w * h * 4);
        for r in y..y + h { px.extend_from_slice(&self.px[(r * self.w + x) * 4..(r * self.w + x + w) * 4]); }
        Pix { w, h, px, alpha: self.alpha, icc: self.icc.clone() }
    }
}

// ---- JPEG XL ---------------------------------------------------------------------------------------
/// `distance` 0 = bitgenau, 1 = Standard von libjxl für „nicht unterscheidbar“.
pub fn jxl(p: &Pix, distance: f32, effort: i64, threads: usize) -> Result<Vec<u8>, String> {
    use jpegxl_sys::{color::color_encoding::*, common::types::*, encoder::encode::*, metadata::codestream_header::*, threads::thread_parallel_runner::*};
    struct Enc(*mut JxlEncoder, *mut c_void);
    impl Drop for Enc { fn drop(&mut self) { unsafe { JxlEncoderDestroy(self.0); JxlThreadParallelRunnerDestroy(self.1); } } }
    unsafe {
        let e = Enc(JxlEncoderCreate(null()), JxlThreadParallelRunnerCreate(null(), threads.max(1)));
        if e.0.is_null() || e.1.is_null() { return Err("JPEG XL ließ sich nicht starten".into()); }
        let ok = |s: JxlEncoderStatus, what: &str| if s == JxlEncoderStatus::Success { Ok(()) } else { Err(format!("JPEG XL: {what} ({:?})", JxlEncoderGetError(e.0))) };
        ok(JxlEncoderSetParallelRunner(e.0, JxlThreadParallelRunner, e.1), "Threads")?;
        let mut b = std::mem::MaybeUninit::<JxlBasicInfo>::zeroed(); JxlEncoderInitBasicInfo(b.as_mut_ptr()); let mut b = b.assume_init();
        let lossless = distance <= 0.0; let ch = if p.alpha { 4 } else { 3 };
        b.xsize = p.w as u32; b.ysize = p.h as u32; b.bits_per_sample = 8; b.uses_original_profile = if lossless { JxlBool::True } else { JxlBool::False };
        b.num_color_channels = 3; if p.alpha { b.num_extra_channels = 1; b.alpha_bits = 8; }
        ok(JxlEncoderSetBasicInfo(e.0, &b), "Kopfdaten")?;
        if p.icc.is_empty() || JxlEncoderSetICCProfile(e.0, p.icc.as_ptr(), p.icc.len()) != JxlEncoderStatus::Success {
            let mut c = std::mem::MaybeUninit::<JxlColorEncoding>::zeroed(); JxlColorEncodingSetToSRGB(c.as_mut_ptr(), JxlBool::False); ok(JxlEncoderSetColorEncoding(e.0, c.as_ptr()), "Farbraum")?;
        }
        let f = JxlEncoderFrameSettingsCreate(e.0, null());
        if effort > 10 { JxlEncoderAllowExpertOptions(e.0); }
        ok(JxlEncoderFrameSettingsSetOption(f, JxlEncoderFrameSettingId::Effort, effort), "Aufwand")?;
        if lossless { ok(JxlEncoderSetFrameLossless(f, JxlBool::True), "verlustfrei")?; } else { ok(JxlEncoderSetFrameDistance(f, distance), "Qualität")?; if p.alpha { JxlEncoderSetExtraChannelDistance(f, 0, 0.0); } }
        let fmt = JxlPixelFormat { num_channels: ch, data_type: JxlDataType::Uint8, endianness: JxlEndianness::Native, align: 0 };
        let rgb; let data: &[u8] = if p.alpha { &p.px } else { rgb = p.rgb(); &rgb };
        ok(JxlEncoderAddImageFrame(f, &fmt, data.as_ptr().cast(), data.len()), "Bilddaten")?;
        JxlEncoderCloseInput(e.0);
        let mut out = vec![0u8; 1 << 20]; let mut used = 0;
        loop {
            let mut next = out.as_mut_ptr().add(used); let mut left = out.len() - used;
            let s = JxlEncoderProcessOutput(e.0, &mut next, &mut left); used = out.len() - left;
            match s { JxlEncoderStatus::Success => break, JxlEncoderStatus::NeedMoreOutput => { let n = out.len() * 2; out.resize(n, 0); } _ => return Err(format!("JPEG XL: Kodieren ({:?})", JxlEncoderGetError(e.0))) }
        }
        out.truncate(used); Ok(out)
    }
}

// ---- WebP ------------------------------------------------------------------------------------------
/// `quality` None = bitgenau. `method` 0–6 bei verlustbehaftet, `level` 0–9 bei verlustfrei.
pub fn webp(p: &Pix, quality: Option<f32>, level: c_int) -> Result<Vec<u8>, String> {
    use libwebp_sys::*;
    if p.w > 16383 || p.h > 16383 { return Err("WebP kann höchstens 16383 Punkte Kantenlänge".into()); }
    unsafe {
        let mut c = std::mem::zeroed::<WebPConfig>();
        if WebPConfigInitInternal(&mut c, WebPPreset::WEBP_PRESET_DEFAULT, 75.0, WEBP_ENCODER_ABI_VERSION as c_int) == 0 { return Err("WebP ließ sich nicht starten".into()); }
        match quality { None => { WebPConfigLosslessPreset(&mut c, level.clamp(0, 9)); c.exact = 1; } Some(q) => { c.quality = q; c.method = level.clamp(0, 6); c.use_sharp_yuv = 1; c.alpha_compression = 1; } }
        c.thread_level = 1;
        let mut pic = std::mem::zeroed::<WebPPicture>(); if WebPPictureInitInternal(&mut pic, WEBP_ENCODER_ABI_VERSION as c_int) == 0 { return Err("WebP ließ sich nicht starten".into()); }
        pic.use_argb = 1; pic.width = p.w as c_int; pic.height = p.h as c_int;
        let mut w = std::mem::zeroed::<WebPMemoryWriter>(); WebPMemoryWriterInit(&mut w); pic.writer = Some(WebPMemoryWrite); pic.custom_ptr = (&raw mut w).cast();
        let ok = if p.alpha { WebPPictureImportRGBA(&mut pic, p.px.as_ptr(), (p.w * 4) as c_int) } else { WebPPictureImportRGBX(&mut pic, p.px.as_ptr(), (p.w * 4) as c_int) } != 0 && WebPEncode(&c, &mut pic) != 0;
        let body = if ok { Ok(std::slice::from_raw_parts(w.mem, w.size).to_vec()) } else { Err(format!("WebP: Fehler {:?}", pic.error_code)) };
        WebPPictureFree(&mut pic); WebPMemoryWriterClear(&mut w); Ok(webp_icc(body?, p))
    }
}
/// Hängt das Farbprofil an: RIFF-Behälter um VP8X und ICCP erweitern.
fn webp_icc(b: Vec<u8>, p: &Pix) -> Vec<u8> {
    if p.icc.is_empty() || b.len() < 20 { return b; }
    let chunk = |id: &[u8; 4], d: &[u8]| { let mut o = id.to_vec(); o.extend((d.len() as u32).to_le_bytes()); o.extend(d); if d.len() % 2 == 1 { o.push(0); } o };
    let mut x = vec![0x20u8 | if p.alpha { 0x10 } else { 0 }, 0, 0, 0]; x.extend(&((p.w - 1) as u32).to_le_bytes()[..3]); x.extend(&((p.h - 1) as u32).to_le_bytes()[..3]);
    // Verlustbehaftet mit Alpha hat bereits einen VP8X-Kopf; der wird durch unseren ersetzt.
    let rest = if &b[12..16] == b"VP8X" { &b[30..] } else { &b[12..] };
    let mut body = b"WEBP".to_vec(); body.extend(chunk(b"VP8X", &x)); body.extend(chunk(b"ICCP", &p.icc)); body.extend(rest);
    let mut o = b"RIFF".to_vec(); o.extend((body.len() as u32).to_le_bytes()); o.extend(body); o
}

// ---- PNG -------------------------------------------------------------------------------------------
/// Stufe 0 = sofort, 1 = gründlich, 2 = Zopfli (dauert).
pub fn png(p: &Pix, level: u8) -> Result<Vec<u8>, String> {
    use oxipng::*;
    let (ct, data) = if p.alpha { (ColorType::RGBA, p.px.clone()) } else { (ColorType::RGB { transparent_color: None }, p.rgb()) };
    let mut r = RawImage::new(p.w as u32, p.h as u32, ct, BitDepth::Eight, data).map_err(|e| format!("PNG: {e}"))?;
    if !p.icc.is_empty() { r.add_icc_profile(&p.icc); }
    let mut o = match level { 0 => Options::from_preset(0), 1 => Options::from_preset(4), _ => Options::max_compression() };
    if level == 0 { o.deflater = Deflater::Libdeflater { compression: 1 }; } if level >= 2 { o.deflater = Deflater::Zopfli(ZopfliOptions { iteration_count: 15.try_into().unwrap(), ..Default::default() }); }
    o.optimize_alpha = false; r.create_optimized_png(&o).map_err(|e| format!("PNG: {e}"))
}

// ---- HEIC und JPEG (ImageIO) ---------------------------------------------------------------------------
pub fn cg_image(p: &Pix) -> Option<crate::capture::CgImg> {
    use crate::ffi::*;
    unsafe {
        let d = Cf(CFDataCreate(null(), p.px.as_ptr(), p.px.len() as isize)); let pr = CGDataProviderCreateWithCFData(d.0);
        let mut cs = Cf(if p.icc.is_empty() { null() } else { let i = Cf(CFDataCreate(null(), p.icc.as_ptr(), p.icc.len() as isize)); CGColorSpaceCreateWithICCData(i.0) }); if cs.0.is_null() { cs = Cf(CGColorSpaceCreateWithName(kCGColorSpaceSRGB)); }
        let i = CGImageCreate(p.w, p.h, 8, 32, p.w * 4, cs.0, if p.alpha { 3 } else { 5 }, pr, null(), false, 0); CGDataProviderRelease(pr); (!i.is_null()).then_some(crate::capture::CgImg(i))
    }
}
pub fn image_io(p: &Pix, uti: &str, quality: f64) -> Result<Vec<u8>, String> {
    use crate::ffi::*;
    let i = cg_image(p).ok_or("Bild nicht lesbar")?;
    unsafe {
        let m = CFDataCreateMutable(null(), 0); let hold = Cf(m.cast_const()); let t = cfstr(uti); let d = Cf(CGImageDestinationCreateWithData(m, t.0, 1, null())); if d.0.is_null() { return Err(format!("{uti} wird von macOS nicht geschrieben")); }
        let q = cfnum(quality); let o = cfdict(&[(kCGImageDestinationLossyCompressionQuality, q.0)]); CGImageDestinationAddImage(d.0, i.0, o.0); if !CGImageDestinationFinalize(d.0) { return Err("Kodieren fehlgeschlagen".into()); }
        Ok(std::slice::from_raw_parts(CFDataGetBytePtr(hold.0), CFDataGetLength(hold.0) as usize).to_vec())
    }
}
#[link(name = "ImageIO", kind = "framework")] unsafe extern "C" { fn CGImageDestinationCreateWithData(d: *mut c_void, t: *const c_void, n: usize, o: *const c_void) -> *const c_void; }
/// Liest eine Bilddatei bitgenau im eigenen Farbraum.
pub fn read(path: &std::path::Path) -> Option<Pix> { use crate::ffi::*; unsafe { let u = cfurl(path); let s = Cf(CGImageSourceCreateWithURL(u.0, null())); if s.0.is_null() { return None; } let i = CGImageSourceCreateImageAtIndex(s.0, 0, null()); if i.is_null() { return None; } crate::capture::CgImg(i).pix() } }

// ---- Auswahl des besten Ergebnisses ------------------------------------------------------------------------
use crate::model::{Effort, ImgFormat as F, ImgQuality as Q};
pub struct Out { pub bytes: Vec<u8>, pub ext: &'static str, pub note: &'static str }
/// Ab so vielen Bit je Bildpunkt gilt ein Bild als Foto oder Videostandbild: Dort kostet Bitgenauigkeit
/// ein Vielfaches, ohne dass ein Unterschied zu sehen wäre. Oberflächen liegen meist unter 1.
const PHOTO: f64 = 2.0;
pub fn best(p: &Pix, fmt: F, q: Q, eff: Effort) -> Result<Out, String> {
    let n = std::thread::available_parallelism().map_or(8, |n| n.get()).saturating_sub(4).max(2); let area = (p.w * p.h) as f64; let photo = |b: &[u8]| b.len() as f64 * 8.0 / area > PHOTO;
    let quick = eff == Effort::Quick; let je = if quick { 7 } else { 9 }; let wl = if quick { 6 } else { 9 }; let out = |bytes, ext, note| Out { bytes, ext, note };
    const EXACT: &str = "bitgenau"; const VISUAL: &str = "optisch verlustfrei"; const SMALL: &str = "sparsam";
    match fmt {
        F::Png => png(p, match eff { Effort::Quick => 0, Effort::Hard => 1, Effort::Max => 2 }).map(|b| out(b, "png", EXACT)),
        F::Heic => image_io(p, "public.heic", match q { Q::Exact => 1.0, Q::Smart => 0.9, Q::Small => 0.7 }).map(|b| out(b, "heic", if q == Q::Small { SMALL } else { VISUAL })),
        F::Jpeg => image_io(p, "public.jpeg", match q { Q::Exact => 1.0, Q::Smart => 0.92, Q::Small => 0.75 }).map(|b| out(b, "jpg", if q == Q::Small { SMALL } else { VISUAL })),
        F::Webp => {
            if q == Q::Small { return webp(p, Some(90.0), 6).map(|b| out(b, "webp", SMALL)); } let b = webp(p, None, wl)?;
            if q == Q::Smart && photo(&b) { let l = webp(p, Some(97.0), 6)?; if l.len() * 10 < b.len() * 6 { return Ok(out(l, "webp", VISUAL)); } } Ok(out(b, "webp", EXACT))
        }
        F::Jxl => {
            if q == Q::Small { return jxl(p, 1.0, je, n).map(|b| out(b, "jxl", SMALL)); } let fast = jxl(p, 0.0, 7, n)?;
            if q == Q::Smart && photo(&fast) { let l = jxl(p, 0.5, je, n)?; if l.len() * 10 < fast.len() * 6 { return Ok(out(l, "jxl", VISUAL)); } }
            if quick { return Ok(out(fast, "jxl", EXACT)); } let b = jxl(p, 0.0, 9, n)?; Ok(out(if b.len() < fast.len() { b } else { fast }, "jxl", EXACT))
        }
        F::Auto => {
            if q == Q::Small { let l = jxl(p, 1.0, je, n)?; let w = webp(p, None, wl); return Ok(match w { Ok(w) if w.len() <= l.len() => out(w, "webp", EXACT), _ => out(l, "jxl", SMALL) }); }
            // Beide Verfahren treten an. JPEG XL rechnet nur dann gründlich weiter, wenn es überhaupt eine Chance hat.
            let (w, j) = std::thread::scope(|s| { let w = s.spawn(|| webp(p, None, wl)); let j = jxl(p, 0.0, 7, n); (w.join().unwrap_or_else(|_| Err("WebP".into())), j) });
            let mut b = match (w, j) { (Ok(w), Ok(j)) if j.len() < w.len() => out(j, "jxl", EXACT), (Ok(w), _) => out(w, "webp", EXACT), (Err(_), Ok(j)) => out(j, "jxl", EXACT), (Err(e), Err(_)) => return Err(e) };
            if q == Q::Smart && photo(&b.bytes) { let l = jxl(p, 0.5, je, n)?; if l.len() * 10 < b.bytes.len() * 6 { return Ok(out(l, "jxl", VISUAL)); } }
            if b.ext == "jxl" && !quick { let d = jxl(p, 0.0, 9, n)?; if d.len() < b.bytes.len() { b.bytes = d; } } Ok(b)
        }
    }
}
#[cfg(test)] mod tests {
    use super::*;
    /// Oberfläche mit Verlauf, Kanten und durchsichtigem Rand.
    fn ui(alpha: bool) -> Pix { let (w, h) = (420, 300); let mut px = vec![]; for y in 0..h { for x in 0..w { let t = (x / 9 + y / 13) % 5 == 0; let c = if t { [20, 20, 30] } else { [(x / 2) as u8, 240, (y / 2) as u8] }; px.extend(c); px.push(if alpha && x < 20 { 0 } else { 255 }); } } if alpha { for p in px.chunks_exact_mut(4) { if p[3] == 0 { p[..3].fill(0); } } } let icc = unsafe { use crate::ffi::*; let s = Cf(CGColorSpaceCreateWithName(cfstr("kCGColorSpaceDisplayP3").0)); let d = Cf(CGColorSpaceCopyICCData(s.0)); std::slice::from_raw_parts(CFDataGetBytePtr(d.0), CFDataGetLength(d.0) as usize).to_vec() }; Pix { w, h, px, alpha, icc }.settle() }
    fn noise() -> Pix { let (w, h) = (400, 300); let mut s = 7u32; let px = (0..w * h).flat_map(|i| { s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); let n = (s >> 28) as u8; [(i % w / 3) as u8 + n, (i / w / 2) as u8 + n, 90 + n, 255] }).collect(); Pix { w, h, px, alpha: false, icc: vec![] } }
    fn tmp(n: &str) -> std::path::PathBuf { let d = std::env::temp_dir().join(format!("knips-t-{}", std::process::id())); std::fs::create_dir_all(&d).unwrap(); d.join(n) }
    /// Jedes verlustfreie Format muss über den Weg der App (Datei → ImageIO) exakt dieselben Pixel und dasselbe Profil liefern.
    #[test] fn exact_roundtrip() {
        for alpha in [false, true] { let p = ui(alpha); for (n, b) in [("a.png", png(&p, 0)), ("b.png", png(&p, 1)), ("a.webp", webp(&p, None, 9)), ("a.jxl", jxl(&p, 0.0, 7, 4))] { let f = tmp(&format!("{alpha}{n}")); std::fs::write(&f, b.unwrap()).unwrap(); let r = read(&f).unwrap_or_else(|| panic!("{n} nicht lesbar")); assert_eq!((r.w, r.h, r.alpha), (p.w, p.h, p.alpha), "{n}"); assert!(r.px == p.px, "{n} alpha {alpha}: Pixel verändert"); assert!(!r.icc.is_empty(), "{n}: Profil fehlt"); } }
    }
    #[test] fn auto_picks() {
        let o = best(&ui(false), F::Auto, Q::Smart, Effort::Quick).unwrap(); assert_eq!(o.note, "bitgenau"); let o = best(&noise(), F::Auto, Q::Exact, Effort::Quick).unwrap(); assert_eq!(o.note, "bitgenau"); let e = o.bytes.len(); let o = best(&noise(), F::Auto, Q::Smart, Effort::Quick).unwrap(); assert!(o.note == "optisch verlustfrei" && o.bytes.len() < e);
        for f in [F::Heic, F::Jpeg, F::Webp, F::Jxl, F::Png] { let o = best(&ui(true), f, Q::Small, Effort::Quick).unwrap(); let p = tmp(&format!("s.{}", o.ext)); std::fs::write(&p, &o.bytes).unwrap(); assert!(read(&p).is_some(), "{f:?}"); }
    }
}
/// Prüft von Hand, wie viele Bildpunkte zweier Dateien abweichen: `KNIPS_A=… KNIPS_B=… cargo test vergleich -- --nocapture --ignored`
#[cfg(test)] #[test] #[ignore] fn vergleich() {
    let f = |n: &str| read(std::path::Path::new(&std::env::var(n).unwrap())).unwrap(); let (a, b) = (f("KNIPS_A"), f("KNIPS_B")); assert_eq!((a.w, a.h), (b.w, b.h)); let mut n = 0usize; let mut r = [usize::MAX, usize::MAX, 0, 0]; let mut out = 0usize;
    for y in 0..a.h { for x in 0..a.w { let i = (y * a.w + x) * 4; if a.px[i..i + 3] != b.px[i..i + 3] { n += 1; r = [r[0].min(x), r[1].min(y), r[2].max(x), r[3].max(y)]; if x > a.w * 9 / 10 || y > a.h * 9 / 10 { out += 1; } } } } println!("{n} von {} Bildpunkten anders, Bereich {r:?}, davon am unberührten Rand {out}", a.w * a.h);
}
