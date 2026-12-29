//! Infobereich, Tastenkürzel und Ziehen in andere Programme.
use super::*;
use crate::{ffi::now, model::Combo, platform::{keys, tray_click, win}};
use std::sync::{atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering}, mpsc, Arc, Mutex, OnceLock};
use windows::{core::{BOOL, HRESULT}, Win32::{Foundation::{DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, S_OK}, System::{Com::{IDataObject, DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL}, LibraryLoader::GetModuleHandleW, Ole::*, SystemServices::MODIFIERKEYS_FLAGS}}};
const CLASS: PCWSTR = w!("KnipsInfo"); const WM_ICON: u32 = WM_APP + 1; const KEYSELECT: u32 = NIN_SELECT | NINF_KEY; const WM_CMD: u32 = WM_APP + 2; const WM_NEW: u32 = WM_APP + 3;
static BAR: AtomicIsize = AtomicIsize::new(0); static STATE: Mutex<(String, u8)> = Mutex::new((String::new(), 0));
fn bar() -> HWND { HWND(BAR.load(Ordering::Acquire) as *mut _) }
/// Läuft Knips schon? Dann bekommt es den Auftrag und dieser Aufruf ist fertig.
pub fn hand_over(cmd: u32) -> bool { unsafe { let _ = CreateMutexW(None, false, w!("Local\\Knips.laeuft")); let there = GetLastError() == ERROR_ALREADY_EXISTS; if !there { return false; } for _ in 0..40 { if let Ok(h) = FindWindowW(CLASS, None) { let mut pid = 0; GetWindowThreadProcessId(h, Some(&mut pid)); let _ = AllowSetForegroundWindow(pid); return PostMessageW(Some(h), WM_CMD, WPARAM(cmd as usize), LPARAM(0)).is_ok(); } std::thread::sleep(std::time::Duration::from_millis(100)); } false } }
fn icon(mode: u8) -> HICON { unsafe {
    let n = GetSystemMetrics(SM_CXSMICON).max(16); let px = crate::platform::tray_icon(n as usize, mode); let i = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: n, biHeight: -n, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() }; let mut b = std::ptr::null_mut(); let Ok(c) = CreateDIBSection(None, &i, DIB_RGB_COLORS, &mut b, None, 0) else { return HICON::default() };
    let o = std::slice::from_raw_parts_mut(b.cast::<u8>(), px.len()); for (o, p) in o.chunks_exact_mut(4).zip(px.chunks_exact(4)) { o.copy_from_slice(&[p[2], p[1], p[0], p[3]]); } let zero = vec![0u8; ((n + 15) / 16 * 2 * n) as usize]; let m = CreateBitmap(n, n, 1, 1, Some(zero.as_ptr().cast())); let h = CreateIconIndirect(&ICONINFO { fIcon: true.into(), hbmMask: m, hbmColor: c, ..Default::default() }).unwrap_or_default(); let _ = DeleteObject(c.into()); let _ = DeleteObject(m.into()); h
} }
fn data(h: HWND) -> NOTIFYICONDATAW { NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 1, ..Default::default() } }
fn put(h: HWND, m: NOTIFY_ICON_MESSAGE) { unsafe { let s = STATE.lock().unwrap().clone(); let mut d = data(h); d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP; d.uCallbackMessage = WM_ICON; d.hIcon = icon(s.1); for (o, c) in d.szTip[..127].iter_mut().zip(s.0.encode_utf16()) { *o = c; } let _ = Shell_NotifyIconW(m, &d); if m == NIM_ADD { d.Anonymous.uVersion = NOTIFYICON_VERSION_4; let _ = Shell_NotifyIconW(NIM_SETVERSION, &d); } let _ = DestroyIcon(d.hIcon); } }
unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT { static MADE: AtomicU32 = AtomicU32::new(0); unsafe { match m {
    WM_CREATE => { MADE.store(RegisterWindowMessageW(w!("TaskbarCreated")), Ordering::Relaxed); LRESULT(0) } WM_NEW => { put(h, NIM_MODIFY); LRESULT(0) } WM_CMD => { crate::platform::command(wp.0 as u32); LRESULT(0) }
    WM_ICON => { match (lp.0 & 0xFFFF) as u32 { NIN_SELECT | KEYSELECT => tray_click(false), WM_CONTEXTMENU => tray_click(true), _ => {} } LRESULT(0) }
    m if m != 0 && m == MADE.load(Ordering::Relaxed) => { put(h, NIM_ADD); LRESULT(0) } _ => DefWindowProcW(h, m, wp, lp) } } }
