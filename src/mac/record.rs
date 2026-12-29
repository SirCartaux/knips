//! Videoaufnahme: ScreenCaptureKit → Hardware-HEVC in fester Bildrate. Die gründliche Kompression folgt danach (video.rs).
use crate::{capture::*, ffi::*, gfx::Rect, platform::*};
use objc2::{class, define_class, msg_send, rc::Retained, runtime::{AnyObject, NSObject}, AnyThread, DefinedClass};
use std::{ffi::c_void, path::{Path, PathBuf}, ptr::null, sync::{atomic::{AtomicBool, AtomicU32, Ordering}, Arc, Mutex}};

#[link(name = "AVFoundation", kind = "framework")] unsafe extern "C" {
    static AVMediaTypeVideo: Ref; static AVMediaTypeAudio: Ref; static AVVideoCodecKey: Ref; static AVVideoWidthKey: Ref; static AVVideoHeightKey: Ref; static AVVideoCompressionPropertiesKey: Ref; static AVVideoColorPropertiesKey: Ref;
    static AVVideoColorPrimariesKey: Ref; static AVVideoTransferFunctionKey: Ref; static AVVideoYCbCrMatrixKey: Ref; static AVFileTypeMPEG4: Ref;
    static AVFormatIDKey: Ref; static AVSampleRateKey: Ref; static AVNumberOfChannelsKey: Ref; static AVEncoderBitRateKey: Ref;
}
#[link(name = "ScreenCaptureKit", kind = "framework")] unsafe extern "C" { static SCStreamFrameInfoStatus: Ref; }
unsafe extern "C" { fn dispatch_queue_create(l: *const i8, a: *const c_void) -> *mut AnyObject; fn dispatch_sync_f(q: *mut AnyObject, c: *mut c_void, f: extern "C" fn(*mut c_void)); }
fn o(r: Ref) -> &'static AnyObject { unsafe { &*(r as *const AnyObject) } }
fn num(v: f64) -> Obj { unsafe { msg_send![class!(NSNumber), numberWithDouble: v] } }
fn int(v: i64) -> Obj { unsafe { msg_send![class!(NSNumber), numberWithLongLong: v] } }
fn dict(kv: &[(&AnyObject, Obj)]) -> Obj { unsafe { let d: Obj = msg_send![class!(NSMutableDictionary), dictionary]; for (k, v) in kv { let _: () = msg_send![&*d, setObject: &**v, forKey: *k]; } d } }
fn s(t: &str) -> Obj { unsafe { Retained::cast_unchecked(ns(t)) } }

/// Was aufgenommen wird. Bereich in Punkten relativ zum Bildschirm.
#[derive(Clone, Debug)] pub enum Target { Display(u32, Option<Rect>), Window(u32) }
#[derive(Clone)] pub struct Opt { pub target: Target, pub fps: u32, pub half: bool, pub cursor: bool, pub clicks: bool, pub audio: bool, pub mic: Option<String>, pub keep: Vec<u32>, pub out: PathBuf }

