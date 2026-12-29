//! Fenster, Bildtakt und Eingabe über winit. Jedes Fenster hat eigenen Takt und eigenen UI-Zustand, wie im Mac-Gegenstück.
use super::*;
use crate::{gfx::{draw::Tex, metal::{rgba_tex, Surface}, Draw}, ui::{kc, Cursor, Ev, Key, Mods, Phase, Ui}};
use std::{cell::Cell, rc::Rc, sync::{atomic::AtomicBool, Arc, OnceLock}, time::{Duration, Instant}};
use winit::{application::ApplicationHandler, dpi::{PhysicalPosition, PhysicalSize}, event::{ElementState, Ime, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent}, event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy, OwnedDisplayHandle}, keyboard::{KeyCode, KeyLocation, ModifiersState, PhysicalKey}, window::{CursorIcon, Icon, Window, WindowAttributes, WindowId, WindowLevel}};

#[derive(Clone, Copy, PartialEq, Debug)] pub enum Kind { Main, Editor, /// Auswahl über dem ganzen Bildschirm
    Overlay(u32), /// Vorschaukarten in der Ecke
    Thumb, /// Aufnahmeleiste
    Hud, /// Rahmen um den aufgenommenen Bereich, für Klicks durchlässig
    Frame, /// Schnellmenü am Symbol im Infobereich
    Tray }
impl Kind { pub fn panel(self) -> bool { !matches!(self, Kind::Main | Kind::Editor) } fn through(self) -> bool { matches!(self, Kind::Thumb | Kind::Hud | Kind::Tray) } fn clear(self) -> bool { self.panel() && !matches!(self, Kind::Overlay(_)) } }
/// Wie das Fenster auf den Schirm kommt.
enum Out { None, Gpu(Surface), /// Ohne durchsichtige Grafikfläche: im Speicher zeichnen und Punkte übergeben
    Soft }
pub struct W { pub id: u64, pub kind: Kind, pub win: Arc<Window>, ui: RefCell<Option<Box<Ui>>>, out: RefCell<Out>, q: RefCell<Vec<Ev>>, want: Cell<bool>, next: Cell<f64>, last: Cell<f64>, text: Cell<bool>, ime: Cell<Rect>, cur: Cell<Cursor>, shown: Cell<bool>, key: Cell<bool>, covered: Cell<bool>, at: Cell<P2>, held: Cell<bool>, click: Cell<(f64, P2, u8, u8)>, place: Cell<Rect>, back: RefCell<Option<Arc<crate::capture::CgImg>>>, fresh: Cell<bool>, pass: Cell<Option<bool>>, shape: RefCell<Vec<[i32; 4]>>, dragging: Cell<bool>, lifted: Cell<bool>, veiled: Cell<bool>, stats: RefCell<Vec<(f32, f32)>> }
thread_local! {
    static APP: RefCell<Option<Box<App>>> = const { RefCell::new(None) };
    static WINS: RefCell<Vec<Rc<W>>> = const { RefCell::new(vec![]) };
    static NEXT: Cell<u64> = const { Cell::new(1) };
    static EL: RefCell<Option<EventLoop<()>>> = const { RefCell::new(None) };
    /// Gilt nur, solange winit uns gerade aufruft; nur dann lassen sich Fenster anlegen.
    static HERE: Cell<*const ActiveEventLoop> = const { Cell::new(std::ptr::null()) };
    static THEME: Cell<Option<bool>> = const { Cell::new(None) };
    static MODS: Cell<Mods> = const { Cell::new(Mods { cmd: false, shift: false, alt: false, ctrl: false }) };
    static LAST: Cell<(i32, i32)> = const { Cell::new((0, 0)) };
}
static PROXY: OnceLock<Mutex<EventLoopProxy<()>>> = OnceLock::new();
static PENDING: AtomicBool = AtomicBool::new(false);
static LEAVE: AtomicBool = AtomicBool::new(false);
/// Ist die Leertaste gerade unten?
pub static SPACE: AtomicBool = AtomicBool::new(false);
pub fn wake() { if !PENDING.swap(true, Ordering::AcqRel) { if let Some(p) = PROXY.get() { let _ = p.lock().unwrap().send_event(()); } } }
/// Verbindung zum Anzeigesystem; legt beim ersten Aufruf die Ereignisschleife an.
pub fn display() -> Option<OwnedDisplayHandle> { EL.with_borrow_mut(|e| {
    if e.is_none() { let mut b = EventLoop::<()>::with_user_event(); sys::loop_setup(&mut b); match b.build() { Ok(l) => { let _ = PROXY.set(Mutex::new(l.create_proxy())); *e = Some(l); } Err(x) => { super::alarm(&format!("Knips findet keinen Bildschirm: {x}")); std::process::exit(1) } } }
    e.as_ref().map(EventLoop::owned_display_handle)
}) }
pub fn leave() { LEAVE.store(true, Ordering::Release); wake(); }
pub fn get(id: u64) -> Option<Rc<W>> { WINS.with_borrow(|w| w.iter().find(|w| w.id == id).cloned()) }
pub fn find(k: Kind) -> Option<Rc<W>> { WINS.with_borrow(|w| w.iter().find(|w| w.kind == k).cloned()) }
pub fn all() -> Vec<Rc<W>> { WINS.with_borrow(Clone::clone) }
pub fn keep_ids() -> Vec<u32> { vec![] }
pub fn with_app<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> { APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(|a| f(a)))) }
pub fn request_all() { for w in all() { w.request(); } }
pub fn activate_app() {}
/// Selbsttest: Fenster öffnen sich hinten und stehlen nie den Fokus.
pub fn back() -> bool { cfg!(any(debug_assertions, feature = "probe")) && std::env::var_os("KNIPS_BACK").is_some() }
pub fn last_mouse() -> (i32, i32) { LAST.get() }
pub fn theme(d: Option<bool>) { THEME.set(d); for w in all() { w.dress(); } }
/// Blendet Karten und Leisten aus, solange der Bildschirm gelesen wird. Unter Windows sind sie für Aufnahmen ohnehin unsichtbar.
pub fn veil() -> bool { if sys::HIDDEN_PANELS { return false; } let mut any = false; for w in all() { if w.kind.panel() && w.shown.get() { w.win.set_visible(false); w.veiled.set(true); any = true; } } any }
pub fn unveil() { for w in all() { if w.veiled.replace(false) && w.shown.get() { sys::appear(&w.win, false); w.fresh.set(true); w.request(); } } }

