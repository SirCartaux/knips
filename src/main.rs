#![allow(clippy::too_many_arguments, clippy::type_complexity)]
mod app; mod capture; mod encode; mod ffi; #[allow(dead_code)] mod gfx; mod model; mod platform; mod record; #[allow(dead_code)] mod ui; mod video; mod views;
#[cfg(any(debug_assertions, feature = "probe"))] mod script;
fn main() {
    let v: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(any(debug_assertions, feature = "probe"))] if v.first().is_some_and(|a| a == "--script") { let s = v[1..].join(" "); let a = Box::new(app::App::new()); platform::win::run(a, move |a| { a.start(); script::run(&s); }); return; }
    let _ = v; platform::win::run(Box::new(app::App::new()), app::App::start);
}