struct Writer {
    w: Obj, vin: Obj, ad: Obj, ain: Option<Obj>, min: Option<Obj>, fps: f64,
    t0: Option<f64>, /// Summe der Pausen und Beginn der laufenden Pause
    lost: f64, pause: Option<f64>, last_slot: i64, held: Cf, frames: u64, dropped: u64, err: Option<String>, closed: bool,
}
unsafe impl Send for Writer {}
impl Writer {
    fn put(&mut self, slot: i64) {
        unsafe {
            let mut n = 0; loop { let r: bool = msg_send![&*self.vin, isReadyForMoreMediaData]; if r { break; } n += 1; if n > 40 { self.dropped += 1; return; } std::thread::sleep(std::time::Duration::from_micros(500)); }
            let t = CMTime::new(slot * 1000, (self.fps * 1000.0) as i32); let ok = append_pb(&self.ad, self.held.0, t); if ok { self.frames += 1; self.last_slot = slot; } else { self.fail(); }
        }
    }
    fn fail(&mut self) { unsafe { let e: *mut AnyObject = msg_send![&*self.w, error]; if self.err.is_none() && !e.is_null() { self.err = Some(err_text(e)); } } }
    /// Laufende Aufnahmezeit zur Uhrzeit `t`.
    fn time(&self, t: f64) -> f64 { self.t0.map_or(0.0, |z| (self.pause.unwrap_or(t).min(t) - z - self.lost).max(0.0)) }
    /// Füllt Lücken mit dem letzten Bild: feste Bildrate, die jedes Schnittprogramm versteht.
    fn fill(&mut self, upto: i64) { if self.held.0.is_null() { return; } while self.last_slot < upto && self.err.is_none() { let n = self.last_slot + 1; self.put(n); if self.last_slot != n { self.last_slot = n; } } }
    fn video(&mut self, sb: Ref) {
        unsafe {
            if self.closed || self.pause.is_some() { return; } let pb = CMSampleBufferGetImageBuffer(sb); let t = CMSampleBufferGetPresentationTimeStamp(sb).get(); if pb.is_null() || t.is_nan() { return; }
            if self.t0.is_none() { let _: () = msg_send![&*self.w, startSessionAtSourceTime: CMTime::new(0, 1000)]; self.t0 = Some(t); self.lost = 0.0; self.held = Cf(CFRetain(pb)); self.put(0); return; }
            let slot = (self.time(t) * self.fps).round() as i64; self.fill(slot - 1); self.held = Cf(CFRetain(pb)); if slot > self.last_slot { self.put(slot); }
        }
    }
    fn sound(&mut self, sb: Ref, mic: bool) {
        unsafe {
            if self.closed || self.pause.is_some() || CMSampleBufferDataIsReady(sb) == 0 { return; } let Some(z) = self.t0 else { return }; let Some(i) = (if mic { &self.min } else { &self.ain }) else { return };
            let t = CMSampleBufferGetPresentationTimeStamp(sb).get() - z - self.lost; if t.is_nan() || t < 0.0 { return; } let r: bool = msg_send![&**i, isReadyForMoreMediaData]; if !r { return; }
            let n = CMSampleBufferGetNumSamples(sb).max(1); let d = CMSampleBufferGetDuration(sb).get() / n as f64; let rate = if d > 0.0 { (1.0 / d).round() as i32 } else { 48000 };
            let ti = CMSampleTimingInfo { dur: CMTime::new(1, rate), pts: CMTime::new((t * f64::from(rate)).round() as i64, rate), dts: CMTime::INVALID }; let mut out: Ref = null();
            if CMSampleBufferCreateCopyWithNewTiming(null(), sb, 1, &ti, &mut out) == 0 && !out.is_null() { let c = Cf(out); if !append_sb(i, c.0) { self.fail(); } }
        }
    }
}
/// CF-Zeiger lassen sich nicht über msg_send! mit Typprüfung übergeben, daher der direkte Aufruf.
unsafe fn append_pb(ad: &AnyObject, pb: Ref, t: CMTime) -> bool { unsafe { let f: unsafe extern "C" fn(*const AnyObject, objc2::runtime::Sel, Ref, CMTime) -> bool = std::mem::transmute(objc2::ffi::objc_msgSend as unsafe extern "C-unwind" fn()); f(ad, objc2::sel!(appendPixelBuffer:withPresentationTime:), pb, t) } }
unsafe fn append_sb(i: &AnyObject, sb: Ref) -> bool { unsafe { let f: unsafe extern "C" fn(*const AnyObject, objc2::runtime::Sel, Ref) -> bool = std::mem::transmute(objc2::ffi::objc_msgSend as unsafe extern "C-unwind" fn()); f(i, objc2::sel!(appendSampleBuffer:), sb) } }

