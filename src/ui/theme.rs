//! Material-3-Farbrollen aus einer Ausgangsfarbe (OKLCH-Tonpaletten).
use crate::gfx::Col;
macro_rules! theme { ($($n:ident),*) => {
    #[derive(Clone, Copy, Default, PartialEq)] pub struct Theme { pub dark: bool, $(pub $n: Col),* }
    impl Theme { pub fn mix(&self, o: &Theme, t: f32) -> Theme { Theme { dark: if t > 0.5 { o.dark } else { self.dark }, $($n: self.$n.mix(o.$n, t)),* } } }
}; }
theme!(primary, on_primary, primary_c, on_primary_c, secondary, on_secondary, secondary_c, on_secondary_c, tertiary, on_tertiary, tertiary_c, on_tertiary_c,
    error, on_error, error_c, on_error_c, bg, surface, sc_lowest, sc_low, sc, sc_high, sc_highest, on_surface, on_var, outline, outline_var, inv, on_inv, inv_primary, shadow, scrim, good, good_c, on_good_c, gold, gold_c, on_gold_c);

/// M3-Ton (0–100, L*) in OKLab-Helligkeit.
fn tone(t: f32) -> f32 { let y = if t > 8.0 { ((t + 16.0) / 116.0).powi(3) } else { t / 903.3 }; y.cbrt() }
pub struct Pal { h: f32, c: f32 }
impl Pal {
    pub fn new(h: f32, c: f32) -> Pal { Pal { h, c } }
    pub fn t(&self, t: f32) -> Col { let k = if t > 90.0 { (100.0 - t) / 10.0 * 0.45 + 0.35 } else if t < 20.0 { 0.45 + t / 20.0 * 0.4 } else { 1.0 }; let c = if t >= 85.0 { (self.c * k).min(0.072) } else { self.c * k }; Col::oklch(tone(t), c, self.h) }
}
impl Theme {
    pub fn new(seed: Col, dark: bool) -> Theme {
        let (_, c, h) = seed.to_oklch(); let grey = c < 0.03;
        let p = Pal::new(h, if grey { 0.01 } else { c.max(0.15) }); let s = Pal::new(h, if grey { 0.006 } else { 0.034 }); let t = Pal::new((h + 62.0) % 360.0, if grey { 0.04 } else { 0.12 });
        let n = Pal::new(h, if grey { 0.002 } else { 0.012 }); let nv = Pal::new(h, if grey { 0.004 } else { 0.022 }); let e = Pal::new(27.0, 0.2); let g = Pal::new(150.0, 0.15); let y = Pal::new(80.0, 0.14);
        let pick = |l: f32, d: f32| if dark { d } else { l };
        Theme { dark,
            primary: p.t(pick(42.0, 80.0)), on_primary: p.t(pick(100.0, 20.0)), primary_c: p.t(pick(89.0, 31.0)), on_primary_c: p.t(pick(15.0, 91.0)),
            secondary: s.t(pick(40.0, 80.0)), on_secondary: s.t(pick(100.0, 20.0)), secondary_c: s.t(pick(89.0, 30.0)), on_secondary_c: s.t(pick(15.0, 90.0)),
            tertiary: t.t(pick(42.0, 80.0)), on_tertiary: t.t(pick(100.0, 20.0)), tertiary_c: t.t(pick(89.0, 31.0)), on_tertiary_c: t.t(pick(15.0, 91.0)),
            error: e.t(pick(43.0, 78.0)), on_error: e.t(pick(100.0, 18.0)), error_c: e.t(pick(91.0, 30.0)), on_error_c: e.t(pick(18.0, 91.0)),
            bg: n.t(pick(94.0, 6.0)), surface: n.t(pick(98.5, 10.0)), sc_lowest: n.t(pick(100.0, 5.0)), sc_low: n.t(pick(96.0, 14.5)), sc: n.t(pick(94.0, 17.0)), sc_high: n.t(pick(92.0, 21.0)), sc_highest: n.t(pick(89.5, 26.0)),
            on_surface: n.t(pick(10.0, 91.0)), on_var: nv.t(pick(34.0, 78.0)), outline: nv.t(pick(52.0, 58.0)), outline_var: nv.t(pick(82.0, 30.0)),
            inv: n.t(pick(20.0, 90.0)), on_inv: n.t(pick(95.0, 20.0)), inv_primary: p.t(pick(80.0, 42.0)),
            shadow: Col::BLACK.a(pick(0.16, 0.45)), scrim: Col::BLACK.a(pick(0.34, 0.55)),
            good: g.t(pick(45.0, 78.0)), good_c: g.t(pick(90.0, 28.0)), on_good_c: g.t(pick(20.0, 90.0)), gold: y.t(pick(50.0, 80.0)), gold_c: y.t(pick(91.0, 30.0)), on_gold_c: y.t(pick(22.0, 91.0)) }
    }
    /// Harmonisch eingefärbte Fläche und Schrift für beliebige Kennfarben (Tags, Ordner).
    pub fn tint(&self, c: Col) -> (Col, Col, Col) { let (_, ch, h) = c.to_oklch(); let p = Pal::new(h, ch.clamp(0.02, 0.095)); if self.dark { (p.t(28.0), p.t(90.0), p.t(75.0)) } else { (p.t(90.0), p.t(20.0), p.t(52.0)) } }
}
