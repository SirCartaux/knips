//! Bilder und Vorschauen: Dekodieren immer im Hintergrund, der Hauptthread wartet nie.
use super::{draw::Tex, metal::*};
use crate::ffi::*;
use objc2::{class, msg_send, rc::Retained, runtime::{AnyObject, Bool}};
use objc2_metal::{MTLPixelFormat, MTLTextureUsage};
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}, ptr::null, sync::{mpsc::{channel, Receiver, Sender}, Arc, Condvar, Mutex}};

#[derive(Clone, Copy)]
pub struct Img { pub tex: Tex, pub w: f32, pub h: f32, pub born: f64 }
enum Slot { Loading, Ready(Img, u64), Failed(f64) }
type Key = (PathBuf, u32);
struct Q { stack: Mutex<Vec<Key>>, cv: Condvar }
type Done = (Key, Option<(SendTex, u32, u32)>);
pub struct Images { slots: HashMap<Key, Slot>, q: Arc<Q>, rx: Receiver<Done>, next: Tex, tick: u64, bytes: usize, wanted: HashSet<Key> }

const IMG_EXT: &[&str] = &["png", "jpg", "jpeg", "heic", "heif", "tif", "tiff", "gif", "bmp", "webp", "icns", "psd", "avif", "jxl"];
/// Lohnt sich ein Vorschaubild (Bild, Video, Dokument)?
pub fn previewable(p: &Path) -> bool { is_image(p) || ext(p).is_some_and(|e| ["mp4", "mov", "m4v", "avi", "mkv", "pdf", "svg", "ai", "key", "pages", "numbers", "docx", "xlsx", "pptx"].contains(&e.as_str())) }
pub fn is_image(p: &Path) -> bool { ext(p).is_some_and(|e| IMG_EXT.contains(&e.as_str())) }
pub fn ext(p: &Path) -> Option<String> { p.extension().map(|e| e.to_string_lossy().to_lowercase()) }

