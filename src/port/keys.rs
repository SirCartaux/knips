//! Systemweite Tastenkürzel. Das Anmelden erledigt `sys`, hier wird nur zugeordnet.
use crate::model::{Action, Combo};
use std::sync::Mutex;
static LIVE: Mutex<(Vec<(Action, Combo)>, bool)> = Mutex::new((vec![], false));
/// Escape bricht den Countdown ab, egal welches Programm gerade vorn ist. Gilt nur, solange er läuft.
pub const ESC: usize = usize::MAX;
pub fn fired(i: usize) { if i == ESC { return super::post(crate::app::App::count_stop); } let a = LIVE.lock().unwrap().0.get(i).map(|x| x.0); if let Some(a) = a { super::post(move |app| app.action(a)); } }
pub fn esc(on: bool) { let mut l = LIVE.lock().unwrap(); if l.1 != on { l.1 = on; let k: Vec<Combo> = l.0.iter().map(|x| x.1.clone()).collect(); drop(l); super::sys::hotkeys(&k, on); } }
pub fn clear() { *LIVE.lock().unwrap() = (vec![], false); super::sys::hotkeys(&[], false); }
/// Meldet alle Kürzel neu an und nennt die, die ein anderes Programm schon hält.
pub fn set(keys: &[(Action, Combo)]) -> Vec<Action> { *LIVE.lock().unwrap() = (keys.to_vec(), false); let k: Vec<Combo> = keys.iter().map(|x| x.1.clone()).collect(); super::sys::hotkeys(&k, false).into_iter().filter_map(|i| keys.get(i).map(|k| k.0)).collect() }
pub fn lend(_on: bool, _known: &[i32]) -> Vec<i32> { vec![] }
/// Nur für Selbsttests: tut so, als wäre das Kürzel gedrückt worden.
#[cfg(any(debug_assertions, feature = "probe"))] pub fn simulate(a: Option<Action>) -> i32 { let i = match a { None => ESC, Some(a) => match LIVE.lock().unwrap().0.iter().position(|x| x.0 == a) { Some(i) => i, None => return -1 } }; fired(i); 0 }
/// Tastennummer (wie überall in Knips) → Lage auf der Tastatur: Scancode bei Windows, Tastencode des Linux-Kerns. 0 = Sondertaste.
#[cfg_attr(target_os = "macos", allow(dead_code))] pub fn lage(c: u16) -> u32 { match c { 0 => 0x1E, 1 => 0x1F, 2 => 0x20, 3 => 0x21, 4 => 0x23, 5 => 0x22, 6 => 0x2C, 7 => 0x2D, 8 => 0x2E, 9 => 0x2F, 11 => 0x30, 12 => 0x10, 13 => 0x11, 14 => 0x12, 15 => 0x13, 16 => 0x15, 17 => 0x14, 18 => 2, 19 => 3, 20 => 4, 21 => 5, 23 => 6, 22 => 7, 26 => 8, 28 => 9, 25 => 0xA, 29 => 0xB, 27 => 0xC, 24 => 0xD, 30 => 0x1B, 31 => 0x18, 32 => 0x16, 33 => 0x1A, 34 => 0x17, 35 => 0x19, 37 => 0x26, 38 => 0x24, 39 => 0x28, 40 => 0x25, 41 => 0x27, 42 => 0x2B, 43 => 0x33, 44 => 0x35, 45 => 0x31, 46 => 0x32, 47 => 0x34, 10 => 0x29, 50 => 0x56, _ => 0 } }
/// Kennung und Beschriftung eines Kürzels, für Desktops, die sie selbst verwalten.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))] pub fn name(i: usize) -> Option<(String, String)> { LIVE.lock().unwrap().0.get(i).map(|x| (format!("{:?}", x.0).to_lowercase(), x.0.label().to_string())) }
