//! Fenster, Metal-Ansicht, Bildtakt, Eingabe und Ziehen in andere Programme. Jedes Fenster hat eigenen Takt und eigenen UI-Zustand.
use super::*;
use crate::{gfx::{metal::Surface, p2, P2}, ui::{Cursor, Ev, Key, Mods, Phase, Ui}};
use objc2::{define_class, runtime::{NSObjectProtocol, ProtocolObject, Sel}, DefinedClass, MainThreadOnly};
use objc2_app_kit::*;
use objc2_foundation::{NSArray, NSAttributedString, NSAttributedStringKey, NSNotFound, NSPoint, NSRange, NSRangePointer, NSRect, NSSize};
use objc2_quartz_core::{CALayer, CAMetalLayer};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, PartialEq, Debug)] pub enum Kind { Main, Editor, /// Auswahl über dem ganzen Bildschirm
    Overlay(u32), /// Vorschaukarten in der Ecke
    Thumb, /// Aufnahmeleiste
    Hud, /// Rahmen um den aufgenommenen Bereich, für Klicks durchlässig
    Frame, /// Schnellmenü unter dem Symbol in der Menüleiste
    Tray }
impl Kind { pub fn panel(self) -> bool { !matches!(self, Kind::Main | Kind::Editor) } fn through(self) -> bool { matches!(self, Kind::Thumb | Kind::Hud | Kind::Tray) } }
pub struct W { pub id: u64, pub kind: Kind, pub win: Retained<NSWindow>, pub view: Retained<KView>, layer: Retained<CAMetalLayer>, link: RefCell<Option<Obj>>, ui: RefCell<Option<Box<Ui>>>, surf: RefCell<Surface>, last: Cell<f64>, text: Cell<bool>, ime: Cell<Rect>, cur: Cell<Cursor>, back: RefCell<Option<Obj>>, stats: RefCell<Vec<(f32, f32)>> }
pub struct IV { id: u64, marked: Cell<bool>, q: RefCell<Vec<Ev>>, last_ev: RefCell<Option<Retained<NSEvent>>>, dragging: Cell<bool>, /// Das Ziehbild ist schon zu sehen; macOS zeigt es erst mit der ersten Bewegung
    lifted: Cell<bool> }
thread_local! {
    static DRAG_T: Cell<f64> = const { Cell::new(0.0) };
    static APP: RefCell<Option<Box<App>>> = const { RefCell::new(None) };
    static WINS: RefCell<Vec<Rc<W>>> = const { RefCell::new(vec![]) };
    static NEXT: Cell<u64> = const { Cell::new(1) };
    static STATUS: RefCell<Option<(Obj, Obj, String, u8)>> = const { RefCell::new(None) };
}
pub fn get(id: u64) -> Option<Rc<W>> { WINS.with_borrow(|w| w.iter().find(|w| w.id == id).cloned()) }
pub fn find(k: Kind) -> Option<Rc<W>> { WINS.with_borrow(|w| w.iter().find(|w| w.kind == k).cloned()) }
pub fn all() -> Vec<Rc<W>> { WINS.with_borrow(Clone::clone) }
/// Eigene Fenster, die auf Fotos sichtbar bleiben sollen.
pub fn keep_ids() -> Vec<u32> { all().iter().filter(|w| !w.kind.panel()).map(|w| w.win.windowNumber() as u32).collect() }
pub fn with_app<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> { APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(|a| f(a)))) }
pub fn request_all() { for w in all() { w.request(); } }
pub fn activate_app() { if back() { return; } unsafe { let a: Obj = msg_send![class!(NSApplication), sharedApplication]; let _: () = msg_send![&*a, activateIgnoringOtherApps: true]; } }
/// Selbsttest: Fenster öffnen sich hinten und stehlen nie den Fokus.
pub fn back() -> bool { cfg!(any(debug_assertions, feature = "probe")) && std::env::var_os("KNIPS_BACK").is_some() }
fn mods(e: &NSEvent) -> Mods { let f = e.modifierFlags().0; Mods { cmd: f & (1 << 20) != 0, shift: f & (1 << 17) != 0, alt: f & (1 << 19) != 0, ctrl: f & (1 << 18) != 0 } }

