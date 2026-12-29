//! Textsatz: Das System formt und rastert (macOS: CoreText, sonst swash), der eigene Atlas hält die Glyphen.
use super::{draw::*, geom::*, schrift::Back};
use std::{collections::HashMap, hash::{Hash, Hasher}, rc::Rc};

pub const ATLAS: usize = 2048;
pub const CATLAS: usize = 1024;
pub const COLOR_ATLAS_TEX: Tex = 1;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Fam { Sans, Icon }
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Style { pub size: f32, pub weight: u16, pub fam: Fam, pub fill: f32, pub track: f32 }
pub fn st(size: f32, weight: u16) -> Style { Style { size, weight, fam: Fam::Sans, fill: 0.0, track: 0.0 } }
impl Style {
    pub fn track(self, t: f32) -> Style { Style { track: t, ..self } }
    pub fn key(&self) -> FKey { FKey { fam: self.fam, weight: self.weight, fill: (self.fill * 8.0).round() as u8 } }
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct FKey { pub fam: Fam, pub weight: u16, pub fill: u8 }
#[derive(Clone, Copy)]
pub struct Gl { pub font: u32, pub g: u16, pub x: f32, pub y: f32, pub color: bool }
pub struct Line { pub gl: Vec<Gl>, pub w: f32, pub asc: f32, pub desc: f32, pub cap: f32, pub size: f32, /// (Byte-Index, x)
    pub carets: Vec<(usize, f32)> }
impl Line {
    pub fn x_at(&self, byte: usize) -> f32 { self.carets.iter().rev().find(|c| c.0 <= byte).map_or(0.0, |c| c.1) }
    pub fn byte_at(&self, x: f32) -> usize { self.carets.iter().min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs())).map_or(0, |c| c.0) }
}
#[derive(Clone, Copy)]
struct Slot { uv: [f32; 4], ox: f32, oy: f32, w: f32, h: f32 }
struct Shelf { x: usize, y: usize, h: usize }
/// Gerastertes Zeichen: linke obere Ecke zur Grundlinie, einfarbig (1 Byte) oder bunt (RGBA, vormultipliziert).
pub struct Bitmap { pub x: f32, pub y: f32, pub w: usize, pub h: usize, pub px: Vec<u8> }

