//! Zeichenliste: Alles, was sichtbar wird, landet als Instanz in einem einzigen Puffer.
use super::geom::*;
pub type Tex = u64;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Inst { pub rect: [f32; 4], pub radii: [f32; 4], pub c1: [f32; 4], pub c2: [f32; 4], pub p: [f32; 4], pub uv: [f32; 4], pub clip: [f32; 4], pub x: [f32; 4] }
#[derive(Clone, Copy)]
pub struct Batch { pub tex: Tex, pub start: u32, pub n: u32 }
/// Ähnlichkeitsabbildung: p' = R(rot)·s·p + t
#[derive(Clone, Copy, Debug)]
pub struct Xf { pub s: f32, pub rot: f32, pub tx: f32, pub ty: f32 }
impl Xf {
    pub const ID: Xf = Xf { s: 1.0, rot: 0.0, tx: 0.0, ty: 0.0 };
    pub fn apply(&self, p: P2) -> P2 {
        if self.rot == 0.0 { return p2(p.x * self.s + self.tx, p.y * self.s + self.ty); }
        let (s, c) = self.rot.sin_cos();
        p2((p.x * c - p.y * s) * self.s + self.tx, (p.x * s + p.y * c) * self.s + self.ty)
    }
    pub fn inv(&self, p: P2) -> P2 {
        let (x, y) = ((p.x - self.tx) / self.s.max(1e-5), (p.y - self.ty) / self.s.max(1e-5));
        if self.rot == 0.0 { return p2(x, y); }
        let (s, c) = (-self.rot).sin_cos();
        p2(x * c - y * s, x * s + y * c)
    }
    pub fn then(&self, inner: Xf) -> Xf { let t = self.apply(p2(inner.tx, inner.ty)); Xf { s: self.s * inner.s, rot: self.rot + inner.rot, tx: t.x, ty: t.y } }
    /// Skalierung und Drehung um einen Punkt.
    pub fn about(c: P2, s: f32, rot: f32) -> Xf { let r = Xf { s, rot, tx: 0.0, ty: 0.0 }.apply(c); Xf { s, rot, tx: c.x - r.x, ty: c.y - r.y } }
    pub fn mv(dx: f32, dy: f32) -> Xf { Xf { s: 1.0, rot: 0.0, tx: dx, ty: dy } }
}
/// Formen aus dem M3-Expressive-Formensatz als (Zacken, Tiefe).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shape(pub f32, pub f32);
impl Shape {
    pub const CIRCLE: Shape = Shape(0.0, 0.0);
    pub const COOKIE4: Shape = Shape(4.0, 0.075);
    pub const COOKIE6: Shape = Shape(6.0, 0.055);
    pub const COOKIE9: Shape = Shape(9.0, 0.04);
    pub const COOKIE12: Shape = Shape(12.0, 0.032);
    pub const SUNNY: Shape = Shape(8.0, 0.075);
    pub const CLOVER: Shape = Shape(4.0, 0.14);
    pub const OVAL: Shape = Shape(2.0, 0.14);
    pub const LOADER: [Shape; 7] = [Shape::SUNNY, Shape::COOKIE9, Shape(5.0, 0.07), Shape::OVAL, Shape(8.0, 0.045), Shape::COOKIE4, Shape::CLOVER];
}
pub struct Draw { pub insts: Vec<Inst>, pub batches: Vec<Batch>, xf: Vec<Xf>, clips: Vec<(Rect, f32)>, alpha: Vec<f32>, cur_tex: Tex }
impl Default for Draw { fn default() -> Self { Draw { insts: Vec::with_capacity(8192), batches: vec![], xf: vec![Xf::ID], clips: vec![(rect(-1e5, -1e5, 2e5, 2e5), 0.0)], alpha: vec![1.0], cur_tex: 0 } } }
impl Draw {
    pub fn begin(&mut self) { self.insts.clear(); self.batches.clear(); self.xf.truncate(1); self.clips.truncate(1); self.alpha.truncate(1); self.cur_tex = 0; }
    pub fn xf(&self) -> Xf { *self.xf.last().unwrap() }
    pub fn push_xf(&mut self, x: Xf) { let n = self.xf().then(x); self.xf.push(n); }
    pub fn pop_xf(&mut self) { if self.xf.len() > 1 { self.xf.pop(); } }
    pub fn push_alpha(&mut self, a: f32) { let n = self.alpha() * a.clamp(0.0, 1.0); self.alpha.push(n); }
    pub fn pop_alpha(&mut self) { if self.alpha.len() > 1 { self.alpha.pop(); } }
    pub fn alpha(&self) -> f32 { *self.alpha.last().unwrap() }
    pub fn clip(&self) -> Rect { self.clips.last().unwrap().0 }
    pub fn push_clip(&mut self, r: Rect, radius: f32) {
        let x = self.xf(); let a = x.apply(p2(r.x, r.y));
        let w = if x.rot == 0.0 { rect(a.x, a.y, r.w * x.s, r.h * x.s) } else { self.clip() };
        let (pr, prad) = *self.clips.last().unwrap(); let n = pr.and(w);
        // Rundung nur behalten, wenn die neue Fläche die engere ist.
        let same = |a: Rect, b: Rect| (a.x - b.x).abs().max((a.y - b.y).abs()).max((a.w - b.w).abs()).max((a.h - b.h).abs()) < 0.01;
        let rad = if same(n, w) { radius * x.s } else if same(n, pr) { prad } else { radius.min(prad) * x.s };
        self.clips.push((n, rad.min(n.w * 0.5).min(n.h * 0.5)));
    }
    pub fn pop_clip(&mut self) { if self.clips.len() > 1 { self.clips.pop(); } }
    /// Liegt das Rechteck (lokal) überhaupt im sichtbaren Bereich?
    pub fn visible(&self, r: Rect) -> bool { let x = self.xf(); if x.rot != 0.0 { return true; } let a = x.apply(p2(r.x, r.y)); rect(a.x, a.y, r.w * x.s, r.h * x.s).hits(self.clip()) }
    #[allow(clippy::too_many_arguments)]
    pub fn emit(&mut self, kind: u8, r: Rect, radii: [f32; 4], c1: Col, c2: Col, p: [f32; 4], uv: [f32; 4], soft: f32, tex: Tex) {
        let x = self.xf(); let al = self.alpha();
        if al <= 0.002 || (c1.a <= 0.0 && c2.a <= 0.0) || r.w < 0.0 || r.h < 0.0 { return; }
        let c = x.apply(r.center()); let (w, h) = (r.w * x.s, r.h * x.s);
        let (clip, cr) = *self.clips.last().unwrap();
        let ext = if x.rot == 0.0 { rect(c.x - w * 0.5, c.y - h * 0.5, w, h) } else { let d = (w * w + h * h).sqrt(); rect(c.x - d * 0.5, c.y - d * 0.5, d, d) };
        if !ext.inset(-soft - 2.0).hits(clip) { return; }
        if tex != 0 && tex != self.cur_tex { self.cur_tex = tex; self.batches.push(Batch { tex, start: self.insts.len() as u32, n: 0 }); }
        if self.batches.is_empty() { self.batches.push(Batch { tex: 0, start: 0, n: 0 }); }
        self.batches.last_mut().unwrap().n += 1;
        let m = (w.min(h) * 0.5).max(0.0);
        self.insts.push(Inst { rect: [c.x - w * 0.5, c.y - h * 0.5, w, h], radii: radii.map(|v| (v * x.s).min(m)), c1: c1.a(al).arr(), c2: c2.a(al).arr(), p, uv, clip: [clip.x, clip.y, clip.w, clip.h], x: [cr, kind as f32, x.rot, soft * x.s] });
    }
    pub fn rect(&mut self, r: Rect, rad: f32, c: Col) { self.emit(0, r, [rad; 4], c, Col::CLEAR, [0.0; 4], [0.0; 4], 0.0, 0); }
    pub fn rrect(&mut self, r: Rect, rad: [f32; 4], c: Col) { self.emit(0, r, rad, c, Col::CLEAR, [0.0; 4], [0.0; 4], 0.0, 0); }
    /// dir: 1 = senkrecht, 2 = waagerecht, 3 = radial
    pub fn grad(&mut self, r: Rect, rad: f32, a: Col, b: Col, dir: u8) { self.emit(0, r, [rad; 4], a, b, [0.0, dir as f32, 0.0, 0.0], [0.0; 4], 0.0, 0); }
    pub fn border(&mut self, r: Rect, rad: f32, w: f32, fill: Col, line: Col) { let s = self.xf().s; self.emit(0, r, [rad; 4], fill, line, [w * s, 0.0, 0.0, 0.0], [0.0; 4], 0.0, 0); }
    pub fn border4(&mut self, r: Rect, rad: [f32; 4], w: f32, fill: Col, line: Col) { let s = self.xf().s; self.emit(0, r, rad, fill, line, [w * s, 0.0, 0.0, 0.0], [0.0; 4], 0.0, 0); }
    pub fn shadow(&mut self, r: Rect, rad: f32, blur: f32, dy: f32, c: Col) { self.emit(1, r.off(0.0, dy), [rad; 4], c, Col::CLEAR, [0.0; 4], [0.0; 4], blur, 0); }
    /// Weicher Schatten, der den durchsichtigen Stellen des Bildes folgt.
    pub fn image_shadow(&mut self, tex: Tex, r: Rect, blur: f32, c: Col) { self.emit(9, r, [0.0; 4], c, Col::CLEAR, [0.0; 4], [0.0, 0.0, 1.0, 1.0], blur, tex); }
    pub fn image(&mut self, tex: Tex, r: Rect, rad: f32, uv: [f32; 4], a: f32) { self.emit(3, r, [rad; 4], Col::WHITE.a(a), Col::CLEAR, [0.0; 4], uv, 0.0, tex); }
    pub fn image_shape(&mut self, tex: Tex, r: Rect, sh: Shape, uv: [f32; 4], a: f32) { self.emit(3, r, [r.w.min(r.h) * 0.5; 4], Col::WHITE.a(a), Col::CLEAR, [sh.0, sh.1, 0.0, 0.0], uv, 0.0, tex); }
    pub fn blob(&mut self, c: P2, radius: f32, a: Shape, b: Shape, t: f32, rot: f32, col: Col) {
        self.push_xf(Xf::about(c, 1.0, rot));
        self.emit(4, rect(c.x - radius, c.y - radius, radius * 2.0, radius * 2.0), [0.0; 4], col, Col::CLEAR, [a.0, a.1, b.0, b.1], [t, 0.0, 0.0, 0.0], 0.0, 0);
        self.pop_xf();
    }
    /// Wellenlinie zwischen x0 und x1 (Punkte ab linkem Rand von r).
    #[allow(clippy::too_many_arguments)]
    pub fn wave(&mut self, r: Rect, amp: f32, len: f32, phase: f32, thick: f32, x0: f32, x1: f32, c: Col) { let s = self.xf().s; self.emit(5, r, [0.0; 4], c, Col::CLEAR, [amp * s, len * s, phase, thick * s], [x0 * s, x1 * s, 0.0, 0.0], 0.0, 0); }
    #[allow(clippy::too_many_arguments)]
    pub fn arc(&mut self, c: P2, radius: f32, thick: f32, a0: f32, sweep: f32, wave: f32, waves: f32, phase: f32, col: Col) {
        let s = self.xf().s; self.emit(6, rect(c.x - radius, c.y - radius, radius * 2.0, radius * 2.0), [0.0; 4], col, Col::CLEAR, [thick * s, a0, sweep.max(0.001), wave * s], [waves, phase, 0.0, 0.0], 0.0, 0);
    }
    pub fn line(&mut self, a: P2, b: P2, thick: f32, c: Col, dash: f32, phase: f32) {
        let r = rect(a.x.min(b.x), a.y.min(b.y), (a.x - b.x).abs(), (a.y - b.y).abs()).inset(-thick); let m = r.center(); let s = self.xf().s;
        self.emit(7, r, [0.0; 4], c, Col::CLEAR, [thick * s, dash * s, phase * s, 0.0], [(a.x - m.x) * s, (a.y - m.y) * s, (b.x - m.x) * s, (b.y - m.y) * s], 0.0, 0);
    }
    pub fn ripple(&mut self, r: Rect, rad: f32, at: P2, radius: f32, c: Col) { let s = self.xf().s; let m = r.center(); self.emit(8, r, [rad; 4], c, Col::CLEAR, [0.0; 4], [(at.x - m.x) * s, (at.y - m.y) * s, radius * s, 14.0 * s], 0.0, 0); }
}
