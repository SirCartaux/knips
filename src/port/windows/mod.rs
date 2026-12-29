//! Windows: Fenstereigenschaften, Systemzustand, Dateien. Bild, Ton und Shell liegen daneben.
mod audio; mod bild; mod shell;
pub use audio::*; pub use bild::*; pub use shell::*;
use crate::platform::win::Kind;
use std::{ffi::OsStr, os::windows::{ffi::OsStrExt, io::AsRawHandle}, path::{Path, PathBuf}};
use windows::{core::{w, PCWSTR, PWSTR}, Win32::{Foundation::*, Graphics::{Dwm::*, Gdi::*}, Storage::FileSystem::*, System::{Com::*, Power::*, Registry::*, Threading::*}, UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*}}};
use winit::{event_loop::EventLoopBuilder, platform::windows::WindowAttributesExtWindows, raw_window_handle::{HasWindowHandle, RawWindowHandle}, window::{Window, WindowAttributes}};

/// Knips' Leisten sind für Aufnahmen unsichtbar geschaltet; nichts muss vorher verschwinden.
pub const HIDDEN_PANELS: bool = true; pub const SETTLE_MS: u64 = 0; pub const SHAPES: bool = false; pub const SOFT: bool = false; pub const SHOW_FIRST: bool = false;
pub enum Area { Screen([i32; 4], Option<[i32; 4]>, String), Window(u32) }
pub struct Pull { pub file: PathBuf, pub w: usize, pub h: usize, pub px: Vec<u8>, pub x: i32, pub y: i32 }
pub fn wide(s: impl AsRef<OsStr>) -> Vec<u16> { s.as_ref().encode_wide().chain([0]).collect() }
fn p(v: &[u16]) -> PCWSTR { PCWSTR(v.as_ptr()) }
fn text(v: &[u16]) -> String { String::from_utf16_lossy(&v[..v.iter().position(|c| *c == 0).unwrap_or(v.len())]) }
/// Meldet COM im laufenden Thread an und am Ende wieder ab.
pub struct Com(bool); impl Com { pub fn new() -> Com { Com(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok()) } } impl Drop for Com { fn drop(&mut self) { if self.0 { unsafe { CoUninitialize() } } } }
pub fn hwnd(w: &Window) -> HWND { match w.window_handle().map(|h| h.as_raw()) { Ok(RawWindowHandle::Win32(h)) => HWND(h.hwnd.get() as *mut _), _ => HWND::default() } }
/// Nur für Prüfläufe: Leisten in Bildschirmfotos sichtbar lassen.
fn sichtbar() -> bool { cfg!(any(debug_assertions, feature = "probe")) && std::env::var_os("KNIPS_SICHTBAR").is_some() }

