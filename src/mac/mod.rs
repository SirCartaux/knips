//! macOS-Anbindung: AppKit nur für Fenster, Ereignisse und Systemdialoge – gezeichnet wird alles selbst.
pub mod keys;
pub mod win;
use crate::{app::App, ffi::*, gfx::{rect, Rect}};
pub use objc2::{class, msg_send, rc::{Allocated, Retained}, runtime::{AnyObject, Bool}, sel, MainThreadMarker};
use objc2_core_foundation::{CGPoint as P, CGRect as R, CGSize as S};
use objc2_foundation::NSString;
use std::{cell::RefCell, path::{Path, PathBuf}, sync::{atomic::{AtomicBool, Ordering}, Mutex}};
pub type Obj = Retained<AnyObject>;
pub fn ns(s: &str) -> Retained<NSString> { NSString::from_str(s) }
pub fn url(p: &Path) -> Obj { unsafe { msg_send![class!(NSURL), fileURLWithPath: &*ns(&p.to_string_lossy())] } }
pub fn alloc(c: &objc2::runtime::AnyClass) -> Allocated<AnyObject> { unsafe { msg_send![c, alloc] } }
pub fn nsarr(v: &[Obj]) -> Obj { unsafe { let a: Obj = msg_send![class!(NSMutableArray), array]; for x in v { let _: () = msg_send![&*a, addObject: &**x]; } a } }
pub fn arr_vec(a: &AnyObject) -> Vec<Obj> { unsafe { let n: usize = msg_send![a, count]; (0..n).map(|i| msg_send![a, objectAtIndex: i]).collect() } }
pub fn str_of(o: Option<Retained<NSString>>) -> String { o.map_or(String::new(), |s| s.to_string()) }
pub fn mtm() -> MainThreadMarker { MainThreadMarker::new().expect("Hauptthread") }
/// Aufrufe mit CF-Zeigern laufen bewusst an der Typprüfung von msg_send! vorbei.
pub unsafe fn get_ref(o: &AnyObject, s: objc2::runtime::Sel) -> Ref { unsafe { let f: unsafe extern "C" fn(*const AnyObject, objc2::runtime::Sel) -> Ref = std::mem::transmute(objc2::ffi::objc_msgSend as unsafe extern "C-unwind" fn()); f(o, s) } }
pub unsafe fn set_ref(o: &AnyObject, s: objc2::runtime::Sel, v: Ref) { unsafe { let f: unsafe extern "C" fn(*const AnyObject, objc2::runtime::Sel, Ref) = std::mem::transmute(objc2::ffi::objc_msgSend as unsafe extern "C-unwind" fn()); f(o, s, v) } }

