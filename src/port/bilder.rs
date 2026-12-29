//! Bilder dekodieren und Vorschauen holen, ohne Systemdienste.
use super::images::is_image;
use crate::{capture::CgImg, encode::Pix};
use std::{path::Path, ptr::null, sync::Arc};

/// Vormultipliziertes RGBA, höchstens `max` Bildpunkte Kantenlänge.
pub fn load(p: &Path, max: u32) -> Option<(usize, usize, Vec<u8>)> { let x = if is_image(p) { read(p)? } else { crate::film::still(p, 0.0, max)? }; Some(shrink(x, max as usize)) }
/// Verkleinert flächentreu und multipliziert die Transparenz ein.
fn shrink(p: Pix, max: usize) -> (usize, usize, Vec<u8>) {
    let mut px = p.px; if p.alpha { for c in px.chunks_exact_mut(4) { let a = u32::from(c[3]); if a != 255 { for v in &mut c[..3] { *v = ((u32::from(*v) * a + 127) / 255) as u8; } } } } let big = p.w.max(p.h); if big <= max || max == 0 { return (p.w, p.h, px); }
    let f = max as f32 / big as f32; let (w, h) = (((p.w as f32 * f).round() as usize).max(1), ((p.h as f32 * f).round() as usize).max(1));
    // Erst waagerecht, dann senkrecht: jeder Zielpunkt mittelt genau seine Fläche.
    let weights = |n: usize, m: usize| -> Vec<(usize, Vec<f32>)> { let r = n as f32 / m as f32; (0..m).map(|i| { let (a, b) = (i as f32 * r, ((i + 1) as f32 * r).min(n as f32)); let s = a as usize; let e = (b.ceil() as usize).clamp(s + 1, n); let w: Vec<f32> = (s..e).map(|k| ((k + 1) as f32).min(b) - (k as f32).max(a)).collect(); let t: f32 = w.iter().sum(); (s, w.iter().map(|x| x / t.max(1e-6)).collect()) }).collect() };
    let wx = weights(p.w, w); let wy = weights(p.h, h); let mut tmp = vec![0f32; w * p.h * 4];
    for (src, dst) in px.chunks_exact(p.w * 4).zip(tmp.chunks_exact_mut(w * 4)) { for ((s, ws), d) in wx.iter().zip(dst.chunks_exact_mut(4)) { for (k, q) in ws.iter().zip(src[s * 4..].chunks_exact(4)) { for c in 0..4 { d[c] += k * f32::from(q[c]); } } } }
    let mut o = vec![0u8; w * h * 4]; let mut row = vec![0f32; w * 4]; for ((s, ws), d) in wy.iter().zip(o.chunks_exact_mut(w * 4)) { row.fill(0.0); for (i, k) in ws.iter().enumerate() { let q = &tmp[(s + i) * w * 4..(s + i + 1) * w * 4]; for (r, v) in row.iter_mut().zip(q) { *r += k * v; } } for (d, v) in d.iter_mut().zip(&row) { *d = (v + 0.5) as u8; } } (w, h, o)
}
pub fn cg_image(p: &Pix) -> Option<CgImg> { (p.w > 0 && p.h > 0).then(|| CgImg(Arc::new(p.clone()))) }
/// Formate, die unter macOS das System schreibt. Hier gibt es davon nur JPEG.
pub fn image_io(p: &Pix, uti: &str, quality: f64) -> Result<Vec<u8>, String> {
    if uti != "public.jpeg" { return Err("HEIC gibt es nur unter macOS".into()); } let (w, h) = (u16::try_from(p.w), u16::try_from(p.h)); let (Ok(w), Ok(h)) = (w, h) else { return Err("JPEG kann höchstens 65535 Punkte Kantenlänge".into()) };
    let mut o = vec![]; let mut e = jpeg_encoder::Encoder::new(&mut o, (quality * 100.0).round().clamp(1.0, 100.0) as u8); e.set_sampling_factor(if quality > 0.8 { jpeg_encoder::SamplingFactor::F_1_1 } else { jpeg_encoder::SamplingFactor::F_2_2 }); e.set_optimized_huffman_tables(true); e.set_progressive(true); if !p.icc.is_empty() { e.add_icc_profile(&p.icc).map_err(|e| e.to_string())?; }
    // JPEG kennt keine Transparenz: auf Weiß legen
    let rgb: Vec<u8> = p.px.chunks_exact(4).flat_map(|c| { let a = u32::from(c[3]); let f = |v: u8| ((u32::from(v) * a + 255 * (255 - a) + 127) / 255) as u8; [f(c[0]), f(c[1]), f(c[2])] }).collect(); e.encode(&rgb, w, h, jpeg_encoder::ColorType::Rgb).map_err(|e| format!("JPEG: {e}"))?; Ok(o)
}
/// Liest eine Bilddatei bitgenau im eigenen Farbraum.
pub fn read(path: &Path) -> Option<Pix> { decode(&std::fs::read(path).ok()?) }
pub fn decode(b: &[u8]) -> Option<Pix> {
    let r = match b.get(..12)? { [0x89, b'P', b'N', b'G', ..] => png(b), [0xFF, 0xD8, ..] => jpeg(b), [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P'] => webp(b), [0xFF, 0x0A, ..] | [0, 0, 0, 0x0C, b'J', b'X', b'L', b' ', ..] => jxl(b), _ => None }; r.map(Pix::settle)
}
fn png(b: &[u8]) -> Option<Pix> {
    let mut d = png::Decoder::new(std::io::Cursor::new(b)); d.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16); let mut r = d.read_info().ok()?; let icc = r.info().icc_profile.as_ref().map_or(vec![], |i| i.to_vec()); let mut o = vec![0; r.output_buffer_size()?]; let i = r.next_frame(&mut o).ok()?; o.truncate(i.buffer_size());
    let px = match i.color_type { png::ColorType::Rgba => o, png::ColorType::Rgb => o.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(), png::ColorType::Grayscale => o.iter().flat_map(|v| [*v, *v, *v, 255]).collect(), png::ColorType::GrayscaleAlpha => o.chunks_exact(2).flat_map(|c| [c[0], c[0], c[0], c[1]]).collect(), png::ColorType::Indexed => return None }; Some(Pix { w: i.width as usize, h: i.height as usize, px, alpha: false, icc })
}
fn jpeg(b: &[u8]) -> Option<Pix> {
    use zune_jpeg::{zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions}, JpegDecoder};
    let mut d = JpegDecoder::new_with_options(ZCursor::new(b), DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA).set_max_width(65535).set_max_height(65535)); let px = d.decode().ok()?; let i = d.info()?; Some(Pix { w: i.width.into(), h: i.height.into(), px, alpha: false, icc: d.icc_profile().unwrap_or_default() })
}
fn webp(b: &[u8]) -> Option<Pix> {
    let (mut w, mut h) = (0, 0); unsafe { if libwebp_sys::WebPGetInfo(b.as_ptr(), b.len(), &mut w, &mut h) == 0 || w <= 0 || h <= 0 { return None; } let (w, h) = (w as usize, h as usize); let mut px = vec![0u8; w * h * 4]; if libwebp_sys::WebPDecodeRGBAInto(b.as_ptr(), b.len(), px.as_mut_ptr(), px.len(), (w * 4) as i32).is_null() { return None; }
        // Farbprofil aus dem RIFF-Behälter
        let mut at = 12; let mut icc = vec![]; while at + 8 <= b.len() { let n = u32::from_le_bytes(b[at + 4..at + 8].try_into().ok()?) as usize; if &b[at..at + 4] == b"ICCP" { icc = b.get(at + 8..at + 8 + n)?.to_vec(); break; } at += 8 + n + n % 2; } Some(Pix { w, h, px, alpha: false, icc }) }
}
fn jxl(b: &[u8]) -> Option<Pix> {
    use jpegxl_sys::{common::types::*, decode::*, metadata::codestream_header::*, threads::thread_parallel_runner::*};
    struct D(*mut JxlDecoder, *mut std::ffi::c_void); impl Drop for D { fn drop(&mut self) { unsafe { JxlDecoderDestroy(self.0); JxlThreadParallelRunnerDestroy(self.1); } } }
    unsafe {
        let n = std::thread::available_parallelism().map_or(2, usize::from).min(8); let d = D(JxlDecoderCreate(null()), JxlThreadParallelRunnerCreate(null(), n)); if d.0.is_null() || d.1.is_null() { return None; } JxlDecoderSetParallelRunner(d.0, JxlThreadParallelRunner, d.1);
        JxlDecoderSubscribeEvents(d.0, JxlDecoderStatus::BasicInfo as i32 | JxlDecoderStatus::ColorEncoding as i32 | JxlDecoderStatus::FullImage as i32); JxlDecoderSetInput(d.0, b.as_ptr(), b.len()); JxlDecoderCloseInput(d.0);
        let f = JxlPixelFormat { num_channels: 4, data_type: JxlDataType::Uint8, endianness: JxlEndianness::Native, align: 0 }; let mut p = Pix::default();
        loop { match JxlDecoderProcessInput(d.0) {
            JxlDecoderStatus::BasicInfo => { let mut i = std::mem::MaybeUninit::<JxlBasicInfo>::zeroed(); if JxlDecoderGetBasicInfo(d.0, i.as_mut_ptr()) != JxlDecoderStatus::Success { return None; } let i = i.assume_init(); p.w = i.xsize as usize; p.h = i.ysize as usize; }
            JxlDecoderStatus::ColorEncoding => { let mut n = 0; if JxlDecoderGetICCProfileSize(d.0, JxlColorProfileTarget::Data, &mut n) == JxlDecoderStatus::Success { p.icc = vec![0; n]; if JxlDecoderGetColorAsICCProfile(d.0, JxlColorProfileTarget::Data, p.icc.as_mut_ptr(), n) != JxlDecoderStatus::Success { p.icc.clear(); } } }
            JxlDecoderStatus::NeedImageOutBuffer => { p.px = vec![0; p.w * p.h * 4]; if JxlDecoderSetImageOutBuffer(d.0, &f, p.px.as_mut_ptr().cast(), p.px.len()) != JxlDecoderStatus::Success { return None; } }
            JxlDecoderStatus::FullImage | JxlDecoderStatus::Success => return (!p.px.is_empty()).then_some(p), _ => return None } }
    }
}
/// Farbprofil für die Selbsttests: ein schlichtes RGB-Profil mit den Grundfarben von Display P3, hier zusammengesetzt.
#[cfg(test)] pub fn test_icc() -> Vec<u8> {
    let s15 = |v: f64| ((v * 65536.0).round() as i32).to_be_bytes(); let xyz = |v: [f64; 3]| { let mut o = b"XYZ \0\0\0\0".to_vec(); for x in v { o.extend(s15(x)); } o }; let curve = { let mut o = b"curv\0\0\0\0\0\0\0\x01".to_vec(); o.extend([2, 0x33, 0, 0]); o }; let desc = { let mut o = b"desc\0\0\0\0\0\0\0\x05Test\0".to_vec(); o.resize(12 + 5 + 78, 0); while o.len() % 4 != 0 { o.push(0); } o }; let text = b"text\0\0\0\0CC0\0".to_vec();
    let tags: Vec<(&[u8; 4], Vec<u8>)> = vec![(b"desc", desc), (b"cprt", text), (b"wtpt", xyz([0.9642, 1.0, 0.8249])), (b"rXYZ", xyz([0.5151, 0.2412, -0.0011])), (b"gXYZ", xyz([0.2919, 0.6922, 0.0419])), (b"bXYZ", xyz([0.1572, 0.0666, 0.7841])), (b"rTRC", curve.clone()), (b"gTRC", curve.clone()), (b"bTRC", curve)];
    let mut at = 132 + tags.len() * 12; let mut tab = (tags.len() as u32).to_be_bytes().to_vec(); let mut body = vec![]; for (n, d) in &tags { tab.extend(*n); tab.extend((at as u32).to_be_bytes()); tab.extend((d.len() as u32).to_be_bytes()); body.extend(d); at += d.len(); }
    let mut h = vec![0u8; 128]; h[..4].copy_from_slice(&(at as u32).to_be_bytes()); h[8..12].copy_from_slice(&[2, 0x40, 0, 0]); h[12..24].copy_from_slice(b"mntrRGB XYZ "); h[36..40].copy_from_slice(b"acsp"); h[68..80].copy_from_slice(&[s15(0.9642), s15(1.0), s15(0.8249)].concat()); h.extend(tab); h.extend(body); h
}
