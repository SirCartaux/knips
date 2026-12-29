//! Ton über PulseAudio, das auch PipeWire versteht. Die Bibliotheken werden erst bei Bedarf geladen: Ohne Ton läuft Knips trotzdem.
use super::*;
use libloading::Library;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
#[repr(C)] #[derive(Clone, Copy)] struct Spec { format: c_int, rate: u32, channels: u8 }
#[repr(C)] struct Attr { max: u32, tlen: u32, pre: u32, min: u32, frag: u32 }
type P = *mut c_void;
struct Simple { new: unsafe extern "C" fn(*const c_char, *const c_char, c_int, *const c_char, *const c_char, *const Spec, *const c_void, *const Attr, *mut c_int) -> P, read: unsafe extern "C" fn(P, *mut c_void, usize, *mut c_int) -> c_int, write: unsafe extern "C" fn(P, *const c_void, usize, *mut c_int) -> c_int, drain: unsafe extern "C" fn(P, *mut c_int) -> c_int, latency: unsafe extern "C" fn(P, *mut c_int) -> u64, free: unsafe extern "C" fn(P) }
fn lib(n: &'static str) -> Option<&'static Library> { unsafe { Library::new(n) }.ok().map(|l| &*Box::leak(Box::new(l))) }
macro_rules! f { ($l:expr, $n:literal) => { *unsafe { $l.get($n.as_bytes()) }.ok()? } }
fn simple() -> Option<&'static Simple> { static S: OnceLock<Option<Simple>> = OnceLock::new(); S.get_or_init(|| { let l = lib("libpulse-simple.so.0")?; Some(Simple { new: f!(l, "pa_simple_new"), read: f!(l, "pa_simple_read"), write: f!(l, "pa_simple_write"), drain: f!(l, "pa_simple_drain"), latency: f!(l, "pa_simple_get_latency"), free: f!(l, "pa_simple_free") }) }).as_ref() }
struct Pipe(P, &'static Simple); unsafe impl Send for Pipe {} impl Drop for Pipe { fn drop(&mut self) { unsafe { (self.1.free)(self.0); } } }
/// `rec`: Quelle, leer = Standardmikrofon. Ohne: Wiedergabe.
fn pipe(rec: Option<&str>, ch: u8) -> Result<Pipe, String> { let s = simple().ok_or("libpulse fehlt")?; let sp = Spec { format: 5, rate: 48000, channels: ch }; let b = 4 * u32::from(ch); let a = Attr { max: u32::MAX, tlen: 48 * 60 * b, pre: 48 * 20 * b, min: u32::MAX, frag: 480 * b }; let dev = rec.filter(|d| !d.is_empty()).and_then(|d| CString::new(d).ok()); let mut e = 0; let p = unsafe { (s.new)(std::ptr::null(), c"Knips".as_ptr(), if rec.is_some() { 2 } else { 1 }, dev.as_ref().map_or(std::ptr::null(), |d| d.as_ptr()), if rec.is_some() { c"Aufnahme".as_ptr() } else { c"Wiedergabe".as_ptr() }, &sp, std::ptr::null(), &a, &mut e) }; if p.is_null() { Err(format!("Der Ton lässt sich nicht öffnen (Fehler {e})")) } else { Ok(Pipe(p, s)) } }
/// Hört zu, bis `stop` gesetzt ist. `mic`: None = Systemton (zwei Kanäle), sonst Mikrofon (ein Kanal), leer = Standardgerät.
pub fn listen(mic: Option<&str>, stop: &AtomicBool, f: &mut dyn FnMut(f64, &[f32])) -> Result<(), String> {
    let ch = if mic.is_some() { 1u8 } else { 2 }; let dev = mic.unwrap_or("@DEFAULT_MONITOR@").to_string(); let mut bad = 0;
    while !stop.load(Ordering::Acquire) {
        let r = pipe(Some(&dev), ch).or_else(|e| if mic.is_some_and(|m| !m.is_empty()) { pipe(Some(""), ch) } else { Err(e) }); let p = match r { Ok(p) => p, Err(e) => { bad += 1; if bad > 20 { return Err(e); } std::thread::sleep(Duration::from_millis(250)); continue; } };
        // Gelesen wird in einem eigenen Thread, denn das Warten auf Ton lässt sich nicht abbrechen.
        let (tx, rx) = std::sync::mpsc::sync_channel::<(f64, Vec<f32>)>(400); std::thread::spawn(move || { let p = p; let mut b = vec![0f32; 480 * ch as usize]; let mut e = 0; loop { if unsafe { (p.1.read)(p.0, b.as_mut_ptr().cast(), b.len() * 4, &mut e) } < 0 { break; } let late = unsafe { (p.1.latency)(p.0, &mut e) }; let late = if late < 2_000_000 { late as f64 / 1e6 } else { 0.0 }; if tx.send((crate::ffi::now() - late - 0.01, b.clone())).is_err() { break; } } });
        loop { if stop.load(Ordering::Acquire) { break; } match rx.recv_timeout(Duration::from_millis(50)) { Ok((t, b)) => { bad = 0; f(t, &b); } Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {} Err(_) => { bad += 1; if bad > 20 { return Err("Die Tonquelle ist verschwunden".into()); } std::thread::sleep(Duration::from_millis(100)); break; } } }
    } Ok(())
}
/// Spielt ab, solange `f` Nachschub liefert (zwei Kanäle).
pub fn stream(f: &mut dyn FnMut(&mut [f32]) -> bool) { let p = match pipe(None, 2) { Ok(p) => p, Err(e) => return eprintln!("Ton: {e}") }; let mut b = vec![0f32; 960]; let mut e = 0; loop { b.fill(0.0); let more = f(&mut b); if unsafe { (p.1.write)(p.0, b.as_ptr().cast(), b.len() * 4, &mut e) } < 0 { return; } if !more { break; } } unsafe { (p.1.drain)(p.0, &mut e); } }
pub fn play(v: &[f32]) { let mut i = 0; stream(&mut |b| { for o in b.chunks_exact_mut(2) { let x = v.get(i).copied().unwrap_or(0.0); o.fill(x); i += 1; } i < v.len() }); }
pub fn beep() { std::thread::spawn(|| { let v: Vec<f32> = (0..5800).map(|i| { let t = i as f32 / 48000.0; (t * 620.0 * std::f32::consts::TAU).sin() * 0.14 * (1.0 - i as f32 / 5800.0) * (i as f32 / 200.0).min(1.0) }).collect(); play(&v); }); }
/// Anfang von `pa_source_info`; mehr braucht Knips nicht.
#[repr(C)] struct Info { name: *const c_char, index: u32, description: *const c_char, spec: Spec, map: [u32; 33], module: u32, volume: [u32; 33], mute: c_int, monitor: u32 }
/// Mikrofone als (Kennung, Name). Die Mithör-Quellen der Lautsprecher gehören nicht dazu.
pub fn mics() -> Vec<(String, String)> {
    fn ask() -> Option<Vec<(String, String)>> {
        type L = Vec<(String, String)>; let l = lib("libpulse.so.0")?; unsafe extern "C" fn each(_: P, i: *const Info, end: c_int, u: P) { unsafe { let v = &mut *u.cast::<(L, bool)>(); if end != 0 || i.is_null() { v.1 = true; return; } let i = &*i; if i.monitor == u32::MAX { let s = |p: *const c_char| if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() }; v.0.push((s(i.name), s(i.description))); } } }
        let (new, api, iter, free): (unsafe extern "C" fn() -> P, unsafe extern "C" fn(P) -> P, unsafe extern "C" fn(P, c_int, *mut c_int) -> c_int, unsafe extern "C" fn(P)) = (f!(l, "pa_mainloop_new"), f!(l, "pa_mainloop_get_api"), f!(l, "pa_mainloop_iterate"), f!(l, "pa_mainloop_free")); let (cnew, conn, state, bye, unref): (unsafe extern "C" fn(P, *const c_char) -> P, unsafe extern "C" fn(P, *const c_char, c_int, P) -> c_int, unsafe extern "C" fn(P) -> c_int, unsafe extern "C" fn(P), unsafe extern "C" fn(P)) = (f!(l, "pa_context_new"), f!(l, "pa_context_connect"), f!(l, "pa_context_get_state"), f!(l, "pa_context_disconnect"), f!(l, "pa_context_unref")); let (list, ounref): (unsafe extern "C" fn(P, unsafe extern "C" fn(P, *const Info, c_int, P), P) -> P, unsafe extern "C" fn(P)) = (f!(l, "pa_context_get_source_info_list"), f!(l, "pa_operation_unref"));
        unsafe { let m = new(); if m.is_null() { return None; } let c = cnew(api(m), c"Knips".as_ptr()); let mut v: (L, bool) = (vec![], false); let t = crate::ffi::now(); let mut op: P = std::ptr::null_mut(); if conn(c, std::ptr::null(), 1, std::ptr::null_mut()) >= 0 { while crate::ffi::now() - t < 1.5 && !v.1 { let r = iter(m, 0, std::ptr::null_mut()); if r < 0 { break; } match state(c) { 4 if op.is_null() => op = list(c, each, (&raw mut v).cast()), 5 | 6 => break, _ => {} } if r == 0 { std::thread::sleep(Duration::from_millis(2)); } } } if !op.is_null() { ounref(op); } bye(c); unref(c); free(m); Some(v.0) }
    }
    ask().unwrap_or_default()
}
pub fn mic_state() -> isize { 3 }
