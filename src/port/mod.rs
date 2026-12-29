//! Dienste des Systems für Windows und Linux: Dateien, Zwischenablage, Töne, Dialoge, Bildschirme. Was sich je System unterscheidet, liegt in `sys`.
pub mod keys;
pub mod win;
#[cfg(windows)] #[path = "sys_win.rs"] pub mod sys;
#[cfg(target_os = "linux")] #[path = "sys_linux.rs"] pub mod sys;
#[cfg(target_os = "macos")] #[path = "sys_probe.rs"] pub mod sys;
use crate::{app::App, gfx::{rect, Col, Rect, P2, p2}};
use crate::ffi::now;
use std::{borrow::Cow, cell::RefCell, path::{Path, PathBuf}, sync::{atomic::{AtomicBool, Ordering}, Mutex}};

// ---- Aufgaben für den Hauptthread --------------------------------------------------------------------
type Later = Box<dyn FnOnce(&mut App)>;
type Posted = Box<dyn FnOnce(&mut App) + Send>;
thread_local! { static LATER: RefCell<Vec<Later>> = const { RefCell::new(vec![]) }; }
static POSTED: Mutex<Vec<Posted>> = Mutex::new(vec![]);
pub fn wake() { win::wake(); }
/// Läuft bald auf dem Hauptthread mit Zugriff auf die App.
pub fn later(f: impl FnOnce(&mut App) + 'static) { LATER.with_borrow_mut(|l| l.push(Box::new(f))); wake(); }
/// Wie `later`, aber von jedem Thread aus.
pub fn post(f: impl FnOnce(&mut App) + Send + 'static) { POSTED.lock().unwrap().push(Box::new(f)); wake(); }
pub fn run_queue(a: &mut App) { let v = std::mem::take(&mut *POSTED.lock().unwrap()); for f in v { f(a); } for f in LATER.with_borrow_mut(std::mem::take) { f(a); } }
pub fn pool<T>(f: impl FnOnce() -> T) -> T { f() }

/// Texte mit Tastenzeichen und Systemnamen in der Sprache dieses Systems.
pub fn t(s: &'static str) -> Cow<'static, str> {
    if s.is_ascii() && !s.contains("Finder") && !s.contains("macOS") { return s.into(); } let files = if cfg!(windows) { "Explorer" } else { "Dateimanager" };
    let mut o = s.to_string(); for (a, b) in [("⇧⌥", "Umschalt+Alt+"), ("⌥⇧", "Umschalt+Alt+"), ("⇧⌘", "Strg+Umschalt+"), ("⌘⇧", "Strg+Umschalt+"), ("mit ⌥ ", "mit Alt "), ("⌘", "Strg+"), ("⌥", "Alt+"), ("⇧", "Umschalt+"), ("⌃", "Strg+"), ("⌫", "Rücktaste"), ("↩", "Eingabe"), ("Im Finder zeigen", "Im Ordner zeigen"), ("im Finder", if cfg!(windows) { "im Explorer" } else { "im Dateimanager" }), ("Finder", files), ("macOS", "Das System"), ("Menüleiste", "Infoleiste")] { if o.contains(a) { o = o.replace(a, b); } } o.into()
}
pub fn home() -> PathBuf { dirs::home_dir().unwrap_or_else(|| ".".into()) }
/// Ordner des Nutzers für Bilder oder Videos.
pub fn media(video: bool) -> PathBuf { if video { dirs::video_dir().unwrap_or_else(|| home().join("Videos")) } else { dirs::picture_dir().unwrap_or_else(|| home().join(if cfg!(windows) { "Pictures" } else { "Bilder" })) } }
/// Datenordner und Zwischenspeicher.
pub fn places() -> (PathBuf, PathBuf) { let n = if cfg!(target_os = "linux") { "knips" } else { "Knips" }; let d = dirs::config_dir().unwrap_or_else(home).join(n); let c = dirs::cache_dir().map_or_else(|| d.join("Zwischenspeicher"), |c| if cfg!(windows) { c.join(n).join("Zwischenspeicher") } else { c.join(n) }); (d, c) }
/// Die Fensterknöpfe sitzen in der eigenen Titelleiste des Systems.
pub const KNOPF_L: f32 = 20.0;
/// Die Auswahl liegt deckend über dem Bildschirm und zeigt das vorher aufgenommene Bild.
pub const ERST_BILD: bool = true;
pub fn space_up() -> bool { !win::SPACE.load(Ordering::Relaxed) }
pub fn ask_right(_first: bool) {}

// ---- Dateien --------------------------------------------------------------------------------------------
pub fn trash(p: &Path) -> Result<PathBuf, String> {
    // Selbsttests werfen nichts in den echten Papierkorb.
    if dry() { let d = std::env::temp_dir().join("knips-testpapierkorb"); let _ = std::fs::create_dir_all(&d); let q = d.join(p.file_name().unwrap_or_default()); return std::fs::rename(p, &q).map(|()| q).map_err(|e| e.to_string()); }
    trash::delete(p).map(|()| p.to_path_buf()).map_err(|e| e.to_string())
}
/// Holt eine Datei aus dem Papierkorb zurück.
pub fn restore(from: &Path, to: &Path) -> Result<(), String> {
    if from != to { return std::fs::rename(from, to).map_err(|e| e.to_string()); }
    #[cfg(not(target_os = "macos"))] { use trash::os_limited::{list, restore_all}; let same = |a: &Path| a == to || cfg!(windows) && a.to_string_lossy().to_lowercase() == to.to_string_lossy().to_lowercase(); let i = list().map_err(|e| e.to_string())?.into_iter().filter(|i| same(&i.original_path())).max_by_key(|i| i.time_deleted).ok_or("Die Datei liegt nicht mehr im Papierkorb")?; restore_all([i]).map_err(|e| e.to_string()) }
    #[cfg(target_os = "macos")] Err("Hier nicht möglich".into())
}
/// Liegt die Datei auf einem Laufwerk, das gerade fehlen darf?
pub fn away(p: &Path) -> bool { sys::away(p) }
/// Gibt `t` die Zeitstempel und Rechte von `dst`.
pub fn alike(dst: &Path, t: &Path) {
    let Ok(m) = dst.metadata() else { return }; let Ok(f) = std::fs::File::options().write(true).open(t) else { return };
    let mut ft = std::fs::FileTimes::new(); if let Ok(x) = m.modified() { ft = ft.set_modified(x); } #[cfg(windows)] if let Ok(c) = m.created() { use std::os::windows::fs::FileTimesExt; ft = ft.set_created(c); } let _ = f.set_times(ft); let _ = std::fs::set_permissions(t, m.permissions());
}
/// Lesezeichen: findet eine Datei wieder, auch wenn sie inzwischen im selben Ordner umbenannt wurde.
pub fn bookmark(p: &Path) -> Option<Vec<u8>> { let i = sys::file_id(p)?; serde_json::to_vec(&(i, p)).ok() }
pub fn resolve(b: &[u8]) -> Option<PathBuf> { let (i, p): ((u64, u64), PathBuf) = serde_json::from_slice(b).ok()?; if sys::file_id(&p) == Some(i) { return Some(p); } std::fs::read_dir(p.parent()?).ok()?.flatten().map(|e| e.path()).find(|q| sys::file_id(q) == Some(i)) }
pub fn dry() -> bool { cfg!(any(debug_assertions, feature = "probe")) && std::env::var_os("KNIPS_DRY").is_some() }
pub fn reveal<P: AsRef<Path>>(p: &[P]) { if dry() || p.is_empty() { return; } let v: Vec<PathBuf> = p.iter().map(|p| p.as_ref().to_path_buf()).collect(); std::thread::spawn(move || sys::reveal(&v)); }
pub fn open_path(p: &Path) { if !dry() { sys::open(p.as_os_str()); } }
pub fn open_url(s: &str) { if !dry() { sys::open(s.as_ref()); } }
pub fn front_app() -> String { sys::front() }

// ---- Zwischenablage --------------------------------------------------------------------------------------
static CLIP: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);
/// Die Verbindung bleibt offen: Unter Linux liefert das Programm selbst den Inhalt, solange es läuft.
fn clip<T>(f: impl Fn(&mut arboard::Clipboard) -> Result<T, arboard::Error>) -> Option<T> {
    let mut c = CLIP.lock().unwrap(); for i in 0..6 { if c.is_none() { *c = arboard::Clipboard::new().ok(); } if let Some(x) = c.as_mut() { match f(x) { Ok(v) => return Some(v), Err(arboard::Error::ContentNotAvailable) => return None, Err(e) => { if i == 5 { eprintln!("Zwischenablage: {e}"); } if !matches!(e, arboard::Error::ClipboardOccupied) { *c = None; } } } } std::thread::sleep(std::time::Duration::from_millis(25)); } None
}
pub fn set_clipboard(s: &str) { if !dry() { clip(|c| c.set_text(s)); } }
pub fn clipboard() -> Option<String> { clip(arboard::Clipboard::get_text) }
pub fn clip_files<P: AsRef<Path>>(f: &[P]) { if dry() { return; } let v: Vec<PathBuf> = f.iter().map(|p| p.as_ref().to_path_buf()).collect(); clip(|c| c.set().file_list(&v)); }
pub fn clip_png(b: &[u8]) { if dry() { return; } let Some(p) = crate::gfx::bilder::decode(b) else { return }; std::thread::spawn(move || clip(|c| c.set_image(arboard::ImageData { width: p.w, height: p.h, bytes: Cow::Borrowed(&p.px) }))); }

// ---- Töne ------------------------------------------------------------------------------------------------
pub fn beep() { if !dry() { sys::beep(); } }
#[derive(Clone, Copy, PartialEq, Debug)] pub enum Klang { Foto, Start, Ende, Papierkorb, Tick, Plopp }
/// Läuft eine Aufnahme mit Systemton? Dann schweigt Knips, sonst wäre es im Video zu hören.
pub static STILL: AtomicBool = AtomicBool::new(false);
pub fn sound(k: Klang) { if dry() || STILL.load(Ordering::Relaxed) { return; } std::thread::spawn(move || sys::play(&tone(k))); }
/// Alle Töne sind selbst gerechnet: 48 kHz, ein Kanal.
pub fn tone(k: Klang) -> Vec<f32> {
    use std::f32::consts::TAU; let mut seed = 0x2F6E_2B1Du32; let mut noise = move || { seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5; seed as f32 / u32::MAX as f32 * 2.0 - 1.0 }; let n = |s: f32| (s * 48000.0) as usize; let bell = |t: f32, f: f32, d: f32| if t < 0.0 { 0.0 } else { (TAU * f * t).sin() * (-t / d).exp() * (t * 900.0).min(1.0) };
    match k {
        Klang::Foto => { let (mut a, mut b) = (0.0f32, 0.0f32); (0..n(0.20)).map(|i| { let t = i as f32 / 48000.0; let x = noise(); a += 0.45 * (x - a); b += 0.08 * (x - b); let c = |t0: f32, d: f32| if t < t0 { 0.0 } else { (-(t - t0) / d).exp() }; let s = (a - b) * (c(0.0, 0.007) + 0.75 * c(0.055, 0.011) + 0.22 * c(0.075, 0.03)); (s + 0.10 * bell(t - 0.055, 180.0, 0.02)) * 0.75 }).collect() }
        Klang::Start => (0..n(0.42)).map(|i| { let t = i as f32 / 48000.0; 0.20 * (bell(t, 659.3, 0.10) + bell(t - 0.10, 987.8, 0.12)) }).collect(),
        Klang::Ende => (0..n(0.42)).map(|i| { let t = i as f32 / 48000.0; 0.20 * (bell(t, 987.8, 0.10) + bell(t - 0.10, 659.3, 0.12)) }).collect(),
        Klang::Papierkorb => { let mut a = 0.0f32; (0..n(0.30)).map(|i| { let t = i as f32 / 48000.0; let g = (TAU * 23.0 * t).sin().abs().powi(3) * (-t / 0.10).exp() * (t * 60.0).min(1.0); let x = noise(); a += 0.30 * (x - a); a * g * 0.6 }).collect() }
        Klang::Tick => (0..n(0.09)).map(|i| 0.16 * bell(i as f32 / 48000.0, 1760.0, 0.016)).collect(),
        Klang::Plopp => (0..n(0.12)).map(|i| { let t = i as f32 / 48000.0; 0.28 * (TAU * (420.0 * t + 900.0 * t * t)).sin() * (-t / 0.03).exp() * (t * 700.0).min(1.0) }).collect(),
    }
}
pub fn haptic() {}

// ---- Dialoge -------------------------------------------------------------------------------------------------
fn dialog(d: rfd::FileDialog, ask: impl FnOnce(rfd::FileDialog) -> Option<PathBuf> + Send + 'static, then: impl FnOnce(&mut App, PathBuf) + 'static) {
    // `then` gehört dem Hauptthread; es wartet dort unter einer Nummer, bis die Antwort kommt.
    thread_local! { static OPEN: RefCell<Vec<(u64, Box<dyn FnOnce(&mut App, PathBuf)>)>> = const { RefCell::new(vec![]) }; } let id = (crate::ffi::now() * 1e6) as u64; OPEN.with_borrow_mut(|o| o.push((id, Box::new(then))));
    std::thread::spawn(move || { let p = ask(d); post(move |a| { let f = OPEN.with_borrow_mut(|o| o.iter().position(|x| x.0 == id).map(|i| o.remove(i))); if let (Some(f), Some(p)) = (f, p) { f.1(a, p); } }); });
}
pub fn pick_folder(w: &win::W, dir: &Path, then: impl FnOnce(&mut App, PathBuf) + 'static) { dialog(rfd::FileDialog::new().set_parent(&*w.win).set_directory(dir).set_title("Ordner auswählen"), rfd::FileDialog::pick_folder, then); }
pub fn save_as(name: &str, then: impl FnOnce(&mut App, PathBuf) + 'static) { let mut d = rfd::FileDialog::new().set_file_name(name).set_directory(media(false)).set_title("Kopie sichern"); if let Some((_, e)) = name.rsplit_once('.') { d = d.add_filter(e.to_uppercase(), &[e]); } if let Some(w) = win::find(win::Kind::Main).or_else(|| win::find(win::Kind::Editor)) { d = d.set_parent(&*w.win); } dialog(d, rfd::FileDialog::save_file, then); }
/// Meldung ohne Oberfläche, wenn Knips gar nicht erst starten kann.
pub fn alarm(s: &str) { eprintln!("{s}"); if !dry() { rfd::MessageDialog::new().set_title("Knips").set_description(s).set_level(rfd::MessageLevel::Error).show(); } }

// ---- System ----------------------------------------------------------------------------------------------------
/// Bildschirm in globalen Punkten. Der Ursprung liegt auf seiner Pixelposition, die Größe ist durch den Maßstab geteilt; so bleibt jeder Punkt eindeutig.
#[derive(Clone, Debug)] pub struct Scr { pub id: u32, pub r: Rect, pub vis: Rect, pub scale: f32, pub hz: f32, pub name: String }
pub(crate) static SCREENS: Mutex<Vec<(Scr, [i32; 4])>> = Mutex::new(vec![]);
pub fn screens() -> Vec<Scr> { SCREENS.lock().unwrap().iter().map(|s| s.0.clone()).collect() }
fn near<'a>(l: &'a [(Scr, [i32; 4])], d: impl Fn(&(Scr, [i32; 4])) -> f32) -> Option<&'a (Scr, [i32; 4])> { l.iter().min_by(|a, b| d(a).total_cmp(&d(b))) }
fn gap(r: Rect, p: P2) -> f32 { let x = (r.x - p.x).max(p.x - r.r()).max(0.0); let y = (r.y - p.y).max(p.y - r.b()).max(0.0); x + y + if r.has(p) { 0.0 } else { 0.5 } }
/// Globale Punkte → Pixel [x, y, w, h].
pub fn px_of(r: Rect) -> [i32; 4] { let l = SCREENS.lock().unwrap(); let c = r.center(); let Some((s, p)) = near(&l, |s| gap(s.0.r, c)) else { return [r.x as i32, r.y as i32, r.w as i32, r.h as i32] }; let f = |v: f32| (v * s.scale).round() as i32; let (x, y) = (f(r.x - s.r.x), f(r.y - s.r.y)); [p[0] + x, p[1] + y, f(r.r() - s.r.x) - x, f(r.b() - s.r.y) - y] }
/// Pixel → globale Punkte.
pub fn from_px(r: [i32; 4]) -> Rect { let l = SCREENS.lock().unwrap(); let q = |v: [i32; 4]| rect(v[0] as f32, v[1] as f32, v[2] as f32, v[3] as f32); let c = q(r).center(); let Some((s, p)) = near(&l, |s| gap(q(s.1), c)) else { return q(r) }; rect(s.r.x + (r[0] - p[0]) as f32 / s.scale, s.r.y + (r[1] - p[1]) as f32 / s.scale, r[2] as f32 / s.scale, r[3] as f32 / s.scale) }
pub fn mouse() -> P2 { let (x, y) = sys::mouse().unwrap_or_else(win::last_mouse); let r = from_px([x, y, 0, 0]); p2(r.x, r.y) }
pub fn system_dark() -> bool { sys::dark() }
pub fn system_accent() -> Col { Col::hex(sys::accent().unwrap_or(0x6750A4)) }
pub fn set_appearance(dark: Option<bool>) { win::theme(dark); }
/// Anmeldeobjekt ein- oder ausschalten.
pub fn login_item(on: bool) -> Result<(), String> { if dry() { return Ok(()); } sys::login(on) }
/// Startbefehl für Autostart und Neustart. Ein AppImage startet sich über seine eigene Datei.
pub fn me() -> PathBuf { std::env::var_os("APPIMAGE").map(PathBuf::from).or_else(|| std::env::current_exe().ok()).unwrap_or_default() }
pub fn on_ac() -> bool { sys::on_ac() }
pub fn quit() { later(|a| if a.begin_quit() { quit_now(); }); }
pub fn quit_now() { win::leave(); }
pub fn relaunch() { let _ = std::process::Command::new(me()).spawn(); quit(); }
