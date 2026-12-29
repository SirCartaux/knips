//! `mac`: natives macOS-Fundament. Mit `--features port` läuft auch unter macOS das von Windows und Linux, zum Ausprobieren.
fn main() {
    println!("cargo::rustc-check-cfg=cfg(mac)"); println!("cargo::rerun-if-changed=build.rs"); println!("cargo::rerun-if-changed=src/jxl.c"); println!("cargo::rerun-if-env-changed=KNIPS_NUR_PRUEFEN");
    let v = |n: &str| std::env::var(n).unwrap_or_default(); if v("CARGO_CFG_TARGET_OS") == "macos" && std::env::var_os("CARGO_FEATURE_PORT").is_none() { println!("cargo::rustc-cfg=mac"); }
    // Für „cargo check“ auf fremde Systeme genügt der Rust-Teil.
    if std::env::var_os("KNIPS_NUR_PRUEFEN").is_some() { return; }
    if v("CARGO_CFG_TARGET_OS") == "linux" { println!("cargo::rerun-if-changed=src/port/linux/pw.c"); let mut c = cc::Build::new(); c.file("src/port/linux/pw.c").flag_if_supported("-Wno-missing-field-initializers"); for d in pkg("libpipewire-0.3") { c.include(d); } c.compile("knipspw"); println!("cargo::rustc-link-lib=dl"); println!("cargo::rustc-link-arg-bins=-Wl,-rpath,$ORIGIN"); }
    if v("CARGO_CFG_TARGET_OS") == "windows" { println!("cargo::rerun-if-changed=assets/icon.ico"); println!("cargo::rerun-if-changed=assets/knips.manifest"); let mut r = winresource::WindowsResource::new(); r.set_icon("assets/icon.ico").set_manifest_file("assets/knips.manifest").set_language(0x0407).set("FileDescription", "Knips").set("ProductName", "Knips").set("CompanyName", "SirCartaux").set("LegalCopyright", "MIT-Lizenz").set("OriginalFilename", "knips.exe"); r.compile().expect("Programmsymbol"); }
    // Erst unsere Brücke, dann libjxl: beim Binden zählt die Reihenfolge.
    let out = std::path::PathBuf::from(v("OUT_DIR")); let mut c = cc::Build::new(); c.file("src/jxl.c").include(out.join("include")).define("JXL_STATIC_DEFINE", None).define("JXL_THREADS_STATIC_DEFINE", None).define("JXL_CMS_STATIC_DEFINE", None);
    jpegxl_src::build(); c.compile("knipsjxl"); println!("cargo::rustc-link-lib=static=jxl"); println!("cargo::rustc-link-lib=static=jxl_threads");
}
/// Ordner mit den Headern eines Pakets. Nur die Header werden gebraucht, geladen wird die Bibliothek erst beim Aufnehmen.
fn pkg(n: &str) -> Vec<String> { let o = std::process::Command::new("pkg-config").args(["--cflags-only-I", n]).output().expect("pkg-config fehlt"); assert!(o.status.success(), "{n} fehlt (Paket libpipewire-0.3-dev)"); String::from_utf8_lossy(&o.stdout).split_whitespace().filter_map(|f| f.strip_prefix("-I").map(String::from)).collect() }
