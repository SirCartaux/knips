//! Bilder und Vorschauen dekodieren (ImageIO, QuickLook).
use super::images::is_image;
use crate::{encode::Pix, ffi::*};
use objc2::{class, msg_send, rc::Retained, runtime::AnyObject};
use std::{path::Path, ptr::null, sync::mpsc::channel};
/// Vormultipliziertes RGBA, höchstens `max` Bildpunkte Kantenlänge.
pub fn load(p: &Path, max: u32) -> Option<(usize, usize, Vec<u8>)> { if is_image(p) { decode(p, max).or_else(|| quicklook(p, max)) } else { quicklook(p, max) } }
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
pub fn cg_image(p: &Pix) -> Option<crate::capture::CgImg> {
    unsafe {
        let d = Cf(CFDataCreate(null(), p.px.as_ptr(), p.px.len() as isize)); let pr = CGDataProviderCreateWithCFData(d.0);
        let mut cs = Cf(if p.icc.is_empty() { null() } else { let i = Cf(CFDataCreate(null(), p.icc.as_ptr(), p.icc.len() as isize)); CGColorSpaceCreateWithICCData(i.0) }); if cs.0.is_null() { cs = Cf(CGColorSpaceCreateWithName(kCGColorSpaceSRGB)); }
        let i = CGImageCreate(p.w, p.h, 8, 32, p.w * 4, cs.0, if p.alpha { 3 } else { 5 }, pr, null(), false, 0); CGDataProviderRelease(pr); (!i.is_null()).then_some(crate::capture::CgImg(i))
    }
}
pub fn image_io(p: &Pix, uti: &str, quality: f64) -> Result<Vec<u8>, String> {
    let i = cg_image(p).ok_or("Bild nicht lesbar")?;
    unsafe {
        let m = CFDataCreateMutable(null(), 0); let hold = Cf(m.cast_const()); let t = cfstr(uti); let d = Cf(CGImageDestinationCreateWithData(m, t.0, 1, null())); if d.0.is_null() { return Err(format!("{uti} wird von macOS nicht geschrieben")); }
        let q = cfnum(quality); let o = cfdict(&[(kCGImageDestinationLossyCompressionQuality, q.0)]); CGImageDestinationAddImage(d.0, i.0, o.0); if !CGImageDestinationFinalize(d.0) { return Err("Kodieren fehlgeschlagen".into()); }
        Ok(std::slice::from_raw_parts(CFDataGetBytePtr(hold.0), CFDataGetLength(hold.0) as usize).to_vec())
    }
}
#[link(name = "ImageIO", kind = "framework")] unsafe extern "C" { fn CGImageDestinationCreateWithData(d: *mut std::ffi::c_void, t: *const std::ffi::c_void, n: usize, o: *const std::ffi::c_void) -> *const std::ffi::c_void; }
/// Liest eine Bilddatei bitgenau im eigenen Farbraum.
pub fn read(path: &std::path::Path) -> Option<Pix> { unsafe { let u = cfurl(path); let s = Cf(CGImageSourceCreateWithURL(u.0, null())); if s.0.is_null() { return None; } let i = CGImageSourceCreateImageAtIndex(s.0, 0, null()); if i.is_null() { return None; } crate::capture::CgImg(i).pix() } }
/// Farbprofil Display P3 für die Selbsttests.
#[cfg(test)] pub fn test_icc() -> Vec<u8> { unsafe { let s = Cf(CGColorSpaceCreateWithName(cfstr("kCGColorSpaceDisplayP3").0)); let d = Cf(CGColorSpaceCopyICCData(s.0)); std::slice::from_raw_parts(CFDataGetBytePtr(d.0), CFDataGetLength(d.0) as usize).to_vec() } }
