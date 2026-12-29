//! Standbilder über ScreenCaptureKit, immer in der vollen Pixelauflösung des Bildschirms.
use crate::{encode::Pix, ffi::*, gfx::{rect, Rect}, platform::*};
use objc2::{class, msg_send, runtime::AnyObject};
use objc2_core_foundation::{CGPoint as P, CGRect as R, CGSize as S};
use std::{cell::RefCell, sync::{Arc, Mutex}};

/// Gehaltenes CGImage; unveränderlich und damit über Threads teilbar.
pub struct CgImg(pub Ref);
unsafe impl Send for CgImg {}
unsafe impl Sync for CgImg {}
impl Drop for CgImg { fn drop(&mut self) { unsafe { CGImageRelease(self.0) } } }
impl CgImg {
    pub fn keep(r: Ref) -> CgImg { CgImg(unsafe { CGImageRetain(r) }) }
    /// Dasselbe Bild noch einmal, ohne zu kopieren.
    pub fn dup(&self) -> CgImg { CgImg::keep(self.0) }
    pub fn size(&self) -> (usize, usize) { unsafe { (CGImageGetWidth(self.0), CGImageGetHeight(self.0)) } }
    /// Ausschnitt in Pixeln, ohne zu kopieren.
    pub fn crop(&self, x: usize, y: usize, w: usize, h: usize) -> Option<CgImg> { let r = unsafe { CGImageCreateWithImageInRect(self.0, cgrect(x as f64, y as f64, w as f64, h as f64)) }; (!r.is_null()).then_some(CgImg(r)) }
    /// Pixel im eigenen Farbraum des Bildes: keine Umrechnung, kein Verlust.
    pub fn pix(&self) -> Option<Pix> {
        unsafe {
            let (w, h) = self.size(); if w == 0 || h == 0 { return None; } let cs = CGImageGetColorSpace(self.0);
            let own = if cs.is_null() { CGColorSpaceCreateWithName(kCGColorSpaceSRGB) } else { CFRetain(cs) }; let own = Cf(own); let mut px = vec![0u8; w * h * 4];
            let mut c = CGBitmapContextCreate(px.as_mut_ptr().cast(), w, h, 8, w * 4, own.0, 1); let mut icc = Cf(CGColorSpaceCopyICCData(own.0));
            if c.is_null() { let s = Cf(CGColorSpaceCreateWithName(kCGColorSpaceSRGB)); c = CGBitmapContextCreate(px.as_mut_ptr().cast(), w, h, 8, w * 4, s.0, 1); icc = Cf(CGColorSpaceCopyICCData(s.0)); if c.is_null() { return None; } }
            CGContextSetInterpolationQuality(c, 1); CGContextDrawImage(c, cgrect(0.0, 0.0, w as f64, h as f64), self.0); CGContextRelease(c);
            for p in px.chunks_exact_mut(4) { let a = u32::from(p[3]); if a != 0 && a != 255 { for v in &mut p[..3] { *v = ((u32::from(*v) * 255 + a / 2) / a).min(255) as u8; } } }
            let icc = if icc.0.is_null() { vec![] } else { std::slice::from_raw_parts(CFDataGetBytePtr(icc.0), CFDataGetLength(icc.0) as usize).to_vec() };
            Some(Pix { w, h, px, alpha: false, icc }.settle())
        }
    }
}
/// Aufnahme eines Bildschirms samt Lage in globalen Punkten (Ursprung oben links am Hauptbildschirm).
#[derive(Clone)] pub struct Shot { pub img: Arc<CgImg>, pub display: u32, pub scale: f32, data: Arc<Mutex<Option<Cf>>> }
impl Shot {
    fn new(img: CgImg, display: u32, scale: f32) -> Shot { let s = Shot { img: Arc::new(img), display, scale, data: Arc::default() }; let t = s.clone(); std::thread::spawn(move || t.load()); s }
    /// Holt die Pixel vorab, damit die Lupe nie ein Bild kostet.
    fn load(&self) { let mut g = self.data.lock().unwrap(); if g.is_none() { *g = Some(Cf(unsafe { CGDataProviderCopyData(CGImageGetDataProvider(self.img.0)) })); } }
    /// Farbe eines Bildpunkts in sRGB, wie Webseiten und Programme sie erwarten.
    pub fn srgb(&self, x: usize, y: usize) -> Option<[u8; 3]> { let i = self.img.crop(x, y, 1, 1)?; let (_, _, p) = crate::gfx::bilder::cg_pixels(i.0)?; Some([p[0], p[1], p[2]]) }
    /// Kleines Quadrat aus RGB-Werten für die Lupe; außerhalb des Bildes schwarz.
    pub fn peek(&self, x: isize, y: isize, n: usize) -> Option<Vec<[u8; 3]>> {
        unsafe {
            let g = self.data.try_lock().ok()?; let d = g.as_ref()?; if d.0.is_null() || CGImageGetBitsPerPixel(self.img.0) != 32 { return None; }
            let (w, h) = self.img.size(); let bpr = CGImageGetBytesPerRow(self.img.0); let (b, len) = (CFDataGetBytePtr(d.0), CFDataGetLength(d.0) as usize); let mut o = Vec::with_capacity(n * n);
            for j in 0..n as isize { for i in 0..n as isize { let (px, py) = (x + i, y + j); let at = if px < 0 || py < 0 { usize::MAX } else { py as usize * bpr + px as usize * 4 }; o.push(if px >= w as isize || py >= h as isize || at.saturating_add(3) >= len { [0; 3] } else { [*b.add(at + 2), *b.add(at + 1), *b.add(at)] }); } } Some(o)
        }
    }
}

