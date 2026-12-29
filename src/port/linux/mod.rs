//! Linux: Fenster und Aufnahme über X11, unter Wayland über die Portale des Desktops. Ton, Infobereich und Ziehen liegen daneben.
mod audio; mod drag; mod portal; mod tray; mod x11;
pub use audio::*; pub use drag::drag; pub use tray::*; pub use x11::*;
use crate::{model::Combo, platform::{win::{self, Kind}, Scr}};
use std::{ffi::OsStr, io::{Read, Write}, os::unix::net::{UnixListener, UnixStream}, path::{Path, PathBuf}, process::{Command, Stdio}, sync::{atomic::{AtomicBool, AtomicU32, Ordering}, OnceLock}, time::Duration};
use winit::{event_loop::EventLoopBuilder, platform::x11::{EventLoopBuilderExtX11, WindowAttributesExtX11, WindowType}, window::{Fullscreen, Window, WindowAttributes}};

/// Leisten kommen mit aufs Bild, also müssen sie vorher weg; so lange braucht der Desktop, bis sie verschwunden sind.
pub const HIDDEN_PANELS: bool = false; pub const SETTLE_MS: u64 = 70; pub const SHAPES: bool = true; pub const SOFT: bool = true; pub const SHOW_FIRST: bool = true;
pub enum Area { Screen([i32; 4], Option<[i32; 4]>, String), Window(u32) }
pub struct Pull { pub file: PathBuf, pub w: usize, pub h: usize, pub px: Vec<u8>, pub x: i32, pub y: i32 }
/// Läuft der Desktop unter Wayland? Dann darf nur er selbst den Bildschirm lesen und Tastenkürzel vergeben.
pub fn wayland() -> bool { static W: OnceLock<bool> = OnceLock::new(); *W.get_or_init(|| std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())) }
/// Unter Wayland wählt man Fenster im Dialog des Desktops aus, nicht in Knips.
pub fn own_picker() -> bool { wayland() }
pub fn loop_setup(b: &mut EventLoopBuilder<()>) {
    // winit bräche ohne diese Bibliothek mit einer unverständlichen Meldung ab. Die beiliegende springt nur ein, wenn das System keine hat, und dann samt ihrem Gegenstück: Verschiedene Fassungen der beiden vertragen sich nicht.
    const X: &str = "libxkbcommon-x11.so.0"; let load = |f: &Path| unsafe { libloading::Library::new(f) }.map(std::mem::forget).is_ok();
    if !load(Path::new(X)) { if let Some(d) = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("lib"))) { for n in ["libxkbcommon.so.0", "libxcb-xkb.so.1", X] { load(&d.join(n)); } } }
    if !load(Path::new(X)) { crate::platform::alarm("Knips braucht das Paket libxkbcommon-x11. Bitte über die Paketverwaltung nachinstallieren."); std::process::exit(1); } b.with_x11(); }
pub fn attributes(a: WindowAttributes, k: Kind) -> WindowAttributes {
    let a = WindowAttributesExtX11::with_name(a, "knips", "knips"); if !k.panel() { return a; }
    // Die Auswahl braucht unter Wayland die Tastatur; die bekommt dort nur ein gewöhnliches Vollbildfenster.
    if wayland() && matches!(k, Kind::Overlay(_)) { return a.with_active(true); } a.with_override_redirect(true).with_x11_window_type(vec![if k == Kind::Tray { WindowType::PopupMenu } else { WindowType::Notification }])
}
pub fn prepare(w: &Window, k: Kind) { if let (true, Kind::Overlay(id)) = (wayland(), k) { let r = crate::platform::screens().iter().find(|s| s.id == id).map(|s| crate::platform::px_of(s.r)); let m = w.available_monitors().find(|m| r.is_some_and(|r| (m.position().x, m.position().y) == (r[0], r[1]))); w.set_fullscreen(Some(Fullscreen::Borderless(m))); } }
pub fn dress(_: &Window, _: bool) {}
pub fn appear(w: &Window, _key: bool) { w.set_visible(true); }
/// Ohne Compositor gibt es keine durchsichtigen Fenster; dann zeichnet Knips im Speicher und schneidet das Fenster zu.
pub fn see_through() -> bool { composited() }
pub fn begin() { tray::start(); look::watch(); } pub fn end() { let _ = std::fs::remove_file(sock()); }