/// Eine Datei auf dem Weg nach draußen: ihr Bild (Breite, Höhe, Bildpunkte) und wo es im Fenster liegt.
pub struct DragItem { pub file: PathBuf, pub px: Rc<(usize, usize, Vec<u8>)>, pub r: Rect }
const BACKDROP: Tex = 0x4000_0000;
impl W {
    pub fn request(&self) { if !self.want.replace(true) { self.last.set(0.0); self.next.set(0.0); } }
    fn ev(&self, e: Ev) { let mut q = self.q.borrow_mut(); if let (Ev::Move(_), Some(Ev::Move(_))) = (&e, q.last()) { q.pop(); } q.push(e); drop(q); self.request(); }
    pub fn hits(&self, p: P2) -> bool { self.ui.try_borrow().ok().and_then(|u| u.as_ref().map(|u| u.hit_test(p))).unwrap_or(false) }
    pub fn scale(&self) -> f32 { (self.win.scale_factor() as f32).max(1.0) }
    /// Lage des Inhalts in Pixeln.
    fn px(&self) -> [i32; 4] { let s = self.win.inner_size(); let p = self.win.inner_position().unwrap_or_default(); [p.x, p.y, s.width as i32, s.height as i32] }
    pub fn rect(&self) -> Rect { if self.kind.panel() { self.place.get() } else { from_px(self.px()) } }
    pub fn set_rect(&self, r: Rect) { if self.place.replace(r) != r { let p = px_of(r); self.win.set_outer_position(PhysicalPosition::new(p[0], p[1])); let _ = self.win.request_inner_size(PhysicalSize::new(p[2].max(1) as u32, p[3].max(1) as u32)); self.request(); } }
    /// Zeigt das Fenster, sobald sein erstes Bild fertig ist; `key` nimmt auch die Tastatur an.
    pub fn show(&self, key: bool) { if self.shown.get() { if key && !back() { self.raise(); } } else { self.fresh.set(true); self.key.set(key); } self.request(); }
    fn raise(&self) { if self.win.is_minimized() == Some(true) { self.win.set_minimized(false); } self.win.focus_window(); sys::focus(&self.win); }
    pub fn is_key(&self) -> bool { self.win.has_focus() }
    pub fn make_key(&self) { self.raise(); }
    pub fn visible(&self) -> bool { self.shown.get() }
    /// Merkt sich das eingefrorene Bild; gezeichnet wird es unter allem anderen.
    pub fn backdrop(&self, img: Option<&Arc<crate::capture::CgImg>>) { *self.back.borrow_mut() = img.cloned(); }
    pub fn paint_backdrop(&self, a: &mut App, ui: &mut Ui, all: Rect) { let k = BACKDROP + self.id as Tex; if let Some(i) = self.back.borrow_mut().take() { let p = &i.0; let m = a.gpu.dev.max_tex(); if p.w <= m && p.h <= m { a.gpu.tex.insert(k, rgba_tex(&a.gpu.dev, p.w, p.h, &p.px)); } } if a.gpu.tex.contains_key(&k) { ui.d.image(k, all, 0.0, [0.0, 0.0, 1.0, 1.0], 1.0); } }
    fn dress(&self) { if !self.kind.panel() { let d = THEME.get(); self.win.set_theme(d.map(|d| if d { winit::window::Theme::Dark } else { winit::window::Theme::Light })); sys::dress(&self.win, d.unwrap_or_else(sys::dark)); } }
    /// Startet eine Ziehsitzung mit den selbst gezeichneten Bildern (BGRA, vormultipliziert). Ohne Ziel fliegen sie an ihren Platz zurück.
    pub fn start_drag(&self, l: &[DragItem]) -> bool {
        if l.is_empty() || self.dragging.replace(true) { return false; } let id = self.id; let o = self.px(); let sc = self.scale();
        let items: Vec<sys::Pull> = l.iter().map(|d| sys::Pull { file: d.file.clone(), w: d.px.0, h: d.px.1, px: d.px.2.clone(), x: o[0] + (d.r.x * sc).round() as i32, y: o[1] + (d.r.y * sc).round() as i32 }).collect(); self.lifted.set(false);
        let done = move |ok: bool| post(move |_| if let Some(w) = get(id) { w.dragging.set(false); w.held.set(false); w.ev(Ev::DragDone(ok)); w.ev(Ev::Leave); w.reshape(); }); let lifted = move || post(move |_| if let Some(w) = get(id) { w.lifted.set(true); w.request(); });
        if back() || dry() { let ok = std::env::var_os("KNIPS_DROP").is_some(); std::thread::spawn(move || { lifted(); std::thread::sleep(Duration::from_millis(300)); done(ok); }); return true; }
        sys::drag(&self.win, items, lifted, done); self.reshape(); true
    }
    pub fn lifted(&self) -> bool { self.lifted.get() }
    pub fn dragging(&self) -> bool { self.dragging.get() }
    /// Durchsichtige Stellen der Leisten lassen Klicks zum Programm darunter durch. Beim Ziehen ist das ganze Fenster durchlässig, sonst ließe sich darunter nichts ablegen.
    fn reshape(&self) {
        if !(self.kind.through() || self.kind == Kind::Frame) || !self.shown.get() { return; }
        if sys::SHAPES { let sc = self.scale(); let v: Vec<[i32; 4]> = if self.dragging.get() || self.kind == Kind::Frame { vec![] } else if self.held.get() { let s = self.win.inner_size(); vec![[0, 0, s.width as i32, s.height as i32]] } else { self.ui.try_borrow().ok().and_then(|u| u.as_ref().map(|u| u.hit_rects())).unwrap_or_default().into_iter().map(|r| [(r.x * sc) as i32, (r.y * sc) as i32, (r.w * sc).ceil() as i32, (r.h * sc).ceil() as i32]).collect() }; let mut s = self.shape.borrow_mut(); if *s != v || self.pass.get().is_none() { self.pass.set(Some(true)); sys::shape(&self.win, &v); *s = v; } return; }
        let over = self.kind != Kind::Frame && !self.dragging.get() && (self.held.get() || { let m = mouse(); let r = self.rect(); self.hits(p2(m.x - r.x, m.y - r.y)) }); if self.pass.replace(Some(!over)) != Some(!over) { let _ = self.win.set_cursor_hittest(over); if !over { self.ev(Ev::Leave); } }
    }
    #[cfg(any(debug_assertions, feature = "probe"))] pub fn push(&self, e: Ev) { self.ev(e); }
    #[cfg(any(debug_assertions, feature = "probe"))] pub fn stats(&self) -> Vec<(f32, f32)> { self.stats.take() }
    #[cfg(any(debug_assertions, feature = "probe"))] pub fn seen(&self) -> Vec<(String, P2)> { self.ui.borrow().as_ref().map_or(vec![], |u| u.seen.clone()) }
    #[cfg(any(debug_assertions, feature = "probe"))] pub fn fake_mouse(&self, _: &[usize]) {}
    /// Nur für Selbsttests: Fensterinhalt ohne Bildschirm rendern.
    #[cfg(any(debug_assertions, feature = "probe"))] pub fn snapshot(&self, a: &mut App, png: &Path) { let mut u = self.ui.borrow_mut(); let Some(ui) = u.as_mut() else { return }; std::mem::swap(&mut ui.f, &mut a.fonts); let sc = self.scale(); ui.f.scale = sc; let bg = if self.kind.panel() { [0.25, 0.3, 0.35, 1.0] } else { ui.th.bg.arr() }; let (w, h, px) = a.gpu.offscreen(&ui.d, &mut ui.f, (ui.size.x, ui.size.y), sc, bg); std::mem::swap(&mut ui.f, &mut a.fonts); crate::ffi::write_png(png, w, h, &px); }
}
fn here<T>(f: impl FnOnce(&ActiveEventLoop) -> T) -> T { let p = HERE.get(); assert!(!p.is_null(), "Fenster nur aus der Ereignisschleife"); f(unsafe { &*p }) }
/// Öffnet ein Fenster (unsichtbar bis zum ersten Bild nach `show`). `r` in globalen Punkten.
pub fn open(a: &App, kind: Kind, r: Rect) -> Rc<W> {
    let id = NEXT.replace(NEXT.get() + 1); let r = if kind.panel() { r } else { kept(kind).unwrap_or_else(|| { let s = a.screen_here().vis; rect(s.cx() - r.w.min(s.w - 40.0) * 0.5, s.cy() - r.h.min(s.h - 60.0) * 0.5, r.w.min(s.w - 40.0), r.h.min(s.h - 60.0)) }) }; let p = px_of(r); let sc = screens().iter().find(|s| s.r.has(r.center())).map_or(1.0, |s| s.scale);
    let mut at = WindowAttributes::default().with_visible(false).with_position(PhysicalPosition::new(p[0], p[1])).with_inner_size(PhysicalSize::new(p[2].max(1) as u32, p[3].max(1) as u32)).with_title(if kind == Kind::Editor { "Knips – Bearbeiten" } else { "Knips" }).with_window_icon(icon()).with_theme(THEME.get().map(|d| if d { winit::window::Theme::Dark } else { winit::window::Theme::Light }));
    at = if kind.panel() { at.with_decorations(false).with_resizable(false).with_transparent(kind.clear()).with_active(false).with_window_level(if back() { WindowLevel::AlwaysOnBottom } else { WindowLevel::AlwaysOnTop }) } else { at.with_min_inner_size(PhysicalSize::new((860.0 * sc) as u32, (560.0 * sc) as u32)) }; let at = sys::attributes(at, kind);
    let win = Arc::new(here(|l| l.create_window(at)).unwrap_or_else(|e| { super::alarm(&format!("Das Fenster ließ sich nicht öffnen: {e}")); std::process::exit(1) })); if kind.panel() { win.set_outer_position(PhysicalPosition::new(p[0], p[1])); } sys::prepare(&win, kind); win.set_ime_allowed(!kind.panel());
    let w = Rc::new(W { id, kind, win, ui: RefCell::new(Some(Box::new(Ui::new()))), out: RefCell::new(Out::None), q: RefCell::default(), want: Cell::new(false), next: Cell::new(0.0), last: Cell::new(0.0), text: Cell::new(false), ime: Cell::default(), cur: Cell::new(Cursor::Arrow), shown: Cell::new(false), key: Cell::new(false), covered: Cell::new(false), at: Cell::new(p2(-1.0, -1.0)), held: Cell::new(false), click: Cell::new((0.0, p2(0.0, 0.0), 0, 0)), place: Cell::new(r), back: RefCell::new(None), fresh: Cell::new(false), pass: Cell::new(None), shape: RefCell::default(), dragging: Cell::new(false), lifted: Cell::new(false), veiled: Cell::new(false), stats: RefCell::default() });
    w.dress(); WINS.with_borrow_mut(|v| v.push(w.clone())); w
}
fn icon() -> Option<Icon> { static I: OnceLock<Option<(Vec<u8>, u32, u32)>> = OnceLock::new(); let (p, w, h) = I.get_or_init(|| { let p = crate::gfx::bilder::decode(include_bytes!("../../assets/symbol-64.png"))?; Some((p.px, p.w as u32, p.h as u32)) }).clone()?; Icon::from_rgba(p, w, h).ok() }
/// Gemerkte Fensterlage, sofern sie noch auf einen Bildschirm passt.
fn kept(k: Kind) -> Option<Rect> { let v: std::collections::HashMap<String, [f32; 4]> = serde_json::from_slice(&std::fs::read(places().0.join("fenster.json")).ok().filter(|_| !dry())?).ok()?; let r = v.get(&format!("{k:?}"))?; let r = rect(r[0], r[1], r[2].max(400.0), r[3].max(300.0)); screens().iter().any(|s| s.vis.has(r.center())).then_some(r) }
fn keep(w: &W) { if dry() || w.kind.panel() || !w.shown.get() || w.win.is_maximized() || w.win.is_minimized() == Some(true) { return; } let p = places().0.join("fenster.json"); let mut v: std::collections::HashMap<String, [f32; 4]> = std::fs::read(&p).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default(); let mut q = w.px(); if let Ok(o) = w.win.outer_position() { (q[0], q[1]) = (o.x, o.y); } let r = from_px(q); v.insert(format!("{:?}", w.kind), [r.x, r.y, r.w, r.h]); let _ = std::fs::write(p, serde_json::to_vec(&v).unwrap_or_default()); }
pub fn close(k: Kind) { if let Some(w) = find(k) { close_id(w.id); } }
pub fn close_id(id: u64) { let w = WINS.with_borrow_mut(|v| v.iter().position(|w| w.id == id).map(|i| v.remove(i))); if let Some(w) = w { keep(&w); w.win.set_visible(false); w.shown.set(false); *w.out.borrow_mut() = Out::None; DROP.with_borrow_mut(|d| d.push(BACKDROP + id as Tex)); sys::gone(&w.win); } }
/// Wo die Maustaste zuletzt gedrückt wurde, in Pixeln.
pub fn press_at() -> (i32, i32) { *PRESS.lock().unwrap() }
static PRESS: Mutex<(i32, i32)> = Mutex::new((0, 0));
static SHUT: Mutex<f64> = Mutex::new(-9.0);
/// Wann das Schnellmenü zuletzt durch einen Klick daneben zuging.
pub fn tray_shut() -> f64 { *SHUT.lock().unwrap() }
thread_local! { static DROP: RefCell<Vec<Tex>> = const { RefCell::new(vec![]) }; }
fn refresh(l: &ActiveEventLoop) -> bool {
    let first = l.primary_monitor(); let mut v: Vec<(Scr, [i32; 4])> = l.available_monitors().filter(|m| m.size().width > 0).map(|m| {
        let (p, z) = (m.position(), m.size()); let px = [p.x, p.y, z.width as i32, z.height as i32]; let scale = (m.scale_factor() as f32).max(1.0); let name = m.name().unwrap_or_else(|| "Bildschirm".into()); let mut h = 0x811C_9DC5u32; for b in name.bytes() { h = (h ^ u32::from(b)).wrapping_mul(0x0100_0193); } let q = |v: [i32; 4]| rect(px[0] as f32 + (v[0] - px[0]) as f32 / scale, px[1] as f32 + (v[1] - px[1]) as f32 / scale, v[2] as f32 / scale, v[3] as f32 / scale);
        (Scr { id: h & 0x7FFF_FFFF, r: q(px), vis: q(sys::work(px)), scale, hz: m.refresh_rate_millihertz().map_or(60.0, |h| h as f32 / 1000.0).clamp(30.0, 500.0), name: sys::screen_name(&name) }, px) }).collect();
    if let Some(f) = first { let p = f.position(); v.sort_by_key(|s| s.1[0] != p.x || s.1[1] != p.y); } let mut o = SCREENS.lock().unwrap(); let new = o.len() != v.len() || o.iter().zip(&v).any(|(a, b)| a.1 != b.1 || a.0.scale != b.0.scale || a.0.id != b.0.id); *o = v; new
}
fn frame(w: &Rc<W>) {
    if w.covered.get() && !w.kind.panel() && !back() && w.q.borrow().is_empty() { w.want.set(false); return; }
    let done = with_app(|a| {
        let t0 = now(); let sc = w.scale(); let z = w.win.inner_size(); if z.width == 0 || z.height == 0 || w.win.is_minimized() == Some(true) { w.want.set(false); return; } run_queue(a); let Some(mut ui) = w.ui.borrow_mut().take() else { return }; let last = w.last.replace(t0); let gap = if last > 0.0 { t0 - last } else { 0.0 };
        for t in DROP.with_borrow_mut(std::mem::take) { a.gpu.tex.remove(&t); }
        std::mem::swap(&mut ui.f, &mut a.fonts); ui.queue.append(&mut w.q.borrow_mut());
        // Auswahl: Position erst jetzt abfragen statt auf Mausereignisse zu warten. Klicks behalten ihren eigenen Punkt.
        if matches!(w.kind, Kind::Overlay(_)) && !back() && ui.inside && ui.queue.iter().all(|e| matches!(e, Ev::Move(_))) { let (m, r) = (mouse(), w.rect()); let p = p2(m.x - r.x, m.y - r.y); if r.has(m) && (p.x != ui.mouse.x || p.y != ui.mouse.y) { ui.queue.clear(); ui.queue.push(Ev::Move(p)); } }
        ui.f.scale = sc; ui.size = p2(z.width as f32 / sc, z.height as f32 / sc); w.want.set(false); a.frame(w, &mut ui, t0); let cpu = now() - t0; let mut again = false;
        if WINS.with_borrow(|v| v.iter().any(|x| x.id == w.id)) && !w.veiled.get() {
            let mut o = w.out.borrow_mut(); if matches!(*o, Out::None) { *o = if w.kind.clear() && sys::SOFT { a.gpu.surface(w.win.clone(), true).map_or(Out::Soft, Out::Gpu) } else { a.gpu.surface(w.win.clone(), w.kind.clear()).map_or(Out::Soft, Out::Gpu) }; }
            let show = w.fresh.get() && !w.shown.get(); if show && sys::SHOW_FIRST { sys::appear(&w.win, w.key.get() && !back()); } let bg = if w.kind.panel() { [0.0; 4] } else { ui.th.bg.arr() }; let Ui { d, f, size, .. } = &mut *ui;
            let ok = match &mut *o { Out::Gpu(s) => a.gpu.present(s, (z.width, z.height), d, f, (size.x, size.y), sc, bg), _ => soft(a, w, d, f, (size.x, size.y), sc, bg) }; again = !ok; drop(o);
            if show { w.shown.set(true); if !sys::SHOW_FIRST { sys::appear(&w.win, w.key.get() && !back()); } if w.key.get() && !back() { w.raise(); } sys::placed(&w.win, px_of(w.place.get()), w.kind); } w.fresh.set(false);
        }
        w.text.set(ui.wants_text()); if ui.wants_text() && ui.ime_rect != w.ime.get() { let r = ui.ime_rect; w.ime.set(r); w.win.set_ime_cursor_area(PhysicalPosition::new((r.x * sc) as i32, (r.y * sc) as i32), PhysicalSize::new((r.w * sc) as u32, (r.h * sc) as u32)); } if ui.cursor != w.cur.get() { w.cur.set(ui.cursor); w.win.set_cursor(cursor(ui.cursor)); }
        let more = again || ui.anim || ui.f.late || !ui.queue.is_empty() || ui.focus != 0 && w.is_key(); std::mem::swap(&mut ui.f, &mut a.fonts); if a.stats { let mut s = w.stats.borrow_mut(); if s.len() < 100_000 { s.push(((cpu * 1e3) as f32, (gap * 1e3) as f32)); } } *w.ui.borrow_mut() = Some(ui);
        if more { w.want.set(true); } else if !w.want.get() { w.last.set(0.0); }
        let m = w.place.get().center(); let hz = screens().iter().find(|s| s.r.has(if w.kind.panel() { m } else { w.rect().center() })).map_or(60.0, |s| s.hz); let step = 1.0 / f64::from(hz); let n = w.next.get(); w.next.set(if again { t0 + 0.05 } else if n > 0.0 && t0 - n < step { n + step } else { t0 + step }); w.reshape();
    }); if done.is_none() { w.next.set(now() + 0.004); }
}
fn soft(a: &App, w: &W, d: &Draw, f: &mut crate::gfx::Fonts, size: (f32, f32), sc: f32, bg: [f32; 4]) -> bool { let (pw, ph, px) = a.gpu.offscreen(d, f, size, sc, bg); sys::paint(&w.win, pw, ph, &px); true }
fn cursor(c: Cursor) -> CursorIcon { match c { Cursor::Arrow => CursorIcon::Default, Cursor::Hand => CursorIcon::Pointer, Cursor::Text => CursorIcon::Text, Cursor::ResizeH => CursorIcon::EwResize, Cursor::ResizeV => CursorIcon::NsResize, Cursor::Grab => CursorIcon::Grabbing, Cursor::Cross | Cursor::Resize2 => CursorIcon::Crosshair } }