// ---- Aufgaben für den Hauptthread --------------------------------------------------------------------
unsafe extern "C" { static _dispatch_main_q: std::ffi::c_void; fn dispatch_async_f(q: *const std::ffi::c_void, c: *mut std::ffi::c_void, f: extern "C" fn(*mut std::ffi::c_void)); }
static PENDING: AtomicBool = AtomicBool::new(false);
extern "C" fn on_main(_: *mut std::ffi::c_void) { PENDING.store(false, Ordering::Release); if win::with_app(run_queue).is_none() { wake(); } win::request_all(); }
pub fn wake() { if !PENDING.swap(true, Ordering::AcqRel) { unsafe { dispatch_async_f(&raw const _dispatch_main_q, std::ptr::null_mut(), on_main); } } }
type Later = Box<dyn FnOnce(&mut App)>;
type Posted = Box<dyn FnOnce(&mut App) + Send>;
thread_local! { static LATER: RefCell<Vec<Later>> = const { RefCell::new(vec![]) }; static KEEP: RefCell<Vec<Obj>> = const { RefCell::new(vec![]) }; }
static POSTED: Mutex<Vec<Posted>> = Mutex::new(vec![]);
/// Läuft bald auf dem Hauptthread mit Zugriff auf die App.
pub fn later(f: impl FnOnce(&mut App) + 'static) { LATER.with_borrow_mut(|l| l.push(Box::new(f))); wake(); }
/// Wie `later`, aber von jedem Thread aus.
pub fn post(f: impl FnOnce(&mut App) + Send + 'static) { POSTED.lock().unwrap().push(Box::new(f)); wake(); }
pub fn run_queue(a: &mut App) { let v = std::mem::take(&mut *POSTED.lock().unwrap()); for f in v { f(a); } for f in LATER.with_borrow_mut(std::mem::take) { f(a); } }

/// Speicherbereich für kurzlebige Systemobjekte in eigenen Threads.
pub fn pool<T>(f: impl FnOnce() -> T) -> T { objc2::rc::autoreleasepool(|_| f()) }
/// Texte mit Tastenzeichen und Systemnamen; andere Systeme übersetzen sie.
pub fn t(s: &'static str) -> std::borrow::Cow<'static, str> { s.into() }
pub fn home() -> PathBuf { std::env::var_os("HOME").map_or_else(|| "/".into(), PathBuf::from) }
/// Ordner des Nutzers für Bilder oder Videos.
pub fn media(video: bool) -> PathBuf { home().join(if video { "Movies" } else { "Pictures" }) }
/// Datenordner und Zwischenspeicher.
pub fn places() -> (PathBuf, PathBuf) { (home().join("Library/Application Support/Knips"), home().join("Library/Caches/com.cartaux.knips")) }
/// Platz für die Fensterknöpfe links oben.
pub const KNOPF_L: f32 = 96.0;
/// Friert den Bildschirm vor jeder Auswahl ein und zeigt sie erst danach. Unter macOS liegt die Auswahl durchsichtig über dem lebenden Bild.
pub const ERST_BILD: bool = false;
#[link(name = "CoreGraphics", kind = "framework")] unsafe extern "C" { fn CGEventSourceKeyState(s: i32, k: u16) -> bool; }
pub fn space_up() -> bool { unsafe { !CGEventSourceKeyState(0, crate::ui::kc::SPACE) } }
/// Bittet um das Recht zur Bildschirmaufnahme: beim ersten Mal mit Systemdialog, danach über die Einstellungen.
pub fn ask_right(first: bool) { if first { unsafe { CGRequestScreenCaptureAccess(); } } else { open_url("x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture"); } }

// ---- Dateien --------------------------------------------------------------------------------------------
pub fn trash(p: &Path) -> Result<PathBuf, String> {
    // Selbsttests werfen nichts in den echten Papierkorb.
    if dry() { let d = std::env::temp_dir().join("knips-testpapierkorb"); let _ = std::fs::create_dir_all(&d); let q = d.join(p.file_name().unwrap_or_default()); return std::fs::rename(p, &q).map(|()| q).map_err(|e| e.to_string()); }
    unsafe {
    let fm: Obj = msg_send![class!(NSFileManager), defaultManager]; let mut out: *mut AnyObject = std::ptr::null_mut(); let mut err: *mut AnyObject = std::ptr::null_mut(); let ok: bool = msg_send![&*fm, trashItemAtURL: &*url(p), resultingItemURL: &mut out, error: &mut err];
    if !ok || out.is_null() { return Err(crate::capture::err_text(err)); } Ok(str_of(msg_send![out, path]).into())
} }
pub fn restore(from: &Path, to: &Path) -> Result<(), String> { std::fs::rename(from, to).map_err(|e| e.to_string()) }
/// Liegt die Datei auf einem Laufwerk, das gerade fehlen darf?
pub fn away(p: &Path) -> bool { p.starts_with("/Volumes") }
unsafe extern "C" { fn copyfile(from: *const i8, to: *const i8, st: *mut std::ffi::c_void, flags: u32) -> i32; }
/// Gibt `t` die Zeitstempel, Finder-Tags, Kommentare und Rechte von `dst`.
pub fn alike(dst: &Path, t: &Path) {
    if let (Ok(f), Ok(m)) = (std::fs::File::options().write(true).open(t), dst.metadata()) { if let Ok(mt) = m.modified() { let mut ft = std::fs::FileTimes::new().set_modified(mt); if let Ok(c) = m.created() { use std::os::macos::fs::FileTimesExt; ft = ft.set_created(c); } let _ = f.set_times(ft); } }
    if let (Ok(a), Ok(b)) = (std::ffi::CString::new(dst.as_os_str().as_encoded_bytes()), std::ffi::CString::new(t.as_os_str().as_encoded_bytes())) { unsafe { copyfile(a.as_ptr(), b.as_ptr(), std::ptr::null_mut(), 5); } }
}
/// Lesezeichen: findet eine Datei wieder, auch wenn sie inzwischen umbenannt oder verschoben wurde.
pub fn bookmark(p: &Path) -> Option<Vec<u8>> { unsafe { let d: Option<Obj> = msg_send![&*url(p), bookmarkDataWithOptions: 0usize, includingResourceValuesForKeys: std::ptr::null::<AnyObject>(), relativeToURL: std::ptr::null::<AnyObject>(), error: std::ptr::null_mut::<*mut AnyObject>()]; d.map(|d| data_vec(&d)) } }
pub fn resolve(b: &[u8]) -> Option<PathBuf> { unsafe { let mut stale = Bool::NO; let u: Option<Obj> = msg_send![class!(NSURL), URLByResolvingBookmarkData: &*data(b), options: 1usize << 8 | 1 << 9, relativeToURL: std::ptr::null::<AnyObject>(), bookmarkDataIsStale: &mut stale, error: std::ptr::null_mut::<*mut AnyObject>()]; u.map(|u| PathBuf::from(str_of(msg_send![&*u, path]))).filter(|p| p.exists()) } }
fn data(b: &[u8]) -> Obj { unsafe { msg_send![class!(NSData), dataWithBytes: b.as_ptr().cast::<std::ffi::c_void>(), length: b.len()] } }
fn data_vec(d: &AnyObject) -> Vec<u8> { unsafe { let n: usize = msg_send![d, length]; let b: *const std::ffi::c_void = msg_send![d, bytes]; if n == 0 || b.is_null() { vec![] } else { std::slice::from_raw_parts(b.cast::<u8>(), n).to_vec() } } }
fn ws() -> Obj { unsafe { msg_send![class!(NSWorkspace), sharedWorkspace] } }
pub fn dry() -> bool { cfg!(any(debug_assertions, feature = "probe")) && std::env::var_os("KNIPS_DRY").is_some() }
pub fn reveal<P: AsRef<Path>>(p: &[P]) { if dry() || p.is_empty() { return; } let l: Vec<Obj> = p.iter().map(|p| url(p.as_ref())).collect(); unsafe { let _: () = msg_send![&*ws(), activateFileViewerSelectingURLs: &*nsarr(&l)]; } }
pub fn open_path(p: &Path) { if dry() { return; } unsafe { let _: bool = msg_send![&*ws(), openURL: &*url(p)]; } }
pub fn open_url(s: &str) { if dry() { return; } unsafe { let u: Option<Obj> = msg_send![class!(NSURL), URLWithString: &*ns(s)]; if let Some(u) = u { let _: bool = msg_send![&*ws(), openURL: &*u]; } } }
/// Knips' eigene Leisten fehlen in Aufnahmen von selbst.
pub const OWN_HIDDEN: bool = true;
pub fn own_picker() -> bool { false }
pub fn key_note() -> &'static str { "Diese Kombination benutzt schon ein anderes Programm." }
pub fn front_app() -> String { unsafe { let a: Option<Obj> = msg_send![&*ws(), frontmostApplication]; a.map_or_else(String::new, |a| str_of(msg_send![&*a, localizedName])) } }

// ---- Zwischenablage --------------------------------------------------------------------------------------
fn pb() -> Obj { unsafe { msg_send![class!(NSPasteboard), generalPasteboard] } }
fn blocked() -> bool { dry() }
pub fn set_clipboard(s: &str) { if blocked() { return; } unsafe { let p = pb(); let _: isize = msg_send![&*p, clearContents]; let _: bool = msg_send![&*p, setString: &*ns(s), forType: &*ns("public.utf8-plain-text")]; } }
pub fn clipboard() -> Option<String> { unsafe { let s: Option<Retained<NSString>> = msg_send![&*pb(), stringForType: &*ns("public.utf8-plain-text")]; s.map(|s| s.to_string()) } }
pub fn clip_files<P: AsRef<Path>>(f: &[P]) { if blocked() { return; } unsafe { let p = pb(); let _: isize = msg_send![&*p, clearContents]; let _: bool = msg_send![&*p, writeObjects: &*nsarr(&f.iter().map(|f| url(f.as_ref())).collect::<Vec<_>>())]; } }
/// Legt PNG-Daten als Bild ab; so nehmen es Chats, Mail und Bildprogramme gleichermaßen.
pub fn clip_png(b: &[u8]) { if blocked() { return; } unsafe { let p = pb(); let _: isize = msg_send![&*p, clearContents]; let _: bool = msg_send![&*p, setData: &*data(b), forType: &*ns("public.png")]; } }

// ---- Töne, Haptik, Mitteilungen ----------------------------------------------------------------------------
unsafe extern "C" { fn NSBeep(); }
pub fn beep() { if !dry() { unsafe { NSBeep() } } }
fn play_file(p: &str, vol: f32) { if dry() { return; } unsafe { let s: Option<Obj> = msg_send![alloc(class!(NSSound)), initWithContentsOfFile: &*ns(p), byReference: true]; if let Some(s) = s { let _: () = msg_send![&*s, setVolume: vol]; let _: bool = msg_send![&*s, play]; KEEP.with_borrow_mut(|k| { if k.len() > 6 { k.remove(0); } k.push(s); }); } } }
#[derive(Clone, Copy, PartialEq, Debug)] pub enum Klang { Foto, Start, Ende, Papierkorb, Tick, Plopp }
pub fn sound(k: Klang) { let sys = |n: &str| play_file(&format!("/System/Library/Components/CoreAudio.component/Contents/SharedSupport/SystemSounds/system/{n}.aif"), 0.8); match k { Klang::Foto => sys("Screen Capture"), Klang::Start => sys("begin_record"), Klang::Ende => sys("end_record"), Klang::Papierkorb => sys("../dock/drag to trash"), Klang::Tick => play_file("/System/Library/Sounds/Tink.aiff", 0.35), Klang::Plopp => play_file("/System/Library/Sounds/Pop.aiff", 0.4) } }
/// Leichter Trackpad-Impuls beim Einrasten.
pub fn haptic() { unsafe { let p: Option<Obj> = msg_send![class!(NSHapticFeedbackManager), defaultPerformer]; if let Some(p) = p { let _: () = msg_send![&*p, performFeedbackPattern: 1isize, performanceTime: 1usize]; } } }

// ---- Dialoge -------------------------------------------------------------------------------------------------
pub fn pick_folder(w: &win::W, dir: &Path, then: impl FnOnce(&mut App, PathBuf) + 'static) { unsafe {
    let p: Obj = msg_send![class!(NSOpenPanel), openPanel]; let _: () = msg_send![&*p, setCanChooseFiles: false]; let _: () = msg_send![&*p, setCanChooseDirectories: true]; let _: () = msg_send![&*p, setCanCreateDirectories: true]; let _: () = msg_send![&*p, setDirectoryURL: &*url(dir)]; let _: () = msg_send![&*p, setPrompt: &*ns("Auswählen")];
    let p2 = p.clone(); let then = RefCell::new(Some(then)); let b = block2::RcBlock::new(move |r: isize| { if r == 1 { let u: Option<Obj> = msg_send![&*p2, URL]; if let (Some(u), Some(t)) = (u, then.borrow_mut().take()) { let q = PathBuf::from(str_of(msg_send![&*u, path])); later(move |a| t(a, q)); } } }); let _: () = msg_send![&*p, beginSheetModalForWindow: &*w.win, completionHandler: &*b];
} }
pub fn save_as(name: &str, then: impl FnOnce(&mut App, PathBuf) + 'static) { unsafe {
    let p: Obj = msg_send![class!(NSSavePanel), savePanel]; let _: () = msg_send![&*p, setNameFieldStringValue: &*ns(name)]; let _: () = msg_send![&*p, setCanCreateDirectories: true]; if let Some(e) = name.rsplit_once('.') { let t: Option<Obj> = msg_send![class!(UTType), typeWithFilenameExtension: &*ns(e.1)]; if let Some(t) = t { let _: () = msg_send![&*p, setAllowedContentTypes: &*nsarr(&[t])]; } }
    let p2 = p.clone(); let then = RefCell::new(Some(then)); let b = block2::RcBlock::new(move |r: isize| { if r == 1 { let u: Option<Obj> = msg_send![&*p2, URL]; if let (Some(u), Some(t)) = (u, then.borrow_mut().take()) { let q = PathBuf::from(str_of(msg_send![&*u, path])); later(move |a| t(a, q)); } } }); win::activate_app(); let _: () = msg_send![&*p, beginWithCompletionHandler: &*b];
} }

// ---- System ----------------------------------------------------------------------------------------------------
/// Bildschirm in globalen Punkten (Ursprung oben links am Hauptbildschirm).
#[derive(Clone, Debug)] pub struct Scr { pub id: u32, pub r: Rect, pub vis: Rect, pub scale: f32, pub hz: f32, pub name: String }
pub fn screens() -> Vec<Scr> { unsafe {
    let a: Obj = msg_send![class!(NSScreen), screens]; let v = arr_vec(&a); let Some(f) = v.first() else { return vec![] }; let fr: R = msg_send![&**f, frame]; let top = fr.size.height;
    let cv = |r: R| rect(r.origin.x as f32, (top - r.origin.y - r.size.height) as f32, r.size.width as f32, r.size.height as f32);
    v.iter().map(|s| { let d: Obj = msg_send![&**s, deviceDescription]; let n: Option<Obj> = msg_send![&*d, objectForKey: &*ns("NSScreenNumber")]; let id: u32 = n.map_or(0, |n| msg_send![&*n, unsignedIntValue]); let (r, vis): (R, R) = (msg_send![&**s, frame], msg_send![&**s, visibleFrame]); let sc: f64 = msg_send![&**s, backingScaleFactor]; let hz: isize = msg_send![&**s, maximumFramesPerSecond]; Scr { id, r: cv(r), vis: cv(vis), scale: sc as f32, hz: hz as f32, name: str_of(msg_send![&**s, localizedName]) } }).collect()
} }
/// Rechteck von „oben links“ nach Cocoa („unten links“).
pub fn cocoa(r: Rect) -> R { let top = screens().first().map_or(0.0, |s| s.r.h); nsrect(rect(r.x, top - r.y - r.h, r.w, r.h)) }
pub fn mouse() -> crate::gfx::P2 { let m: P = unsafe { msg_send![class!(NSEvent), mouseLocation] }; crate::gfx::p2(m.x as f32, screens().first().map_or(0.0, |s| s.r.h) - m.y as f32) }
pub fn nsrect(r: Rect) -> R { R { origin: P { x: r.x.into(), y: r.y.into() }, size: S { width: r.w.into(), height: r.h.into() } } }
pub fn system_dark() -> bool { unsafe { let d: Obj = msg_send![class!(NSUserDefaults), standardUserDefaults]; let s: Option<Retained<NSString>> = msg_send![&*d, stringForKey: &*ns("AppleInterfaceStyle")]; s.is_some_and(|s| s.to_string().contains("Dark")) } }
pub fn system_accent() -> crate::gfx::Col { unsafe { let c: Obj = msg_send![class!(NSColor), controlAccentColor]; let s: Obj = msg_send![class!(NSColorSpace), sRGBColorSpace]; let c: Option<Obj> = msg_send![&*c, colorUsingColorSpace: &*s]; c.map_or(crate::gfx::Col::hex(0x6750A4), |c| { let (r, g, b): (f64, f64, f64) = (msg_send![&*c, redComponent], msg_send![&*c, greenComponent], msg_send![&*c, blueComponent]); crate::gfx::Col { r: r as f32, g: g as f32, b: b as f32, a: 1.0 } }) } }
pub fn set_appearance(dark: Option<bool>) { unsafe { let a: Obj = msg_send![class!(NSApplication), sharedApplication]; let x: Option<Obj> = dark.and_then(|d| msg_send![class!(NSAppearance), appearanceNamed: &*ns(if d { "NSAppearanceNameDarkAqua" } else { "NSAppearanceNameAqua" })]); let _: () = msg_send![&*a, setAppearance: x.as_deref()]; } }
pub fn bundled() -> bool { unsafe { let b: Obj = msg_send![class!(NSBundle), mainBundle]; let i: Option<Retained<NSString>> = msg_send![&*b, bundleIdentifier]; i.is_some() } }
/// Anmeldeobjekt ein- oder ausschalten.
pub fn login_item(on: bool) -> Result<(), String> { if !bundled() { return Err("Nur in der installierten App möglich".into()); } unsafe { let s: Obj = msg_send![class!(SMAppService), mainAppService]; let mut e: *mut AnyObject = std::ptr::null_mut(); let ok: bool = if on { msg_send![&*s, registerAndReturnError: &mut e] } else { msg_send![&*s, unregisterAndReturnError: &mut e] }; if ok { Ok(()) } else { Err(crate::capture::err_text(e)) } } }
static DOCK: AtomicBool = AtomicBool::new(false);
/// Soll Knips auch ohne offenes Fenster im Dock stehen?
pub fn dock_icon(always: bool) { DOCK.store(always, Ordering::Relaxed); dock_sync(false); }
/// Im Dock steht Knips nur mit offenem Fenster (`soon`: gleich geht eins auf), sonst allein in der Menüleiste.
pub fn dock_sync(soon: bool) { let on = !win::back() && (soon || DOCK.load(Ordering::Relaxed) || win::all().iter().any(|w| !w.kind.panel())); let want = isize::from(!on); unsafe { let a: Obj = msg_send![class!(NSApplication), sharedApplication]; let is: isize = msg_send![&*a, activationPolicy]; if is != want { let _: bool = msg_send![&*a, setActivationPolicy: want]; } } }
#[link(name = "IOKit", kind = "framework")] unsafe extern "C" { fn IOPSGetTimeRemainingEstimate() -> f64; }
/// Hängt der Rechner am Netz? (−2 = unbegrenzt)
pub fn on_ac() -> bool { unsafe { IOPSGetTimeRemainingEstimate() == -2.0 } }
pub fn quit() { unsafe { let a: Obj = msg_send![class!(NSApplication), sharedApplication]; let _: () = msg_send![&*a, performSelector: sel!(terminate:), withObject: std::ptr::null::<AnyObject>(), afterDelay: 0.0f64]; } }
pub fn quit_now() { unsafe { let a: Obj = msg_send![class!(NSApplication), sharedApplication]; let _: () = msg_send![&*a, replyToApplicationShouldTerminate: true]; } }
/// Startet die App neu, etwa nachdem macOS das Aufnahmerecht erteilt hat.
pub fn relaunch() { unsafe { let b: Obj = msg_send![class!(NSBundle), mainBundle]; let p = str_of(msg_send![&*b, bundlePath]); let _ = std::process::Command::new("/bin/sh").args(["-c", "sleep 0.6; /usr/bin/open \"$0\"", &p]).spawn(); } quit(); }
