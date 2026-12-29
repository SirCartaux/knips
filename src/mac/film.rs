//! Videos abspielen, Einzelbilder holen und schneiden (AVFoundation).
use crate::{app::App, encode, gfx::Rect, platform::{self as pf, win, Obj}, ui::Ui};
use objc2::{class, msg_send, runtime::AnyObject};
use std::path::Path;
#[repr(C)] #[derive(Clone, Copy)] struct Tm { v: i64, scale: i32, flags: u32, epoch: i64 } unsafe impl objc2::Encode for Tm { const ENCODING: objc2::Encoding = objc2::Encoding::Struct("?", &[i64::ENCODING, i32::ENCODING, u32::ENCODING, i64::ENCODING]); }
#[repr(C)] #[derive(Clone, Copy)] struct TmRange { a: Tm, d: Tm } unsafe impl objc2::Encode for TmRange { const ENCODING: objc2::Encoding = objc2::Encoding::Struct("?", &[Tm::ENCODING, Tm::ENCODING]); }

fn tm(s: f64) -> Tm { Tm { v: (s * 60000.0).round() as i64, scale: 60000, flags: 1, epoch: 0 } }
#[link(name = "AVFoundation", kind = "framework")] unsafe extern "C" { static AVAssetExportPresetPassthrough: *const AnyObject; static AVFileTypeMPEG4: *const AnyObject; }
fn asset(p: &Path) -> Obj { unsafe { msg_send![class!(AVURLAsset), URLAssetWithURL: &*pf::url(p), options: None::<&AnyObject>] } }
pub struct Player { pl: Obj, layer: Obj }
impl Player {
    pub fn open(p: &Path, _w: u32, _h: u32, _secs: f64) -> Option<Player> { unsafe { let a = asset(p); let it: Obj = msg_send![class!(AVPlayerItem), playerItemWithAsset: &*a]; let pl: Obj = msg_send![class!(AVPlayer), playerWithPlayerItem: &*it]; let _: () = msg_send![&*pl, setActionAtItemEnd: 1isize]; if pf::dry() { let _: () = msg_send![&*pl, setMuted: true]; } let l: Obj = msg_send![class!(AVPlayerLayer), playerLayerWithPlayer: &*pl]; let _: () = msg_send![&*l, setCornerRadius: 12.0f64]; let _: () = msg_send![&*l, setMasksToBounds: true]; Some(Player { pl, layer: l }) } }
    pub fn play(&self, on: bool) { unsafe { if on { let _: () = msg_send![&*self.pl, play]; } else { let _: () = msg_send![&*self.pl, pause]; } } }
    pub fn playing(&self) -> bool { let r: f32 = unsafe { msg_send![&*self.pl, rate] }; r > 0.0 }
    pub fn time(&self) -> f64 { let t: Tm = unsafe { msg_send![&*self.pl, currentTime] }; if t.scale == 0 { 0.0 } else { t.v as f64 / f64::from(t.scale) } }
    pub fn seek(&self, s: f64) { unsafe { let z = tm(0.0); let _: () = msg_send![&*self.pl, seekToTime: tm(s), toleranceBefore: z, toleranceAfter: z]; } }
    /// Legt das Videobild über die Oberfläche; unter einem offenen Menü verschwindet es.
    pub fn show(&self, a: &mut App, _ui: &mut Ui, r: Rect) { if let Some(w) = win::find(win::Kind::Editor) { w.overlay_layer(&self.layer, r); } let on = a.menu.is_some(); unsafe { let _: () = msg_send![&*self.layer, setHidden: on]; } }
}
impl Drop for Player { fn drop(&mut self) { self.play(false); unsafe { let _: () = msg_send![&*self.layer, removeFromSuperlayer]; } } }
pub fn frame_png(f: &Path, at: f64, w: f64, to: &Path) -> bool { unsafe {
    let g: Obj = msg_send![class!(AVAssetImageGenerator), assetImageGeneratorWithAsset: &*asset(f)]; let _: () = msg_send![&*g, setAppliesPreferredTrackTransform: true]; let _: () = msg_send![&*g, setMaximumSize: objc2_foundation::NSSize::new(w * 2.0, w * 2.0)];
    let fun: unsafe extern "C" fn(*const AnyObject, objc2::runtime::Sel, Tm, *mut Tm, *mut *mut AnyObject) -> crate::ffi::Ref = std::mem::transmute(objc2::ffi::objc_msgSend as unsafe extern "C-unwind" fn()); let i = fun(&*g, objc2::sel!(copyCGImageAtTime:actualTime:error:), tm(at), std::ptr::null_mut(), std::ptr::null_mut()); if i.is_null() { return false; }
    let i = crate::capture::CgImg(i); i.pix().and_then(|p| encode::png(&p, 0).ok()).is_some_and(|b| std::fs::write(to, b).is_ok())
} }
pub fn export(src: &Path, to: &Path, from: f64, end: f64, then: impl FnOnce(Result<(), String>) + Send + 'static) { unsafe {
    let _ = std::fs::remove_file(to); let a = asset(src); let x: Option<Obj> = msg_send![class!(AVAssetExportSession), exportSessionWithAsset: &*a, presetName: &*AVAssetExportPresetPassthrough]; let Some(x) = x else { return then(Err("Export nicht möglich".into())) }; let _: () = msg_send![&*x, setOutputURL: &*pf::url(to)]; let _: () = msg_send![&*x, setOutputFileType: &*AVFileTypeMPEG4]; let _: () = msg_send![&*x, setTimeRange: TmRange { a: tm(from), d: tm(end - from) }];
    let x2 = crate::capture::SendObj(x.clone()); let c = std::sync::Mutex::new(Some(then)); let b = block2::RcBlock::new(move || { let x = &x2; let s: isize = msg_send![&*x.0, status]; let e: *mut AnyObject = msg_send![&*x.0, error]; if let Some(f) = c.lock().unwrap().take() { f(if s == 3 { Ok(()) } else { Err(crate::capture::err_text(e)) }); } }); let _: () = msg_send![&*x, exportAsynchronouslyWithCompletionHandler: &*b];
} }
