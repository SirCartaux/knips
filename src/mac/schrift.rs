//! Schriften über CoreText.
use super::text::*;
use crate::ffi::*;
use std::{collections::HashMap, ptr::null};
enum FontSrc { Base(FKey), Fallback(Cf, f32) }
pub struct Back { sans: Cf, icon: Cf, srcs: Vec<FontSrc>, base_ids: HashMap<FKey, u32>, sized: HashMap<(u32, u32), Cf> }
fn desc_from(bytes: &'static [u8]) -> Cf { unsafe { let d = Cf(CFDataCreate(null(), bytes.as_ptr(), bytes.len() as isize)); Cf(CTFontManagerCreateFontDescriptorFromData(d.0)) } }
fn tag(s: &[u8; 4]) -> i64 { i64::from(u32::from_be_bytes(*s)) }

impl Back {
    fn with(sans: Cf, icon: Cf) -> Back { Back { sans, icon, srcs: vec![], base_ids: HashMap::new(), sized: HashMap::new() } }
    pub fn empty() -> Back { Back::with(Cf(null()), Cf(null())) }
    pub fn new() -> Back { Back::with(desc_from(include_bytes!("../../assets/GoogleSans.ttf")), desc_from(include_bytes!("../../assets/icons.ttf"))) }
    fn base(&mut self, k: FKey) -> u32 { if let Some(i) = self.base_ids.get(&k) { return *i; } let id = self.srcs.len() as u32; self.srcs.push(FontSrc::Base(k)); self.base_ids.insert(k, id); id }
    fn make(&self, k: FKey, size: f64) -> Cf {
        unsafe {
            let (d, vars): (&Cf, Vec<(i64, f64)>) = match k.fam {
                Fam::Sans => (&self.sans, vec![(tag(b"wght"), f64::from(k.weight.clamp(400, 700)))]),
                Fam::Icon => (&self.icon, vec![(tag(b"FILL"), f64::from(k.fill) / 8.0)]),
            };
            let ks: Vec<Cf> = vars.iter().map(|v| cfint(v.0)).collect(); let vs: Vec<Cf> = vars.iter().map(|v| cfnum(v.1)).collect();
            let kv: Vec<(Ref, Ref)> = ks.iter().zip(&vs).map(|(a, b)| (a.0, b.0)).collect();
            let var = cfdict(&kv); let at = cfdict(&[(kCTFontVariationAttribute, var.0)]);
            let dd = Cf(CTFontDescriptorCreateCopyWithAttributes(d.0, at.0));
            Cf(CTFontCreateWithFontDescriptor(dd.0, size, null()))
        }
    }
    fn sized(&mut self, id: u32, size: f32) -> Ref {
        let q = (size * 8.0).round() as u32;
        if let Some(f) = self.sized.get(&(id, q)) { return f.0; }
        let s = f64::from(q) / 8.0;
        let f = match &self.srcs[id as usize] { FontSrc::Base(k) => self.make(*k, s), FontSrc::Fallback(f, _) => unsafe { let ratio = s / CTFontGetSize(f.0); let _ = ratio; Cf(CTFontCreateCopyWithAttributes(f.0, s, null(), null())) } };
        let r = f.0; self.sized.insert((id, q), f); r
    }
    pub fn shape(&mut self, text: &str, s: Style) -> Line {
        let id = self.base(s.key()); let f = self.sized(id, s.size);
        if f.is_null() { return Line { gl: vec![], w: 0.0, asc: s.size, desc: 0.0, cap: s.size * 0.7, size: s.size, carets: vec![(0, 0.0), (text.len(), 0.0)] }; } // Platzhalter ohne Schriften: lieber kein Text als ein Absturz
        unsafe {
            let (asc, desc, cap) = (CTFontGetAscent(f) as f32, CTFontGetDescent(f) as f32, CTFontGetCapHeight(f) as f32);
            let str_ = cfstr(text); let at = cfdict(&[(kCTFontAttributeName, f)]);
            if str_.0.is_null() { return Line { gl: vec![], w: 0.0, asc, desc, cap, size: s.size, carets: vec![(0, 0.0)] }; }
            let a = Cf(CFAttributedStringCreate(null(), str_.0, at.0)); let line = Cf(CTLineCreateWithAttributedString(a.0));
            let runs = CTLineGetGlyphRuns(line.0); let mut gl = Vec::with_capacity(text.len()); let mut n = 0f32; let mut at = vec![f32::NAN; text.len() + 1];
            for i in 0..CFArrayGetCount(runs) {
                let r = CFArrayGetValueAtIndex(runs, i); let c = CTRunGetGlyphCount(r) as usize; if c == 0 { continue; }
                let mut g = vec![0u16; c]; let mut p = vec![CGPoint::default(); c];
                CTRunGetGlyphs(r, CFRange::default(), g.as_mut_ptr()); CTRunGetPositions(r, CFRange::default(), p.as_mut_ptr()); let mut ix = vec![0isize; c]; CTRunGetStringIndices(r, CFRange::default(), ix.as_mut_ptr()); for (j, q) in ix.iter().zip(&p) { if let Some(v) = at.get_mut(*j as usize) { *v = v.min(q.x as f32); } }
                let rf = CFDictionaryGetValue(CTRunGetAttributes(r), kCTFontAttributeName);
                let color = CTFontGetSymbolicTraits(rf) & (1 << 13) != 0;
                let fid = if CFEqual(rf, f) != 0 { id } else { self.fallback(rf, s.size) };
                for (g, p) in g.iter().zip(&p) { gl.push(Gl { font: fid, g: *g, x: p.x as f32 + n * s.track, y: p.y as f32, color }); n += 1.0; }
            }
            let w = CTLineGetTypographicBounds(line.0, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) as f32 + s.track * n;
            let mut carets = Vec::with_capacity(text.len() + 1); let mut u = 0isize;
            for (k, (b, ch)) in text.char_indices().enumerate() { let x = at[u as usize]; let x = if x.is_nan() { CTLineGetOffsetForStringIndex(line.0, u, std::ptr::null_mut()) as f32 } else { x }; carets.push((b, x + k as f32 * s.track)); u += ch.len_utf16() as isize; }
            carets.push((text.len(), w));
            Line { gl, w, asc, desc, cap, size: s.size, carets }
        }
    }
    fn fallback(&mut self, f: Ref, size: f32) -> u32 {
        for (i, s) in self.srcs.iter().enumerate() { if let FontSrc::Fallback(c, sz) = s { if *sz == size && unsafe { CFEqual(c.0, f) } != 0 { return i as u32; } } }
        self.srcs.push(FontSrc::Fallback(Cf(unsafe { CFRetain(f) }), size)); self.srcs.len() as u32 - 1
    }
    pub fn glyph(&mut self, gl: &Gl, px_size: f32, sub: u8) -> Option<Bitmap> {
        let f = self.sized(gl.font, px_size);
        unsafe {
            let mut bb = CGRect::default(); CTFontGetBoundingRectsForGlyphs(f, 0, &gl.g, &mut bb, 1); if bb.s.w <= 0.0 || bb.s.h <= 0.0 { return None; }
            let sx = f64::from(sub) * 0.25; let x0 = (bb.o.x + sx).floor() - 1.0; let y0 = bb.o.y.floor() - 1.0;
            let w = ((bb.o.x + sx + bb.s.w).ceil() + 1.0 - x0) as usize; let h = ((bb.o.y + bb.s.h).ceil() + 1.0 - y0) as usize; if w > ATLAS || h > ATLAS { return None; }
            let bpp = if gl.color { 4 } else { 1 }; let mut buf = vec![0u8; w * h * bpp];
            let cs = if gl.color { CGColorSpaceCreateWithName(kCGColorSpaceSRGB) } else { CGColorSpaceCreateDeviceGray() };
            let c = CGBitmapContextCreate(buf.as_mut_ptr() as _, w, h, 8, w * bpp, cs, if gl.color { 1 } else { 0 }); CGColorSpaceRelease(cs); if c.is_null() { return None; }
            CGContextSetShouldAntialias(c, true); CGContextSetShouldSmoothFonts(c, false); CGContextSetAllowsFontSubpixelPositioning(c, true); CGContextSetShouldSubpixelPositionFonts(c, true); CGContextSetGrayFillColor(c, 1.0, 1.0);
            let p = CGPoint { x: sx - x0, y: -y0 }; CTFontDrawGlyphs(f, &gl.g, &p, 1, c); CGContextRelease(c); Some(Bitmap { x: x0 as f32, y: -(y0 as f32) - h as f32, w, h, px: buf })
        }
    }
}
#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" { fn CTFontCreateCopyWithAttributes(f: Ref, size: f64, m: *const CGAffine, d: Ref) -> Ref; }
