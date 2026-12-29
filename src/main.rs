#![cfg_attr(windows, windows_subsystem = "windows")]
#![allow(clippy::too_many_arguments, clippy::type_complexity)]
mod app; mod encode; #[allow(dead_code)] mod gfx; mod model; #[allow(dead_code)] mod ui; mod video; mod views;
// Zwei Fundamente mit gleicher Schnittstelle: `mac` spricht direkt mit macOS, `port` bedient Windows und Linux.
#[cfg(mac)] #[path = "mac/mod.rs"] mod platform; #[cfg(mac)] #[path = "mac/ffi.rs"] mod ffi; #[cfg(mac)] #[path = "mac/capture.rs"] mod capture; #[cfg(mac)] #[path = "mac/record.rs"] mod record; #[cfg(mac)] #[path = "mac/film.rs"] mod film;
#[cfg(not(mac))] #[path = "port/mod.rs"] mod platform; #[cfg(not(mac))] #[path = "port/ffi.rs"] mod ffi; #[cfg(not(mac))] #[path = "port/capture.rs"] mod capture; #[cfg(not(mac))] #[path = "port/record.rs"] mod record; #[cfg(not(mac))] #[path = "port/film.rs"] mod film;
#[cfg(any(debug_assertions, feature = "probe"))] mod script;
fn main() {
    let v: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(any(debug_assertions, feature = "probe"))] if v.first().is_some_and(|a| a == "--script") { let s = v[1..].join(" "); #[cfg(not(mac))] if platform::single() { return; } let a = Box::new(app::App::new()); platform::win::run(a, move |a| { a.start(); script::run(&s); }); return; }
    #[cfg(not(mac))] if platform::single() { return; }
    let _ = v; platform::win::run(Box::new(app::App::new()), app::App::start);
}