pub fn start_tray() { if crate::platform::dry() { return; } std::thread::spawn(|| unsafe { let i: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into(); RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: i, lpszClassName: CLASS, ..Default::default() }); let Ok(h) = CreateWindowExW(WS_EX_TOOLWINDOW, CLASS, w!("Knips"), WS_POPUP, 0, 0, 0, 0, None, None, Some(i), None) else { return }; put(h, NIM_ADD); BAR.store(h.0 as isize, Ordering::Release); let _ = PostMessageW(Some(h), WM_NEW, WPARAM(0), LPARAM(0)); let mut m = MSG::default(); while GetMessageW(&mut m, None, 0, 0).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); } }); }
pub fn end_tray() { let h = bar(); if !h.is_invalid() { unsafe { let _ = Shell_NotifyIconW(NIM_DELETE, &data(h)); } } }
pub fn tray(t: &str, mode: u8) { *STATE.lock().unwrap() = (t.into(), mode); let h = bar(); if !h.is_invalid() { unsafe { let _ = PostMessageW(Some(h), WM_NEW, WPARAM(0), LPARAM(0)); } } }
pub fn tray_rect() -> Option<[i32; 4]> { let r = unsafe { Shell_NotifyIconGetRect(&NOTIFYICONIDENTIFIER { cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32, hWnd: bar(), uID: 1, ..Default::default() }) }.ok()?; Some([r.left, r.top, r.right - r.left, r.bottom - r.top]) }

// ---- Tastenkürzel: eigener Thread, weil Windows sie an den anmeldenden Thread zustellt ----
type Order = (Vec<Combo>, bool, mpsc::Sender<Vec<usize>>);
/// Tastennummer (wie überall in Knips) → virtuelle Taste nach ihrer Lage auf der Tastatur.
fn vk(c: u16) -> u32 { let s = keys::lage(c); if s != 0 { return unsafe { MapVirtualKeyW(s, MAPVK_VSC_TO_VK_EX) }; }
    u32::from(match c { 36 => VK_RETURN, 48 => VK_TAB, 49 => VK_SPACE, 51 => VK_BACK, 53 => VK_ESCAPE, 65 => VK_DECIMAL, 67 => VK_MULTIPLY, 69 => VK_ADD, 75 => VK_DIVIDE, 76 => VK_RETURN, 78 => VK_SUBTRACT, 82..=89 => VIRTUAL_KEY(VK_NUMPAD0.0 + c - 82), 91 | 92 => VIRTUAL_KEY(VK_NUMPAD8.0 + c - 91), 96 => VK_F5, 97 => VK_F6, 98 => VK_F7, 99 => VK_F3, 100 => VK_F8, 101 => VK_F9, 103 => VK_F11, 105 => VK_SNAPSHOT, 109 => VK_F10, 111 => VK_F12, 114 => VK_INSERT, 115 => VK_HOME, 116 => VK_PRIOR, 117 => VK_DELETE, 118 => VK_F4, 119 => VK_END, 120 => VK_F2, 121 => VK_NEXT, 122 => VK_F1, 123 => VK_LEFT, 124 => VK_RIGHT, 125 => VK_DOWN, 126 => VK_UP, _ => return 0 }.0) }
