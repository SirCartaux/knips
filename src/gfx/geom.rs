//! Geometrie und Farben.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Rect { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct P2 { pub x: f32, pub y: f32 }
pub fn p2(x: f32, y: f32) -> P2 { P2 { x, y } }
pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect { Rect { x, y, w, h } }

impl Rect {
    pub fn r(&self) -> f32 { self.x + self.w }
    pub fn b(&self) -> f32 { self.y + self.h }
    pub fn cx(&self) -> f32 { self.x + self.w * 0.5 }
    pub fn cy(&self) -> f32 { self.y + self.h * 0.5 }
    pub fn center(&self) -> P2 { p2(self.cx(), self.cy()) }
    pub fn has(&self, p: P2) -> bool { p.x >= self.x && p.x < self.r() && p.y >= self.y && p.y < self.b() }
    pub fn inset(&self, d: f32) -> Rect { self.inset2(d, d) }
    pub fn inset2(&self, dx: f32, dy: f32) -> Rect {
        rect(self.x + dx, self.y + dy, (self.w - 2.0 * dx).max(0.0), (self.h - 2.0 * dy).max(0.0))
    }
    pub fn cut_l(&mut self, w: f32) -> Rect { let w = w.min(self.w); let o = rect(self.x, self.y, w, self.h); self.x += w; self.w -= w; o }
    pub fn cut_r(&mut self, w: f32) -> Rect { let w = w.min(self.w); self.w -= w; rect(self.r(), self.y, w, self.h) }
    pub fn cut_t(&mut self, h: f32) -> Rect { let h = h.min(self.h); let o = rect(self.x, self.y, self.w, h); self.y += h; self.h -= h; o }
    pub fn cut_b(&mut self, h: f32) -> Rect { let h = h.min(self.h); self.h -= h; rect(self.x, self.b(), self.w, h) }
    pub fn off(&self, dx: f32, dy: f32) -> Rect { rect(self.x + dx, self.y + dy, self.w, self.h) }
    pub fn and(&self, o: Rect) -> Rect {
        let x = self.x.max(o.x); let y = self.y.max(o.y);
        rect(x, y, (self.r().min(o.r()) - x).max(0.0), (self.b().min(o.b()) - y).max(0.0))
    }
    pub fn union(&self, o: Rect) -> Rect {
        let x = self.x.min(o.x); let y = self.y.min(o.y);
        rect(x, y, self.r().max(o.r()) - x, self.b().max(o.b()) - y)
    }
    pub fn hits(&self, o: Rect) -> bool { self.x < o.r() && o.x < self.r() && self.y < o.b() && o.y < self.b() }
    /** Nur in der Höhe um die Mitte skaliert. */ pub fn scaled_y(self, f: f32) -> Rect { rect(self.x, self.cy() - self.h * f * 0.5, self.w, self.h * f) } pub fn scaled(&self, s: f32) -> Rect { let (w, h) = (self.w * s, self.h * s); rect(self.cx() - w * 0.5, self.cy() - h * 0.5, w, h) }
    pub fn mid(&self, w: f32, h: f32) -> Rect { rect(self.cx() - w * 0.5, self.cy() - h * 0.5, w, h) }
    pub fn lerp(&self, o: Rect, t: f32) -> Rect { rect(lerp(self.x, o.x, t), lerp(self.y, o.y, t), lerp(self.w, o.w, t), lerp(self.h, o.h, t)) }
}
pub fn lerp(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }
pub fn smooth(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Col { pub r: f32, pub g: f32, pub b: f32, pub a: f32 }
impl Col {
    pub const CLEAR: Col = Col { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };
    pub const WHITE: Col = Col { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
    pub const BLACK: Col = Col { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
    pub fn hex(v: u32) -> Col { Col { r: ((v >> 16) & 255) as f32 / 255.0, g: ((v >> 8) & 255) as f32 / 255.0, b: (v & 255) as f32 / 255.0, a: 1.0 } }
    pub fn a(self, a: f32) -> Col { Col { a: self.a * a, ..self } }
    pub fn mix(self, o: Col, t: f32) -> Col { Col { r: lerp(self.r, o.r, t), g: lerp(self.g, o.g, t), b: lerp(self.b, o.b, t), a: lerp(self.a, o.a, t) } }
    pub fn arr(self) -> [f32; 4] { [self.r, self.g, self.b, self.a] }
    /// Farbe aus OKLCH – Grundlage der tonalen Paletten.
    pub fn oklch(l: f32, c: f32, h: f32) -> Col {
        // Chroma so weit senken, bis die Farbe in sRGB liegt.
        let mut c = c;
        for _ in 0..24 {
            let v = oklch_raw(l, c, h);
            if v.iter().all(|x| (-0.002..=1.002).contains(x)) || c < 0.002 { return Col { r: v[0].clamp(0.0, 1.0), g: v[1].clamp(0.0, 1.0), b: v[2].clamp(0.0, 1.0), a: 1.0 }; }
            c *= 0.92;
        }
        let v = oklch_raw(l, 0.0, h);
        Col { r: v[0].clamp(0.0, 1.0), g: v[1].clamp(0.0, 1.0), b: v[2].clamp(0.0, 1.0), a: 1.0 }
    }
    /// (L, C, H) in OKLCH.
    pub fn to_oklch(self) -> (f32, f32, f32) {
        let f = |x: f32| if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) };
        let (r, g, b) = (f(self.r), f(self.g), f(self.b));
        let l = (0.41222147 * r + 0.53633254 * g + 0.051445995 * b).cbrt();
        let m = (0.2119035 * r + 0.6806995 * g + 0.10739696 * b).cbrt();
        let s = (0.08830246 * r + 0.28171884 * g + 0.6299787 * b).cbrt();
        let (ll, a, bb) = (0.21045426 * l + 0.7936178 * m - 0.004072047 * s, 1.9779985 * l - 2.4285922 * m + 0.4505937 * s, 0.025904037 * l + 0.78277177 * m - 0.80867577 * s);
        (ll, (a * a + bb * bb).sqrt(), bb.atan2(a).to_degrees().rem_euclid(360.0))
    }
}
fn oklch_raw(l: f32, c: f32, h: f32) -> [f32; 3] {
    let (a, b) = (c * h.to_radians().cos(), c * h.to_radians().sin());
    let l_ = (l + 0.39633778 * a + 0.21580376 * b).powi(3);
    let m_ = (l - 0.105561346 * a - 0.06385417 * b).powi(3);
    let s_ = (l - 0.08948418 * a - 1.2914855 * b).powi(3);
    let g = |x: f32| if x <= 0.0031308 { x * 12.92 } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 };
    [g(4.0767417 * l_ - 3.3077116 * m_ + 0.23096994 * s_), g(-1.268438 * l_ + 2.6097574 * m_ - 0.34131938 * s_), g(-0.0041960863 * l_ - 0.7034186 * m_ + 1.7076147 * s_)]
}