pub fn loop_setup(_: &mut EventLoopBuilder<()>) {}
pub fn attributes(a: WindowAttributes, k: Kind) -> WindowAttributes { a.with_no_redirection_bitmap(true).with_drag_and_drop(false).with_skip_taskbar(k.panel()).with_content_protected(k.panel() && !sichtbar()) }
fn attr(h: HWND, a: DWMWINDOWATTRIBUTE, v: u32) { unsafe { let _ = DwmSetWindowAttribute(h, a, (&raw const v).cast(), 4); } }
pub fn prepare(w: &Window, k: Kind) { if !k.panel() { return; } let h = hwnd(w); attr(h, DWMWA_TRANSITIONS_FORCEDISABLED, 1); attr(h, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND.0 as u32); attr(h, DWMWA_BORDER_COLOR, 0xFFFF_FFFE); if matches!(k, Kind::Thumb | Kind::Hud | Kind::Frame) { unsafe { let s = GetWindowLongPtrW(h, GWL_EXSTYLE); SetWindowLongPtrW(h, GWL_EXSTYLE, s | WS_EX_NOACTIVATE.0 as isize); } } }
/// Titelleiste in der Farbe der Oberfläche.
pub fn dress(w: &Window, dark: bool) { let h = hwnd(w); attr(h, DWMWA_USE_IMMERSIVE_DARK_MODE, u32::from(dark)); }
pub fn appear(w: &Window, _key: bool) { w.set_visible(true); }
pub fn placed(w: &Window, r: [i32; 4], k: Kind) { if k.panel() { unsafe { let _ = SetWindowPos(hwnd(w), Some(HWND_TOPMOST), r[0], r[1], r[2], r[3], SWP_NOACTIVATE); } } }
pub fn gone(_: &Window) {} pub fn shape(_: &Window, _: &[[i32; 4]]) {} pub fn paint(_: &Window, _: usize, _: usize, _: &[u8]) {}
/// Holt das Fenster nach vorn, auch wenn der Anstoß von einem Tastenkürzel kam.
pub fn focus(w: &Window) { unsafe { let h = hwnd(w); let f = GetForegroundWindow(); if f == h { return; } let (me, other) = (GetCurrentThreadId(), GetWindowThreadProcessId(f, None)); let link = other != 0 && other != me && AttachThreadInput(me, other, true).as_bool(); let _ = SetForegroundWindow(h); let _ = SetFocus(Some(h)); if link { let _ = AttachThreadInput(me, other, false); } } }
pub fn own_picker() -> bool { false } pub fn keys_work() -> bool { true } pub fn see_through() -> bool { true }
pub fn begin() { shell::start_tray(); } pub fn end() { shell::end_tray(); }