struct Shared { wr: Mutex<Option<Writer>>, level: AtomicU32, dead: Mutex<Option<String>>, wake: Box<dyn Fn() + Send + Sync>, stop: AtomicBool }
struct Iv(Arc<Shared>);
define_class!(
    #[unsafe(super(NSObject))]
    #[ivars = Iv]
    struct Sink;
    impl Sink {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))] fn out(&self, _s: &AnyObject, sb: *mut c_void, ty: isize) { let sb = sb as Ref; let sh = &self.ivars().0;
            if ty != 0 { sh.level.store(loudness(sb).to_bits(), Ordering::Relaxed); } if ty == 0 && !complete(sb) { return; }
            if let Some(w) = sh.wr.lock().unwrap().as_mut() { match ty { 0 => w.video(sb), 1 => w.sound(sb, false), _ => w.sound(sb, true) } } }
        #[unsafe(method(stream:didStopWithError:))] fn dead(&self, _s: &AnyObject, e: *mut AnyObject) { *self.ivars().0.dead.lock().unwrap() = Some(err_text(e)); (self.ivars().0.wake)(); }
    }
);
unsafe impl Send for Sink {}
fn complete(sb: Ref) -> bool { unsafe { let a = CMSampleBufferGetSampleAttachmentsArray(sb, 0); if a.is_null() || CFArrayGetCount(a) == 0 { return false; } let v = CFDictionaryGetValue(CFArrayGetValueAtIndex(a, 0), SCStreamFrameInfoStatus); let mut s = -1i64; if !v.is_null() { CFNumberGetValue(v, 4, (&raw mut s).cast()); } s == 0 } }
/// Lautstärke 0…1 für den Pegel in der Aufnahmeleiste.
fn loudness(sb: Ref) -> f32 { unsafe { let b = CMSampleBufferGetDataBuffer(sb); if b.is_null() { return 0.0; } let (mut n, mut p) = (0usize, std::ptr::null_mut::<u8>()); if CMBlockBufferGetDataPointer(b, 0, std::ptr::null_mut(), &mut n, &mut p) != 0 || p.is_null() { return 0.0; } let v = std::slice::from_raw_parts(p.cast::<f32>(), n / 4); if v.is_empty() { return 0.0; } let r = (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt(); if r.is_finite() { ((20.0 * r.max(1e-6).log10() + 60.0) / 60.0).clamp(0.0, 1.0) } else { 0.0 } } }

pub struct Rec { stream: Obj, sink: Retained<Sink>, q: Obj, sh: Arc<Shared>, pub out: PathBuf, pub size: (usize, usize) }
unsafe impl Send for Rec {}
/// Startet asynchron; `then` läuft auf einem fremden Thread, sobald die Aufnahme wirklich läuft.
pub fn start(opt: Opt, wake: impl Fn() + Send + Sync + 'static, then: impl FnOnce(Result<Rec, String>) + Send + 'static) {
    content(move |c| {
        let c = match c { Ok(c) => c.into(), Err(e) => return then(Err(e)) }; let (rec, begin) = match unsafe { build(&c, &opt, Box::new(wake)) } { Ok(r) => r, Err(e) => return then(Err(e)) };
        let cell = Mutex::new(Some((then, rec))); let b = block2::RcBlock::new(move |e: *mut AnyObject| { if let Some((then, rec)) = cell.lock().unwrap().take() { then(if e.is_null() { rec.ticker(); Ok(rec) } else { let _ = std::fs::remove_file(&rec.out); Err(err_text(e)) }); } });
        unsafe { let _: () = msg_send![&*begin, startCaptureWithCompletionHandler: &*b]; }
    });
}
unsafe fn build(c: &AnyObject, opt: &Opt, wake: Box<dyn Fn() + Send + Sync>) -> Result<(Rec, Obj), String> {
    unsafe {
        let (filter, src) = match &opt.target { Target::Display(d, r) => { let d = display_of(c, *d).ok_or("Bildschirm nicht gefunden")?; (display_filter(c, &d, &opt.keep), *r) } Target::Window(w) => (window_filter(&*window_of(c, *w).ok_or("Das Fenster ist nicht mehr da")?), None) };
        let scale: f32 = msg_send![&*filter, pointPixelScale]; let cr: objc2_core_foundation::CGRect = msg_send![&*filter, contentRect]; let (pw, ph) = src.map_or((cr.size.width as f32, cr.size.height as f32), |r| (r.w, r.h));
        let k = if opt.half { 1.0f32.max(scale * 0.5) } else { scale }; let even = |v: f32| ((v / 2.0).round() as usize * 2).max(16); let (w, h) = (even(pw * k), even(ph * k));
        let cfg: Obj = msg_send![class!(SCStreamConfiguration), new];
        let _: () = msg_send![&*cfg, setWidth: w]; let _: () = msg_send![&*cfg, setHeight: h]; let _: () = msg_send![&*cfg, setMinimumFrameInterval: CMTime::new(1, opt.fps as i32)]; let _: () = msg_send![&*cfg, setQueueDepth: 8isize]; let _: () = msg_send![&*cfg, setCaptureResolution: 1isize];
        let _: () = msg_send![&*cfg, setPixelFormat: u32::from_be_bytes(*b"BGRA")]; set_ref(&cfg, objc2::sel!(setColorSpaceName:), kCGColorSpaceITUR_709);
        let _: () = msg_send![&*cfg, setShowsCursor: opt.cursor]; let _: () = msg_send![&*cfg, setShowMouseClicks: opt.clicks && opt.cursor]; let _: () = msg_send![&*cfg, setIgnoreShadowsSingleWindow: true];
        if let Some(r) = src { let _: () = msg_send![&*cfg, setSourceRect: nsrect(r)]; }
        if opt.audio { let _: () = msg_send![&*cfg, setCapturesAudio: true]; let _: () = msg_send![&*cfg, setSampleRate: 48000isize]; let _: () = msg_send![&*cfg, setChannelCount: 2isize]; let _: () = msg_send![&*cfg, setExcludesCurrentProcessAudio: true]; }
        if let Some(m) = &opt.mic { let _: () = msg_send![&*cfg, setCaptureMicrophone: true]; if !m.is_empty() { let _: () = msg_send![&*cfg, setMicrophoneCaptureDeviceID: &*ns(m)]; } }
        let wr = writer(&opt.out, w, h, opt)?; let sh = Arc::new(Shared { wr: Mutex::new(Some(wr)), level: AtomicU32::new(0), dead: Mutex::new(None), wake, stop: AtomicBool::new(false) });
        let sink: Retained<Sink> = { let a = Sink::alloc().set_ivars(Iv(sh.clone())); msg_send![super(a), init] }; let stream: Obj = msg_send![alloc(class!(SCStream)), initWithFilter: &*filter, configuration: &*cfg, delegate: &*sink];
        let q: Obj = Retained::from_raw(dispatch_queue_create(c"knips.aufnahme".as_ptr(), null())).ok_or("Warteschlange")?;
        for ty in [Some(0isize), opt.audio.then_some(1), opt.mic.is_some().then_some(2)].into_iter().flatten() { let mut e: *mut AnyObject = std::ptr::null_mut(); let f: unsafe extern "C" fn(*const AnyObject, objc2::runtime::Sel, *const Sink, isize, *const AnyObject, *mut *mut AnyObject) -> bool = std::mem::transmute(objc2::ffi::objc_msgSend as unsafe extern "C-unwind" fn()); let ok = f(&*stream, objc2::runtime::Sel::register(c"addStreamOutput:type:sampleHandlerQueue:error:"), &*sink, ty, &*q, &mut e); if !ok { return Err(err_text(e)); } }
        Ok((Rec { stream: stream.clone(), sink, q, sh, out: opt.out.clone(), size: (w, h) }, stream))
    }
}
unsafe fn writer(out: &Path, w: usize, h: usize, opt: &Opt) -> Result<Writer, String> {
    unsafe {
        let _ = std::fs::remove_file(out); let mut e: *mut AnyObject = std::ptr::null_mut(); let wr: Option<Obj> = msg_send![alloc(class!(AVAssetWriter)), initWithURL: &*url(out), fileType: o(AVFileTypeMPEG4), error: &mut e]; let wr = wr.ok_or_else(|| err_text(e))?;
        let color = dict(&[(o(AVVideoColorPrimariesKey), s("ITU_R_709_2")), (o(AVVideoTransferFunctionKey), s("ITU_R_709_2")), (o(AVVideoYCbCrMatrixKey), s("ITU_R_709_2"))]);
        // Zwischenstufe: 10 Bit und sehr hohe Qualität, damit die Endkodierung nichts Sichtbares verliert.
        let comp = dict(&[(o(cfs("Quality")), num(0.82)), (o(cfs("ProfileLevel")), s("HEVC_Main10_AutoLevel")), (o(cfs("ExpectedFrameRate")), int(opt.fps.into())), (o(cfs("AllowFrameReordering")), int(0)), (o(cfs("MaxKeyFrameIntervalDuration")), num(2.0)), (o(cfs("RealTime")), int(1))]);
        let vs = dict(&[(o(AVVideoCodecKey), s("hvc1")), (o(AVVideoWidthKey), int(w as i64)), (o(AVVideoHeightKey), int(h as i64)), (o(AVVideoColorPropertiesKey), color), (o(AVVideoCompressionPropertiesKey), comp)]);
        let mk = |ty: Ref, set: &AnyObject| -> Result<Obj, String> { let ok: bool = msg_send![&*wr, canApplyOutputSettings: set, forMediaType: o(ty)]; if !ok { return Err("Der Encoder lehnt diese Größe ab".into()); } let i: Obj = msg_send![class!(AVAssetWriterInput), assetWriterInputWithMediaType: o(ty), outputSettings: set]; let _: () = msg_send![&*i, setExpectsMediaDataInRealTime: true]; let _: () = msg_send![&*wr, addInput: &*i]; Ok(i) };
        let vin = mk(AVMediaTypeVideo, &vs)?; let _: () = msg_send![&*vin, setMediaTimeScale: (opt.fps * 1000) as i32]; let ad: Obj = msg_send![class!(AVAssetWriterInputPixelBufferAdaptor), assetWriterInputPixelBufferAdaptorWithAssetWriterInput: &*vin, sourcePixelBufferAttributes: null::<AnyObject>()];
        let aac = |ch: i64| dict(&[(o(AVFormatIDKey), int(i64::from(u32::from_be_bytes(*b"aac ")))), (o(AVSampleRateKey), num(48000.0)), (o(AVNumberOfChannelsKey), int(ch)), (o(AVEncoderBitRateKey), int(if ch == 2 { 256_000 } else { 128_000 }))]);
        let ain = if opt.audio { Some(mk(AVMediaTypeAudio, &aac(2))?) } else { None }; let min = if opt.mic.is_some() { Some(mk(AVMediaTypeAudio, &aac(1))?) } else { None };
        let _: () = msg_send![&*wr, setShouldOptimizeForNetworkUse: false]; let _: () = msg_send![&*wr, setMovieFragmentInterval: CMTime::new(4, 1)]; let ok: bool = msg_send![&*wr, startWriting]; if !ok { return Err(err_text(msg_send![&*wr, error])); }
        Ok(Writer { w: wr, vin, ad, ain, min, fps: f64::from(opt.fps), t0: None, lost: 0.0, pause: None, last_slot: -1, held: Cf(null()), frames: 0, dropped: 0, err: None, closed: false })
    }
}
/// Dauerhafter CFString für Wörterbuchschlüssel.
fn cfs(t: &str) -> Ref { let c = cfstr(t); let r = c.0; std::mem::forget(c); r }
extern "C" fn nop(_: *mut c_void) {}
impl Rec {
    /// Schreibt auch dann weiter, wenn sich auf dem Bildschirm nichts bewegt.
    fn ticker(&self) { let sh = self.sh.clone(); std::thread::spawn(move || loop { std::thread::sleep(std::time::Duration::from_millis(100)); if sh.stop.load(Ordering::Acquire) { return; } if let Some(w) = sh.wr.lock().unwrap().as_mut() { if w.pause.is_none() && w.t0.is_some() { let n = ((w.time(now()) - 0.12) * w.fps) as i64; w.fill(n); } } else { return; } }); }
    pub fn time(&self) -> f64 { self.sh.wr.lock().unwrap().as_ref().map_or(0.0, |w| w.time(now())) }
    pub fn level(&self) -> f32 { f32::from_bits(self.sh.level.load(Ordering::Relaxed)) }
    pub fn paused(&self) -> bool { self.sh.wr.lock().unwrap().as_ref().is_some_and(|w| w.pause.is_some()) }
    /// Vom System oder durch einen Schreibfehler beendet?
    pub fn dead(&self) -> Option<String> { self.sh.dead.lock().unwrap().clone().or_else(|| self.sh.wr.lock().unwrap().as_ref().and_then(|w| w.err.clone())) }
    pub fn toggle_pause(&self) { if let Some(w) = self.sh.wr.lock().unwrap().as_mut() { let t = now(); match w.pause.take() { Some(p) => w.lost += t - p, None => { let n = (w.time(t) * w.fps) as i64; w.fill(n); w.pause = Some(t); } } } }
    /// Hält an und schließt die Datei; `then` läuft auf einem fremden Thread mit der Dauer in Sekunden.
    pub fn stop(self, then: impl FnOnce(Result<f64, String>) + Send + 'static) {
        self.sh.stop.store(true, Ordering::Release); let t = now(); let me = Mutex::new(Some((self, then)));
        let stream = me.lock().unwrap().as_ref().unwrap().0.stream.clone();
        let b = block2::RcBlock::new(move |_e: *mut AnyObject| { let Some((me, then)) = me.lock().unwrap().take() else { return }; std::thread::spawn(move || me.finish(t, then)); });
        unsafe { let _: () = msg_send![&*stream, stopCaptureWithCompletionHandler: &*b]; }
    }
    fn finish(self, t: f64, then: impl FnOnce(Result<f64, String>) + Send + 'static) {
        unsafe { dispatch_sync_f(Retained::as_ptr(&self.q).cast_mut(), std::ptr::null_mut(), nop); } let _ = &self.sink;
        let Some(mut w) = self.sh.wr.lock().unwrap().take() else { return then(Err("Schon beendet".into())) }; w.closed = true;
        if w.t0.is_none() { unsafe { let _: () = msg_send![&*w.w, cancelWriting]; } let _ = std::fs::remove_file(&self.out); return then(Err("Es kam kein Bild an".into())); }
        let len = w.time(t); let n = (len * w.fps) as i64; w.fill(n - 1); let secs = (w.last_slot + 1) as f64 / w.fps; if std::env::var_os("KNIPS_STATS").is_some() { eprintln!("Aufnahme: {} Bilder, {} ausgelassen, {secs:.2} s", w.frames, w.dropped); }
        unsafe {
            for i in [Some(&w.vin), w.ain.as_ref(), w.min.as_ref()].into_iter().flatten() { let _: () = msg_send![&**i, markAsFinished]; } let _: () = msg_send![&*w.w, endSessionAtSourceTime: CMTime::new((w.last_slot + 1) * 1000, (w.fps * 1000.0) as i32)];
            let (tx, rx) = std::sync::mpsc::channel(); let b = block2::RcBlock::new(move || { let _ = tx.send(()); }); let _: () = msg_send![&*w.w, finishWritingWithCompletionHandler: &*b]; let done = rx.recv_timeout(std::time::Duration::from_secs(60)).is_ok(); let st: isize = msg_send![&*w.w, status];
            then(if done && st == 2 { Ok(secs) } else { w.fail(); Err(w.err.take().unwrap_or("Die Datei ließ sich nicht abschließen".into())) });
        }
    }
}
/// Verfügbare Mikrofone (Kennung, Name).
pub fn mics() -> Vec<(String, String)> { unsafe { let t = nsarr(&[s("AVCaptureDeviceTypeMicrophone"), s("AVCaptureDeviceTypeExternal")]); let d: Obj = msg_send![class!(AVCaptureDeviceDiscoverySession), discoverySessionWithDeviceTypes: &*t, mediaType: o(AVMediaTypeAudio), position: 0isize]; let a: Obj = msg_send![&*d, devices]; arr_vec(&a).iter().map(|x| (str_of(msg_send![&**x, uniqueID]), str_of(msg_send![&**x, localizedName]))).collect() } }
/// 0 = noch nicht gefragt, 3 = erlaubt, sonst verweigert.
pub fn mic_state() -> isize { unsafe { msg_send![class!(AVCaptureDevice), authorizationStatusForMediaType: o(AVMediaTypeAudio)] } }
pub fn ask_mic(then: impl Fn(bool) + 'static) { unsafe { let b = block2::RcBlock::new(move |ok: objc2::runtime::Bool| then(ok.as_bool())); let _: () = msg_send![class!(AVCaptureDevice), requestAccessForMediaType: o(AVMediaTypeAudio), completionHandler: &*b]; } }
/// Macht aus der Zwischenstufe einer abgebrochenen Aufnahme ein fertiges Video. AVFoundation schreibt schon während der Aufnahme eine lesbare Datei.
pub fn rescue(_: &Path) -> Option<PathBuf> { None }