pub struct SendObj(pub Obj);
unsafe impl Send for SendObj {}
unsafe impl Sync for SendObj {}
impl SendObj { pub fn into(self) -> Obj { self.0 } }
pub fn err_text(e: *mut AnyObject) -> String { if e.is_null() { "Unbekannter Fehler".into() } else { unsafe { str_of(msg_send![e, localizedDescription]) } } }
fn once<T>(f: impl FnOnce(T) + Send + 'static) -> impl Fn(T) { let c = RefCell::new(Some(f)); move |v| if let Some(f) = c.borrow_mut().take() { f(v); } }

/// Fragt Bildschirme, Fenster und Programme ab.
pub fn content(then: impl FnOnce(Result<SendObj, String>) + Send + 'static) {
    let f = once(then); let b = block2::RcBlock::new(move |c: *mut AnyObject, e: *mut AnyObject| { f(match unsafe { objc2::rc::Retained::retain(c) } { Some(c) => Ok(SendObj(c)), None => Err(err_text(e)) }); });
    unsafe { let _: () = msg_send![class!(SCShareableContent), getShareableContentExcludingDesktopWindows: false, onScreenWindowsOnly: false, completionHandler: &*b]; }
}
pub fn display_of(c: &AnyObject, id: u32) -> Option<Obj> { unsafe { let a: Obj = msg_send![c, displays]; arr_vec(&a).into_iter().find(|d| { let i: u32 = msg_send![&**d, displayID]; i == id }) } }
pub fn window_of(c: &AnyObject, id: u32) -> Option<Obj> { unsafe { let a: Obj = msg_send![c, windows]; arr_vec(&a).into_iter().find(|d| { let i: u32 = msg_send![&**d, windowID]; i == id }) } }
/// Filter für einen Bildschirm ohne Knips' eigene Leisten und Karten. `keep` sind eigene Fenster, die sichtbar bleiben (Hauptfenster, Editor).
pub fn display_filter(c: &AnyObject, d: &AnyObject, keep: &[u32]) -> Obj {
    unsafe {
        let me = std::process::id() as i32; let apps: Obj = msg_send![c, applications]; let mine: Vec<Obj> = arr_vec(&apps).into_iter().filter(|a| { let p: i32 = msg_send![&**a, processID]; p == me }).collect();
        let ws: Vec<Obj> = keep.iter().filter_map(|i| window_of(c, *i)).collect();
        msg_send![alloc(class!(SCContentFilter)), initWithDisplay: d, excludingApplications: &*nsarr(&mine), exceptingWindows: &*nsarr(&ws)]
    }
}
pub fn window_filter(w: &AnyObject) -> Obj { unsafe { msg_send![alloc(class!(SCContentFilter)), initWithDesktopIndependentWindow: w] } }
fn grab(filter: &AnyObject, cfg: &AnyObject, then: impl FnOnce(Result<CgImg, String>) + Send + 'static) {
    let f = once(then); let b = block2::RcBlock::new(move |i: *const std::ffi::c_void, e: *mut AnyObject| { f(if i.is_null() { Err(err_text(e)) } else { Ok(CgImg::keep(i)) }); });
    unsafe { let _: () = msg_send![class!(SCScreenshotManager), captureImageWithFilter: filter, configuration: cfg, completionHandler: &*b]; }
}
fn frame_of(d: &AnyObject) -> Rect { let r: R = unsafe { msg_send![d, frame] }; rect(r.origin.x as f32, r.origin.y as f32, r.size.width as f32, r.size.height as f32) }
/// Zuletzt gelesene Bildschirmliste. Sie abzufragen kostet spürbar Zeit, deshalb liegt sie für das nächste Kürzel bereit.
static READY: Mutex<Option<SendObj>> = Mutex::new(None);
pub fn prepare() { content(|c| *READY.lock().unwrap() = c.ok()); }
pub fn forget() { *READY.lock().unwrap() = None; }
/// Nimmt die bereitliegende Liste, wenn sie alles Nötige kennt, sonst eine frische.
fn quick(ids: &[u32], keep: &[u32], then: impl FnOnce(Result<SendObj, String>) + Send + 'static) {
    let c = READY.lock().unwrap().take(); let ok = c.as_ref().is_some_and(|c| unsafe { let me = std::process::id() as i32; let apps: Obj = msg_send![&*c.0, applications]; let mine = arr_vec(&apps).iter().any(|a| { let p: i32 = msg_send![&**a, processID]; p == me }); mine && ids.iter().all(|i| display_of(&c.0, *i).is_some()) && keep.iter().all(|i| window_of(&c.0, *i).is_some()) });
    match c.filter(|_| ok) { Some(c) => { then(Ok(c)); prepare(); } None => content(move |c| { then(c); prepare(); }) }
}
/// Fotografiert die genannten Bildschirme gleichzeitig.
pub fn displays(ids: Vec<u32>, cursor: bool, keep: Vec<u32>, then: impl FnOnce(Result<Vec<Shot>, String>) + Send + 'static) {
    quick(&ids.clone(), &keep.clone(), move |c| {
        let c = match c { Ok(c) => c.into(), Err(e) => return then(Err(e)) }; let ds: Vec<(u32, Obj)> = ids.iter().filter_map(|i| Some((*i, display_of(&c, *i)?))).collect();
        if ds.is_empty() { return then(Err("Bildschirm nicht gefunden".into())); }
        type Col<F> = Arc<Mutex<(Vec<Shot>, usize, Option<F>, Option<String>)>>; let st: Col<_> = Arc::new(Mutex::new((vec![], ds.len(), Some(then), None)));
        for (id, d) in ds {
            let f = display_filter(&c, &d, &keep); let fr = frame_of(&d); let scale: f32 = unsafe { msg_send![&*f, pointPixelScale] };
            let cfg: Obj = unsafe { let k: Obj = msg_send![class!(SCStreamConfiguration), new]; let _: () = msg_send![&*k, setWidth: (fr.w * scale).round() as usize]; let _: () = msg_send![&*k, setHeight: (fr.h * scale).round() as usize]; let _: () = msg_send![&*k, setShowsCursor: cursor]; let _: () = msg_send![&*k, setCaptureResolution: 1isize]; k };
            let st = st.clone();
            grab(&f, &cfg, move |r| {
                let mut s = st.lock().unwrap(); match r { Ok(i) => s.0.push(Shot::new(i, id, scale)), Err(e) => s.3 = Some(e) } s.1 -= 1;
                if s.1 == 0 { let v = std::mem::take(&mut s.0); let e = s.3.take(); let t = s.2.take(); drop(s); if let Some(t) = t { t(if v.is_empty() { Err(e.unwrap_or_default()) } else { Ok(v) }); } }
            });
        }
    });
}
/// Fotografiert ein einzelnes Fenster mit durchsichtigen Ecken, wahlweise samt Schatten.
pub fn window(id: u32, cursor: bool, shadow: bool, then: impl FnOnce(Result<CgImg, String>) + Send + 'static) {
    content(move |c| {
        let c = match c { Ok(c) => c.into(), Err(e) => return then(Err(e)) }; let Some(w) = window_of(&c, id) else { return then(Err("Das Fenster ist nicht mehr da".into())) };
        let f = window_filter(&w);
        // macOS 15 kennt die neue Aufnahme noch nicht. Der ältere Weg liefert das Fenster bildpunktgenau, aber ohne Schatten.
        if objc2::runtime::AnyClass::get(c"SCScreenshotConfiguration").is_none() { let fr = frame_of(&w); let cfg: Obj = unsafe { let sc: f32 = msg_send![&*f, pointPixelScale]; let k: Obj = msg_send![class!(SCStreamConfiguration), new]; let _: () = msg_send![&*k, setWidth: (fr.w * sc).round() as usize]; let _: () = msg_send![&*k, setHeight: (fr.h * sc).round() as usize]; let _: () = msg_send![&*k, setShowsCursor: cursor]; let _: () = msg_send![&*k, setIgnoreShadowsSingleWindow: true]; let _: () = msg_send![&*k, setCaptureResolution: 1isize]; k }; return grab(&f, &cfg, then); }
        let f2 = once(then);
        unsafe {
            // Ohne feste Größe liefert das System das Fenster samt Schatten in Originalpixeln.
            let k: Obj = msg_send![class!(SCScreenshotConfiguration), new]; let _: () = msg_send![&*k, setShowsCursor: cursor]; let _: () = msg_send![&*k, setIgnoreShadows: !shadow]; let _: () = msg_send![&*k, setIncludeChildWindows: true]; let _: () = msg_send![&*k, setDisplayIntent: 1isize];
            let b = block2::RcBlock::new(move |o: *mut AnyObject, e: *mut AnyObject| { let i: Ref = if o.is_null() { std::ptr::null() } else { get_ref(&*o, objc2::sel!(sdrImage)) }; f2(if i.is_null() { Err(err_text(e)) } else { Ok(CgImg::keep(i)) }); });
            let _: () = msg_send![class!(SCScreenshotManager), captureScreenshotWithFilter: &*f, configuration: &*k, completionHandler: &*b];
        }
    });
}
/// Sichtbares Fenster in globalen Punkten, vorderstes zuerst.
#[derive(Clone, Debug)] pub struct WinInfo { pub id: u32, pub app: String, pub title: String, pub r: Rect }
pub fn windows() -> Vec<WinInfo> {
    unsafe {
        let a = Cf(CGWindowListCopyWindowInfo(1 | 16, 0)); if a.0.is_null() { return vec![]; } let me = std::process::id() as i64; let mut v = vec![];
        let num = |d: Ref, k: &str| { let x = CFDictionaryGetValue(d, cfstr(k).0); let mut o = 0i64; if !x.is_null() { CFNumberGetValue(x, 4, (&raw mut o).cast()); } o }; let txt = |d: Ref, k: &str| { let x = CFDictionaryGetValue(d, cfstr(k).0); cf_to_string(x) };
        for i in 0..CFArrayGetCount(a.0) {
            let d = CFArrayGetValueAtIndex(a.0, i); let layer = num(d, "kCGWindowLayer"); let pid = num(d, "kCGWindowOwnerPID"); if layer != 0 && !(layer > 0 && layer < 20) { continue; }
            let mut r = CGRect::default(); let b = CFDictionaryGetValue(d, cfstr("kCGWindowBounds").0); if b.is_null() || !CGRectMakeWithDictionaryRepresentation(b, &mut r) || r.s.w < 40.0 || r.s.h < 40.0 { continue; }
            let id = num(d, "kCGWindowNumber") as u32; if pid == me && !win::keep_ids().contains(&id) { continue; }
            v.push(WinInfo { id, app: txt(d, "kCGWindowOwnerName"), title: txt(d, "kCGWindowName"), r: rect(r.o.x as f32, r.o.y as f32, r.s.w as f32, r.s.h as f32) });
        }
        v
    }
}
pub fn allowed() -> bool { unsafe { CGPreflightScreenCaptureAccess() } }
#[allow(dead_code)] fn _t(_: P, _: S) {}
