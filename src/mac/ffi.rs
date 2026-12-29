//! Schlanke Bindungen an die C-Schnittstellen von macOS (CoreFoundation, CoreText, CoreGraphics, ImageIO …).
#![allow(non_upper_case_globals, non_snake_case, dead_code, clippy::missing_safety_doc, clippy::upper_case_acronyms)]
use std::ffi::c_void;
pub type Ref = *const c_void;
pub type MRef = *mut c_void;
#[repr(C)] #[derive(Clone, Copy, Default, Debug)] pub struct CGPoint { pub x: f64, pub y: f64 }
#[repr(C)] #[derive(Clone, Copy, Default, Debug)] pub struct CGSize { pub w: f64, pub h: f64 }
#[repr(C)] #[derive(Clone, Copy, Default, Debug)] pub struct CGRect { pub o: CGPoint, pub s: CGSize }
#[repr(C)] #[derive(Clone, Copy, Default, Debug)] pub struct CFRange { pub loc: isize, pub len: isize }
#[repr(C)] #[derive(Clone, Copy, Debug)] pub struct CGAffine { pub a: f64, pub b: f64, pub c: f64, pub d: f64, pub tx: f64, pub ty: f64 }
pub fn cgrect(x: f64, y: f64, w: f64, h: f64) -> CGRect { CGRect { o: CGPoint { x, y }, s: CGSize { w, h } } }

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    pub fn CFRelease(r: Ref); pub fn CFRetain(r: Ref) -> Ref; pub fn CFEqual(a: Ref, b: Ref) -> u8;
    pub fn CFStringCreateWithBytes(a: Ref, b: *const u8, n: isize, enc: u32, ext: u8) -> Ref;
    pub fn CFStringGetLength(s: Ref) -> isize;
    pub fn CFStringGetBytes(s: Ref, r: CFRange, enc: u32, loss: u8, ext: u8, buf: *mut u8, max: isize, used: *mut isize) -> isize;
    pub fn CFDataCreate(a: Ref, b: *const u8, n: isize) -> Ref; pub fn CFDataCreateMutable(a: Ref, cap: isize) -> MRef;
    pub fn CFDataGetBytePtr(d: Ref) -> *const u8; pub fn CFDataGetLength(d: Ref) -> isize;
    pub fn CFNumberCreate(a: Ref, t: isize, v: *const c_void) -> Ref; pub fn CFNumberGetValue(n: Ref, t: isize, v: *mut c_void) -> u8;
    pub fn CFDictionaryCreate(a: Ref, k: *const Ref, v: *const Ref, n: isize, kc: Ref, vc: Ref) -> Ref;
    pub fn CFDictionaryGetValue(d: Ref, k: Ref) -> Ref;
    pub fn CFAttributedStringCreate(a: Ref, s: Ref, d: Ref) -> Ref;
    pub fn CFArrayGetCount(a: Ref) -> isize; pub fn CFArrayGetValueAtIndex(a: Ref, i: isize) -> Ref;
    pub fn CFURLCreateFromFileSystemRepresentation(a: Ref, b: *const u8, n: isize, dir: u8) -> Ref;
    pub static kCFTypeDictionaryKeyCallBacks: c_void; pub static kCFTypeDictionaryValueCallBacks: c_void;
    pub static kCFBooleanTrue: Ref; pub static kCFBooleanFalse: Ref;
}
#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    pub fn CTFontManagerCreateFontDescriptorFromData(d: Ref) -> Ref;
    pub fn CTFontManagerCopyAvailableFontFamilyNames() -> Ref;
    pub fn CTFontDescriptorCreateCopyWithAttributes(d: Ref, attrs: Ref) -> Ref;
    pub fn CTFontCreateWithFontDescriptor(d: Ref, size: f64, m: *const CGAffine) -> Ref;
    pub fn CTFontCreateWithName(n: Ref, size: f64, m: *const CGAffine) -> Ref;
    pub fn CTFontGetAscent(f: Ref) -> f64; pub fn CTFontGetDescent(f: Ref) -> f64; pub fn CTFontGetCapHeight(f: Ref) -> f64; pub fn CTFontGetSize(f: Ref) -> f64;
    pub fn CTFontGetSymbolicTraits(f: Ref) -> u32;
    pub fn CTFontGetGlyphsForCharacters(f: Ref, c: *const u16, g: *mut u16, n: isize) -> bool;
    pub fn CTFontGetBoundingRectsForGlyphs(f: Ref, o: u32, g: *const u16, r: *mut CGRect, n: isize) -> CGRect;
    pub fn CTFontGetAdvancesForGlyphs(f: Ref, o: u32, g: *const u16, r: *mut CGSize, n: isize) -> f64;
    pub fn CTFontDrawGlyphs(f: Ref, g: *const u16, p: *const CGPoint, n: usize, c: MRef);
    pub fn CTLineCreateWithAttributedString(s: Ref) -> Ref; pub fn CTLineGetGlyphRuns(l: Ref) -> Ref;
    pub fn CTLineGetTypographicBounds(l: Ref, a: *mut f64, d: *mut f64, le: *mut f64) -> f64;
    pub fn CTLineGetOffsetForStringIndex(l: Ref, i: isize, s: *mut f64) -> f64; pub fn CTLineDraw(l: Ref, c: MRef);
    pub fn CTRunGetGlyphCount(r: Ref) -> isize; pub fn CTRunGetGlyphs(r: Ref, ra: CFRange, b: *mut u16); pub fn CTRunGetStringIndices(r: Ref, g: CFRange, b: *mut isize); pub fn CTRunGetPositions(r: Ref, ra: CFRange, b: *mut CGPoint);
    pub fn CTRunGetAttributes(r: Ref) -> Ref;
    pub static kCTFontAttributeName: Ref; pub static kCTFontVariationAttribute: Ref; pub static kCTForegroundColorFromContextAttributeName: Ref;
}
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    pub fn CGColorSpaceCreateDeviceGray() -> Ref; pub fn CGColorSpaceCreateDeviceRGB() -> Ref; pub fn CGColorSpaceCreateWithName(n: Ref) -> Ref; pub fn CGColorSpaceRelease(c: Ref);
    pub static kCGColorSpaceSRGB: Ref; pub static kCGColorSpaceITUR_709: Ref; pub fn CGColorSpaceCopyICCData(c: Ref) -> Ref; pub fn CGColorSpaceCreateWithICCData(d: Ref) -> Ref;
    pub fn CGImageGetColorSpace(i: Ref) -> Ref; pub fn CGImageRetain(i: Ref) -> Ref; pub fn CGImageCreateWithImageInRect(i: Ref, r: CGRect) -> Ref;
    pub fn CGPreflightScreenCaptureAccess() -> bool; pub fn CGRequestScreenCaptureAccess() -> bool;
    pub fn CGWindowListCopyWindowInfo(o: u32, rel: u32) -> Ref; pub fn CGRectMakeWithDictionaryRepresentation(d: Ref, r: *mut CGRect) -> bool;
    pub fn CGImageGetDataProvider(i: Ref) -> Ref; pub fn CGDataProviderCopyData(p: Ref) -> Ref; pub fn CGImageGetBytesPerRow(i: Ref) -> usize; pub fn CGImageGetBitsPerPixel(i: Ref) -> usize;
    pub fn CGBitmapContextCreate(d: *mut c_void, w: usize, h: usize, bpc: usize, bpr: usize, cs: Ref, info: u32) -> MRef;
    pub fn CGBitmapContextCreateImage(c: MRef) -> Ref;
    pub fn CGContextRelease(c: MRef); pub fn CGContextSetGrayFillColor(c: MRef, g: f64, a: f64); pub fn CGContextSetRGBFillColor(c: MRef, r: f64, g: f64, b: f64, a: f64);
    pub fn CGContextSetShouldAntialias(c: MRef, v: bool); pub fn CGContextSetShouldSmoothFonts(c: MRef, v: bool); pub fn CGContextSetAllowsFontSubpixelPositioning(c: MRef, v: bool); pub fn CGContextSetShouldSubpixelPositionFonts(c: MRef, v: bool);
    pub fn CGContextSetTextPosition(c: MRef, x: f64, y: f64); pub fn CGContextSetTextMatrix(c: MRef, m: CGAffine);
    pub fn CGContextDrawImage(c: MRef, r: CGRect, i: Ref); pub fn CGContextFillRect(c: MRef, r: CGRect); pub fn CGContextSetInterpolationQuality(c: MRef, q: i32);
    pub fn CGContextTranslateCTM(c: MRef, x: f64, y: f64); pub fn CGContextScaleCTM(c: MRef, x: f64, y: f64);
    pub fn CGContextAddPath(c: MRef, p: Ref); pub fn CGContextFillPath(c: MRef); pub fn CGPathCreateWithRoundedRect(r: CGRect, w: f64, h: f64, t: *const CGAffine) -> Ref; pub fn CGPathRelease(p: Ref);
    pub fn CGImageGetWidth(i: Ref) -> usize; pub fn CGImageGetHeight(i: Ref) -> usize; pub fn CGImageRelease(i: Ref);
    pub fn CGImageCreate(w: usize, h: usize, bpc: usize, bpp: usize, bpr: usize, cs: Ref, info: u32, prov: Ref, dec: *const f64, interp: bool, intent: i32) -> Ref;
    pub fn CGDataProviderCreateWithCFData(d: Ref) -> Ref; pub fn CGDataProviderRelease(p: Ref);
    pub fn CGPDFContextCreateWithURL(u: Ref, r: *const CGRect, aux: Ref) -> MRef; pub fn CGPDFContextBeginPage(c: MRef, d: Ref); pub fn CGPDFContextEndPage(c: MRef); pub fn CGPDFContextClose(c: MRef);
    pub fn CGEventSourceSecondsSinceLastEventType(state: i32, ty: u32) -> f64;
}
#[link(name = "ImageIO", kind = "framework")]
unsafe extern "C" {
    pub fn CGImageSourceCreateWithURL(u: Ref, o: Ref) -> Ref; pub fn CGImageSourceCreateWithData(d: Ref, o: Ref) -> Ref;
    pub fn CGImageSourceCreateThumbnailAtIndex(s: Ref, i: usize, o: Ref) -> Ref; pub fn CGImageSourceCopyPropertiesAtIndex(s: Ref, i: usize, o: Ref) -> Ref;
    pub static kCGImageSourceCreateThumbnailFromImageAlways: Ref; pub static kCGImageSourceThumbnailMaxPixelSize: Ref; pub static kCGImageSourceCreateThumbnailWithTransform: Ref; pub static kCGImageSourceShouldCacheImmediately: Ref;
    pub static kCGImagePropertyPixelWidth: Ref; pub static kCGImageDestinationLossyCompressionQuality: Ref; pub fn CGImageSourceCreateImageAtIndex(s: Ref, i: usize, o: Ref) -> Ref; pub static kCGImagePropertyPixelHeight: Ref;
    pub fn CGImageDestinationCreateWithURL(u: Ref, t: Ref, n: usize, o: Ref) -> Ref; pub fn CGImageDestinationAddImage(d: Ref, i: Ref, o: Ref); pub fn CGImageDestinationFinalize(d: Ref) -> bool;
}
#[link(name = "AppKit", kind = "framework")] unsafe extern "C" {}
#[link(name = "Metal", kind = "framework")] unsafe extern "C" {}
#[link(name = "QuartzCore", kind = "framework")] unsafe extern "C" { pub fn CACurrentMediaTime() -> f64; }
#[link(name = "QuickLookThumbnailing", kind = "framework")] unsafe extern "C" {}
#[link(name = "AVFoundation", kind = "framework")] unsafe extern "C" {}
#[link(name = "UserNotifications", kind = "framework")] unsafe extern "C" {}
#[link(name = "ScreenCaptureKit", kind = "framework")] unsafe extern "C" {}
#[link(name = "ServiceManagement", kind = "framework")] unsafe extern "C" {}
#[link(name = "UniformTypeIdentifiers", kind = "framework")] unsafe extern "C" {}