// ---- Erscheinungsbild ----
mod look { use super::*;
    static DARK: AtomicBool = AtomicBool::new(false); static ACCENT: AtomicU32 = AtomicU32::new(0);
    fn read() { let (d, a) = portal::look(); let d = d.unwrap_or_else(|| Command::new("gsettings").args(["get", "org.gnome.desktop.interface", "color-scheme"]).stderr(Stdio::null()).output().is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("dark")) || std::env::var("GTK_THEME").is_ok_and(|t| t.to_lowercase().contains("dark"))); DARK.store(d, Ordering::Relaxed); ACCENT.store(a.map_or(0, |c| c | 0xFF00_0000), Ordering::Relaxed); }
    /// Beim ersten Mal kurz warten, danach hält ein eigener Thread den Stand frisch: Das Portal darf die Oberfläche nie aufhalten.
    pub fn watch() { static ON: OnceLock<()> = OnceLock::new(); ON.get_or_init(|| { let (tx, rx) = std::sync::mpsc::channel(); std::thread::spawn(move || { read(); let _ = tx.send(()); loop { std::thread::sleep(Duration::from_secs(3)); read(); } }); let _ = rx.recv_timeout(Duration::from_millis(400)); }); }
    pub fn dark() -> bool { watch(); DARK.load(Ordering::Relaxed) }
    pub fn accent() -> Option<u32> { watch(); let v = ACCENT.load(Ordering::Relaxed); (v != 0).then_some(v & 0xFF_FFFF) }
}
pub use look::{accent, dark};

