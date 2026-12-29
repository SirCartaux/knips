//! Systemweite Tastenkürzel (Carbon) und das Ausleihen von Apples Foto-Kürzeln.
use crate::model::{Action, Combo};
use std::{cell::RefCell, ffi::c_void};
#[repr(C)] #[derive(Clone, Copy)] struct Id { sig: u32, id: u32 }
#[repr(C)] struct Spec { class: u32, kind: u32 }
type Handler = extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;
#[link(name = "Carbon", kind = "framework")] unsafe extern "C" {
    fn RegisterEventHotKey(code: u32, mods: u32, id: Id, target: *mut c_void, opt: u32, out: *mut *mut c_void) -> i32; fn UnregisterEventHotKey(r: *mut c_void) -> i32; fn GetApplicationEventTarget() -> *mut c_void;
    fn InstallEventHandler(t: *mut c_void, h: Handler, n: usize, s: *const Spec, u: *mut c_void, out: *mut *mut c_void) -> i32; fn GetEventParameter(e: *mut c_void, n: u32, ty: u32, a: *mut u32, sz: usize, got: *mut usize, d: *mut c_void) -> i32;
}
#[link(name = "CoreGraphics", kind = "framework")] unsafe extern "C" { fn CGSSetSymbolicHotKeyEnabled(k: i32, on: bool) -> i32; fn CGSIsSymbolicHotKeyEnabled(k: i32) -> bool; }
thread_local! { static LIVE: RefCell<Vec<(*mut c_void, Action)>> = const { RefCell::new(vec![]) }; static INST: RefCell<bool> = const { RefCell::new(false) }; static LENT: RefCell<Vec<i32>> = const { RefCell::new(vec![]) }; }
extern "C" fn fired(_: *mut c_void, e: *mut c_void, _: *mut c_void) -> i32 {
    let mut i = Id { sig: 0, id: 0 }; let ok = unsafe { GetEventParameter(e, u32::from_be_bytes(*b"----"), u32::from_be_bytes(*b"hkid"), std::ptr::null_mut(), size_of::<Id>(), std::ptr::null_mut(), (&raw mut i).cast()) };
    if ok == 0 && i.id == ESC { super::later(crate::app::App::count_stop); return 0; }
    if ok == 0 { if let Some(a) = LIVE.with_borrow(|l| l.get(i.id as usize).map(|x| x.1)) { super::later(move |app| app.action(a)); } } 0
}
const ESC: u32 = 9000;
/// Escape bricht den Countdown ab, egal welches Programm gerade vorn ist. Gilt nur, solange er läuft.
pub fn esc(on: bool) {
    thread_local! { static E: std::cell::Cell<*mut c_void> = const { std::cell::Cell::new(std::ptr::null_mut()) }; } let old = E.replace(std::ptr::null_mut()); if !old.is_null() { unsafe { UnregisterEventHotKey(old); } }
    if on { listen(); let mut r = std::ptr::null_mut(); if unsafe { RegisterEventHotKey(53, 0, Id { sig: u32::from_be_bytes(*b"KNPS"), id: ESC }, GetApplicationEventTarget(), 0, &mut r) } == 0 { E.set(r); } }
}
fn listen() { unsafe { INST.with_borrow_mut(|i| if !*i { *i = true; let s = Spec { class: u32::from_be_bytes(*b"keyb"), kind: 5 }; InstallEventHandler(GetApplicationEventTarget(), fired, 1, &s, std::ptr::null_mut(), std::ptr::null_mut()); }); } }
pub fn clear() { LIVE.with_borrow_mut(|l| for (r, _) in l.drain(..) { if !r.is_null() { unsafe { UnregisterEventHotKey(r); } } }); }
/// Meldet alle Kürzel neu an und nennt die, die ein anderes Programm schon hält.
pub fn set(keys: &[(Action, Combo)]) -> Vec<Action> {
    clear(); let mut bad = vec![];
    listen();
    for (a, c) in keys { let m = u32::from(c.cmd) << 8 | u32::from(c.shift) << 9 | u32::from(c.alt) << 11 | u32::from(c.ctrl) << 12; let mut r = std::ptr::null_mut(); let id = LIVE.with_borrow(Vec::len) as u32; let e = unsafe { RegisterEventHotKey(c.code.into(), m, Id { sig: u32::from_be_bytes(*b"KNPS"), id }, GetApplicationEventTarget(), 0, &mut r) }; if e != 0 { bad.push(*a); } LIVE.with_borrow_mut(|l| l.push((r, *a))); }
    bad
}
/// Schaltet Apples ⇧⌘3/4/5 für die Dauer der Sitzung aus oder gibt sie zurück. Die Systemeinstellungen bleiben unberührt.
/// `known` sind Kürzel, die ein früherer, abgestürzter Lauf nicht zurückgeben konnte. Liefert die nun ausgeliehenen.
pub fn lend(on: bool, known: &[i32]) -> Vec<i32> { LENT.with_borrow_mut(|l| unsafe { for k in known { if !l.contains(k) { l.push(*k); } } if on { for k in [28, 29, 30, 31, 184] { if CGSIsSymbolicHotKeyEnabled(k) { CGSSetSymbolicHotKeyEnabled(k, false); if !l.contains(&k) { l.push(k); } } } } else { for k in l.drain(..) { CGSSetSymbolicHotKeyEnabled(k, true); } } l.clone() }) }
/// Nur für Selbsttests: stellt Knips ein Kürzel-Ereignis zu, wie macOS es nach dem Tastendruck tut.
#[cfg(any(debug_assertions, feature = "probe"))] pub fn simulate(a: Option<Action>) -> i32 {
    unsafe extern "C" { fn CreateEvent(al: *const c_void, class: u32, kind: u32, t: f64, attr: u32, out: *mut *mut c_void) -> i32; fn SetEventParameter(e: *mut c_void, n: u32, ty: u32, sz: usize, d: *const c_void) -> i32; fn SendEventToEventTarget(e: *mut c_void, t: *mut c_void) -> i32; fn ReleaseEvent(e: *mut c_void); }
    let Some(n) = a.map_or(Some(ESC as usize), |a| LIVE.with_borrow(|l| l.iter().position(|x| x.1 == a))) else { return -1 }; let i = Id { sig: u32::from_be_bytes(*b"KNPS"), id: n as u32 }; let mut e = std::ptr::null_mut();
    unsafe { CreateEvent(std::ptr::null(), u32::from_be_bytes(*b"keyb"), 5, 0.0, 0, &mut e); SetEventParameter(e, u32::from_be_bytes(*b"----"), u32::from_be_bytes(*b"hkid"), size_of::<Id>(), (&raw const i).cast()); let r = SendEventToEventTarget(e, GetApplicationEventTarget()); ReleaseEvent(e); r }
}