/// Zeitangabe von CoreMedia.
#[repr(C)] #[derive(Clone, Copy, Debug)] pub struct CMTime { pub value: i64, pub scale: i32, pub flags: u32, pub epoch: i64 }
unsafe impl objc2::Encode for CMTime { const ENCODING: objc2::Encoding = objc2::Encoding::Struct("?", &[i64::ENCODING, i32::ENCODING, u32::ENCODING, i64::ENCODING]); }
#[repr(C)] #[derive(Clone, Copy, Debug)] pub struct CMTimeRange { pub start: CMTime, pub dur: CMTime }
unsafe impl objc2::Encode for CMTimeRange { const ENCODING: objc2::Encoding = objc2::Encoding::Struct("?", &[CMTime::ENCODING, CMTime::ENCODING]); }
#[repr(C)] #[derive(Clone, Copy)] pub struct CMSampleTimingInfo { pub dur: CMTime, pub pts: CMTime, pub dts: CMTime }
impl CMTime {
    pub const INVALID: CMTime = CMTime { value: 0, scale: 0, flags: 0, epoch: 0 };
    pub fn new(value: i64, scale: i32) -> CMTime { CMTime { value, scale, flags: 1, epoch: 0 } }
    pub fn secs(s: f64) -> CMTime { CMTime::new((s * 1e6).round() as i64, 1_000_000) }
    pub fn get(self) -> f64 { if self.flags & 1 == 0 || self.scale == 0 { f64::NAN } else { self.value as f64 / f64::from(self.scale) } }
}
#[link(name = "CoreMedia", kind = "framework")] unsafe extern "C" {
    pub fn CMSampleBufferGetPresentationTimeStamp(s: Ref) -> CMTime; pub fn CMSampleBufferGetImageBuffer(s: Ref) -> Ref; pub fn CMSampleBufferGetNumSamples(s: Ref) -> isize; pub fn CMSampleBufferGetDuration(s: Ref) -> CMTime;
    pub fn CMSampleBufferGetSampleAttachmentsArray(s: Ref, make: u8) -> Ref; pub fn CMSampleBufferDataIsReady(s: Ref) -> u8; pub fn CMSampleBufferGetDataBuffer(s: Ref) -> Ref;
    pub fn CMSampleBufferCreateCopyWithNewTiming(a: Ref, s: Ref, n: isize, t: *const CMSampleTimingInfo, out: *mut Ref) -> i32;
    pub fn CMBlockBufferGetDataPointer(b: Ref, off: usize, at: *mut usize, total: *mut usize, p: *mut *mut u8) -> i32;
}