/// CGImage → vormultipliziertes RGBA.
pub fn cg_pixels(img: Ref) -> Option<(usize, usize, Vec<u8>)> {
    unsafe {
        let (w, h) = (CGImageGetWidth(img), CGImageGetHeight(img)); if w == 0 || h == 0 || w > 8192 || h > 8192 { return None; }
        let mut px = vec![0u8; w * h * 4]; let cs = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        let c = CGBitmapContextCreate(px.as_mut_ptr() as _, w, h, 8, w * 4, cs, 1); CGColorSpaceRelease(cs); if c.is_null() { return None; }
        CGContextDrawImage(c, cgrect(0.0, 0.0, w as f64, h as f64), img); CGContextRelease(c); Some((w, h, px))
    }
}
fn thumb_from(src: Ref, max: u32) -> Option<(usize, usize, Vec<u8>)> {
    unsafe {
        if src.is_null() { return None; }
        let n = cfint(max.into());
        let o = cfdict(&[(kCGImageSourceCreateThumbnailFromImageAlways, kCFBooleanTrue), (kCGImageSourceCreateThumbnailWithTransform, kCFBooleanTrue), (kCGImageSourceThumbnailMaxPixelSize, n.0), (kCGImageSourceShouldCacheImmediately, kCFBooleanTrue)]);
        let i = CGImageSourceCreateThumbnailAtIndex(src, 0, o.0); if i.is_null() { return None; }
        let r = cg_pixels(i); CGImageRelease(i); r
    }
}
pub fn decode(p: &Path, max: u32) -> Option<(usize, usize, Vec<u8>)> { let u = cfurl(p); let s = Cf(unsafe { CGImageSourceCreateWithURL(u.0, null()) }); thumb_from(s.0, max) }
pub fn decode_bytes(b: &[u8], max: u32) -> Option<(usize, usize, Vec<u8>)> { unsafe { let d = Cf(CFDataCreate(null(), b.as_ptr(), b.len() as isize)); let s = Cf(CGImageSourceCreateWithData(d.0, null())); thumb_from(s.0, max) } }
pub fn image_size(p: &Path) -> Option<(u32, u32)> {
    unsafe {
        let u = cfurl(p); let s = Cf(CGImageSourceCreateWithURL(u.0, null())); if s.0.is_null() { return None; }
        let d = Cf(CGImageSourceCopyPropertiesAtIndex(s.0, 0, null())); if d.0.is_null() { return None; }
        let g = |k| { let v = CFDictionaryGetValue(d.0, k); let mut o = 0i64; if v.is_null() { 0 } else { CFNumberGetValue(v, 4, &mut o as *mut i64 as _); o as u32 } };
        Some((g(kCGImagePropertyPixelWidth), g(kCGImagePropertyPixelHeight)))
    }
}
/// Vorschaubild über den QuickLook-Dienst (Videos, PDF, Dokumente).
fn quicklook(p: &Path, max: u32) -> Option<(usize, usize, Vec<u8>)> {
    unsafe {
        let (tx, rx) = channel::<Option<(usize, usize, Vec<u8>)>>();
        let url: Retained<AnyObject> = msg_send![class!(NSURL), fileURLWithPath: &*objc2_foundation::NSString::from_str(&p.to_string_lossy())];
        let a: objc2::rc::Allocated<AnyObject> = msg_send![class!(QLThumbnailGenerationRequest), alloc];
        let size = objc2_core_foundation::CGSize { width: f64::from(max), height: f64::from(max) };
        let req: Retained<AnyObject> = msg_send![a, initWithFileAtURL: &*url, size: size, scale: 1.0f64, representationTypes: 4usize];
        let g: Retained<AnyObject> = msg_send![class!(QLThumbnailGenerator), sharedGenerator];
        let b = block2::RcBlock::new(move |r: *mut AnyObject, _e: *mut AnyObject| {
            let v = if r.is_null() { None } else { let i: *const std::ffi::c_void = cgimage_of(r); cg_pixels(i) }; let _ = tx.send(v);
        });
        let _: () = msg_send![&*g, generateBestRepresentationForRequest: &*req, completionHandler: &*b];
        rx.recv_timeout(std::time::Duration::from_secs(12)).ok().flatten()
    }
}
unsafe fn cgimage_of(r: *mut AnyObject) -> *const std::ffi::c_void {
    // CGImage liefert einen CF-Zeiger; der Aufruf läuft bewusst am Typ-Check von msg_send! vorbei.
    unsafe { let f: unsafe extern "C" fn(*mut AnyObject, objc2::runtime::Sel) -> *const std::ffi::c_void = std::mem::transmute(objc2::ffi::objc_msgSend as unsafe extern "C-unwind" fn()); f(r, objc2::sel!(CGImage)) }
}
impl Images {
    pub fn new(dev: Device, wake: Arc<dyn Fn() + Send + Sync>) -> Images {
        let q = Arc::new(Q { stack: Mutex::new(vec![]), cv: Condvar::new() }); let (tx, rx) = channel(); let dev = Arc::new(SendDev(dev));
        for i in 0..4 {
            let (q, tx, dev, wake): (_, Sender<Done>, _, _) = (q.clone(), tx.clone(), dev.clone(), wake.clone());
            std::thread::Builder::new().name(format!("bild-{i}")).spawn(move || loop {
                let key = { let mut s = q.stack.lock().unwrap(); loop { if let Some(k) = s.pop() { break k; } s = q.cv.wait(s).unwrap(); } };
                let r = objc2::rc::autoreleasepool(|_| { let px = if is_image(&key.0) { decode(&key.0, key.1).or_else(|| quicklook(&key.0, key.1)) } else { quicklook(&key.0, key.1) };
                    px.map(|(w, h, px)| { let t = make_tex(&dev.0, MTLPixelFormat::RGBA8Unorm, w, h, MTLTextureUsage::ShaderRead); upload(&t, 0, 0, w, h, w * 4, &px); (SendTex(t), w as u32, h as u32) }) });
                if tx.send((key, r)).is_err() { return; } wake();
            }).unwrap();
        }
        Images { slots: HashMap::new(), q, rx, next: 100, tick: 0, bytes: 0, wanted: HashSet::new() }
    }
    /// Fertige Bilder übernehmen; liefert true, wenn sich etwas geändert hat.
    pub fn pump(&mut self, gpu: &mut Gpu) -> bool {
        self.tick += 1; let mut any = false;
        while let Ok((k, r)) = self.rx.try_recv() {
            any = true; self.wanted.remove(&k);
            let s = match r { Some((t, w, h)) => { self.next += 1; gpu.tex.insert(self.next, t.0); self.bytes += (w * h * 4) as usize; Slot::Ready(Img { tex: self.next, w: w as f32, h: h as f32, born: now() }, self.tick) } None => Slot::Failed(now()) };
            self.slots.insert(k, s);
        }
        if self.bytes > 384 << 20 { // selten: die am längsten ungenutzten Bilder freigeben
            let mut v: Vec<(u64, Key, Tex, usize)> = self.slots.iter().filter_map(|(k, s)| if let Slot::Ready(i, t) = s { (self.tick.saturating_sub(*t) > 30).then(|| (*t, k.clone(), i.tex, (i.w * i.h * 4.0) as usize)) } else { None }).collect();
            v.sort_by_key(|x| x.0);
            for (_, k, t, b) in v { if self.bytes < 256 << 20 { break; } self.slots.remove(&k); gpu.tex.remove(&t); self.bytes -= b; }
        }
        any
    }
    pub fn builtin(&mut self, gpu: &mut Gpu, name: &str, bytes: &[u8]) {
        if let Some((w, h, px)) = decode_bytes(bytes, 256) { let t = make_tex(&gpu.dev, MTLPixelFormat::RGBA8Unorm, w, h, MTLTextureUsage::ShaderRead); upload(&t, 0, 0, w, h, w * 4, &px); self.next += 1; gpu.tex.insert(self.next, t);
            self.slots.insert((PathBuf::from(name), 0), Slot::Ready(Img { tex: self.next, w: w as f32, h: h as f32, born: 0.0 }, u64::MAX / 2)); }
    }
    pub fn icon(&self, name: &str) -> Option<Img> { match self.slots.get(&(PathBuf::from(name), 0)) { Some(Slot::Ready(i, _)) => Some(*i), _ => None } }
    /// Liefert das Bild oder fordert es an. `max` ist die Kantenlänge in Pixeln.
    pub fn get(&mut self, p: &Path, max: u32) -> Option<Img> {
        let k = (p.to_path_buf(), max); let t = self.tick;
        match self.slots.get_mut(&k) { Some(Slot::Ready(i, u)) => { *u = (*u).max(t); return Some(*i); } Some(Slot::Loading) => return None, Some(Slot::Failed(at)) if now() - *at < 30.0 => return None, _ => {} }
        self.slots.insert(k.clone(), Slot::Loading); self.wanted.insert(k.clone()); self.q.stack.lock().unwrap().push(k); self.q.cv.notify_one(); None
    }
    pub fn failed(&self, p: &Path, max: u32) -> bool { matches!(self.slots.get(&(p.to_path_buf(), max)), Some(Slot::Failed(_))) }
    pub fn loading(&self) -> usize { self.wanted.len() }
    pub fn invalidate(&mut self, p: &Path) { self.slots.retain(|k, _| k.0 != p); }
}
#[allow(dead_code)] fn _b(_: Bool) {}