define_class!(
    #[unsafe(super(NSPanel))] #[thread_kind = MainThreadOnly]
    /// Randlose Leiste, die Tasten annimmt, ohne das vordere Programm zu verdrängen.
    pub struct KPanel;
    impl KPanel {
        #[unsafe(method(canBecomeKeyWindow))] fn cbk(&self) -> bool { true }
        #[unsafe(method(canBecomeMainWindow))] fn cbm(&self) -> bool { false }
        #[unsafe(method(constrainFrameRect:toScreen:))] fn cfr(&self, r: NSRect, _s: Option<&NSScreen>) -> NSRect { r }
    }
);
define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = IV]
    pub struct KView;
    unsafe impl NSObjectProtocol for KView {}
    impl KView {
        #[unsafe(method(isFlipped))] fn flipped(&self) -> bool { true }
        #[unsafe(method(acceptsFirstResponder))] fn afr(&self) -> bool { true }
        #[unsafe(method(acceptsFirstMouse:))] fn afm(&self, _e: Option<&NSEvent>) -> bool { true }
        #[unsafe(method(mouseDownCanMoveWindow))] fn mdc(&self) -> bool { false }
        #[unsafe(method(wantsUpdateLayer))] fn wul(&self) -> bool { true }
        #[unsafe(method(setFrameSize:))] fn sfs(&self, s: NSSize) { let _: () = unsafe { msg_send![super(self), setFrameSize: s] }; frame(self.ivars().id, true); }
        #[unsafe(method(viewDidChangeBackingProperties))] fn vbp(&self) { let _: () = unsafe { msg_send![super(self), viewDidChangeBackingProperties] }; self.req(); }
        #[unsafe(method(tick:))] fn tick(&self, _l: &AnyObject) { frame(self.ivars().id, false); }
        #[unsafe(method(updateTrackingAreas))] fn uta(&self) { unsafe { let _: () = msg_send![super(self), updateTrackingAreas]; for a in self.trackingAreas().iter() { self.removeTrackingArea(&a); } let a: Obj = msg_send![alloc(class!(NSTrackingArea)), initWithRect: self.bounds(), options: 0x01usize | 0x02 | 0x80 | 0x200, owner: self, userInfo: std::ptr::null::<AnyObject>()]; let _: () = msg_send![self, addTrackingArea: &*a]; } }
        #[unsafe(method(mouseMoved:))] fn mm(&self, e: &NSEvent) { self.ev(Ev::Move(self.pt(e))); }
        #[unsafe(method(mouseEntered:))] fn me(&self, e: &NSEvent) { self.ev(Ev::Move(self.pt(e))); }
        #[unsafe(method(mouseExited:))] fn mx(&self, _e: &NSEvent) { self.ev(Ev::Leave); }
        #[unsafe(method(mouseDragged:))] fn md(&self, e: &NSEvent) { *self.ivars().last_ev.borrow_mut() = Some(unsafe { Retained::retain(e as *const _ as *mut NSEvent).unwrap() }); self.ev(Ev::Move(self.pt(e))); }
        #[unsafe(method(rightMouseDragged:))] fn rmd(&self, e: &NSEvent) { self.ev(Ev::Move(self.pt(e))); }
        #[unsafe(method(mouseDown:))] fn mdn(&self, e: &NSEvent) {
            let p = self.pt(e); if let Some(w) = self.window() { w.makeFirstResponder(Some(self)); let me = get(self.ivars().id); let kind = me.as_ref().map(|m| m.kind); let title = matches!(kind, Some(Kind::Main | Kind::Editor)) && p.y < 52.0 || kind == Some(Kind::Hud);
                if title && !me.is_some_and(|m| m.hits(p)) { if e.clickCount() == 2 && kind != Some(Kind::Hud) { w.performZoom(None); } else { w.performWindowDragWithEvent(e); } return; } }
            let m = mods(e); self.ev(Ev::Down(p, u8::from(m.ctrl), e.clickCount().clamp(1, 9) as u8, m));
        }
        #[unsafe(method(mouseUp:))] fn mu(&self, e: &NSEvent) { self.ev(Ev::Up(self.pt(e), 0)); }
        #[unsafe(method(rightMouseDown:))] fn rd(&self, e: &NSEvent) { self.ev(Ev::Down(self.pt(e), 1, 1, mods(e))); }
        #[unsafe(method(rightMouseUp:))] fn ru(&self, e: &NSEvent) { self.ev(Ev::Up(self.pt(e), 1)); }
        #[unsafe(method(scrollWheel:))] fn sw(&self, e: &NSEvent) {
            let ph = e.phase().0; let mo = e.momentumPhase().0; let p = if mo & 12 != 0 { Phase::MomentumEnd } else if mo != 0 { Phase::Momentum } else if ph & 1 != 0 { Phase::Began } else if ph & 6 != 0 { Phase::Changed } else if ph & 24 != 0 { Phase::Ended } else { Phase::None };
            self.ev(Ev::Move(self.pt(e))); let (dx, dy) = (e.scrollingDeltaX() as f32, e.scrollingDeltaY() as f32); if mods(e).cmd { self.ev(Ev::Zoom(dy * 0.01)); } else { self.ev(Ev::Wheel(dx, dy, e.hasPreciseScrollingDeltas(), p)); }
        }
        #[unsafe(method(magnifyWithEvent:))] fn mag(&self, e: &NSEvent) { self.ev(Ev::Move(self.pt(e))); self.ev(Ev::Zoom(e.magnification() as f32)); }
        #[unsafe(method(flagsChanged:))] fn fc(&self, e: &NSEvent) { self.ev(Ev::Mods(mods(e))); }
        #[unsafe(method(keyDown:))] fn kd(&self, e: &NSEvent) {
            let m = mods(e); let code = e.keyCode();
            if get(self.ivars().id).is_some_and(|w| w.text.get()) { if m.cmd && code == 36 { self.ev(Ev::Cmd("submit".into())); return; } unsafe { let a = nsarr(&[]); let _: () = msg_send![&*a, addObject: e]; let _: () = msg_send![self, interpretKeyEvents: &*a]; } return; }
            self.ev(Ev::Key(Key { code, ch: str_of(e.charactersIgnoringModifiers()), mods: m, repeat: e.isARepeat() }));
        }
        // Kürzel mit ⌘ erst selbst ansehen: Das Aufzeichnen neuer Tastenkürzel soll auch ⌘W oder ⌘Q sehen können.
        #[unsafe(method(performKeyEquivalent:))] fn pke(&self, e: &NSEvent) -> bool { let rec = with_app(|a| a.key_rec.is_some()).unwrap_or(false); if rec { self.ev(Ev::Key(Key { code: e.keyCode(), ch: str_of(e.charactersIgnoringModifiers()), mods: mods(e), repeat: false })); } rec }
        #[unsafe(method(cancelOperation:))] fn co(&self, _s: Option<&AnyObject>) { if get(self.ivars().id).is_some_and(|w| w.text.get()) { self.ev(Ev::Cmd("cancel:".into())); } }
    }
    unsafe impl NSDraggingSource for KView {
        #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))] fn som(&self, _s: &NSDraggingSession, _c: NSDraggingContext) -> NSDragOperation { if back() { NSDragOperation::None } else { NSDragOperation::Copy } } // Selbsttests legen nirgends etwas ab
        #[unsafe(method(draggingSession:movedToPoint:))] fn dsm(&self, _s: &NSDraggingSession, _p: NSPoint) { if !self.ivars().lifted.replace(true) { self.req(); } }
        #[unsafe(method(draggingSession:endedAtPoint:operation:))] fn dse(&self, _s: &NSDraggingSession, _p: NSPoint, op: NSDragOperation) { self.ivars().dragging.set(false); if back() { eprintln!("Ziehen beendet nach {:.0} ms, abgelegt: {}", (now() - DRAG_T.get()) * 1e3, op.0 != 0); } self.ev(Ev::DragDone(op.0 != 0 || back() && std::env::var_os("KNIPS_DROP").is_some())); self.ev(Ev::Leave); }
    }
    unsafe impl NSTextInputClient for KView {
        #[unsafe(method(insertText:replacementRange:))] unsafe fn it(&self, s: &AnyObject, _r: NSRange) { self.ivars().marked.set(false); self.ev(Ev::Text(any_str(s))); }
        #[unsafe(method(doCommandBySelector:))] unsafe fn dc(&self, s: Sel) { self.ev(Ev::Cmd(s.name().to_string_lossy().into_owned())); }
        #[unsafe(method(setMarkedText:selectedRange:replacementRange:))] unsafe fn smt(&self, s: &AnyObject, _a: NSRange, _b: NSRange) { let t = any_str(s); self.ivars().marked.set(!t.is_empty()); self.ev(Ev::Marked(t)); }
        #[unsafe(method(unmarkText))] fn umt(&self) { self.ivars().marked.set(false); self.ev(Ev::Marked(String::new())); }
        #[unsafe(method(selectedRange))] fn sr(&self) -> NSRange { NSRange::new(0, 0) }
        #[unsafe(method(markedRange))] fn mr(&self) -> NSRange { if self.ivars().marked.get() { NSRange::new(0, 1) } else { NSRange::new(NSNotFound as usize, 0) } }
        #[unsafe(method(hasMarkedText))] fn hmt(&self) -> bool { self.ivars().marked.get() }
        #[unsafe(method_id(attributedSubstringForProposedRange:actualRange:))] unsafe fn asp(&self, _r: NSRange, _a: NSRangePointer) -> Option<Retained<NSAttributedString>> { None }
        #[unsafe(method_id(validAttributesForMarkedText))] fn vam(&self) -> Retained<NSArray<NSAttributedStringKey>> { NSArray::new() }
        #[unsafe(method(firstRectForCharacterRange:actualRange:))] unsafe fn frc(&self, _r: NSRange, _a: NSRangePointer) -> NSRect { let r = get(self.ivars().id).map_or(Rect::default(), |w| w.ime.get()); let w = self.convertRect_toView(nsrect(r), None); self.window().map_or(w, |x| x.convertRectToScreen(w)) }
        #[unsafe(method(characterIndexForPoint:))] fn cip(&self, _p: NSPoint) -> usize { NSNotFound as usize }
    }
);
fn any_str(s: &AnyObject) -> String { unsafe { let a: bool = msg_send![s, isKindOfClass: class!(NSAttributedString)]; if a { str_of(msg_send![s, string]) } else { str_of(msg_send![s, description]) } } }
/// Eine Datei auf dem Weg nach draußen: ihr Bild (Breite, Höhe, Bildpunkte) und wo es im Fenster liegt.
pub struct DragItem { pub file: PathBuf, pub px: Rc<(usize, usize, Vec<u8>)>, pub r: Rect }
impl KView {
    fn pt(&self, e: &NSEvent) -> P2 { let p = self.convertPoint_fromView(e.locationInWindow(), None); p2(p.x as f32, p.y as f32) }
    fn req(&self) { if let Some(w) = get(self.ivars().id) { w.request(); } }
    fn ev(&self, e: Ev) { let mut q = self.ivars().q.borrow_mut(); if let (Ev::Move(_), Some(Ev::Move(_))) = (&e, q.last()) { q.pop(); } q.push(e); drop(q); self.req(); }
}
impl W {
    pub fn request(&self) { if let Some(l) = &*self.link.borrow() { unsafe { let p: bool = msg_send![&**l, isPaused]; if p { self.last.set(0.0); let _: () = msg_send![&**l, setPaused: false]; } } } }
    pub fn hits(&self, p: P2) -> bool { self.ui.try_borrow().ok().and_then(|u| u.as_ref().map(|u| u.hit_test(p))).unwrap_or(false) }
    fn pressed(&self) -> bool { self.ui.try_borrow().ok().and_then(|u| u.as_ref().map(|u| u.press_pos().is_some())).unwrap_or(true) }
    pub fn rect(&self) -> Rect { let f = self.win.frame(); let top = screens().first().map_or(0.0, |s| s.r.h); rect(f.origin.x as f32, top - f.origin.y as f32 - f.size.height as f32, f.size.width as f32, f.size.height as f32) }
    pub fn set_rect(&self, r: Rect) { if self.rect() != r { self.win.setFrame_display(cocoa(r), false); } }
    /// Zeigt das Fenster; `key` nimmt auch die Tastatur an.
    pub fn show(&self, key: bool) { if back() { self.win.orderBack(None); } else if self.kind.panel() { self.win.orderFrontRegardless(); if key { self.win.makeKeyWindow(); } } else { dock_sync(true); activate_app(); if self.win.isMiniaturized() { self.win.deminiaturize(None); } self.win.makeKeyAndOrderFront(None); } self.win.makeFirstResponder(Some(&self.view)); self.request(); }
    pub fn scale(&self) -> f32 { self.win.backingScaleFactor() as f32 }
    pub fn is_key(&self) -> bool { self.win.isKeyWindow() }
    pub fn make_key(&self) { self.win.makeKeyWindow(); }
    pub fn visible(&self) -> bool { self.win.isVisible() }
    /// Legt ein Bild farbgenau hinter die Oberfläche (eingefrorener Bildschirm).
    pub fn backdrop(&self, img: Option<&crate::capture::CgImg>) { unsafe {
        let _: () = msg_send![class!(CATransaction), begin]; let _: () = msg_send![class!(CATransaction), setDisableActions: true];
        if let Some(o) = self.back.borrow_mut().take() { let _: () = msg_send![&*o, removeFromSuperlayer]; }
        if let Some(i) = img { let l: Obj = msg_send![class!(CALayer), layer]; let _: () = msg_send![&*l, setFrame: self.view.bounds()]; set_ref(&l, sel!(setContents:), i.0); let root: Obj = msg_send![&*self.view, layer]; let _: () = msg_send![&*root, insertSublayer: &*l, atIndex: 0u32]; *self.back.borrow_mut() = Some(l); }
        let _: () = msg_send![class!(CATransaction), commit];
    } }
    /// Das eingefrorene Bild liegt hier als eigene Ebene unter der Oberfläche.
    pub fn paint_backdrop(&self, _: &mut App, _: &mut Ui, _: Rect) {}
    /// Zusätzliche Ebene über der Oberfläche (Videobild im Editor).
    pub fn overlay_layer(&self, l: &AnyObject, r: Rect) { unsafe { let _: () = msg_send![class!(CATransaction), begin]; let _: () = msg_send![class!(CATransaction), setDisableActions: true]; let sup: Option<Obj> = msg_send![l, superlayer]; if sup.is_none() { let root: Obj = msg_send![&*self.view, layer]; let _: () = msg_send![&*root, addSublayer: l]; } let _: () = msg_send![l, setFrame: nsrect(r)]; let _: () = msg_send![class!(CATransaction), commit]; } }
    /// Startet eine Ziehsitzung mit den selbst gezeichneten Bildern (BGRA, vormultipliziert). Ohne Ziel fliegen sie an ihren Platz zurück.
    pub fn start_drag(&self, l: &[DragItem]) -> bool {
        let v = &self.view; let e = v.ivars().last_ev.borrow().clone(); let e = e.or_else(|| self.fake_event()); let Some(e) = e else { return false }; if v.ivars().dragging.replace(true) { return false; } let mut its = vec![];
        for d in l { let Some(img) = image_of(d.px.0, d.px.1, &d.px.2, NSSize::new(d.r.w.into(), d.r.h.into())) else { continue }; unsafe { let it: Obj = msg_send![alloc(class!(NSDraggingItem)), initWithPasteboardWriter: &*url(&d.file)]; let _: () = msg_send![&*it, setDraggingFrame: nsrect(d.r), contents: &*img]; its.push(it); } }
        if its.is_empty() { v.ivars().dragging.set(false); return false; } DRAG_T.set(now()); v.ivars().lifted.set(false); let s: Option<Obj> = unsafe { msg_send![&**v, beginDraggingSessionWithItems: &*nsarr(&its), event: &*e, source: &**v] };
        match s { Some(s) => { unsafe { let _: () = msg_send![&*s, setAnimatesToStartingPositionsOnCancelOrFail: true]; if its.len() > 1 { let _: () = msg_send![&*s, setDraggingFormation: 2isize]; } } true } None => { v.ivars().dragging.set(false); false } }
    }
    /// Nur für Selbsttests: Mausereignis, wie es AppKit beim Ziehen liefert.
    fn fake_event(&self) -> Option<Retained<NSEvent>> { if !back() { return None; } let p = self.win.mouseLocationOutsideOfEventStream(); unsafe { msg_send![class!(NSEvent), mouseEventWithType: 6usize, location: p, modifierFlags: 0usize, timestamp: now(), windowNumber: self.win.windowNumber(), context: std::ptr::null::<AnyObject>(), eventNumber: 0isize, clickCount: 1isize, pressure: 1.0f32] } }
    /// Nur für Selbsttests: Ziehen (6) oder Loslassen (2) der Maus, zugestellt nur an Knips selbst.
    #[cfg(any(debug_assertions, feature = "probe"))] pub fn fake_mouse(&self, types: &[usize]) { let p = self.win.mouseLocationOutsideOfEventStream(); for ty in types.iter().copied() { unsafe { let e: Option<Obj> = msg_send![class!(NSEvent), mouseEventWithType: ty, location: p, modifierFlags: 0usize, timestamp: now(), windowNumber: self.win.windowNumber(), context: std::ptr::null::<AnyObject>(), eventNumber: 0isize, clickCount: 1isize, pressure: 0.0f32]; if let Some(e) = e { let a: Obj = msg_send![class!(NSApplication), sharedApplication]; let _: () = msg_send![&*a, postEvent: &*e, atStart: false]; } } } }
    /// Nur für Selbsttests: Was kostet das aktuelle Bild die Grafikkarte?
    #[cfg(any(debug_assertions, feature = "probe"))] pub fn gpu_ms(&self, a: &mut App) -> (f64, f64) { let mut u = self.ui.borrow_mut(); let Some(ui) = u.as_mut() else { return (0.0, 0.0) }; std::mem::swap(&mut ui.f, &mut a.fonts); let sc = self.win.backingScaleFactor() as f32; let r = a.gpu.gpu_ms(&ui.d, &mut ui.f, (ui.size.x, ui.size.y), sc, 40); std::mem::swap(&mut ui.f, &mut a.fonts); r }
    pub fn lifted(&self) -> bool { self.view.ivars().lifted.get() }
    pub fn dragging(&self) -> bool { self.view.ivars().dragging.get() }
    #[cfg(any(debug_assertions, feature = "probe"))] pub fn push(&self, e: Ev) { self.view.ev(e); }
    #[cfg(any(debug_assertions, feature = "probe"))] pub fn stats(&self) -> Vec<(f32, f32)> { self.stats.take() }
    #[cfg(any(debug_assertions, feature = "probe"))] pub fn seen(&self) -> Vec<(String, P2)> { self.ui.borrow().as_ref().map_or(vec![], |u| u.seen.clone()) }
    /// Nur für Selbsttests: Fensterinhalt ohne Bildschirm rendern.
    #[cfg(any(debug_assertions, feature = "probe"))] pub fn snapshot(&self, a: &mut App, png: &Path) { let mut u = self.ui.borrow_mut(); let Some(ui) = u.as_mut() else { return }; std::mem::swap(&mut ui.f, &mut a.fonts); let sc = self.win.backingScaleFactor() as f32; ui.f.scale = sc; let bg = if self.kind.panel() { [0.25, 0.3, 0.35, 1.0] } else { ui.th.bg.arr() }; let (w, h, px) = a.gpu.offscreen(&ui.d, &mut ui.f, (ui.size.x, ui.size.y), sc, bg); std::mem::swap(&mut ui.f, &mut a.fonts); crate::ffi::write_png(png, w, h, &px); }
}
/// Bild aus BGRA-Punkten mit vormultipliziertem Alpha.
fn image_of(w: usize, h: usize, px: &[u8], pt: NSSize) -> Option<Obj> { unsafe {
    let r: Option<Obj> = msg_send![alloc(class!(NSBitmapImageRep)), initWithBitmapDataPlanes: std::ptr::null_mut::<*mut u8>(), pixelsWide: w as isize, pixelsHigh: h as isize, bitsPerSample: 8isize, samplesPerPixel: 4isize, hasAlpha: true, isPlanar: false, colorSpaceName: &*ns("NSDeviceRGBColorSpace"), bytesPerRow: (w * 4) as isize, bitsPerPixel: 32isize];
    let r = r?; let d: *mut u8 = msg_send![&*r, bitmapData]; if d.is_null() { return None; } let o = std::slice::from_raw_parts_mut(d, w * h * 4); for (o, p) in o.chunks_exact_mut(4).zip(px.chunks_exact(4)) { o.copy_from_slice(&[p[2], p[1], p[0], p[3]]); }
    let cs: Obj = msg_send![class!(NSColorSpace), sRGBColorSpace]; let r: Obj = msg_send![&*r, bitmapImageRepByRetaggingWithColorSpace: &*cs]; let _: () = msg_send![&*r, setSize: pt]; let i: Obj = msg_send![alloc(class!(NSImage)), initWithSize: pt]; let _: () = msg_send![&*i, addRepresentation: &*r]; Some(i)
} }
/// Öffnet ein Fenster (unsichtbar bis `show`). `r` in globalen Punkten.
pub fn open(a: &App, kind: Kind, r: Rect) -> Rc<W> {
    let mt = mtm(); let id = NEXT.replace(NEXT.get() + 1); let fr = cocoa(r); let layer = CAMetalLayer::new(); layer.setDevice(Some(&a.gpu.dev)); layer.setPixelFormat(objc2_metal::MTLPixelFormat::BGRA8Unorm); layer.setMaximumDrawableCount(if matches!(kind, Kind::Overlay(_)) { 2 } else { 3 }); /* Auswahl: ein Bild weniger Rückstand zum Zeiger (gemessen 35 → 26 ms) */ layer.setFramebufferOnly(true); layer.setOpaque(!kind.panel());
    unsafe { let cs = Cf(CGColorSpaceCreateWithName(kCGColorSpaceSRGB)); set_ref(&*(&*layer as *const CAMetalLayer as *const AnyObject), sel!(setColorspace:), cs.0); }
    let view: Retained<KView> = unsafe { let v = KView::alloc(mt).set_ivars(IV { id, marked: Cell::new(false), q: RefCell::new(vec![]), last_ev: RefCell::new(None), dragging: Cell::new(false), lifted: Cell::new(false) }); msg_send![super(v), initWithFrame: nsrect(rect(0.0, 0.0, r.w, r.h))] };
    // Wurzelebene ist eine schlichte Ebene; Metal liegt darüber, ein eingefrorenes Bild darunter.
    unsafe { let root = CALayer::new(); let _: () = msg_send![&*root, setGeometryFlipped: true]; let _: () = msg_send![&*view, setLayer: &*root]; } view.setWantsLayer(true); unsafe { let _: () = msg_send![&*view, setLayerContentsRedrawPolicy: 0isize]; let root: Obj = msg_send![&*view, layer]; let _: () = msg_send![&*root, addSublayer: &*layer]; }
    let win: Retained<NSWindow> = if kind.panel() {
        let p: Retained<KPanel> = unsafe { msg_send![KPanel::alloc(mt), initWithContentRect: fr, styleMask: 1usize << 7, backing: 2usize, defer: false] };
        unsafe { let _: () = msg_send![&*p, setFloatingPanel: true]; let _: () = msg_send![&*p, setHidesOnDeactivate: false]; let _: () = msg_send![&*p, setBecomesKeyOnlyIfNeeded: false]; let _: () = msg_send![&*p, setOpaque: false]; let c: Obj = msg_send![class!(NSColor), clearColor]; let _: () = msg_send![&*p, setBackgroundColor: &*c]; let _: () = msg_send![&*p, setHasShadow: false];
            let lv: isize = match kind { Kind::Overlay(_) => 1000, Kind::Frame => 24, Kind::Tray => 101, Kind::Hud => 27, _ => 26 }; let lv = if back() { -1 } else { lv }; let _: () = msg_send![&*p, setLevel: lv]; let _: () = msg_send![&*p, setCollectionBehavior: 1usize | 16 | 64 | 256]; let _: () = msg_send![&*p, setAnimationBehavior: 2isize]; let _: () = msg_send![&*p, setIgnoresMouseEvents: kind.through() || kind == Kind::Frame || back()]; let _: () = msg_send![&*p, setAcceptsMouseMovedEvents: true]; }
        Retained::into_super(Retained::into_super(p))
    } else {
        let mask = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable | NSWindowStyleMask::Resizable | NSWindowStyleMask::FullSizeContentView; let w = unsafe { NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(mt), fr, mask, NSBackingStoreType::Buffered, false) };
        unsafe { let _: () = msg_send![&*w, setTitlebarAppearsTransparent: true]; let _: () = msg_send![&*w, setTitleVisibility: 1isize]; let tb: Obj = msg_send![alloc(class!(NSToolbar)), initWithIdentifier: &*ns("knips")]; let _: () = msg_send![&*w, setToolbar: &*tb]; let _: () = msg_send![&*w, setToolbarStyle: 3isize]; let _: () = msg_send![&*w, setTitlebarSeparatorStyle: 1isize]; let _: () = msg_send![&*w, setTabbingMode: 2isize]; }
        w.setTitle(&ns(if kind == Kind::Main { "Knips" } else { "Knips – Bearbeiten" })); w.setMinSize(NSSize { width: 860.0, height: 560.0 }); w.center(); w.setFrameAutosaveName(&ns(if kind == Kind::Main { "knips-haupt" } else { "knips-editor" })); DELE.with_borrow(|d| if let Some(d) = d { w.setDelegate(Some(ProtocolObject::from_ref(&**d))); }); w
    };
    if back() { unsafe { let _: () = msg_send![&*win, setLevel: -1isize]; } }
    unsafe { win.setReleasedWhenClosed(false); } win.setContentView(Some(&view));
    let link: Obj = unsafe { let l: Obj = msg_send![&*view, displayLinkWithTarget: &*view, selector: sel!(tick:)]; let rl: Obj = msg_send![class!(NSRunLoop), mainRunLoop]; let _: () = msg_send![&*l, addToRunLoop: &*rl, forMode: objc2_foundation::NSRunLoopCommonModes]; #[repr(C)] struct Fr(f32, f32, f32); let m = screens().iter().map(|s| s.hz).fold(60.0, f32::max); let f: unsafe extern "C" fn(*const AnyObject, Sel, Fr) = std::mem::transmute(objc2::ffi::objc_msgSend as unsafe extern "C-unwind" fn()); f(&*l, sel!(setPreferredFrameRateRange:), Fr(m.min(80.0), m, m)); l };
    let w = Rc::new(W { id, kind, win, view, layer, link: RefCell::new(Some(link)), ui: RefCell::new(Some(Box::new(Ui::new()))), surf: RefCell::new(Surface::new(&a.gpu)), last: Cell::new(0.0), text: Cell::new(false), ime: Cell::new(Rect::default()), cur: Cell::new(Cursor::Arrow), back: RefCell::new(None), stats: RefCell::new(vec![]) });
    WINS.with_borrow_mut(|v| v.push(w.clone())); w
}
pub fn close(k: Kind) { if let Some(w) = find(k) { close_id(w.id); } }
pub fn close_id(id: u64) { let w = WINS.with_borrow_mut(|v| v.iter().position(|w| w.id == id).map(|i| v.remove(i))); if let Some(w) = w { if let Some(l) = w.link.borrow_mut().take() { unsafe { let _: () = msg_send![&*l, invalidate]; } } w.win.orderOut(None); w.win.setContentView(None); w.win.close(); if !w.kind.panel() { dock_sync(false); } } }
fn frame(id: u64, sync: bool) {
    let Some(w) = get(id) else { return }; if !sync && !w.surf.borrow().ready() { return; } // Grafikkarte noch beschäftigt: lieber auslassen als blockieren
    // Verdeckte Fenster zeichnen nicht: macOS gibt dafür keine Bildpuffer frei, und das Warten darauf hielte alle anderen Fenster auf.
    let hidden = !sync && (!w.kind.panel() || back()) && { let o: usize = unsafe { msg_send![&*w.win, occlusionState] }; o & 2 == 0 };
    if hidden && !back() && w.view.ivars().q.borrow().is_empty() { w.last.set(0.0); if let Some(l) = &*w.link.borrow() { unsafe { let _: () = msg_send![&**l, setPaused: true]; } } return; }
    with_app(|a| {
        let t0 = now(); let b = w.view.bounds(); let sc = w.win.backingScaleFactor(); let (bw, bh) = (b.size.width, b.size.height); if bw < 1.0 || bh < 1.0 { return; }
        let ds = w.layer.drawableSize(); let want = (bw * sc, bh * sc); if ds.width != want.0 || ds.height != want.1 { unsafe { let _: () = msg_send![class!(CATransaction), begin]; let _: () = msg_send![class!(CATransaction), setDisableActions: true]; } w.layer.setFrame(b); w.layer.setContentsScale(sc); w.layer.setDrawableSize(S { width: want.0, height: want.1 }); unsafe { let _: () = msg_send![class!(CATransaction), commit]; } }
        run_queue(a); let Some(mut ui) = w.ui.borrow_mut().take() else { return }; let last = w.last.replace(t0); let gap = if last > 0.0 { t0 - last } else { 0.0 };
        std::mem::swap(&mut ui.f, &mut a.fonts); ui.queue.append(&mut w.view.ivars().q.borrow_mut());
        // Auswahl: Position erst jetzt abfragen statt auf Mausereignisse zu warten; die kommen stoßweise, und das Fadenkreuz stockte. Klicks behalten ihren eigenen Punkt.
        if matches!(w.kind, Kind::Overlay(_)) && !back() && ui.queue.iter().all(|e| matches!(e, Ev::Move(_))) { let (m, r) = (mouse(), w.rect()); let p = p2(m.x - r.x, m.y - r.y); if r.has(m) && (p.x != ui.mouse.x || p.y != ui.mouse.y) { ui.queue.clear(); ui.queue.push(Ev::Move(p)); } }
        ui.f.scale = sc as f32; ui.size = p2(bw as f32, bh as f32);
        #[cfg(any(debug_assertions, feature = "probe"))] crate::gfx::metal::AT.store(if matches!(w.kind, Kind::Overlay(_)) { ui.next_x().to_bits() } else { 0 }, std::sync::atomic::Ordering::Relaxed);
        a.frame(&w, &mut ui, t0); let cpu = now() - t0;
        w.layer.setPresentsWithTransaction(sync); let bg = if w.kind.panel() { [0.0; 4] } else { ui.th.bg.arr() }; let Ui { d, f, size, .. } = &mut *ui; if !hidden { a.gpu.present(&mut w.surf.borrow_mut(), &w.layer, d, f, (size.x, size.y), sc as f32, bg, sync); }
        w.text.set(ui.wants_text()); w.ime.set(ui.ime_rect); if ui.inside && (ui.cursor != w.cur.get() || ui.frame % 30 == 0) { w.cur.set(ui.cursor); set_cursor(ui.cursor); }
        let more = ui.anim || ui.f.late || !ui.queue.is_empty() || ui.focus != 0 && w.win.isKeyWindow(); std::mem::swap(&mut ui.f, &mut a.fonts);
        if a.stats { let mut s = w.stats.borrow_mut(); if s.len() < 100_000 { s.push(((cpu * 1e3) as f32, (gap * 1e3) as f32)); } }
        *w.ui.borrow_mut() = Some(ui); if !more && !sync { w.last.set(0.0); if let Some(l) = &*w.link.borrow() { unsafe { let _: () = msg_send![&**l, setPaused: true]; } } }
    }); if w.kind.through() { passing(&w); }
}
/// Durchsichtige Stellen der Leisten lassen Klicks zum Programm darunter durch. Beim Ziehen ist das ganze Fenster durchlässig, sonst ließe sich darunter nichts ablegen.
fn passing(w: &W) { if back() { return; } let m = mouse(); let r = w.rect(); let over = !w.dragging() && (w.pressed() || w.hits(p2(m.x - r.x, m.y - r.y))); if w.win.ignoresMouseEvents() == over { w.win.setIgnoresMouseEvents(!over); if !over { w.view.ev(Ev::Leave); } else { w.view.ev(Ev::Move(p2(m.x - r.x, m.y - r.y))); } } }
#[link(name = "CoreGraphics", kind = "framework")] unsafe extern "C" { fn CGSMainConnectionID() -> i32; fn CGSSetConnectionProperty(c: i32, t: i32, k: Ref, v: Ref) -> i32; }
fn set_cursor(c: Cursor) { unsafe { let k: Obj = match c { Cursor::Arrow => msg_send![class!(NSCursor), arrowCursor], Cursor::Hand => msg_send![class!(NSCursor), pointingHandCursor], Cursor::Text => msg_send![class!(NSCursor), IBeamCursor], Cursor::ResizeH => msg_send![class!(NSCursor), resizeLeftRightCursor], Cursor::ResizeV => msg_send![class!(NSCursor), resizeUpDownCursor], Cursor::Grab => msg_send![class!(NSCursor), closedHandCursor], Cursor::Cross | Cursor::Resize2 => msg_send![class!(NSCursor), crosshairCursor] }; let _: () = msg_send![&*k, set]; } }

