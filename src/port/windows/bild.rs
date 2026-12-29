//! Bildschirm und Fenster lesen: Standbilder über GDI, Fenster und Videos über Windows.Graphics.Capture.
use super::*;
use crate::{encode::Pix, record::Source};
use std::ffi::c_void;
use windows::{core::{factory, Interface, BOOL}, Graphics::{Capture::*, DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat}, SizeInt32}, Win32::{Graphics::{Direct3D::*, Direct3D11::*, Dxgi::IDXGIDevice}, Storage::Xps::*, System::WinRT::{Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess}, Graphics::Capture::IGraphicsCaptureItemInterop}}};

/// Speicherbild, in das GDI zeichnen kann.
struct Dib { dc: HDC, bmp: HBITMAP, old: HGDIOBJ, bits: *mut u8, w: i32, h: i32 }
impl Dib {
    fn new(w: i32, h: i32) -> Result<Dib, String> { unsafe { let dc = CreateCompatibleDC(None); let i = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() }; let mut bits: *mut c_void = std::ptr::null_mut(); let bmp = CreateDIBSection(Some(dc), &i, DIB_RGB_COLORS, &mut bits, None, 0).map_err(|e| { let _ = DeleteDC(dc); e.message() })?; let old = SelectObject(dc, bmp.into()); Ok(Dib { dc, bmp, old, bits: bits.cast(), w, h }) } }
    fn px(&self) -> &[u8] { unsafe { let _ = GdiFlush(); std::slice::from_raw_parts(self.bits, (self.w * self.h * 4) as usize) } }
    fn screen(&self, x: i32, y: i32, cursor: bool) -> Result<(), String> { unsafe { let s = GetDC(None); let r = BitBlt(self.dc, 0, 0, self.w, self.h, Some(s), x, y, SRCCOPY | CAPTUREBLT); ReleaseDC(None, s); r.map_err(|e| e.message())?; if cursor { self.cursor(x, y); } Ok(()) } }
    fn cursor(&self, x: i32, y: i32) { unsafe { let mut c = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() }; if GetCursorInfo(&mut c).is_err() || c.flags != CURSOR_SHOWING { return; } let mut i = ICONINFO::default(); if GetIconInfo(c.hCursor.into(), &mut i).is_err() { return; } let _ = DrawIconEx(self.dc, c.ptScreenPos.x - x - i.xHotspot as i32, c.ptScreenPos.y - y - i.yHotspot as i32, c.hCursor.into(), 0, 0, 0, None, DI_NORMAL); let _ = DeleteObject(i.hbmMask.into()); if !i.hbmColor.is_invalid() { let _ = DeleteObject(i.hbmColor.into()); } } }
}
impl Drop for Dib { fn drop(&mut self) { unsafe { SelectObject(self.dc, self.old); let _ = DeleteObject(self.bmp.into()); let _ = DeleteDC(self.dc); } } }
fn rgba(b: &[u8]) -> Vec<u8> { b.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], 255]).collect() }
pub fn grab(r: &[[i32; 4]], cursor: bool) -> Result<Vec<Pix>, String> { r.iter().map(|r| { let d = Dib::new(r[2], r[3])?; d.screen(r[0], r[1], cursor)?; Ok(Pix { w: r[2] as usize, h: r[3] as usize, px: rgba(d.px()), alpha: false, icc: vec![] }) }).collect() }
fn wnd(id: u32) -> HWND { HWND(id as i32 as isize as *mut c_void) }
/// Sichtbarer Rahmen eines Fensters, ohne den unsichtbaren Greifrand.
fn bounds(h: HWND) -> Option<[i32; 4]> { let mut r = RECT::default(); unsafe { if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut r).cast(), size_of::<RECT>() as u32).is_err() { GetWindowRect(h, &mut r).ok()?; } } Some([r.left, r.top, r.right - r.left, r.bottom - r.top]) }
pub fn windows() -> Vec<(u32, String, String, [i32; 4])> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL { unsafe {
        let v = &mut *(l.0 as *mut Vec<(u32, String, String, [i32; 4])>); if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() { return true.into(); } let mut c = 0u32; let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut c).cast(), 4); if c != 0 { return true.into(); }
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32; if ex & (WS_EX_TOOLWINDOW.0 | WS_EX_TRANSPARENT.0) != 0 { return true.into(); } let mut pid = 0; GetWindowThreadProcessId(h, Some(&mut pid)); if pid == std::process::id() && ex & WS_EX_TOPMOST.0 != 0 { return true.into(); }
        let mut b = [0u16; 512]; let mut k = [0u16; 64]; GetClassNameW(h, &mut k); let k = text(&k); if matches!(k.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") { return true.into(); } GetWindowTextW(h, &mut b); let Some(r) = bounds(h) else { return true.into() }; if r[2] < 40 || r[3] < 40 { return true.into(); }
        v.push((h.0 as usize as u32, app_name(h), text(&b), r)); true.into()
    } }
    let mut v: Vec<(u32, String, String, [i32; 4])> = vec![]; unsafe { let _ = EnumWindows(Some(each), LPARAM(&raw mut v as isize)); } v
}
pub fn grab_window(id: u32, cursor: bool) -> Result<Pix, String> {
    let h = wnd(id); if !unsafe { IsWindow(Some(h)) }.as_bool() { return Err("Das Fenster ist nicht mehr da".into()); } let _c = Com::new();
    let live = || -> Result<Pix, String> { let mut s = Wgc::new(&Area::Window(id), cursor)?; let mut b = vec![]; let t = crate::ffi::now(); while !s.grab(&mut b)? { if crate::ffi::now() - t > 1.5 { return Err("kein Bild".into()); } std::thread::sleep(std::time::Duration::from_millis(4)); } let (w, h) = s.size();
        for p in b.chunks_exact_mut(4) { p.swap(0, 2); let a = u32::from(p[3]); if a != 0 && a != 255 { for v in &mut p[..3] { *v = ((u32::from(*v) * 255 + a / 2) / a).min(255) as u8; } } } if b.chunks_exact(4).all(|p| p[3] == 0) { for p in b.chunks_exact_mut(4) { p[3] = 255; } } Ok(Pix { w, h, px: b, alpha: true, icc: vec![] }) };
    live().or_else(|e| unsafe { eprintln!("Fensterbild über Umweg: {e}"); let mut r = RECT::default(); GetWindowRect(h, &mut r).map_err(|e| e.message())?; let d = Dib::new(r.right - r.left, r.bottom - r.top)?; if !PrintWindow(h, d.dc, PRINT_WINDOW_FLAGS(2)).as_bool() { return Err("Das Fenster lässt sich nicht lesen".into()); } let p = Pix { w: d.w as usize, h: d.h as usize, px: rgba(d.px()), alpha: false, icc: vec![] }; let b = bounds(h).unwrap_or([r.left, r.top, d.w, d.h]); Ok(p.crop((b[0] - r.left).max(0) as usize, (b[1] - r.top).max(0) as usize, b[2] as usize, b[3] as usize)) })
}