pub fn now() -> f64 { unsafe { CACurrentMediaTime() } }
/// Besitzender CF-Zeiger.
pub struct Cf(pub Ref);
impl Drop for Cf { fn drop(&mut self) { if !self.0.is_null() { unsafe { CFRelease(self.0) } } } }
unsafe impl Send for Cf {}
unsafe impl Sync for Cf {}
pub fn cfstr(s: &str) -> Cf { unsafe { Cf(CFStringCreateWithBytes(std::ptr::null(), s.as_ptr(), s.len() as isize, 0x0800_0100, 0)) } }
pub fn cfnum(v: f64) -> Cf { unsafe { Cf(CFNumberCreate(std::ptr::null(), 13, &v as *const f64 as _)) } }
pub fn cfint(v: i64) -> Cf { unsafe { Cf(CFNumberCreate(std::ptr::null(), 4, &v as *const i64 as _)) } }
pub fn cfurl(p: &std::path::Path) -> Cf { use std::os::unix::ffi::OsStrExt; let b = p.as_os_str().as_bytes(); unsafe { Cf(CFURLCreateFromFileSystemRepresentation(std::ptr::null(), b.as_ptr(), b.len() as isize, 0)) } }
pub fn cfdict(kv: &[(Ref, Ref)]) -> Cf {
    let k: Vec<Ref> = kv.iter().map(|x| x.0).collect(); let v: Vec<Ref> = kv.iter().map(|x| x.1).collect();
    unsafe { Cf(CFDictionaryCreate(std::ptr::null(), k.as_ptr(), v.as_ptr(), k.len() as isize, &kCFTypeDictionaryKeyCallBacks as *const _ as Ref, &kCFTypeDictionaryValueCallBacks as *const _ as Ref)) }
}
pub fn cf_to_string(s: Ref) -> String {
    if s.is_null() { return String::new(); }
    unsafe { let n = CFStringGetLength(s); let mut b = vec![0u8; (n as usize) * 4 + 4]; let mut used = 0; CFStringGetBytes(s, CFRange { loc: 0, len: n }, 0x0800_0100, b'?', 0, b.as_mut_ptr(), b.len() as isize, &mut used); b.truncate(used as usize); String::from_utf8_lossy(&b).into_owned() }
}
/// Speichert BGRA-Pixel als PNG (für die Bildtests).
#[cfg(any(debug_assertions, feature = "probe"))]
pub fn write_png(p: &std::path::Path, w: usize, h: usize, px: &[u8]) -> bool {
    unsafe {
        let d = Cf(CFDataCreate(std::ptr::null(), px.as_ptr(), px.len() as isize)); let pr = CGDataProviderCreateWithCFData(d.0); let cs = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        let i = CGImageCreate(w, h, 8, 32, w * 4, cs, (2 << 12) | 6, pr, std::ptr::null(), false, 0); CGColorSpaceRelease(cs); CGDataProviderRelease(pr);
        let u = cfurl(p); let t = cfstr("public.png"); let de = Cf(CGImageDestinationCreateWithURL(u.0, t.0, 1, std::ptr::null())); if de.0.is_null() || i.is_null() { return false; }
        CGImageDestinationAddImage(de.0, i, std::ptr::null()); let ok = CGImageDestinationFinalize(de.0); CGImageRelease(i); ok
    }
}
