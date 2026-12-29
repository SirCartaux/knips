//! `mac`: natives macOS-Fundament. Mit `--features port` läuft auch unter macOS das von Windows und Linux, zum Ausprobieren.
fn main() {
    println!("cargo::rustc-check-cfg=cfg(mac)"); println!("cargo::rerun-if-changed=build.rs");
    let v = |n: &str| std::env::var(n).unwrap_or_default(); if v("CARGO_CFG_TARGET_OS") == "macos" && std::env::var_os("CARGO_FEATURE_PORT").is_none() { println!("cargo::rustc-cfg=mac"); }
}
