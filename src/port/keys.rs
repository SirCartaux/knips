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