/// Laufende Bildquelle von Windows; liefert nur dann ein Bild, wenn sich etwas geändert hat.
struct Wgc { dev: ID3D11Device, cx: ID3D11DeviceContext, d3d: IDirect3DDevice, pool: Direct3D11CaptureFramePool, ses: GraphicsCaptureSession, have: SizeInt32, stage: Option<(ID3D11Texture2D, u32, u32)>, cut: Option<[i32; 4]>, w: usize, h: usize, at: Option<HWND>, org: (i32, i32) }
unsafe impl Send for Wgc {}
impl Wgc {
    fn new(a: &Area, cursor: bool) -> Result<Wgc, String> { Self::make(a, cursor).map_err(|e| format!("Windows-Aufnahme: {}", e.message())) }
    fn make(a: &Area, cursor: bool) -> windows::core::Result<Wgc> { unsafe {
        let mut dev = None; let mut cx = None; let mut r = Ok(()); for t in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] { r = D3D11CreateDevice(None, t, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut cx)); if r.is_ok() { break; } } r?; let (dev, cx) = (dev.unwrap(), cx.unwrap()); let d3d: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&dev.cast::<IDXGIDevice>()?)?.cast()?;
        let f = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?; let (item, cut, at, org): (GraphicsCaptureItem, _, _, _) = match a { Area::Screen(s, r, _) => { let o = r.unwrap_or(*s); (f.CreateForMonitor(monitor(*s))?, Some([o[0] - s[0], o[1] - s[1], o[2], o[3]]), None, (o[0], o[1])) } Area::Window(id) => (f.CreateForWindow(wnd(*id))?, None, Some(wnd(*id)), (0, 0)) };
        let z = item.Size()?; let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&d3d, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, z)?; let ses = pool.CreateCaptureSession(&item)?; let _ = ses.SetIsCursorCaptureEnabled(cursor); borderless(); let _ = ses.SetIsBorderRequired(false); let (w, h) = cut.map_or((z.Width as usize, z.Height as usize), |c| (c[2] as usize, c[3] as usize)); ses.StartCapture()?;
        Ok(Wgc { dev, cx, d3d, pool, ses, have: z, stage: None, cut, w, h, at, org })
    } }
    fn pull(&mut self, to: &mut Vec<u8>) -> windows::core::Result<bool> { unsafe {
        let mut f = None; while let Ok(n) = self.pool.TryGetNextFrame() { f = Some(n); } let Some(f) = f else { return Ok(false) }; let z = f.ContentSize()?; let t: ID3D11Texture2D = f.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()?; let mut d = D3D11_TEXTURE2D_DESC::default(); t.GetDesc(&mut d);
        if self.stage.as_ref().is_none_or(|s| (s.1, s.2) != (d.Width, d.Height)) { let q = D3D11_TEXTURE2D_DESC { Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0, MipLevels: 1, ArraySize: 1, ..d }; let mut n = None; self.dev.CreateTexture2D(&q, None, Some(&mut n))?; self.stage = n.map(|n| (n, d.Width, d.Height)); }
        let s = &self.stage.as_ref().unwrap().0; let (cx, cy) = self.cut.map_or((0, 0), |c| (c[0].max(0) as u32, c[1].max(0) as u32)); let (r, b) = ((cx + self.w as u32).min(d.Width).min(z.Width.max(1) as u32), (cy + self.h as u32).min(d.Height).min(z.Height.max(1) as u32)); let n = (self.w * self.h * 4, r.saturating_sub(cx) as usize, b.saturating_sub(cy) as usize);
        self.cx.CopySubresourceRegion(s, 0, 0, 0, 0, &t, 0, Some(&D3D11_BOX { left: cx, top: cy, front: 0, right: r.max(cx + 1), bottom: b.max(cy + 1), back: 1 })); let mut m = D3D11_MAPPED_SUBRESOURCE::default(); self.cx.Map(s, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
        if to.len() != n.0 || n.1 < self.w || n.2 < self.h { to.clear(); to.resize(n.0, 0); } for y in 0..n.2 { std::ptr::copy_nonoverlapping(m.pData.cast::<u8>().add(y * m.RowPitch as usize), to.as_mut_ptr().add(y * self.w * 4), n.1 * 4); } self.cx.Unmap(s, 0);
        // Das Fenster hat seine Größe geändert: neue Puffer, das Video behält sein Format.
        if z != self.have && z.Width > 0 && z.Height > 0 { self.have = z; drop(f); self.pool.Recreate(&self.d3d, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, z)?; } Ok(true)
    } }
}
impl Drop for Wgc { fn drop(&mut self) { let _ = self.ses.Close(); let _ = self.pool.Close(); } }
impl Source for Wgc {
    fn size(&self) -> (usize, usize) { (self.w, self.h) }
    fn grab(&mut self, to: &mut Vec<u8>) -> Result<bool, String> { if let Some(h) = self.at { if !unsafe { IsWindow(Some(h)) }.as_bool() { return Err("Das Fenster wurde geschlossen".into()); } } self.pull(to).map_err(|e| e.message()) }
    fn origin(&self) -> Option<(i32, i32)> { match self.at { Some(h) => bounds(h).map(|b| (b[0], b[1])), None => Some(self.org) } }
}
/// Rückfallweg für Systeme ohne Windows.Graphics.Capture: den Schirm im Takt abfotografieren.
struct Poll { d: Dib, at: (i32, i32), win: Option<HWND>, cursor: bool } unsafe impl Send for Poll {}
impl Source for Poll { fn size(&self) -> (usize, usize) { (self.d.w as usize, self.d.h as usize) } fn grab(&mut self, to: &mut Vec<u8>) -> Result<bool, String> { if let Some(h) = self.win { let b = bounds(h).filter(|_| unsafe { IsWindow(Some(h)) }.as_bool()).ok_or("Das Fenster wurde geschlossen")?; self.at = (b[0], b[1]); } self.d.screen(self.at.0, self.at.1, self.cursor)?; to.clear(); to.extend_from_slice(self.d.px()); Ok(true) } fn origin(&self) -> Option<(i32, i32)> { Some(self.at) } }
pub fn source(a: &Area, cursor: bool, _fps: u32) -> Result<Box<dyn Source>, String> {
    std::mem::forget(Com::new()); let e = match Wgc::new(a, cursor) { Ok(mut s) => { let mut b = vec![]; let t = crate::ffi::now(); loop { match s.grab(&mut b) { Ok(true) => return Ok(Box::new(First(s, Some(b)))), Ok(false) if crate::ffi::now() - t < 2.0 => std::thread::sleep(std::time::Duration::from_millis(4)), Ok(false) => break "kein Bild".to_string(), Err(e) => break e } } } Err(e) => e };
    eprintln!("Aufnahme über Umweg: {e}"); let (r, win) = match a { Area::Screen(s, r, _) => (r.unwrap_or(*s), None), Area::Window(i) => (bounds(wnd(*i)).ok_or("Das Fenster ist nicht mehr da")?, Some(wnd(*i))) }; Ok(Box::new(Poll { d: Dib::new(r[2], r[3])?, at: (r[0], r[1]), win, cursor }))
}
/// Reicht das beim Prüfen schon geholte erste Bild nach.
struct First(Wgc, Option<Vec<u8>>);
impl Source for First { fn size(&self) -> (usize, usize) { self.0.size() } fn grab(&mut self, to: &mut Vec<u8>) -> Result<bool, String> { if let Some(b) = self.1.take() { *to = b; return Ok(true); } self.0.grab(to) } fn origin(&self) -> Option<(i32, i32)> { self.0.origin() } }
/// Ohne diese Erlaubnis malt Windows beim Filmen einen gelben Rahmen um den Bildschirm. Windows 10 kennt sie nicht, dort bleibt er.
fn borderless() { static O: std::sync::Once = std::sync::Once::new(); O.call_once(|| { let _ = windows::Graphics::Capture::GraphicsCaptureAccess::RequestAccessAsync(windows::Graphics::Capture::GraphicsCaptureAccessKind::Borderless).and_then(|r| r.join()).inspect(|s| if std::env::var_os("KNIPS_STATS").is_some() { eprintln!("Ohne gelben Rahmen: {s:?}"); }).inspect_err(|e| eprintln!("Gelber Rahmen bleibt: {}", e.message())); }); }