// ---- Tastatur --------------------------------------------------------------------------------------------------
/// Tasten nach ihrer Lage: winit-Name ↔ die Nummern, die Knips überall benutzt (dieselben wie unter macOS).
pub const KEYS: &[(KeyCode, u16)] = { use KeyCode as K; &[(K::KeyA, 0), (K::KeyS, 1), (K::KeyD, 2), (K::KeyF, 3), (K::KeyH, 4), (K::KeyG, 5), (K::KeyZ, 6), (K::KeyX, 7), (K::KeyC, 8), (K::KeyV, 9), (K::KeyB, 11), (K::KeyQ, 12), (K::KeyW, 13), (K::KeyE, 14), (K::KeyR, 15), (K::KeyY, 16), (K::KeyT, 17), (K::Digit1, 18), (K::Digit2, 19), (K::Digit3, 20), (K::Digit4, 21), (K::Digit6, 22), (K::Digit5, 23), (K::Equal, 24), (K::Digit9, 25), (K::Digit7, 26), (K::Minus, 27), (K::Digit8, 28), (K::Digit0, 29), (K::BracketRight, 30), (K::KeyO, 31), (K::KeyU, 32), (K::BracketLeft, 33), (K::KeyI, 34), (K::KeyP, 35), (K::Enter, 36), (K::KeyL, 37), (K::KeyJ, 38), (K::Quote, 39), (K::KeyK, 40), (K::Semicolon, 41), (K::Backslash, 42), (K::Comma, 43), (K::Slash, 44), (K::KeyN, 45), (K::KeyM, 46), (K::Period, 47), (K::Tab, 48), (K::Space, 49), (K::Backquote, 10), (K::Backspace, 51), (K::Escape, 53), (K::IntlBackslash, 50),
    (K::NumpadDecimal, 65), (K::NumpadMultiply, 67), (K::NumpadAdd, 69), (K::NumpadDivide, 75), (K::NumpadEnter, 76), (K::NumpadSubtract, 78), (K::Numpad0, 82), (K::Numpad1, 83), (K::Numpad2, 84), (K::Numpad3, 85), (K::Numpad4, 86), (K::Numpad5, 87), (K::Numpad6, 88), (K::Numpad7, 89), (K::Numpad8, 91), (K::Numpad9, 92),
    (K::F5, 96), (K::F6, 97), (K::F7, 98), (K::F3, 99), (K::F8, 100), (K::F9, 101), (K::F11, 103), (K::PrintScreen, 105), (K::F10, 109), (K::F12, 111), (K::Insert, 114), (K::Home, 115), (K::PageUp, 116), (K::Delete, 117), (K::F4, 118), (K::End, 119), (K::F2, 120), (K::PageDown, 121), (K::F1, 122), (K::ArrowLeft, 123), (K::ArrowRight, 124), (K::ArrowDown, 125), (K::ArrowUp, 126)] };