// ---- Rechner, Dateien, Anmeldung ----
pub fn screen_name(s: &str) -> String { if s.starts_with("eDP") || s.starts_with("LVDS") { "Eingebauter Bildschirm".into() } else { s.into() } }
pub fn on_ac() -> bool { let Ok(d) = std::fs::read_dir("/sys/class/power_supply") else { return true }; let mut bat = false; for e in d.flatten() { let f = |n: &str| std::fs::read_to_string(e.path().join(n)).unwrap_or_default().trim().to_string(); match f("type").as_str() { "Mains" | "USB" if f("online") == "1" => return true, "Battery" if f("scope") != "Device" => bat = true, _ => {} } } !bat }
/// Wechseldatenträger und Netzlaufwerke dürfen fehlen, ohne dass Aufnahmen aus dem Verlauf fallen.
pub fn away(q: &Path) -> bool { for (top, n) in [("/run/media", 5), ("/media", 4), ("/mnt", 3), ("/run/user", 6)] { if q.starts_with(top) { let root: PathBuf = q.components().take(n).collect(); return !root.exists() || std::fs::read_dir(&root).is_ok_and(|mut d| d.next().is_none()); } } false }
/// Pfad als Teil einer Exec-Zeile.
fn exec() -> String { format!("\"{}\"", crate::platform::me().to_string_lossy().replace('\\', "\\\\").replace('"', "\\\"").replace('%', "%%")) }
pub fn login(on: bool) -> Result<(), String> { let d = dirs::config_dir().ok_or("Kein Einstellungsordner")?.join("autostart"); let f = d.join("knips.desktop"); if !on { return match std::fs::remove_file(f) { Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()), _ => Ok(()) }; } std::fs::create_dir_all(&d).and_then(|()| std::fs::write(f, format!("[Desktop Entry]\nType=Application\nName=Knips\nExec={} --hintergrund\nIcon=knips\nX-GNOME-Autostart-enabled=true\n", exec()))).map_err(|e| e.to_string()) }
/// Der Desktop erkennt Knips an diesem Eintrag; bei AppImage und Archiv legt Knips ihn selbst an.
pub fn register() { let known = std::env::var("XDG_DATA_DIRS").unwrap_or("/usr/local/share:/usr/share".into()).split(':').any(|d| Path::new(d).join("applications/com.cartaux.knips.desktop").exists()); let Some(d) = dirs::data_dir().filter(|_| !known && !crate::platform::dry()) else { return }; let f = d.join("applications/com.cartaux.knips.desktop"); let i = d.join("icons/hicolor/64x64/apps/com.cartaux.knips.png"); let t = include_str!("../../../assets/linux/com.cartaux.knips.desktop").replace("Exec=knips", &format!("Exec={}", exec())); if std::fs::read_to_string(&f).is_ok_and(|o| o == t) { return; } for p in [&f, &i] { let _ = std::fs::create_dir_all(p.parent().unwrap()); } let _ = std::fs::write(f, t); let _ = std::fs::write(i, include_bytes!("../../../assets/symbol-64.png")); }
pub fn open(s: &OsStr) { let s = s.to_os_string(); std::thread::spawn(move || { let _ = Command::new("xdg-open").arg(s).stdout(Stdio::null()).stderr(Stdio::null()).status(); }); }
pub fn uri(p: &Path) -> String { use std::os::unix::ffi::OsStrExt; let mut o = String::from("file://"); for &b in p.as_os_str().as_bytes() { if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) { o.push(b as char); } else { o.push_str(&format!("%{b:02X}")); } } o }
/// Zeigt die Dateien im Dateiverwalter, ausgewählt. Kennt er das nicht, öffnet sich der Ordner.
pub fn reveal(v: &[PathBuf]) { let u: Vec<String> = v.iter().map(|p| uri(p)).collect(); if !portal::show_items(&u) { if let Some(d) = v.first().and_then(|p| p.parent()) { open(d.as_os_str()); } } }
pub fn file_id(p: &Path) -> Option<(u64, u64)> { use std::os::unix::fs::MetadataExt; p.metadata().ok().map(|m| (m.dev(), m.ino())) }

// ---- Zweiter Start ----
fn sock() -> PathBuf { std::env::var_os("XDG_RUNTIME_DIR").map_or_else(|| std::env::temp_dir().join(format!("knips-{}", unsafe { libc::getuid() })), PathBuf::from).join("knips.sock") }
/// Läuft Knips schon? Dann bekommt es den Auftrag und dieser Aufruf ist fertig.
pub fn hand_over(cmd: u32) -> bool {
    let s = sock(); if let Some(d) = s.parent() { let _ = std::fs::create_dir_all(d); } if let Ok(mut c) = UnixStream::connect(&s) { return c.write_all(&cmd.to_le_bytes()).is_ok(); }
    let _ = std::fs::remove_file(&s); if let Ok(l) = UnixListener::bind(&s) { std::thread::spawn(move || for c in l.incoming().flatten() { let mut c = c; let _ = c.set_read_timeout(Some(Duration::from_secs(1))); let mut b = [0u8; 4]; if c.read_exact(&mut b).is_ok() { crate::platform::command(u32::from_le_bytes(b)); } }); } register(); false
}
/// Meldet die Tastenkürzel an; zurück kommen die abgelehnten.
pub fn hotkeys(k: &[Combo], esc: bool) -> Vec<usize> { if wayland() { portal::hotkeys(k); if portal::keys_work() { vec![] } else { (0..k.len()).collect() } } else { x11::grab_keys(k, esc) } }
/// Kann der Desktop Tastenkürzel für andere Programme halten? Sonst muss man sie dort selbst eintragen.
pub fn keys_work() -> bool { !wayland() || portal::keys_work() }
pub fn shape(w: &Window, r: &[[i32; 4]]) { x11::input_shape(w, r); }
#[allow(dead_code)] fn _s(_: &Scr) { let _ = win::back(); }