pub fn monitor(r: [i32; 4]) -> HMONITOR { unsafe { MonitorFromPoint(POINT { x: r[0] + r[2] / 2, y: r[1] + r[3] / 2 }, MONITOR_DEFAULTTONEAREST) } }
pub fn work(r: [i32; 4]) -> [i32; 4] { unsafe { let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() }; if GetMonitorInfoW(monitor(r), &mut i).as_bool() { let w = i.rcWork; [w.left, w.top, w.right - w.left, w.bottom - w.top] } else { r } } }
pub fn screen_name(s: &str) -> String { let n: String = s.chars().filter(char::is_ascii_digit).collect(); if n.is_empty() { s.into() } else { format!("Bildschirm {n}") } }
pub fn mouse() -> Option<(i32, i32)> { let mut q = POINT::default(); unsafe { GetCursorPos(&mut q) }.ok().map(|()| (q.x, q.y)) }
pub fn pressed() -> Option<(bool, i32, i32)> { let (x, y) = mouse()?; let k = if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { VK_RBUTTON } else { VK_LBUTTON }; Some((unsafe { GetAsyncKeyState(k.0.into()) } < 0, x, y)) }
fn reg(k: PCWSTR, v: PCWSTR) -> Option<u32> { let mut o = 0u32; let mut n = 4u32; unsafe { RegGetValueW(HKEY_CURRENT_USER, k, v, RRF_RT_REG_DWORD, None, Some((&raw mut o).cast()), Some(&mut n)) }.is_ok().then_some(o) }
pub fn dark() -> bool { reg(w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), w!("AppsUseLightTheme")) == Some(0) }
pub fn accent() -> Option<u32> { reg(w!("Software\\Microsoft\\Windows\\DWM"), w!("AccentColor")).map(|c| (c & 0xFF) << 16 | c & 0xFF00 | c >> 16 & 0xFF) }
pub fn front() -> String { unsafe { app_name(GetForegroundWindow()) } }
/// Name des Programms, zu dem ein Fenster gehört, wie er in dessen Eigenschaften steht.
pub fn app_name(h: HWND) -> String { unsafe {
    static KNOWN: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(vec![]); let mut pid = 0; GetWindowThreadProcessId(h, Some(&mut pid)); let Ok(pr) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() }; let mut b = [0u16; 1024]; let mut n = 1024u32; let ok = QueryFullProcessImageNameW(pr, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).is_ok(); let _ = CloseHandle(pr); if !ok { return String::new(); }
    let path = text(&b); if let Some(k) = KNOWN.lock().unwrap().iter().find(|k| k.0 == path) { return k.1.clone(); } let stem = Path::new(&path).file_stem().unwrap_or_default().to_string_lossy().into_owned(); let wp = wide(&path);
    let name = (|| { let n = GetFileVersionInfoSizeW(p(&wp), None); if n == 0 { return None; } let mut d = vec![0u8; n as usize]; GetFileVersionInfoW(p(&wp), None, n, d.as_mut_ptr().cast()).ok()?; let mut q = std::ptr::null_mut(); let mut l = 0; if !VerQueryValueW(d.as_ptr().cast(), w!("\\VarFileInfo\\Translation"), &mut q, &mut l).as_bool() || l < 4 { return None; } let t = std::slice::from_raw_parts(q.cast::<u16>(), 2); let k = wide(format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", t[0], t[1])); if !VerQueryValueW(d.as_ptr().cast(), p(&k), &mut q, &mut l).as_bool() || l < 2 { return None; } let s = text(std::slice::from_raw_parts(q.cast::<u16>(), l as usize)); let s = s.trim().to_string(); (!s.is_empty()).then_some(s) })().unwrap_or(stem);
    KNOWN.lock().unwrap().push((path, name.clone())); name
} }
pub fn on_ac() -> bool { let mut s = SYSTEM_POWER_STATUS::default(); unsafe { GetSystemPowerStatus(&mut s) }.is_err() || s.ACLineStatus != 0 }
/// Netzlaufwerke und Wechseldatenträger dürfen fehlen, ohne dass Aufnahmen aus dem Verlauf fallen.
pub fn away(q: &Path) -> bool { let s = q.to_string_lossy(); if s.starts_with("\\\\") { return true; } let Some(d) = s.get(..2).filter(|d| d.ends_with(':')) else { return false }; let sys = std::env::var("SystemDrive").unwrap_or("C:".into()); !d.eq_ignore_ascii_case(&sys) && !Path::new(&format!("{d}\\")).exists() }
pub fn login(on: bool) -> Result<(), String> { let k = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"); let r = unsafe { if on { let v = wide(format!("\"{}\" --hintergrund", crate::platform::me().display())); RegSetKeyValueW(HKEY_CURRENT_USER, k, w!("Knips"), REG_SZ.0, Some(v.as_ptr().cast()), (v.len() * 2) as u32) } else { RegDeleteKeyValueW(HKEY_CURRENT_USER, k, w!("Knips")) } }; if r.is_ok() || !on { Ok(()) } else { Err(r.to_hresult().message()) } }
pub fn open(s: &OsStr) { let v = wide(s); std::thread::spawn(move || { let _c = Com::new(); unsafe { ShellExecuteW(None, w!("open"), p(&v), None, None, SW_SHOWNORMAL); } }); }
/// Öffnet je Ordner ein Fenster und wählt die Dateien darin aus.
pub fn reveal(v: &[PathBuf]) { let _c = Com::new(); let mut dirs: Vec<&Path> = v.iter().filter_map(|p| p.parent()).collect(); dirs.sort(); dirs.dedup(); for d in dirs { unsafe { let f = ILCreateFromPathW(p(&wide(d))); let l: Vec<_> = v.iter().filter(|p| p.parent() == Some(d)).map(|q| ILCreateFromPathW(p(&wide(q)))).filter(|q| !q.is_null()).collect(); if !f.is_null() { let k: Vec<_> = l.iter().map(|q| q.cast_const()).collect(); let _ = SHOpenFolderAndSelectItems(f, Some(&k), 0); ILFree(Some(f)); } for q in l { ILFree(Some(q)); } } } }
/// Kennung der Datei auf ihrem Laufwerk; sie bleibt beim Umbenennen gleich.
pub fn file_id(q: &Path) -> Option<(u64, u64)> { let f = std::fs::File::open(q).ok()?; let mut i = BY_HANDLE_FILE_INFORMATION::default(); unsafe { GetFileInformationByHandle(HANDLE(f.as_raw_handle()), &mut i) }.ok()?; Some((i.dwVolumeSerialNumber.into(), u64::from(i.nFileIndexHigh) << 32 | u64::from(i.nFileIndexLow))) }