pub fn hotkeys(k: &[Combo], esc: bool) -> Vec<usize> {
    static T: OnceLock<(Mutex<mpsc::Sender<Order>>, u32)> = OnceLock::new(); if k.is_empty() && !esc && T.get().is_none() { return vec![]; }
    let (tx, id) = T.get_or_init(|| { let (tx, rx) = mpsc::channel::<Order>(); let (up, id) = mpsc::channel(); std::thread::spawn(move || unsafe {
        let mut m = MSG::default(); let _ = PeekMessageW(&mut m, None, WM_USER, WM_USER, PM_NOREMOVE); let _ = up.send(GetCurrentThreadId()); let mut live: Vec<i32> = vec![];
        while GetMessageW(&mut m, None, 0, 0).as_bool() { if m.message == WM_HOTKEY { keys::fired(if m.wParam.0 == 999 { keys::ESC } else { m.wParam.0 }); } while let Ok((k, esc, back)) = rx.try_recv() {
            for i in live.drain(..) { let _ = UnregisterHotKey(None, i); } let mut bad = vec![]; let mut add = |i: usize, f: HOT_KEY_MODIFIERS, v: u32| { if v != 0 && RegisterHotKey(None, i as i32, f | MOD_NOREPEAT, v).is_ok() { live.push(i as i32); true } else { false } };
            for (i, c) in k.iter().enumerate() { let mut f = HOT_KEY_MODIFIERS(0); for (on, b) in [(c.cmd, MOD_CONTROL), (c.alt, MOD_ALT), (c.shift, MOD_SHIFT), (c.ctrl, MOD_WIN)] { if on { f |= b; } } if !add(i, f, vk(c.code)) { bad.push(i); } } if esc { add(999, HOT_KEY_MODIFIERS(0), VK_ESCAPE.0.into()); } let _ = back.send(bad); } } }); (Mutex::new(tx), id.recv().unwrap_or(0)) });
    let (a, b) = mpsc::channel(); let _ = tx.lock().unwrap().send((k.to_vec(), esc, a)); unsafe { let _ = PostThreadMessageW(*id, WM_NULL, WPARAM(0), LPARAM(0)); } b.recv_timeout(std::time::Duration::from_secs(2)).unwrap_or_default()
}