pub fn code_of(k: KeyCode) -> Option<u16> { KEYS.iter().find(|x| x.0 == k).map(|x| x.1) }
pub const M_SETTINGS: u32 = 1; pub const M_UNDO: u32 = 2; pub const M_REDO: u32 = 3; pub const M_CUT: u32 = 4; pub const M_COPY: u32 = 5; pub const M_PASTE: u32 = 6; pub const M_ALL: u32 = 7; pub const M_CLOSE: u32 = 8; pub const M_DELETE: u32 = 9; pub const M_SAVE: u32 = 10; pub const M_ACT: u32 = 100;
/// Strg-Kürzel, die auf dem Mac im Menü stehen.
fn menu_of(code: u16, ch: &str, m: Mods) -> Option<u32> { if code == kc::DEL && !m.cmd && !m.shift && !m.alt { return Some(M_DELETE); } if !m.cmd || m.alt || m.ctrl { return None; } if matches!(code, kc::BACK | kc::DEL) { return Some(M_DELETE); } Some(match (ch, m.shift) { ("z", false) => M_UNDO, ("z", true) | ("y", false) => M_REDO, ("x", false) => M_CUT, ("c", false) => M_COPY, ("v", false) => M_PASTE, ("a", false) => M_ALL, ("w", false) => M_CLOSE, ("s", false) => M_SAVE, (",", false) => M_SETTINGS, _ => return None }) }
fn key(w: &W, e: &winit::event::KeyEvent, rec: bool) {
    use winit::platform::modifier_supplement::KeyEventExtModifierSupplement; let PhysicalKey::Code(pc) = e.physical_key else { return }; if e.state != ElementState::Pressed { return; } let m = MODS.get(); let code = code_of(pc).map(|c| if e.location == KeyLocation::Numpad && c == kc::RET { kc::ENTER } else { c }); let ch = e.key_without_modifiers().to_text().unwrap_or_default().to_lowercase(); let ch = if ch.chars().any(char::is_control) { String::new() } else { ch };
    if rec { if let Some(code) = code { w.ev(Ev::Key(Key { code, ch, mods: m, repeat: e.repeat })); } return; }
    if w.text.get() {
        let ext = if m.shift { "AndModifySelection" } else { "" }; let mv = |s: &str| Some(format!("{s}{ext}:")); let one = |s: &str| Some(s.to_string());
        let c = match (code.unwrap_or(u16::MAX), m.cmd) { (kc::LEFT, false) => mv("moveLeft"), (kc::LEFT, true) => mv("moveWordLeft"), (kc::RIGHT, false) => mv("moveRight"), (kc::RIGHT, true) => mv("moveWordRight"), (kc::UP, _) => mv("moveUp"), (kc::DOWN, _) => mv("moveDown"), (115, false) => mv("moveToBeginningOfLine"), (115, true) => mv("moveToBeginningOfDocument"), (119, false) => mv("moveToEndOfLine"), (119, true) => mv("moveToEndOfDocument"),
            (kc::BACK, false) => one("deleteBackward:"), (kc::BACK, true) => one("deleteWordBackward:"), (kc::DEL, false) => one(if m.shift { "cut:" } else { "deleteForward:" }), (kc::DEL, true) => one("deleteWordForward:"), (kc::RET | kc::ENTER, false) => one("insertNewline:"), (kc::RET | kc::ENTER, true) => one("submit"), (kc::TAB, _) => one(if m.shift { "insertBacktab:" } else { "insertTab:" }), (kc::ESC, _) => one("cancel:"), (114, true) => one("copy:"), (114, false) if m.shift => one("paste:"),
            (_, true) if !m.alt => match ch.as_str() { "c" => one("copy:"), "x" => one("cut:"), "v" => one("paste:"), "z" => one("undo:"), "a" => one("selectAll:"), _ => None }, _ => None };
        if let Some(c) = c { w.ev(Ev::Cmd(c)); return; } if m.cmd && !m.alt { if let Some(t @ (M_CLOSE | M_SETTINGS | M_SAVE)) = menu_of(code.unwrap_or(u16::MAX), &ch, m) { menu(w, t); } return; }
        if let Some(t) = e.text.as_ref().filter(|t| !t.chars().any(char::is_control)) { w.ev(Ev::Text(t.to_string())); } return;
    }
    if let Some(t) = menu_of(code.unwrap_or(u16::MAX), &ch, m) { menu(w, t); return; } if let Some(code) = code { w.ev(Ev::Key(Key { code, ch, mods: m, repeat: e.repeat })); }
}
fn menu(w: &W, t: u32) { if matches!(t, M_SETTINGS | M_CLOSE) { later(move |a| a.menu_cmd(t)); } else { w.ev(Ev::Menu(t)); } }

