//! Eigener UI-Kern: Immediate Mode mit dauerhaftem Animationszustand.
pub mod theme;
pub mod widgets;
use crate::{ffi::now, gfx::*};
use std::{collections::HashMap, hash::{Hash, Hasher}, path::PathBuf};
pub use theme::Theme;
pub use widgets::*;

pub type Id = u64;
/// Abgeleitete Kennung für den inneren Zustand eines Bedienelements; stößt nie mit `k ^ n` der Aufrufer zusammen.
pub fn sub(k: Id, n: u64) -> Id { (k.rotate_left(23) ^ n.wrapping_mul(0x9E37_79B9_7F4A_7C15)).wrapping_mul(0xD6E8_FEB8_6659_FD93) }
pub fn id(t: impl Hash) -> Id { let mut h = std::collections::hash_map::DefaultHasher::new(); t.hash(&mut h); h.finish() }

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Mods { pub cmd: bool, pub shift: bool, pub alt: bool, pub ctrl: bool }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase { None, Began, Changed, Ended, Momentum, MomentumEnd }
#[derive(Clone, Debug)]
pub struct Key { pub code: u16, pub ch: String, pub mods: Mods, pub repeat: bool }
pub mod kc { #![allow(dead_code)] pub const RET: u16 = 36; pub const TAB: u16 = 48; pub const SPACE: u16 = 49; pub const BACK: u16 = 51; pub const ESC: u16 = 53; pub const LEFT: u16 = 123; pub const RIGHT: u16 = 124; pub const DOWN: u16 = 125; pub const UP: u16 = 126; pub const DEL: u16 = 117; pub const ENTER: u16 = 76; }
#[derive(Clone, Debug)]
pub enum Ev {
    Move(P2), Down(P2, u8, u8, Mods), Up(P2, u8), Leave, Wheel(f32, f32, bool, Phase), Zoom(f32), Key(Key), Mods(Mods),
    Text(String), Marked(String), Cmd(String), Menu(u32), FilesOver(P2), FilesExit, FilesDrop(P2, Vec<PathBuf>, Vec<String>),
    /// Eine Ziehsitzung nach außen ist zu Ende; true = irgendwo abgelegt.
    DragDone(bool),
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cursor { Arrow, Hand, Text, ResizeH, ResizeV, Grab, Cross, Resize2 }

/// Federn nach M3 Expressive: „spatial" darf überschwingen, „effects" nicht.
#[derive(Clone, Copy, PartialEq)]
pub struct Sp(pub f32, pub f32);
impl Sp { pub const FAST: Sp = Sp(0.6, 800.0); pub const STD: Sp = Sp(0.75, 380.0); pub const SLOW: Sp = Sp(0.8, 180.0); pub const FX: Sp = Sp(1.0, 1400.0); pub const FXS: Sp = Sp(1.0, 420.0); pub const BOUNCY: Sp = Sp(0.42, 420.0); pub const NUM: Sp = Sp(1.0, 34.0); }
struct Spring { x: f64, v: f64, target: f64, seen: u64 }
impl Spring {
    fn step(&mut self, k: Sp, dt: f64) -> bool {
        let w = f64::from(k.1).sqrt(); let z = f64::from(k.0); let d = self.x - self.target;
        let (nd, nv) = if z < 0.999 { let wd = w * (1.0 - z * z).sqrt(); let e = (-z * w * dt).exp(); let b = (self.v + z * w * d) / wd; let (s, c) = (wd * dt).sin_cos(); let nd = e * (d * c + b * s); (nd, e * ((b * wd - z * w * d) * c - (d * wd + z * w * b) * s)) }
            else { let e = (-w * dt).exp(); let b = self.v + w * d; (e * (d + b * dt), e * (self.v - w * b * dt)) };
        let eps = 1e-4 * self.target.abs().max(1.0).min(50.0) * 4.0;
        if nd.abs() < eps && nv.abs() < eps * 12.0 { self.x = self.target; self.v = 0.0; false } else { self.x = self.target + nd; self.v = nv; true }
    }
}
#[derive(Clone, Copy)]
struct Hit { id: Id, r: Rect, xf: Xf, clip: Rect, layer: u8, cur: Cursor, seq: usize }
#[derive(Clone, Copy)]
struct Press { id: Id, p: P2, btn: u8, clicks: u8, moved: bool, at: f64 }
#[derive(Clone, Copy, Default)]
pub struct Scroll { pub off: f32, pub target: f32, over: f32, over_v: f32, touch: bool, pub max: f32, pub view: f32, seen: u64, last: f64, grab: bool }
#[derive(Clone, Copy)]
struct ScrollHit { id: Id, r: Rect, layer: u8 }
#[derive(Clone, Copy, Default, Debug)]
pub struct Resp { pub hover: bool, pub held: bool, pub down: bool, pub click: bool, pub dbl: bool, pub rclick: bool, pub drag: bool, pub drag_start: bool, pub drag_end: bool }
#[derive(Default)]
pub struct Edit { pub id: Id, pub caret: usize, pub anchor: usize, pub marked: Option<(usize, usize)>, pub scroll: f32, pub blink: f64, fresh: bool, undo: Vec<(String, usize)> }
#[derive(Clone, Debug)]
pub enum TextEv { Insert(String), Marked(String), Cmd(String) }

pub struct Ui {
    pub d: Draw, pub f: Fonts, pub th: Theme,
    pub t: f64, pub dt: f32, pub size: P2, pub frame: u64, pub anim: bool, pub reduce: bool, pub lift: bool,
    pub mouse: P2, pub mods: Mods, pub inside: bool, pub cursor: Cursor,
    springs: HashMap<Id, Spring>, vals: HashMap<Id, (f64, u64)>, hits: Vec<Hit>, prev_hits: Vec<Hit>, pub hot: Id, press: Option<Press>, just_down: Option<Press>, just_up: Option<(Press, bool)>, hover_since: (Id, f64),
    scrolls: HashMap<Id, Scroll>, shits: Vec<ScrollHit>, prev_shits: Vec<ScrollHit>,
    pub layer: u8, top_layer: u8, prev_top: u8,
    pub keys: Vec<(Key, bool)>, pub focus: Id, pub next_focus: Id, pub edit: Edit, pub text_evs: Vec<TextEv>, fields: Vec<Id>, prev_fields: Vec<Id>, pub ime_rect: Rect,
    pub menu_cmds: Vec<u32>, pub zoom_delta: f32, /// Zwei-Finger-Weg dieses Bildes in Punkten, auch außerhalb von Scrollbereichen
    pub wheel_delta: P2, pub files_over: Option<P2>, pub files_drop: Option<(P2, Vec<PathBuf>, Vec<String>)>, pub tip: Option<(Rect, String, Id)>, pub drag_done: Option<bool>, pub queue: Vec<Ev>, pub wheel_used: bool, ripples: HashMap<Id, (P2, f64, bool)>, pub blocked: bool, pub field_esc: bool, keep: bool, #[cfg(any(debug_assertions, feature = "probe"))] pub seen: Vec<(String, P2)>,
}
impl Ui {
    pub fn new() -> Ui {
        Ui { d: Draw::default(), f: Fonts::empty(), th: Theme::new(Col::hex(0x6750A4), false), t: now(), dt: 0.0, size: p2(1200.0, 800.0), frame: 0, anim: false, reduce: false, lift: true, mouse: p2(-1.0, -1.0), mods: Mods::default(), inside: false, cursor: Cursor::Arrow,
            springs: HashMap::new(), vals: HashMap::new(), hits: vec![], prev_hits: vec![], hot: 0, press: None, just_down: None, just_up: None, hover_since: (0, 0.0), scrolls: HashMap::new(), shits: vec![], prev_shits: vec![], layer: 0, top_layer: 0, prev_top: 0,
            keys: vec![], focus: 0, next_focus: 0, edit: Edit::default(), text_evs: vec![], fields: vec![], prev_fields: vec![], ime_rect: Rect::default(), menu_cmds: vec![], zoom_delta: 0.0, wheel_delta: p2(0.0, 0.0), files_over: None, files_drop: None, tip: None, drag_done: None, queue: vec![], wheel_used: false, ripples: HashMap::new(), blocked: false, field_esc: false, keep: false, #[cfg(any(debug_assertions, feature = "probe"))] seen: vec![] }
    }
    pub fn wake_next(&mut self) { self.keep = true; }
    /// Alle Flächen, die auf die Maus reagieren, in Fensterpunkten.
    pub fn hit_rects(&self) -> Vec<Rect> { self.prev_hits.iter().chain(&self.hits).map(|h| { let c = [(h.r.x, h.r.y), (h.r.r(), h.r.y), (h.r.x, h.r.b()), (h.r.r(), h.r.b())].map(|(x, y)| h.xf.apply(p2(x, y))); let f = |g: fn(f32, f32) -> f32, v: [f32; 4]| v.into_iter().reduce(g).unwrap_or(0.0); let (xs, ys) = (c.map(|p| p.x), c.map(|p| p.y)); let (x, y) = (f(f32::min, xs), f(f32::min, ys)); rect(x, y, f(f32::max, xs) - x, f(f32::max, ys) - y).and(h.clip) }).filter(|r| r.w > 0.5 && r.h > 0.5).collect() }
    pub fn hit_test(&self, p: P2) -> bool { self.top_hit(p).is_some() }
    /// Nimmt einen Textbefehl aus der Warteschlange (z. B. Pfeiltasten in der Suche), bevor das Feld ihn sieht.
    pub fn take_cmd(&mut self, c: &str) -> bool { if let Some(i) = self.text_evs.iter().position(|e| matches!(e, TextEv::Cmd(x) if x == c)) { self.text_evs.remove(i); true } else { false } }
    pub fn wants_text(&self) -> bool { self.focus != 0 }
    fn top_hit(&self, p: P2) -> Option<Hit> { self.prev_hits.iter().filter(|h| h.clip.has(p) && h.r.has(h.xf.inv(p))).max_by_key(|h| (h.layer, h.seq)).copied() }
    // ---- Bildanfang / Bildende --------------------------------------------------------------
    pub fn begin(&mut self, t: f64) {
        self.frame += 1; self.dt = ((t - self.t) as f32).clamp(0.0, 0.05); self.t = t; self.anim = std::mem::take(&mut self.keep); self.d.begin(); self.f.tick();
        #[cfg(any(debug_assertions, feature = "probe"))] self.seen.clear();
        std::mem::swap(&mut self.hits, &mut self.prev_hits); self.hits.clear(); std::mem::swap(&mut self.shits, &mut self.prev_shits); self.shits.clear(); std::mem::swap(&mut self.fields, &mut self.prev_fields); self.fields.clear();
        self.prev_top = self.top_layer; self.top_layer = 0; self.layer = 0; self.just_down = None; self.just_up = None; self.keys.clear(); self.text_evs.clear(); self.menu_cmds.clear(); self.zoom_delta = 0.0; self.wheel_delta = p2(0.0, 0.0); self.files_drop = None; self.tip = None; self.drag_done = None; self.wheel_used = false; self.field_esc = false;
        if self.next_focus != 0 { self.set_focus(self.next_focus); self.next_focus = 0; }
        let mut evs = std::mem::take(&mut self.queue).into_iter(); let mut btn = false;
        while let Some(e) = evs.next() {
            match e {
                Ev::Move(p) => { self.mouse = p; self.inside = true; if let Some(pr) = &mut self.press { if !pr.moved && ((p.x - pr.p.x).powi(2) + (p.y - pr.p.y).powi(2)) > 16.0 { pr.moved = true; } } }
                Ev::Leave => { self.inside = false; if self.press.is_none() { self.mouse = p2(-999.0, -999.0); } }
                Ev::Mods(m) => self.mods = m,
                Ev::Down(..) | Ev::Up(..) if btn => { let mut rest = vec![e]; rest.extend(evs); self.queue = rest; self.anim = true; break; }
                Ev::Down(p, b, n, m) => {
                    btn = true; self.mouse = p; self.mods = m; self.inside = true; let h = self.top_hit(p); let pr = Press { id: h.map_or(0, |h| h.id), p, btn: b, clicks: n, moved: false, at: self.t }; self.press = Some(pr); self.just_down = Some(pr);
                    if self.focus != 0 && pr.id != self.focus { self.set_focus(0); }
                    for s in self.scrolls.values_mut() { s.target = s.off; }
                }
                Ev::Up(p, b) => { btn = true; self.mouse = p; if let Some(pr) = self.press.take() { let same = self.top_hit(p).map_or(0, |h| h.id) == pr.id; self.just_up = Some((Press { btn: b, ..pr }, same)); } }
                Ev::Wheel(dx, dy, precise, ph) => { let f = if precise { 1.0 } else { 30.0 }; self.wheel_delta.x += dx * f; self.wheel_delta.y += dy * f; self.wheel(dx, dy, precise, ph); }
                Ev::Zoom(z) => self.zoom_delta += z,
                Ev::Key(k) => { self.mods = k.mods; self.keys.push((k, false)); }
                Ev::Text(s) => self.text_evs.push(TextEv::Insert(s)), Ev::Marked(s) => self.text_evs.push(TextEv::Marked(s)), Ev::Cmd(s) => self.text_evs.push(TextEv::Cmd(s)),
                Ev::Menu(m) => self.menu_cmds.push(m), Ev::FilesOver(p) => { self.files_over = Some(p); self.mouse = p; } Ev::FilesExit => self.files_over = None,
                Ev::DragDone(ok) => { self.drag_done = Some(ok); self.press = None; }
                Ev::FilesDrop(p, f, u) => { self.files_over = None; self.mouse = p; self.files_drop = Some((p, f, u)); }
            }
        }
        let h = if self.inside { self.top_hit(self.mouse) } else { None };
        self.cursor = if let Some(p) = self.press { self.prev_hits.iter().rev().find(|h| h.id == p.id).map_or(Cursor::Arrow, |h| h.cur) } else { h.map_or(Cursor::Arrow, |h| h.cur) };
        self.hot = h.map_or(0, |h| h.id); if self.hover_since.0 != self.hot { self.hover_since = (self.hot, self.t); }
    }
    pub fn end(&mut self) {
        if self.focus != 0 && !self.fields.contains(&self.focus) { self.focus = 0; }
        if self.focus != 0 { self.anim |= false; }
        let f = self.frame; if f % 240 == 0 { self.springs.retain(|_, s| f - s.seen < 3); self.vals.retain(|_, s| f.saturating_sub(s.1) < 3); self.scrolls.retain(|_, s| f - s.seen < 20_000); let t = self.t; self.ripples.retain(|_, r| t - r.1 < 2.0); }
        else { self.springs.retain(|_, s| f - s.seen < 3); }
        if self.hits.len() != self.prev_hits.len() { self.anim = true; } // Nachlauf für den Treffertest
    }
    // ---- Animation ---------------------------------------------------------------------------
    pub fn spring_from(&mut self, k: Id, init: f32, target: f32, sp: Sp) -> f32 {
        let f = self.frame; let dt = f64::from(self.dt); let init = if self.reduce { target } else { init };
        let s = self.springs.entry(k).or_insert(Spring { x: init.into(), v: 0.0, target: target.into(), seen: f });
        s.target = target.into();
        if self.reduce { s.x = s.target; s.v = 0.0; } else if s.x != s.target || s.v != 0.0 { if s.seen != f { s.step(sp, dt); } if s.x != s.target || s.v != 0.0 { self.anim = true; } }
        s.seen = f; s.x as f32
    }
    pub fn spring(&mut self, k: Id, target: f32, sp: Sp) -> f32 { self.spring_from(k, target, target, sp) }
    pub fn on(&mut self, k: Id, b: bool, sp: Sp) -> f32 { self.spring(k, if b { 1.0 } else { 0.0 }, sp) }
    pub fn kick(&mut self, k: Id, v: f32) { if let Some(s) = self.springs.get_mut(&k) { s.v += f64::from(v); self.anim = true; } }
    /// Setzt eine Feder hart auf einen Wert (z. B. beim Loslassen nach dem Ziehen).
    pub fn put(&mut self, k: Id, x: f32) { let f = self.frame; let e = self.springs.entry(k).or_insert(Spring { x: x.into(), v: 0.0, target: x.into(), seen: f }); e.x = x.into(); e.v = 0.0; e.seen = f.saturating_sub(1); self.anim = true; }
    /// 0→1 ab dem ersten Bild, in dem der Schlüssel auftaucht, wahlweise verzögert.
    pub fn enter(&mut self, k: Id, delay: f32, sp: Sp) -> f32 { let age = self.age(sub(k, 0x51)); let on = age >= delay; if !on { self.anim = true; } self.spring_from(k, 0.0, if on { 1.0 } else { 0.0 }, sp) }
    /// Sekunden seit dem ersten Auftauchen (verfällt, sobald der Schlüssel ein paar Bilder fehlt).
    pub fn age(&mut self, k: Id) -> f32 { let (t, f) = (self.t, self.frame); let e = self.vals.entry(k).or_insert((t, f)); if f.saturating_sub(e.1) > 3 { e.0 = t; } e.1 = f; if self.reduce { 1e3 } else { (t - e.0) as f32 } }
    /// Animiertes Rechteck.
    pub fn glide(&mut self, k: Id, r: Rect, sp: Sp) -> Rect { rect(self.spring(sub(k, 11), r.x, sp), self.spring(sub(k, 12), r.y, sp), self.spring(sub(k, 13), r.w, sp), self.spring(sub(k, 14), r.h, sp)) }
    // ---- Treffertest ------------------------------------------------------------------------
    /// Nur für Selbsttests: Mausposition, die das kommende Bild zeigen wird.
    #[cfg(any(debug_assertions, feature = "probe"))] pub fn next_x(&self) -> f32 { self.queue.iter().rev().find_map(|e| if let Ev::Move(p) = e { Some(p.x) } else { None }).unwrap_or(self.mouse.x) }
    pub fn set_layer(&mut self, l: u8) { self.layer = l; self.top_layer = self.top_layer.max(l); }
    /// Meldet die aktuelle Ebene als oberste an.
    pub fn top_up(&mut self) { self.top_layer = self.top_layer.max(self.layer); }
    /// Zeichnet über allem, ohne Eingaben an sich zu ziehen.
    pub fn set_ghost_layer(&mut self) { self.layer = 40; }
    pub fn is_top(&self) -> bool { self.layer >= self.prev_top && !self.blocked }
    pub fn local_mouse(&self) -> P2 { self.d.xf().inv(self.mouse) }
    pub fn hit(&mut self, k: Id, r: Rect, cur: Cursor) -> Resp {
        let seq = self.hits.len(); let clip = self.d.clip(); let xf = self.d.xf();
        if self.d.visible(r) { self.hits.push(Hit { id: k, r, xf, clip, layer: self.layer, cur, seq }); }
        let mut o = Resp { hover: self.hot == k && self.press.is_none_or(|p| p.id == k), ..Default::default() };
        if let Some(p) = self.press { if p.id == k && p.btn == 0 { o.held = true; o.drag = p.moved; } }
        if let Some(p) = self.just_down { if p.id == k { o.down = p.btn == 0; o.rclick = p.btn == 1; } }
        if let Some((p, same)) = self.just_up { if p.id == k && p.btn == 0 { o.click = same && !p.moved; o.dbl = o.click && p.clicks == 2; o.drag_end = p.moved; } }
        o.drag_start = o.drag && self.press.is_some_and(|p| p.at > 0.0) && { let kk = sub(k, 0xD4A6); let f = self.frame; let first = self.vals.get(&kk).is_none_or(|v| f.saturating_sub(v.1) > 1); self.vals.insert(kk, (self.t, f)); first };
        o
    }
    pub fn over(&self, r: Rect) -> bool { self.inside && self.d.clip().has(self.mouse) && r.has(self.local_mouse()) }
    /// Wo die Taste herunterging. Die Maus kann im selben Bild schon weiter sein.
    pub fn down_pos(&self) -> P2 { self.just_down.map_or(self.mouse, |p| p.p) }
    pub fn press_pos(&self) -> Option<P2> { self.press.map(|p| p.p) }
    pub fn drag_id(&self) -> Id { self.press.filter(|p| p.moved).map_or(0, |p| p.id) }
    pub fn clicked_nothing(&self) -> bool { self.just_down.is_some_and(|p| p.id == 0 && p.btn == 0) }
    /// Wurde gerade eine Ziehbewegung losgelassen?
    pub fn released(&self) -> bool { self.just_up.is_some_and(|(p, _)| p.moved) }
    /// Verbraucht den zweiten Klick eines Doppelklicks, dessen erster die Ansicht schon gewechselt hat.
    pub fn take_dbl(&mut self) -> bool { if self.just_up.is_some_and(|(p, _)| p.clicks == 2 && p.btn == 0 && !p.moved) { self.just_up = None; true } else { false } }
    pub fn any_down(&self) -> bool { self.just_down.is_some() }
    pub fn cancel_press(&mut self) { self.press = None; }
    pub fn hover_time(&self, k: Id) -> f32 { if self.hover_since.0 == k && self.press.is_none() { (self.t - self.hover_since.1) as f32 } else { 0.0 } }
    pub fn tooltip(&mut self, k: Id, r: Rect, text: &str) { let h = self.hover_time(k); if h > 0.0 { if h > 0.45 { let x = self.d.xf(); let a = x.apply(p2(r.x, r.y)); self.tip = Some((rect(a.x, a.y, r.w * x.s, r.h * x.s), text.into(), k)); } else { self.anim = true; } } }
    // ---- Tasten ------------------------------------------------------------------------------
    pub fn key(&mut self, code: u16, m: Mods) -> bool { if self.focus != 0 || !self.is_top() { return false; } self.key_any(code, m) }
    /// Taste ohne Rücksicht auf Umschalter und ohne Wiederholungen.
    pub fn take_key(&mut self, code: u16) -> bool { for k in &mut self.keys { if !k.1 && k.0.code == code { k.1 = true; if !k.0.repeat { return true; } } } false }
    /// Ist die Leertaste gerade losgelassen?
    pub fn space_up(&self) -> bool { crate::platform::space_up() }
    pub fn key_any(&mut self, code: u16, m: Mods) -> bool { if !self.is_top() { return false; } for k in &mut self.keys { if !k.1 && k.0.code == code && k.0.mods == m { k.1 = true; return true; } } false }
    // ---- Scrollen ----------------------------------------------------------------------------
    fn wheel(&mut self, dx: f32, dy: f32, precise: bool, ph: Phase) {
        let m = self.mouse; let horiz = dx.abs() > dy.abs() * 1.5;
        let Some(sh) = self.prev_shits.iter().filter(|s| s.r.has(m)).max_by_key(|s| s.layer).copied() else { return };
        let _ = horiz; let t = self.t; let d = if dy.abs() >= dx.abs() { dy } else { dx };
        let Some(s) = self.scrolls.get_mut(&sh.id) else { return }; s.last = t; self.anim = true;
        if !precise { s.target = (s.target - d * 46.0).clamp(0.0, s.max); s.grab = false; return; }
        match ph { Phase::Began | Phase::Changed => s.touch = true, Phase::Ended | Phase::MomentumEnd => { s.touch = false; } _ => s.touch = false }
        let want = s.off - d;
        if ph == Phase::Momentum { if (want < 0.0 || want > s.max) && s.max > 0.0 { if s.over == 0.0 && s.over_v == 0.0 { s.over_v = -d * 14.0; } s.off = want.clamp(0.0, s.max); } else { s.off = want; } }
        else if s.over != 0.0 && (s.over > 0.0) == (d > 0.0) && s.touch { let o = s.over; s.over -= d * 0.6; if (s.over > 0.0) != (o > 0.0) { s.over = 0.0; } }
        else if want < 0.0 || want > s.max { let c = want.clamp(0.0, s.max); let ex = want - c; s.off = c; if s.touch { s.over += ex * 0.42 / (1.0 + s.over.abs() * 0.02); } }
        else { s.off = want; }
        s.target = s.off;
    }
    /// Beginnt einen Scrollbereich; der Inhalt wird um den Rückgabewert nach oben verschoben gezeichnet.
    pub fn scroll(&mut self, k: Id, r: Rect) -> f32 {
        let f = self.frame; let dt = self.dt; let x = self.d.xf(); let a = x.apply(p2(r.x, r.y));
        self.shits.push(ScrollHit { id: k, r: rect(a.x, a.y, r.w * x.s, r.h * x.s).and(self.d.clip()), layer: self.layer });
        let sc = self.f.scale; let s = self.scrolls.entry(k).or_default(); s.seen = f; s.view = r.h; let mut an = false;
        s.target = s.target.clamp(0.0, s.max);
        if s.off != s.target { let k = 1.0 - (-dt * 18.0).exp(); s.off += (s.target - s.off) * k; if (s.off - s.target).abs() < 0.3 { s.off = s.target; } an = true; }
        if !s.touch && (s.over != 0.0 || s.over_v != 0.0) { let w = 17.0f32; let acc = -w * w * s.over - 2.0 * w * s.over_v; s.over_v += acc * dt; s.over += s.over_v * dt; if s.over.abs() < 0.2 && s.over_v.abs() < 8.0 { s.over = 0.0; s.over_v = 0.0; } an = true; }
        let o = s.off + s.over; if an { self.anim = true; }
        (o * sc).round() / sc
    }
    /// Meldet die Inhaltshöhe und zeichnet den Balken.
    pub fn scroll_end(&mut self, k: Id, r: Rect, content: f32) {
        let t = self.t; let mouse = self.local_mouse(); let mut off = 0.0; let mut max = 0.0; let mut last = 0.0;
        if let Some(s) = self.scrolls.get_mut(&k) { s.max = (content - r.h).max(0.0); if s.off > s.max && !s.touch { s.target = s.max; } off = s.off + s.over; max = s.max; last = s.last; }
        if max < 1.0 { return; }
        let track = rect(r.r() - 12.0, r.y + 6.0, 10.0, r.h - 12.0); let hh = (r.h / content * track.h).max(36.0); let pos = (off / max).clamp(0.0, 1.0) * (track.h - hh);
        let bar = rect(track.x, track.y + pos, track.w, hh); let hk = sub(k, 0x5C); let near = self.over(track);
        let rs = self.hit(hk, bar, Cursor::Arrow);
        if rs.held { let gk = sub(hk, 1); if rs.down { self.vals.insert(gk, (f64::from(mouse.y - bar.y), u64::MAX / 2)); } let g = self.vals.get(&gk).map_or(0.0, |v| v.0 as f32); let y = ((mouse.y - g - track.y) / (track.h - hh).max(1.0)).clamp(0.0, 1.0); if let Some(s) = self.scrolls.get_mut(&k) { s.off = y * s.max; s.target = s.off; s.last = t; } self.anim = true; }
        let recent = t - last < 0.9; if recent { self.anim = true; }
        let vis = self.on(sub(hk, 2), recent || near || rs.held, Sp::FXS); let wide = self.on(sub(hk, 3), near || rs.held, Sp::FAST);
        let w = 4.0 + 3.0 * wide; let c = self.th.on_var.a(0.45 * vis); self.d.rect(rect(bar.r() - w - 1.0, bar.y, w, bar.h), w * 0.5, c);
    }
    pub fn scroll_state(&self, k: Id) -> Scroll { self.scrolls.get(&k).copied().unwrap_or_default() }
    pub fn scroll_to(&mut self, k: Id, y: f32) { let f = self.frame; let s = self.scrolls.entry(k).or_insert(Scroll { seen: f, max: 1e9, ..Default::default() }); s.target = y.max(0.0); self.anim = true; }
    pub fn scroll_reset(&mut self, k: Id) { self.scrolls.remove(&k); }
    pub fn reveal(&mut self, k: Id, y: f32, h: f32) { if let Some(s) = self.scrolls.get(&k).copied() { if y < s.off + 12.0 { self.scroll_to(k, y - 12.0); } else if y + h > s.off + s.view - 12.0 { self.scroll_to(k, (y + h - s.view + 12.0).min(s.max)); } } }
    // ---- Textfokus ----------------------------------------------------------------------------
    pub fn set_focus(&mut self, k: Id) { if self.focus != k { self.focus = k; self.edit = Edit { id: k, fresh: true, blink: self.t, ..Default::default() }; self.anim = true; } }
    pub fn field_seen(&mut self, k: Id) { self.fields.push(k); }
    pub fn cycle_focus(&mut self, back: bool) { let l = &self.prev_fields; if l.is_empty() { return; } let i = l.iter().position(|x| *x == self.focus).unwrap_or(0); let n = l.len(); self.next_focus = l[if back { (i + n - 1) % n } else { (i + 1) % n }]; self.anim = true; }
    pub fn edit_fresh(&mut self) -> bool { std::mem::take(&mut self.edit.fresh) }
    // ---- Text-Kurzformen ----------------------------------------------------------------------
    #[cfg(any(debug_assertions, feature = "probe"))] fn note(&mut self, s: &str, x: f32, base: f32, w: f32) { let p = self.d.xf().apply(p2(x + w * 0.5, base - 4.0)); if self.d.clip().has(p) && !s.is_empty() { self.seen.push((s.to_string(), p)); } }
    #[cfg(not(any(debug_assertions, feature = "probe")))] #[inline(always)] fn note(&mut self, _: &str, _: f32, _: f32, _: f32) {}
    pub fn text(&mut self, s: &str, x: f32, base: f32, stl: Style, c: Col) -> f32 { let l = self.f.line(s, stl); self.note(s, x, base, l.w); self.f.draw(&mut self.d, &l, x, base, c); l.w }
    /// Senkrecht mittig, links bündig, gekürzt.
    pub fn label(&mut self, s: &str, r: Rect, stl: Style, c: Col) -> f32 { let l = self.f.fit(s, stl, r.w); let y = r.cy() + l.cap * 0.5; self.note(s, r.x, y, l.w); self.f.draw(&mut self.d, &l, r.x, y, c); l.w }
    pub fn label_mid(&mut self, s: &str, r: Rect, stl: Style, c: Col) -> f32 { let l = self.f.fit_mid(s, stl, r.w); let y = r.cy() + l.cap * 0.5; self.note(s, r.x, y, l.w); self.f.draw(&mut self.d, &l, r.x, y, c); l.w }
    pub fn label_c(&mut self, s: &str, r: Rect, stl: Style, c: Col) { let l = self.f.fit(s, stl, r.w); let y = r.cy() + l.cap * 0.5; self.note(s, r.cx() - l.w * 0.5, y, l.w); self.f.draw(&mut self.d, &l, r.cx() - l.w * 0.5, y, c); }
    pub fn label_r(&mut self, s: &str, r: Rect, stl: Style, c: Col) -> f32 { let l = self.f.fit(s, stl, r.w); let y = r.cy() + l.cap * 0.5; self.note(s, r.r() - l.w, y, l.w); self.f.draw(&mut self.d, &l, r.r() - l.w, y, c); l.w }
    pub fn width(&mut self, s: &str, stl: Style) -> f32 { self.f.line(s, stl).w }
    /// Fließtext mit Umbruch; liefert die Höhe.
    pub fn para(&mut self, s: &str, x: f32, y: f32, w: f32, stl: Style, lh: f32, c: Col) -> f32 { let ls = self.f.wrap(s, stl, w); for (i, l) in ls.iter().enumerate() { let li = self.f.line(l, stl); if i == 0 { self.note(s, x, y + lh * 0.7, li.w); } let yy = y + lh * i as f32 + lh * 0.5 + li.cap * 0.5; self.f.draw(&mut self.d, &li, x, yy, c); } ls.len() as f32 * lh }
    pub fn para_h(&mut self, s: &str, w: f32, stl: Style, lh: f32) -> f32 { self.f.wrap(s, stl, w).len() as f32 * lh }
    pub fn icon(&mut self, ic: char, c: P2, size: f32, fill: f32, col: Col) { let mut b = [0; 4]; let l = self.f.line(ic.encode_utf8(&mut b), Style { size, weight: 400, fam: Fam::Icon, fill, track: 0.0 }); self.f.draw(&mut self.d, &l, c.x - size * 0.5, c.y + size * 0.5, col); }
    /// Buchstabenwelle: jeder Buchstabe hüpft nacheinander.
    pub fn wave_text(&mut self, s: &str, x: f32, base: f32, stl: Style, w: f32, c: Col, age: f32) { let l = self.f.fit(s, stl, w); self.note(s, x, base, l.w); let on = !self.reduce && age < 0.9; if on { self.anim = true; } let amp = stl.size * 0.28; self.f.draw_with(&mut self.d, &l, x, base, c, |i| { if !on { return (0.0, 0.0); } let t = (age - i as f32 * 0.018) / 0.34; if !(0.0..1.0).contains(&t) { (0.0, 0.0) } else { (0.0, -(t * std::f32::consts::PI).sin() * amp * (1.0 - t * 0.3)) } }); }
    // ---- Druckwelle -----------------------------------------------------------------------------
    pub fn ink(&mut self, k: Id, r: Rect, rad: f32, rs: Resp, c: Col) {
        let hv = self.on(sub(k, 0x10), rs.hover && !rs.held, Sp::FX); if hv > 0.003 { self.d.rect(r, rad, c.a(0.08 * hv)); }
        if rs.down { let m = self.local_mouse(); self.ripples.insert(k, (m, self.t, true)); }
        if let Some((p, t0, held)) = self.ripples.get(&k).copied() {
            if held && !rs.held { self.ripples.insert(k, (p, t0, false)); }
            let age = (self.t - t0) as f32; let grow = 1.0 - (1.0 - (age / 0.45).min(1.0)).powi(3); let fade = self.on(sub(k, 0x20), rs.held || age < 0.18, Sp::FXS);
            if fade < 0.01 && age > 0.4 { self.ripples.remove(&k); } else { self.anim = true; let far = (r.w * r.w + r.h * r.h).sqrt() + 14.0; self.d.ripple(r, rad, p, far * (0.1 + 0.9 * grow), c.a(0.12 * fade)); }
        }
    }
}

