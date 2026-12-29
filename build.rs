//! `mac`: natives macOS-Fundament. Mit `--features port` läuft auch unter macOS das von Windows und Linux, zum Ausprobieren.
fn main() {
    println!("cargo::rustc-check-cfg=cfg(mac)"); println!("cargo::rerun-if-changed=build.rs"); println!("cargo::rerun-if-changed=src/jxl.c"); println!("cargo::rerun-if-env-changed=KNIPS_NUR_PRUEFEN");
    let v = |n: &str| std::env::var(n).unwrap_or_default(); if v("CARGO_CFG_TARGET_OS") == "macos" && std::env::var_os("CARGO_FEATURE_PORT").is_none() { println!("cargo::rustc-cfg=mac"); }
    // Für „cargo check“ auf fremde Systeme genügt der Rust-Teil.
    if std::env::var_os("KNIPS_NUR_PRUEFEN").is_some() { return; }
    // Erst unsere Brücke, dann libjxl: beim Binden zählt die Reihenfolge.
    let out = std::path::PathBuf::from(v("OUT_DIR")); let mut c = cc::Build::new(); c.file("src/jxl.c").include(out.join("include")).define("JXL_STATIC_DEFINE", None).define("JXL_THREADS_STATIC_DEFINE", None).define("JXL_CMS_STATIC_DEFINE", None);
    jpegxl_src::build(); c.compile("knipsjxl"); println!("cargo::rustc-link-lib=static=jxl"); println!("cargo::rustc-link-lib=static=jxl_threads");
}