// ---- Infobereich und Programmstart ------------------------------------------------------------------------
/// Symbol im Infobereich. `mode`: 0 = bereit, 1 = nimmt auf, 2 = pausiert.
pub fn status(text: &str, mode: u8) { thread_local! { static OLD: RefCell<(String, u8)> = const { RefCell::new((String::new(), 9)) }; } if dry() { return; } OLD.with_borrow_mut(|o| if o.0 != text || o.1 != mode { *o = (text.into(), mode); sys::tray(&match mode { 0 => "Knips".to_string(), 1 => format!("Knips nimmt auf · {text}"), _ => format!("Knips · Pause bei {text}") }, mode); }); }
pub fn status_rect() -> Option<Rect> { sys::tray_rect().map(from_px) }

struct Handler { start: Option<Box<dyn FnOnce(&mut App)>>, tick: f64, poll: f64, up: bool }
impl Handler { fn enter<T>(&mut self, l: &ActiveEventLoop, f: impl FnOnce(&mut Self) -> T) -> T { let o = HERE.replace(l); let r = f(self); HERE.set(o); r } }
impl ApplicationHandler for Handler {
    fn resumed(&mut self, l: &ActiveEventLoop) { self.enter(l, |s| { if s.up { return; } s.up = true; refresh(l); sys::begin(); if let Some(f) = s.start.take() { later(f); } }); }
    fn user_event(&mut self, l: &ActiveEventLoop, (): ()) { self.enter(l, |_| { PENDING.store(false, Ordering::Release); if with_app(run_queue).is_none() { wake(); } request_all(); }); }
    fn window_event(&mut self, l: &ActiveEventLoop, id: WindowId, e: WindowEvent) { self.enter(l, |_| { if let Some(w) = all().into_iter().find(|w| w.win.id() == id) { event(&w, e); } }); }
    fn about_to_wait(&mut self, l: &ActiveEventLoop) { self.enter(l, |s| {
        if LEAVE.load(Ordering::Acquire) { for w in all() { keep(&w); } with_app(App::last_words); sys::end(); l.exit(); return; }
        let t = now(); if t >= s.tick { s.tick = t + 0.25; if refresh(l) { later(App::screens_changed); } with_app(App::tick); }
        // Ob Klicks durchgehen, hängt vom Zeiger ab; ohne Formen im Fenstersystem hilft nur Nachsehen.
        let mut wait = s.tick; if !sys::SHAPES && !back() { let v: Vec<_> = all().into_iter().filter(|w| (w.kind.through() || w.kind == Kind::Frame) && w.shown.get()).collect(); if !v.is_empty() { if t >= s.poll { s.poll = t + 0.02; for w in v { w.reshape(); } } wait = wait.min(s.poll); } }
        for w in all() { if w.want.get() && now() >= w.next.get() - 0.0004 { frame(&w); } } for w in all() { if w.want.get() { wait = wait.min(w.next.get()); } }
        let d = wait - now(); l.set_control_flow(if d <= 0.0002 { ControlFlow::Poll } else { ControlFlow::WaitUntil(Instant::now() + Duration::from_secs_f64(d)) });
    }); }
}
fn event(w: &Rc<W>, e: WindowEvent) {
    let sc = f64::from(w.scale()); let pt = |p: PhysicalPosition<f64>| p2((p.x / sc) as f32, (p.y / sc) as f32); let old = MODS.get();
    match e {
        WindowEvent::CloseRequested => { let k = w.kind; later(move |a| a.close_window(k)); }
        WindowEvent::Resized(_) => { w.want.set(true); if w.shown.get() && !w.kind.panel() { frame(w); } }
        WindowEvent::ScaleFactorChanged { mut inner_size_writer, .. } => { if w.kind.panel() { let p = px_of(w.place.get()); let _ = inner_size_writer.request_inner_size(PhysicalSize::new(p[2].max(1) as u32, p[3].max(1) as u32)); } w.request(); }
        WindowEvent::RedrawRequested => { w.request(); } WindowEvent::Occluded(o) => { w.covered.set(o); if !o { w.request(); } } WindowEvent::ThemeChanged(_) => { w.dress(); w.request(); }
        WindowEvent::Focused(f) => { if !f { MODS.set(Mods::default()); SPACE.store(false, Ordering::Relaxed); w.ev(Ev::Mods(Mods::default())); if w.kind == Kind::Tray && w.shown.get() && !back() { *SHUT.lock().unwrap() = now(); later(App::close_tray); } } w.request(); }
        WindowEvent::ModifiersChanged(m) => { let s = m.state(); let m = Mods { cmd: s.contains(ModifiersState::CONTROL), shift: s.contains(ModifiersState::SHIFT), alt: s.contains(ModifiersState::ALT), ctrl: s.contains(ModifiersState::SUPER) }; MODS.set(m); w.ev(Ev::Mods(m)); }
        WindowEvent::KeyboardInput { event: e, is_synthetic: false, .. } => { if e.physical_key == PhysicalKey::Code(KeyCode::Space) { SPACE.store(e.state == ElementState::Pressed, Ordering::Relaxed); } let rec = with_app(|a| a.key_rec.is_some()).unwrap_or(false); key(w, &e, rec); }
        WindowEvent::Ime(Ime::Commit(t)) => { w.ev(Ev::Marked(String::new())); w.ev(Ev::Text(t)); } WindowEvent::Ime(Ime::Preedit(t, _)) => { if w.text.get() { w.ev(Ev::Marked(t)); } }
        WindowEvent::CursorMoved { position: p, .. } => { let q = pt(p); w.at.set(q); let o = w.px(); LAST.set((o[0] + p.x as i32, o[1] + p.y as i32)); if !w.dragging.get() { w.ev(Ev::Move(q)); } }
        WindowEvent::CursorLeft { .. } => { if !w.dragging.get() && !w.held.get() { w.ev(Ev::Leave); } }
        WindowEvent::MouseInput { state, button, .. } => {
            let b = match button { MouseButton::Left => 0u8, MouseButton::Right => 1, _ => return }; let p = w.at.get(); if state == ElementState::Released { w.held.set(false); if !w.dragging.get() { w.ev(Ev::Up(p, b)); } return; } if w.dragging.get() { return; }
            let (t, q, n, ob) = w.click.get(); let near = (p.x - q.x).abs() < 5.0 && (p.y - q.y).abs() < 5.0; let n = if ob == b && near && now() - t < 0.45 { n.saturating_add(1).min(9) } else { 1 }; w.click.set((now(), p, n, b)); w.held.set(true); *PRESS.lock().unwrap() = LAST.get(); w.ev(Ev::Down(p, b, n, old));
        }
        WindowEvent::MouseWheel { delta, phase, .. } => { let (dx, dy, fine) = match delta { MouseScrollDelta::LineDelta(x, y) => (x, y, false), MouseScrollDelta::PixelDelta(p) => ((p.x / sc) as f32, (p.y / sc) as f32, true) }; if old.cmd { w.ev(Ev::Zoom(if fine { dy * 0.01 } else { dy * 0.12 })); } else { let (dx, dy) = if old.shift && dx == 0.0 { (dy, 0.0) } else { (dx, dy) }; w.ev(Ev::Wheel(dx, dy, fine, if fine { match phase { TouchPhase::Started => Phase::Began, TouchPhase::Moved => Phase::None, _ => Phase::Ended } } else { Phase::None })); } }
        WindowEvent::PinchGesture { delta, .. } => w.ev(Ev::Zoom(delta as f32)),
        _ => {}
    }
}
pub fn run(state: Box<App>, start: impl FnOnce(&mut App) + 'static) { display(); let l = EL.with_borrow_mut(Option::take).expect("Ereignisschleife"); APP.set(Some(state)); let mut h = Handler { start: Some(Box::new(start)), tick: 0.0, poll: 0.0, up: false }; if let Err(e) = l.run_app(&mut h) { eprintln!("Ereignisschleife: {e}"); } std::process::exit(0); }
#[cfg(any(debug_assertions, feature = "probe"))] pub fn report(s: &[(f32, f32)]) -> String { let mut c: Vec<f32> = s.iter().map(|x| x.0).collect(); c.sort_by(f32::total_cmp); let mut g: Vec<f32> = s.iter().map(|x| x.1).filter(|x| *x > 0.0).collect(); g.sort_by(f32::total_cmp); let q = |v: &[f32], p: f32| if v.is_empty() { 0.0 } else { v[((v.len() - 1) as f32 * p) as usize] }; format!("Bilder {} · CPU ms p50 {:.2} p99 {:.2} max {:.2} · Abstand ms p50 {:.2} p99 {:.2} max {:.2}", s.len(), q(&c, 0.5), q(&c, 0.99), q(&c, 1.0), q(&g, 0.5), q(&g, 0.99), q(&g, 1.0)) }