// ---- Ziehen ----------------------------------------------------------------------------------------------
fn bitmap(q: &Pull) -> windows::core::Result<HBITMAP> { unsafe { let i = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: q.w as i32, biHeight: -(q.h as i32), biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() }; let mut b = std::ptr::null_mut(); let h = CreateDIBSection(None, &i, DIB_RGB_COLORS, &mut b, None, 0)?; std::ptr::copy_nonoverlapping(q.px.as_ptr(), b.cast::<u8>(), q.px.len()); Ok(h) } }
/// Gibt der Ziehschleife von Windows Bescheid, wann losgelassen oder abgebrochen wurde.
#[windows::core::implement(IDropSource)] struct Source { up: Arc<AtomicBool>, seen: AtomicU32 }
/// Auskunft für den Prüfstand
fn note() -> bool { static N: OnceLock<bool> = OnceLock::new(); *N.get_or_init(|| std::env::var_os("KNIPS_STATS").is_some()) }
impl IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(&self, esc: BOOL, _: MODIFIERKEYS_FLAGS) -> HRESULT { if esc.as_bool() || unsafe { GetAsyncKeyState(VK_ESCAPE.0.into()) } < 0 { DRAGDROP_S_CANCEL } else if self.up.load(Ordering::Acquire) { DRAGDROP_S_DROP } else { S_OK } }
    fn GiveFeedback(&self, e: DROPEFFECT) -> HRESULT { if note() && self.seen.swap(e.0, Ordering::Relaxed) != e.0 { let mut c = [0u16; 64]; let at = mouse().unwrap_or_default(); let n = unsafe { GetClassNameW(WindowFromPoint(POINT { x: at.0, y: at.1 }), &mut c) }; eprintln!("Ziehen über {} bei {at:?}: Wirkung {}", String::from_utf16_lossy(&c[..n as usize]), e.0); } DRAGDROP_S_USEDEFAULTCURSORS }
}
/// Eigener Thread, damit die Oberfläche beim Ziehen weiterläuft. Er teilt sich den Tastenzustand mit dem Fenster.
pub fn drag(w: &winit::window::Window, l: Vec<Pull>, lifted: impl Fn() + Send + 'static, done: impl Fn(bool) + Send + 'static) {
    let ui = unsafe { GetWindowThreadProcessId(hwnd(w), None) };
    std::thread::spawn(move || unsafe {
        let _ = OleInitialize(None); let me = GetCurrentThreadId(); let _ = AttachThreadInput(me, ui, true); let from = win::press_at(); let mut m = MSG::default(); let _ = PeekMessageW(&mut m, None, WM_USER, WM_USER, PM_NOREMOVE); // legt die Warteschlange an
        let (up, end) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicU32::new(0))); let files: Vec<_> = l.iter().map(|q| wide(&q.file)).collect(); let pics = { let (up, end) = (up.clone(), end.clone()); std::thread::spawn(move || carry(&l, from, me, &up, &end, lifted)) };
        let r = (|| -> windows::core::Result<bool> {
            let ids: Vec<_> = files.iter().map(|f| ILCreateFromPathW(p(f))).filter(|q| !q.is_null()).collect(); let k: Vec<_> = ids.iter().map(|q| q.cast_const()).collect(); let d = SHCreateShellItemArrayFromIDLists(&k).and_then(|a| a.BindToHandler::<_, IDataObject>(None, &BHID_DataObject)); for i in ids { ILFree(Some(i)); } let d = d?; // wie der Explorer: samt Dateiliste, die andere Programme erwarten
            if note() { let f = FORMATETC { cfFormat: CF_HDROP.0, dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32, ..Default::default() }; eprintln!("Dateiliste dabei: {:?}", d.QueryGetData(&f)); }
            let s: IDropSource = Source { up, seen: AtomicU32::new(99) }.into(); let mut e = DROPEFFECT_NONE; let h = DoDragDrop(&d, &s, DROPEFFECT_COPY | DROPEFFECT_LINK, &mut e); if note() { eprintln!("Ablage: {h:?}, Wirkung {}", e.0); } h.ok()?; Ok(h == DRAGDROP_S_DROP && e != DROPEFFECT_NONE)
        })(); let _ = AttachThreadInput(me, ui, false); let ok = r.unwrap_or_else(|e| { eprintln!("Ziehen: {}", e.message()); false });
        end.store(if ok { 1 } else { 2 }, Ordering::Release); let _ = pics.join(); done(ok); OleUninitialize();
    });
}
/// Durchlässiges Fenster nur mit dem Bild darin.
fn sheet(q: &Pull) -> windows::core::Result<HWND> { unsafe {
    let h = CreateWindowExW(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("Static"), None, WS_POPUP, q.x, q.y, q.w as i32, q.h as i32, None, None, None, None)?; let dc = CreateCompatibleDC(None); let b = bitmap(q)?; let old = SelectObject(dc, b.into()); let z = SIZE { cx: q.w as i32, cy: q.h as i32 }; let o = POINT::default(); let at = POINT { x: q.x, y: q.y }; let bl = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 235, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
    let r = UpdateLayeredWindow(h, None, Some(&at), Some(&z), Some(dc), Some(&o), COLORREF(0), Some(&bl), ULW_ALPHA); SelectObject(dc, old); let _ = DeleteObject(b.into()); let _ = DeleteDC(dc); let _ = ShowWindow(h, SW_SHOWNOACTIVATE); r.map(|()| h)
} }
/// Trägt die Bilder mit der Maus mit; ohne Ziel fliegen sie an ihren Platz zurück. Die Mausereignisse gehören dem Fenster, in dem gedrückt wurde, deshalb meldet diese Schleife sie der Ziehschleife weiter.
fn carry(l: &[Pull], from: (i32, i32), to: u32, up: &AtomicBool, end: &AtomicU32, lifted: impl Fn()) { unsafe {
    let v: Vec<_> = l.iter().take(24).filter_map(|q| sheet(q).ok().map(|h| (h, q))).collect(); let place = |h: HWND, x: i32, y: i32| { let _ = SetWindowPos(h, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER); }; let pause = || if DwmFlush().is_err() { std::thread::sleep(std::time::Duration::from_millis(8)); }; let mut last = from; lifted();
    while end.load(Ordering::Acquire) == 0 {
        if !up.load(Ordering::Acquire) { if let Some((down, x, y)) = pressed() {
            last = (x, y); let at = LPARAM(((y as u16 as isize) << 16) | x as u16 as isize); for (h, q) in &v { place(*h, q.x + x - from.0, q.y + y - from.1); } let _ = PostThreadMessageW(to, WM_MOUSEMOVE, WPARAM(1), at);
            if !down { std::thread::sleep(std::time::Duration::from_millis(25)); up.store(true, Ordering::Release); let _ = PostThreadMessageW(to, WM_LBUTTONUP, WPARAM(0), at); }
        } } pause();
    }
    if end.load(Ordering::Acquire) == 2 { let t = now(); loop { let k = ((now() - t) / 0.26).min(1.0); let e = (1.0 - k).powi(3); for (h, q) in &v { place(*h, q.x + (f64::from(last.0 - from.0) * e) as i32, q.y + (f64::from(last.1 - from.1) * e) as i32); } if k >= 1.0 { break; } pause(); } }
    for (h, _) in v { let _ = DestroyWindow(h); }
} }
#[allow(dead_code)] fn _b(_: BOOL) {}