pub struct Fonts {
    back: Back,
    lines: HashMap<u64, (Rc<Line>, u64)>, wraps: HashMap<u64, (Rc<Vec<String>>, u64)>,
    slots: HashMap<(u32, u16, u32, u8), Option<Slot>>, shelf: Shelf, cshelf: Shelf,
    pub px: Vec<u8>, pub cpx: Vec<u8>, pub dirty: Option<(usize, usize)>, pub cdirty: bool,
    pub scale: f32, tick: u64, pub full: bool, spent: f64, spent_line: f64, pub late: bool, warm: usize,
    /// Ohne Zeitbudget (PDF): Es muss jedes Zeichen da sein.
    pub exact: bool,
}
impl Fonts {
    /// Platzhalter für Fenster, die gerade nicht zeichnen.
    pub fn empty() -> Fonts { Self::make_new(Back::empty(), 0, 0) }
    pub fn new() -> Fonts { Self::make_new(Back::new(), ATLAS * ATLAS, CATLAS * CATLAS * 4) }
    fn make_new(back: Back, a: usize, c: usize) -> Fonts {
        Fonts { back,
            lines: HashMap::new(), wraps: HashMap::new(), slots: HashMap::new(), shelf: Shelf { x: 1, y: 1, h: 0 }, cshelf: Shelf { x: 1, y: 1, h: 0 }, px: vec![0; a], cpx: vec![0; c], dirty: None, cdirty: false, scale: 2.0, tick: 0, full: false, spent: 0.0, spent_line: 0.0, late: false, warm: 0, exact: false }
    }
    pub fn line(&mut self, text: &str, s: Style) -> Rc<Line> {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        text.hash(&mut h); s.key().hash(&mut h); s.size.to_bits().hash(&mut h); s.track.to_bits().hash(&mut h);
        let key = h.finish(); let t = self.tick;
        if let Some(l) = self.lines.get_mut(&key) { l.1 = t; return l.0.clone(); }
        // Auch neue Zeilen haben ein Zeitbudget: Darüber hinaus steht ein Bild lang ein leerer Platzhalter gleicher Größenordnung.
        if !self.exact && self.spent_line > 0.003 && text.len() > 1 { self.late = true; let c = s.size * 0.52; let n = text.chars().count() as f32; let mut carets: Vec<(usize, f32)> = text.char_indices().enumerate().map(|(i, (b, _))| (b, i as f32 * c)).collect(); carets.push((text.len(), n * c)); return Rc::new(Line { gl: vec![], w: n * c, asc: s.size * 0.95, desc: s.size * 0.25, cap: s.size * 0.7, size: s.size, carets }); }
        let t0 = crate::ffi::now(); let l = Rc::new(self.back.shape(text, s)); self.spent_line += crate::ffi::now() - t0; self.lines.insert(key, (l.clone(), t)); l
    }
    /// Kürzt mit Auslassungspunkten auf die Breite.
    pub fn fit(&mut self, text: &str, s: Style, w: f32) -> Rc<Line> {
        let l = self.line(text, s); if l.w <= w + 0.5 { return l; }
        let e = self.line("…", s).w; let mut cut = 0;
        for (b, x) in &l.carets { if *x + e <= w { cut = *b; } else { break; } }
        let t = format!("{}…", text[..cut].trim_end()); self.line(&t, s)
    }
    /// Kürzt in der Mitte – für Dateinamen, damit die Endung sichtbar bleibt.
    pub fn fit_mid(&mut self, text: &str, s: Style, w: f32) -> Rc<Line> {
        let l = self.line(text, s); if l.w <= w + 0.5 { return l; }
        let e = self.line("…", s).w; let half = (w - e).max(0.0); let mut a = 0; let mut b = text.len();
        for (i, x) in &l.carets { if *x <= half * 0.6 { a = *i; } }
        for (i, x) in l.carets.iter().rev() { if l.w - *x <= half * 0.4 { b = *i; } }
        let t = format!("{}…{}", &text[..a], &text[b.max(a)..]); self.line(&t, s)
    }
    pub fn wrap(&mut self, text: &str, s: Style, w: f32) -> Rc<Vec<String>> {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (text, s.weight, s.size.to_bits(), (w * 2.0) as i32, s.key()).hash(&mut h); let key = h.finish(); let t = self.tick;
        if let Some(l) = self.wraps.get_mut(&key) { l.1 = t; return l.0.clone(); }
        let mut out = vec![];
        for para in text.split('\n') {
            let l = self.back.shape(para, s); if l.w <= w { out.push(para.to_string()); continue; }
            let (mut start, mut last, mut x0) = (0usize, 0usize, 0f32);
            for (i, (b, x)) in l.carets.iter().enumerate() {
                if i > 0 && para[..*b].ends_with([' ', '-', '/']) && *x - x0 <= w + 4.0 { last = *b; }
                if *x - x0 > w && *b > start {
                    let cut = if last > start { last } else { l.carets[i - 1].0.max(start + para[start..].chars().next().map_or(1, char::len_utf8)) };
                    out.push(para[start..cut].trim_end().to_string()); start = cut; last = cut; x0 = l.x_at(cut);
                }
            }
            if start < para.len() { out.push(para[start..].to_string()); }
        }
        let r = Rc::new(out); self.wraps.insert(key, (r.clone(), t)); r
    }
    /// Bereitet die gebräuchlichen Schnitte häppchenweise vor (CoreText braucht für jeden neuen Schnitt rund eine halbe
    /// Millisekunde), damit der erste Aufruf einer Ansicht kein Bild kostet. false = noch nicht fertig.
    pub fn warm(&mut self, budget: f64) -> bool {
        const S: [(f32, u16); 56] = [(14.0, 600), (12.5, 450), (13.0, 600), (13.5, 600), (13.5, 500), (14.0, 500), (14.0, 700), (13.0, 450), (12.0, 600), (12.5, 600), (14.5, 600), (12.0, 450), (13.0, 500), (11.5, 450), (18.0, 700), (22.0, 700), (15.0, 600), (14.0, 450), (13.5, 450), (12.5, 500), (12.0, 500), (26.0, 700), (17.0, 700), (15.0, 450), (14.5, 650), (12.5, 700), (24.0, 700), (20.0, 700), (15.0, 650), (13.5, 700), (13.0, 700), (13.0, 550), (11.5, 550), (11.0, 600), (48.0, 700), (38.0, 700), (36.0, 700), (32.0, 700), (29.0, 700), (28.0, 700), (27.0, 700), (21.0, 700), (16.0, 700), (16.0, 600), (15.5, 650), (15.0, 700), (15.0, 500), (14.5, 700), (13.0, 650), (12.0, 700), (12.0, 550), (11.5, 700), (11.5, 600), (24.0, 600), (11.0, 450), (18.0, 600)];
        const T: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyzäöüÄÖÜß0123456789.,:-–·%€()"; let t0 = crate::ffi::now(); let sc = self.scale; let n = S.len();
        while self.warm < n + 16 { if crate::ffi::now() - t0 > budget { return false; } let i = self.warm; self.warm += 1; self.spent_line = 0.0; if i < n { self.line(T, st(S[i].0, S[i].1)); if i == 1 { self.line("⌘⇧⌥⌫↩…„“", st(12.5, 450)); } } else { let s = st(S[i - n].0, S[i - n].1); let l = self.line(T, s); for g in &l.gl { self.spent = 0.0; let _ = self.slot(g, l.size * sc, 0); } } }
        true
    }
    pub fn tick(&mut self) {
        self.tick += 1; self.spent = 0.0; self.spent_line = 0.0; self.late = false;
        if self.tick % 600 == 0 { let t = self.tick; self.lines.retain(|_, v| t - v.1 < 900); self.wraps.retain(|_, v| t - v.1 < 900); }
        if self.full { self.full = false; self.slots.clear(); self.px.fill(0); self.cpx.fill(0); self.shelf = Shelf { x: 1, y: 1, h: 0 }; self.cshelf = Shelf { x: 1, y: 1, h: 0 }; self.dirty = Some((0, ATLAS)); self.cdirty = true; }
    }
    fn slot(&mut self, gl: &Gl, px_size: f32, sub: u8) -> Option<Slot> {
        let q = (px_size * 8.0).round() as u32; let key = (gl.font, gl.g, q, sub);
        if let Some(s) = self.slots.get(&key) { return *s; }
        // Neue Zeichen kosten Zeit. Je Bild höchstens 2,5 ms; was fehlt, kommt mit dem nächsten Bild (Ansichten blenden dann noch ein).
        if self.spent > 0.0025 { self.late = true; return (0..4u8).find_map(|n| self.slots.get(&(gl.font, gl.g, q, n)).copied().flatten()); }
        let t0 = crate::ffi::now(); let s = self.make_slot(gl, px_size, sub, key); self.spent += crate::ffi::now() - t0; s
    }
    fn make_slot(&mut self, gl: &Gl, px_size: f32, sub: u8, key: (u32, u16, u32, u8)) -> Option<Slot> {
        let Some(b) = self.back.glyph(gl, px_size, sub) else { self.slots.insert(key, None); return None }; let (w, h) = (b.w, b.h);
        let (shelf, dim) = if gl.color { (&mut self.cshelf, CATLAS) } else { (&mut self.shelf, ATLAS) };
        if w + 2 > dim || h + 2 > dim { self.slots.insert(key, None); return None; }
        if shelf.x + w + 1 > dim { shelf.y += shelf.h + 1; shelf.x = 1; shelf.h = 0; }
        if shelf.y + h + 1 > dim { self.full = true; return None; }
        let (ax, ay) = (shelf.x, shelf.y); shelf.x += w + 1; shelf.h = shelf.h.max(h);
        let bpp = if gl.color { 4 } else { 1 }; let dst = if gl.color { &mut self.cpx } else { &mut self.px };
        for r in 0..h { let d = ((ay + r) * dim + ax) * bpp; dst[d..d + w * bpp].copy_from_slice(&b.px[r * w * bpp..(r + 1) * w * bpp]); }
        if gl.color { self.cdirty = true; } else { let (a, b) = self.dirty.unwrap_or((ay, ay + h)); self.dirty = Some((a.min(ay), b.max(ay + h))); }
        let d = dim as f32; let s = Slot { uv: [ax as f32 / d, ay as f32 / d, (ax + w) as f32 / d, (ay + h) as f32 / d], ox: b.x, oy: b.y, w: w as f32, h: h as f32 };
        self.slots.insert(key, Some(s)); Some(s)
    }
    /// Zeichnet eine Zeile; `y` ist die Grundlinie.
    pub fn draw(&mut self, d: &mut Draw, l: &Line, x: f32, y: f32, c: Col) { self.draw_with(d, l, x, y, c, |_| (0.0, 0.0)); }
    pub fn draw_with(&mut self, d: &mut Draw, l: &Line, x: f32, y: f32, c: Col, f: impl Fn(usize) -> (f32, f32)) {
        if !d.visible(rect(x - 4.0, y - l.asc - 12.0, l.w + 8.0, l.asc + l.desc + 24.0)) { return; }
        let sc = self.scale; let xf = d.xf(); let straight = xf.rot == 0.0 && (xf.s - 1.0).abs() < 1e-4;
        for (i, g) in l.gl.iter().enumerate() {
            let (dx, dy) = f(i); let (gx, gy) = (x + g.x + dx, y - g.y + dy);
            if straight {
                let w = xf.apply(p2(gx, gy)); let px = w.x * sc; let st = if sc >= 2.0 { 2.0 } else { 4.0 }; let ix = (px * st).round() / st; let bx = ix.floor(); let sub = ((ix - bx) * 4.0) as u8;
                let py = if dy == 0.0 { (w.y * sc).round() } else { w.y * sc };
                if let Some(s) = self.slot(g, l.size * sc, sub) {
                    let r = rect((bx + s.ox) / sc - xf.tx, (py + s.oy) / sc - xf.ty, s.w / sc, s.h / sc); self.quad(d, r, s, g.color, c);
                }
            } else if let Some(s) = self.slot(g, l.size * sc, 0) {
                let r = rect(gx + s.ox / sc, gy + s.oy / sc, s.w / sc, s.h / sc);
                if xf.rot == 0.0 { self.quad(d, r, s, g.color, c); }
                else { let m = r.center(); d.push_xf(Xf::mv(m.x, m.y)); self.quad(d, rect(-r.w * 0.5, -r.h * 0.5, r.w, r.h), s, g.color, c); d.pop_xf(); }
            }
        }
    }
    fn quad(&self, d: &mut Draw, r: Rect, s: Slot, color: bool, c: Col) {
        if color { d.image(COLOR_ATLAS_TEX, r, 0.0, s.uv, c.a); } else { d.emit(2, r, [0.0; 4], c, Col::CLEAR, [0.0; 4], s.uv, 0.0, 0); }
    }
}
