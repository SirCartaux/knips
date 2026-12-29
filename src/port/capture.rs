//! Standbilder in der vollen Pixelauflösung des Bildschirms. Das eigentliche Abgreifen liegt je System in `sys`.
use crate::{encode::Pix, ffi::now, gfx::Rect, platform::{self as pf, sys, win}};
use std::sync::Arc;

/// Fertiges Bild; unveränderlich und damit über Threads teilbar.
pub struct CgImg(pub Arc<Pix>);
impl CgImg {
    /// Dasselbe Bild noch einmal, ohne zu kopieren.
    pub fn dup(&self) -> CgImg { CgImg(self.0.clone()) }
    pub fn size(&self) -> (usize, usize) { (self.0.w, self.0.h) }
    pub fn crop(&self, x: usize, y: usize, w: usize, h: usize) -> Option<CgImg> { let p = self.0.crop(x, y, w, h); (p.w > 0 && p.h > 0).then(|| CgImg(Arc::new(p))) }
    pub fn pix(&self) -> Option<Pix> { Some((*self.0).clone().settle()) }
}
/// Aufnahme eines Bildschirms samt Lage in globalen Punkten.
#[derive(Clone)] pub struct Shot { pub img: Arc<CgImg>, pub display: u32, pub scale: f32 }
impl Shot {
    fn at(&self, x: isize, y: isize) -> Option<[u8; 3]> { let p = &self.img.0; if x < 0 || y < 0 || x as usize >= p.w || y as usize >= p.h { return None; } let i = (y as usize * p.w + x as usize) * 4; Some([p.px[i], p.px[i + 1], p.px[i + 2]]) }
    pub fn srgb(&self, x: usize, y: usize) -> Option<[u8; 3]> { self.at(x as isize, y as isize) }
    /// Kleines Quadrat aus RGB-Werten für die Lupe; außerhalb des Bildes schwarz.
    pub fn peek(&self, x: isize, y: isize, n: usize) -> Option<Vec<[u8; 3]>> { Some((0..n as isize).flat_map(|j| (0..n as isize).map(move |i| (x + i, y + j))).map(|(x, y)| self.at(x, y).unwrap_or([0; 3])).collect()) }
}
pub fn allowed() -> bool { true }
pub fn prepare() {}
pub fn forget() {}
/// Fotografiert die genannten Bildschirme. Knips' eigene Leisten und Karten bleiben unsichtbar.
pub fn displays(ids: Vec<u32>, cursor: bool, _keep: Vec<u32>, then: impl FnOnce(Result<Vec<Shot>, String>) + Send + 'static) {
    let s: Vec<pf::Scr> = pf::screens().into_iter().filter(|s| ids.contains(&s.id)).collect(); if s.is_empty() { return then(Err("Bildschirm nicht gefunden".into())); } let px: Vec<[i32; 4]> = s.iter().map(|s| pf::px_of(s.r)).collect(); let hid = win::veil();
    std::thread::spawn(move || {
        let t = now(); if hid { std::thread::sleep(std::time::Duration::from_millis(sys::SETTLE_MS)); } let r = sys::grab(&px, cursor); if hid { pf::post(|_| win::unveil()); } if std::env::var_os("KNIPS_STATS").is_some() { eprintln!("Bildschirm gelesen in {:.0} ms", (now() - t) * 1e3); }
        then(r.map(|v| v.into_iter().zip(s).map(|(p, s)| { let scale = p.w as f32 / s.r.w.max(1.0); Shot { img: Arc::new(CgImg(Arc::new(p))), display: s.id, scale } }).collect()));
    });
}
/// Fotografiert ein einzelnes Fenster, wahlweise mit Schatten.
pub fn window(id: u32, cursor: bool, shadow: bool, then: impl FnOnce(Result<CgImg, String>) + Send + 'static) {
    let sc = windows().iter().find(|w| w.id == id).and_then(|w| pf::screens().into_iter().find(|s| s.r.has(w.r.center()))).map_or(1.0, |s| s.scale);
    std::thread::spawn(move || then(sys::grab_window(id, cursor).map(|p| { let p = p.settle(); CgImg(Arc::new(if shadow { with_shadow(&p, sc) } else { p })) })));
}
/// Weicher Schatten rund um das Fenster, wie ihn ein schwebendes Fenster wirft.
fn with_shadow(p: &Pix, sc: f32) -> Pix {
    let (m, r) = ((48.0 * sc) as usize, (16.0 * sc).max(1.0) as usize); let dy = (14.0 * sc) as usize; let (w, h) = (p.w + 2 * m, p.h + 2 * m); let mut a = vec![0f32; w * h]; for y in 0..p.h { for x in 0..p.w { a[(y + m + dy).min(h - 1) * w + x + m] = f32::from(p.px[(y * p.w + x) * 4 + 3]) / 255.0; } }
    // Drei Kästen hintereinander kommen einer Glockenkurve sehr nahe.
    let n = (2 * r + 1) as f32; for _ in 0..3 {
        for row in a.chunks_exact_mut(w) { let s = row.to_vec(); let mut t: f32 = s[..r].iter().sum(); for x in 0..w { if x + r < w { t += s[x + r]; } if x > r { t -= s[x - r - 1]; } row[x] = t / n; } }
        let s = a.clone(); let mut t = vec![0f32; w]; for y in 0..r { for x in 0..w { t[x] += s[y * w + x]; } } for y in 0..h { for x in 0..w { if y + r < h { t[x] += s[(y + r) * w + x]; } if y > r { t[x] -= s[(y - r - 1) * w + x]; } a[y * w + x] = t[x] / n; } } }
    let mut px = vec![0u8; w * h * 4]; for (o, a) in px.chunks_exact_mut(4).zip(&a) { o[3] = (a.clamp(0.0, 1.0) * 0.42 * 255.0) as u8; }
    for y in 0..p.h { for x in 0..p.w { let s = &p.px[(y * p.w + x) * 4..][..4]; let o = &mut px[((y + m) * w + x + m) * 4..][..4]; let (sa, oa) = (f32::from(s[3]) / 255.0, f32::from(o[3]) / 255.0); let ra = sa + oa * (1.0 - sa); if ra > 0.0 { for c in 0..3 { o[c] = (f32::from(s[c]) * sa / ra) as u8; } o[3] = (ra * 255.0).round() as u8; } } }
    Pix { w, h, px, alpha: true, icc: p.icc.clone() }
}
/// Sichtbares Fenster in globalen Punkten, vorderstes zuerst.
#[derive(Clone, Debug)] pub struct WinInfo { pub id: u32, pub app: String, pub title: String, pub r: Rect }
pub fn windows() -> Vec<WinInfo> { sys::windows().into_iter().map(|(id, app, title, r)| WinInfo { id, app, title, r: pf::from_px(r) }).collect() }