// ---- Menüleiste, Menüs, Programmstart ------------------------------------------------------------------------
/// Symbol und Text in der Menüleiste. `mode`: 0 = bereit, 1 = nimmt auf, 2 = pausiert.
pub fn status(text: &str, mode: u8) { STATUS.with_borrow_mut(|st| unsafe {
    if st.is_none() { let bar: Obj = msg_send![class!(NSStatusBar), systemStatusBar]; let i: Obj = msg_send![&*bar, statusItemWithLength: -1.0f64]; let b: Obj = msg_send![&*i, button]; let _: () = msg_send![&*b, setAction: sel!(statusClicked:)]; DELE.with_borrow(|d| if let Some(d) = d { let _: () = msg_send![&*b, setTarget: &**d]; }); let _: isize = msg_send![&*b, sendActionOn: (1u64 << 2) | (1 << 4)]; let _: () = msg_send![&*b, setToolTip: &*ns("Klick: Knips öffnen\nRechtsklick: Schnellmenü")]; let f: Obj = msg_send![class!(NSFont), monospacedDigitSystemFontOfSize: 12.0f64, weight: 0.3f64]; let _: () = msg_send![&*b, setFont: &*f]; let _: () = msg_send![&*b, setImagePosition: 2isize]; *st = Some((i, b, "?".into(), 9)); }
    let (_, b, old, om) = st.as_mut().unwrap(); if old != text { *old = text.into(); let _: () = msg_send![&**b, setTitle: &*ns(&if text.is_empty() { String::new() } else { format!(" {text}") })]; }
    if *om != mode { *om = mode; let i: Option<Obj> = msg_send![class!(NSImage), imageWithSystemSymbolName: &*ns(["camera.aperture", "stop.circle.fill", "pause.circle.fill"][mode as usize]), accessibilityDescription: &*ns("Knips")]; if let Some(i) = i { let _: () = msg_send![&*i, setTemplate: true]; let _: () = msg_send![&**b, setImage: &*i]; } let c: Option<Obj> = if mode == 1 { Some(msg_send![class!(NSColor), systemRedColor]) } else { None }; let _: () = msg_send![&**b, setContentTintColor: c.as_deref()]; }
}); }
/// Nur für Selbsttests: derselbe Weg wie ein echter Klick auf das Symbol.
#[cfg(any(debug_assertions, feature = "probe"))] pub fn status_press() { let b = STATUS.with_borrow(|s| s.as_ref().map(|s| s.1.clone())); if let Some(b) = b { unsafe { let _: () = msg_send![&*b, performClick: std::ptr::null::<AnyObject>()]; } } }
pub fn status_rect() -> Option<Rect> { STATUS.with_borrow(|s| s.as_ref().and_then(|s| unsafe { let w: Option<Obj> = msg_send![&*s.1, window]; let f: R = msg_send![&*w?, frame]; let top = screens().first()?.r.h; Some(rect(f.origin.x as f32, top - f.origin.y as f32 - f.size.height as f32, f.size.width as f32, f.size.height as f32)) })) }
define_class!(
    #[unsafe(super(objc2::runtime::NSObject))] #[thread_kind = MainThreadOnly]
    struct Dele;
    unsafe impl NSObjectProtocol for Dele {}
    impl Dele {
        #[unsafe(method(second:))] fn second(&self, _l: &AnyObject) { with_app(App::tick); }
        #[unsafe(method(statusClicked:))] fn status(&self, _s: Option<&AnyObject>) { let right = unsafe { let a: Obj = msg_send![class!(NSApplication), sharedApplication]; let e: Option<Retained<NSEvent>> = msg_send![&*a, currentEvent]; e.is_some_and(|e| { let f: usize = msg_send![&*e, modifierFlags]; matches!(e.r#type().0, 3 | 4) || f & (1 << 18) != 0 }) }; later(move |a| a.status_clicked(right)); }
        #[unsafe(method(menuCmd:))] fn menu(&self, s: &AnyObject) { let t: isize = unsafe { msg_send![s, tag] }; menu_cmd(t as u32); }
        #[unsafe(method(coverChanged:))] fn cc(&self, _n: &AnyObject) { request_all(); }
        #[unsafe(method(screensChanged:))] fn sc(&self, _n: &AnyObject) { later(App::screens_changed); }
    }
    unsafe impl NSApplicationDelegate for Dele {
        #[unsafe(method(applicationShouldTerminate:))] fn ast(&self, _a: &NSApplication) -> NSApplicationTerminateReply { match with_app(App::begin_quit) { Some(true) => NSApplicationTerminateReply::TerminateNow, Some(false) => NSApplicationTerminateReply::TerminateLater, None => { quit(); NSApplicationTerminateReply::TerminateCancel } } }
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))] fn asr(&self, _a: &NSApplication, _v: bool) -> bool { later(|a| a.open_main(None)); true }
        #[unsafe(method(applicationSupportsSecureRestorableState:))] fn ssr(&self, _a: &NSApplication) -> bool { true }
        #[unsafe(method(applicationWillTerminate:))] fn awt(&self, _n: &objc2_foundation::NSNotification) { with_app(App::last_words); }
    }
    unsafe impl NSWindowDelegate for Dele {
        #[unsafe(method(windowShouldClose:))] fn wsc(&self, w: &NSWindow) -> bool { let n = w.windowNumber(); later(move |a| if let Some(k) = all().iter().find(|x| x.win.windowNumber() == n) { a.close_window(k.kind); }); false }
    }
);
thread_local! { static DELE: RefCell<Option<Retained<Dele>>> = const { RefCell::new(None) }; }
pub const M_SETTINGS: u32 = 1; pub const M_UNDO: u32 = 2; pub const M_REDO: u32 = 3; pub const M_CUT: u32 = 4; pub const M_COPY: u32 = 5; pub const M_PASTE: u32 = 6; pub const M_ALL: u32 = 7; pub const M_CLOSE: u32 = 8; pub const M_DELETE: u32 = 9; pub const M_SAVE: u32 = 10; pub const M_ACT: u32 = 100;
fn menu_cmd(t: u32) {
    let Some(w) = all().into_iter().find(|w| w.win.isKeyWindow()) else { if t >= M_ACT || t == M_SETTINGS { later(move |a| a.menu_cmd(t)); } return };
    if w.text.get() { let c = match t { M_COPY => "copy:", M_CUT => "cut:", M_PASTE => "paste:", M_UNDO => "undo:", M_ALL => "selectAll:", M_DELETE => "deleteToBeginningOfLine:", _ => "" }; if !c.is_empty() { w.view.ev(Ev::Cmd(c.into())); return; } }
    if t >= M_ACT || matches!(t, M_SETTINGS | M_CLOSE) { later(move |a| a.menu_cmd(t)); } else { w.view.ev(Ev::Menu(t)); }
}
fn item(menu: &AnyObject, title: &str, tag: u32, key: &str, m: usize) { unsafe { if title == "-" { let s: Obj = msg_send![class!(NSMenuItem), separatorItem]; let _: () = msg_send![menu, addItem: &*s]; return; } let it: Obj = msg_send![alloc(class!(NSMenuItem)), initWithTitle: &*ns(title), action: sel!(menuCmd:), keyEquivalent: &*ns(key)]; let _: () = msg_send![&*it, setKeyEquivalentModifierMask: m]; let _: () = msg_send![&*it, setTag: tag as isize]; DELE.with_borrow(|d| if let Some(d) = d { let _: () = msg_send![&*it, setTarget: &**d]; }); let _: () = msg_send![menu, addItem: &*it]; } }
fn std_item(menu: &AnyObject, title: &str, a: Sel, key: &str, m: usize) { unsafe { let it: Obj = msg_send![alloc(class!(NSMenuItem)), initWithTitle: &*ns(title), action: a, keyEquivalent: &*ns(key)]; let _: () = msg_send![&*it, setKeyEquivalentModifierMask: m]; let _: () = msg_send![menu, addItem: &*it]; } }
fn menus(app: &NSApplication) { unsafe {
    let bar: Obj = msg_send![class!(NSMenu), new]; let sub = |t: &str| -> Obj { let m: Obj = msg_send![alloc(class!(NSMenu)), initWithTitle: &*ns(t)]; let it: Obj = msg_send![class!(NSMenuItem), new]; let _: () = msg_send![&*it, setSubmenu: &*m]; let _: () = msg_send![&*bar, addItem: &*it]; m }; let (c, s, a) = (1usize << 20, 1usize << 17, 1usize << 19);
    let m = sub("Knips"); std_item(&m, "Über Knips", sel!(orderFrontStandardAboutPanel:), "", 0); item(&m, "-", 0, "", 0); item(&m, "Einstellungen …", M_SETTINGS, ",", c); item(&m, "-", 0, "", 0); std_item(&m, "Knips ausblenden", sel!(hide:), "h", c); std_item(&m, "Andere ausblenden", sel!(hideOtherApplications:), "h", c | a); item(&m, "-", 0, "", 0); std_item(&m, "Knips beenden", sel!(terminate:), "q", c);
    let m = sub("Aufnahme"); for (i, x) in crate::model::Action::ALL.iter().enumerate() { item(&m, x.label(), M_ACT + i as u32, "", 0); } item(&m, "-", 0, "", 0); item(&m, "Sichern", M_SAVE, "s", c);
    let m = sub("Bearbeiten"); item(&m, "Widerrufen", M_UNDO, "z", c); item(&m, "Wiederholen", M_REDO, "z", c | s); item(&m, "-", 0, "", 0); item(&m, "Ausschneiden", M_CUT, "x", c); item(&m, "Kopieren", M_COPY, "c", c); item(&m, "Einsetzen", M_PASTE, "v", c); item(&m, "Alles auswählen", M_ALL, "a", c); item(&m, "-", 0, "", 0); item(&m, "In den Papierkorb", M_DELETE, "\u{8}", c);
    let m = sub("Fenster"); std_item(&m, "Im Dock ablegen", sel!(performMiniaturize:), "m", c); item(&m, "Schließen", M_CLOSE, "w", c); let _: () = msg_send![app, setWindowsMenu: &*m]; let _: () = msg_send![app, setMainMenu: &*bar];
} }
pub fn run(state: Box<App>, start: impl FnOnce(&mut App) + 'static) {
    let mt = mtm(); let app = NSApplication::sharedApplication(mt); app.setActivationPolicy(NSApplicationActivationPolicy::Accessory); dock_icon(state.set.general.dock_always);
    let d: Retained<Dele> = unsafe { msg_send![Dele::alloc(mt), init] }; app.setDelegate(Some(ProtocolObject::from_ref(&*d))); DELE.set(Some(d.clone())); menus(&app); APP.set(Some(state));
    unsafe {
        let k = cfstr("SetsCursorInBackground"); let c = CGSMainConnectionID(); CGSSetConnectionProperty(c, c, k.0, kCFBooleanTrue);
        let rl: Obj = msg_send![class!(NSRunLoop), mainRunLoop]; let t: Obj = msg_send![class!(NSTimer), timerWithTimeInterval: 0.25f64, target: &*d, selector: sel!(second:), userInfo: std::ptr::null::<AnyObject>(), repeats: true]; let _: () = msg_send![&*t, setTolerance: 0.05f64]; let _: () = msg_send![&*rl, addTimer: &*t, forMode: objc2_foundation::NSRunLoopCommonModes];
        let nc: Obj = msg_send![class!(NSNotificationCenter), defaultCenter]; let _: () = msg_send![&*nc, addObserver: &*d, selector: sel!(screensChanged:), name: &*ns("NSApplicationDidChangeScreenParametersNotification"), object: std::ptr::null::<AnyObject>()]; let _: () = msg_send![&*nc, addObserver: &*d, selector: sel!(coverChanged:), name: &*ns("NSWindowDidChangeOcclusionStateNotification"), object: std::ptr::null::<AnyObject>()];
        let hover = || for w in all() { if w.kind.through() && w.visible() { passing(&w); } }; let g = block2::RcBlock::new(move |e: *mut AnyObject| { hover(); let t = (&*(e as *const NSEvent)).r#type().0; if (t == 1 || t == 3) && find(Kind::Tray).is_some() { later(App::close_tray); } }); let m: Option<Obj> = msg_send![class!(NSEvent), addGlobalMonitorForEventsMatchingMask: 1u64 << 1 | 1 << 3 | 1 << 5 | 1 << 6, handler: &*g]; std::mem::forget(m);
        let l = block2::RcBlock::new(move |e: *mut AnyObject| -> *mut AnyObject { hover(); e }); let m: Option<Obj> = msg_send![class!(NSEvent), addLocalMonitorForEventsMatchingMask: 1u64 << 5, handler: &*l]; std::mem::forget(m);
    }
    later(start); app.run();
}
#[cfg(any(debug_assertions, feature = "probe"))] pub fn report(s: &[(f32, f32)]) -> String { let mut c: Vec<f32> = s.iter().map(|x| x.0).collect(); c.sort_by(f32::total_cmp); let mut g: Vec<f32> = s.iter().map(|x| x.1).filter(|x| *x > 0.0).collect(); g.sort_by(f32::total_cmp); let q = |v: &[f32], p: f32| if v.is_empty() { 0.0 } else { v[((v.len() - 1) as f32 * p) as usize] }; format!("Bilder {} · CPU ms p50 {:.2} p99 {:.2} max {:.2} · Abstand ms p50 {:.2} p99 {:.2} max {:.2}", s.len(), q(&c, 0.5), q(&c, 0.99), q(&c, 1.0), q(&g, 0.5), q(&g, 0.99), q(&g, 1.0)) }
