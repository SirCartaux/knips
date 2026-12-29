//! Zeitgeber und kleine Helfer, die unter macOS direkt vom System kommen.
use std::{sync::OnceLock, time::Instant};
/// Sekunden seit dem Programmstart (monoton).
pub fn now() -> f64 { static T: OnceLock<Instant> = OnceLock::new(); T.get_or_init(Instant::now).elapsed().as_secs_f64() + 1.0 }
/// Speichert BGRA-Pixel (vormultipliziert) als PNG, für die Bildtests.
#[cfg(any(debug_assertions, feature = "probe"))]
pub fn write_png(p: &std::path::Path, w: usize, h: usize, px: &[u8]) -> bool {
    let px = px.chunks_exact(4).flat_map(|c| { let a = u32::from(c[3]); let f = |v: u8| if a == 0 { 0 } else { (u32::from(v) * 255 / a).min(255) as u8 }; [f(c[2]), f(c[1]), f(c[0]), c[3]] }).collect();
    crate::encode::png(&crate::encode::Pix { w, h, px, alpha: false, icc: vec![] }.settle(), 0).is_ok_and(|b| std::fs::write(p, b).is_ok())
}
