//! Attrappe, damit das Fundament von Windows und Linux auch auf einem Mac gebaut und angesehen werden kann. Aufnahmen gibt es hier nicht, nur Testbilder.
#![allow(clippy::unnecessary_wraps)]
use crate::{encode::Pix, model::Combo, platform::win::Kind, record::Source};
use std::{ffi::OsStr, path::{Path, PathBuf}, sync::{atomic::{AtomicBool, Ordering}}, time::Duration};
use winit::{event_loop::EventLoopBuilder, window::{Window, WindowAttributes}};
pub const SETTLE_MS: u64 = 0; pub const HIDDEN_PANELS: bool = true; pub const SHAPES: bool = false; pub const SOFT: bool = false; pub const SHOW_FIRST: bool = true;
pub enum Area { Screen([i32; 4], Option<[i32; 4]>, String), Window(u32) }
pub struct Pull { pub file: PathBuf, pub w: usize, pub h: usize, pub px: Vec<u8>, pub x: i32, pub y: i32 }
pub fn loop_setup(b: &mut EventLoopBuilder<()>) { use winit::platform::macos::*; if crate::platform::win::back() { b.with_activation_policy(ActivationPolicy::Accessory).with_activate_ignoring_other_apps(false); } }
pub fn begin() {} pub fn end() {}
pub fn attributes(a: WindowAttributes, _: Kind) -> WindowAttributes { a }
pub fn prepare(_: &Window, _: Kind) {} pub fn placed(_: &Window, _: [i32; 4], _: Kind) {} pub fn dress(_: &Window, _: bool) {} pub fn gone(_: &Window) {} pub fn focus(_: &Window) {} pub fn shape(_: &Window, _: &[[i32; 4]]) {} pub fn paint(_: &Window, _: usize, _: usize, _: &[u8]) {}
pub fn appear(w: &Window, _key: bool) { w.set_visible(true); }
pub fn work(r: [i32; 4]) -> [i32; 4] { [r[0], r[1] + 50, r[2], r[3] - 50] }
pub fn screen_name(s: &str) -> String { s.into() }
pub fn mouse() -> Option<(i32, i32)> { None } pub fn pressed() -> Option<(bool, i32, i32)> { None }
pub fn dark() -> bool { false } pub fn accent() -> Option<u32> { None } pub fn front() -> String { "Testprogramm".into() } pub fn on_ac() -> bool { true } pub fn away(_: &Path) -> bool { false }
pub fn login(_: bool) -> Result<(), String> { Ok(()) } pub fn beep() {} pub fn play(_: &[f32]) {} pub fn open(_: &OsStr) {} pub fn reveal(_: &[PathBuf]) {}
pub fn file_id(p: &Path) -> Option<(u64, u64)> { use std::os::unix::fs::MetadataExt; p.metadata().ok().map(|m| (m.dev(), m.ino())) }
fn picture(w: usize, h: usize, k: usize) -> Vec<u8> { (0..w * h).flat_map(|i| { let (x, y) = (i % w, i / w); [(x * 255 / w) as u8, (y * 255 / h) as u8, ((x + k * 4) / 40 % 2 * 90 + 60) as u8, 255] }).collect() }
pub fn grab(r: &[[i32; 4]], _: bool) -> Result<Vec<Pix>, String> { Ok(r.iter().map(|r| { let (w, h) = (r[2] as usize, r[3] as usize); Pix { w, h, px: picture(w, h, 0), alpha: false, icc: vec![] } }).collect()) }
pub fn grab_window(_: u32, _: bool) -> Result<Pix, String> { Ok(Pix { w: 900, h: 600, px: picture(900, 600, 0), alpha: false, icc: vec![] }) }
pub fn windows() -> Vec<(u32, String, String, [i32; 4])> { vec![(7, "Testprogramm".into(), "Ein Fenster".into(), [300, 300, 900, 600])] }
pub fn hotkeys(_: &[Combo], _: bool) -> Vec<usize> { vec![] } pub fn tray(_: &str, _: u8) {} pub fn tray_rect() -> Option<[i32; 4]> { None }
pub fn drag(_: &Window, _: Vec<Pull>, lifted: impl Fn() + Send + 'static, done: impl Fn(bool) + Send + 'static) { lifted(); done(false); }
struct Test(usize, usize, usize); impl Source for Test { fn size(&self) -> (usize, usize) { (self.0, self.1) } fn grab(&mut self, to: &mut Vec<u8>) -> Result<bool, String> { self.2 += 1; *to = picture(self.0, self.1, self.2); Ok(true) } fn origin(&self) -> Option<(i32, i32)> { None } }
pub fn source(a: &Area, _: bool, _: u32) -> Result<Box<dyn Source>, String> { let r = match a { Area::Screen(s, r, _) => r.unwrap_or(*s), Area::Window(_) => [0, 0, 900, 600] }; Ok(Box::new(Test(r[2] as usize, r[3] as usize, 0))) }
pub fn listen(mic: Option<&str>, stop: &AtomicBool, f: &mut dyn FnMut(f64, &[f32])) -> Result<(), String> { let ch = if mic.is_some() { 1 } else { 2 }; let mut n = 0usize; while !stop.load(Ordering::Acquire) { std::thread::sleep(Duration::from_millis(10)); let b: Vec<f32> = (0..480).flat_map(|i| { let v = ((n + i) as f32 * std::f32::consts::TAU * 440.0 / 48000.0).sin() * 0.2; std::iter::repeat_n(v, ch) }).collect(); n += 480; f(crate::ffi::now() - 0.01, &b); } Ok(()) }
pub fn stream(f: &mut dyn FnMut(&mut [f32]) -> bool) { let mut b = vec![0f32; 960]; while f(&mut b) { std::thread::sleep(Duration::from_millis(10)); } }
pub fn own_picker() -> bool { false } pub fn keys_work() -> bool { true } pub fn see_through() -> bool { true }
pub fn hand_over(_: u32) -> bool { false }
pub fn mics() -> Vec<(String, String)> { vec![("test".into(), "Testmikrofon".into())] } pub fn mic_state() -> isize { 3 }
