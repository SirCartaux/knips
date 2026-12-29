//! M3-Expressive-Bausteine: Formwechsel beim Drücken, Federn, Wellen-Fortschritt.
use super::*;
use crate::gfx::icons as ic;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind { Filled, Tonal, Outlined, Text, Elevated, Danger, Tertiary }
impl Ui {
    fn btn_cols(&self, k: Kind, en: bool) -> (Col, Col) {
        let t = &self.th; if !en { return (if k == Kind::Text || k == Kind::Outlined { Col::CLEAR } else { t.on_surface.a(0.10) }, t.on_surface.a(0.38)); }
        match k { Kind::Filled => (t.primary, t.on_primary), Kind::Tonal => (t.secondary_c, t.on_secondary_c), Kind::Outlined => (Col::CLEAR, t.on_var), Kind::Text => (Col::CLEAR, t.primary), Kind::Elevated => (t.sc_low, t.primary), Kind::Danger => (t.error, t.on_error), Kind::Tertiary => (t.tertiary_c, t.on_tertiary_c) }
    }
    pub fn btn_w(&mut self, label: &str, icon: Option<char>) -> f32 { self.width(label, st(14.0, 600)) + if icon.is_some() { 24.0 + 16.0 + 26.0 } else { 44.0 } }
    pub fn btn(&mut self, k: Id, r: Rect, label: &str, icon: Option<char>, kind: Kind) -> bool { self.btn_en(k, r, label, icon, kind, true) }
    pub fn btn_en(&mut self, k: Id, r: Rect, label: &str, icon: Option<char>, kind: Kind, en: bool) -> bool {
        let rs = if en { self.hit(k, r, Cursor::Hand) } else { Resp::default() }; let (bg, fg) = self.btn_cols(kind, en);
        let p = self.on(k, rs.held, Sp::FAST); let h = self.on(sub(k, 1), rs.hover, Sp::FXS); let rad = lerp(r.h * 0.5, r.h * 0.22, p).max(2.0);
        let rr = r.inset2(-1.5 * p, 0.0);
        if en && (kind == Kind::Elevated || h > 0.01 && matches!(kind, Kind::Filled | Kind::Tonal | Kind::Danger | Kind::Tertiary)) { let c = self.th.shadow.a(if kind == Kind::Elevated { 0.8 } else { h }); self.d.shadow(rr, rad, 6.0, 2.0, c); }
        if kind == Kind::Outlined { let c = self.th.outline_var; self.d.border(rr, rad, 1.0, bg, c); } else if bg.a > 0.0 { self.d.rect(rr, rad, bg); }
        self.ink(k, rr, rad, rs, fg);
        let w = self.width(label, st(14.0, 600)); let iw = if icon.is_some() { 26.0 } else { 0.0 }; let tw = (w + iw).min(r.w - 12.0); let mut x = r.cx() - tw * 0.5;
        if let Some(i) = icon { let wig = if self.reduce { 0.0 } else { self.spring(sub(k, 2), if rs.hover { 1.0 } else { 0.0 }, Sp::BOUNCY) }; self.d.push_xf(Xf::about(p2(x + 9.0, r.cy()), 1.0 + 0.10 * wig, 0.0)); self.icon(i, p2(x + 9.0, r.cy()), 19.0, h, fg); self.d.pop_xf(); x += iw; }
        self.label(label, rect(x, r.y, r.r() - x - 6.0, r.h), st(14.0, 600), fg); rs.click
    }
    /// Symbolknopf; gewählt = kantiger und gefüllt.
    pub fn ibtn(&mut self, k: Id, r: Rect, icon: char, kind: Kind, sel: bool, tip: &str) -> Resp {
        let rs = self.hit(k, r, Cursor::Hand); let (mut bg, mut fg) = self.btn_cols(kind, true); if kind == Kind::Text { fg = self.th.on_var; }
        let s = self.on(sub(k, 3), sel, Sp::STD); let p = self.on(k, rs.held, Sp::FAST);
        bg = bg.mix(self.th.primary, s.clamp(0.0, 1.0)); if s > 0.01 { bg.a = bg.a.max(s.min(1.0)); } fg = fg.mix(self.th.on_primary, s.clamp(0.0, 1.0));
        let rad = lerp(r.h * 0.5, r.h * 0.28, s.max(p).clamp(0.0, 1.0)); let rr = r.scaled(1.0 - 0.06 * p);
        if bg.a > 0.001 { if kind == Kind::Outlined && s < 0.5 { let c = self.th.outline_var; self.d.border(rr, rad, 1.0, bg, c); } else { self.d.rect(rr, rad, bg); } } else if kind == Kind::Outlined { let c = self.th.outline_var; self.d.border(rr, rad, 1.0, Col::CLEAR, c); }
        self.ink(k, rr, rad, rs, fg); let hv = self.spring(sub(k, 4), if rs.hover { 1.0 } else { 0.0 }, Sp::BOUNCY); let c = r.center();
        self.d.push_xf(Xf::about(c, 1.0 + 0.09 * hv - 0.08 * p, 0.0)); self.icon(icon, c, (r.h * 0.52).clamp(14.0, 28.0), s.clamp(0.0, 1.0), fg); self.d.pop_xf();
        if !tip.is_empty() { self.tooltip(k, r, tip); } rs
    }
    pub fn chip_w(&mut self, label: &str, icon: bool) -> f32 { self.width(label, st(13.0, 500)) + 24.0 + if icon { 22.0 } else { 0.0 } }
    pub fn chip(&mut self, k: Id, r: Rect, label: &str, icon: Option<char>, sel: bool) -> Resp {
        let rs = self.hit(k, r, Cursor::Hand); let s = self.on(k, sel, Sp::STD); let p = self.on(sub(k, 1), rs.held, Sp::FAST); let t = self.th;
        let rad = lerp(9.0, r.h * 0.5, s.clamp(0.0, 1.0)) - 3.0 * p; let bg = t.sc_low.a(0.0).mix(t.secondary_c, s.clamp(0.0, 1.0)); let fg = t.on_var.mix(t.on_secondary_c, s.clamp(0.0, 1.0));
        self.d.border(r, rad, 1.0, bg, t.outline_var.a(1.0 - s.clamp(0.0, 1.0))); self.ink(k, r, rad, rs, fg);
        let mut x = r.x + 12.0; if let Some(i) = icon { self.icon(i, p2(x + 7.0, r.cy()), 17.0, s, fg); x += 22.0; }
        self.label(label, rect(x, r.y, r.r() - x - 8.0, r.h), st(13.0, if sel { 600 } else { 500 }), fg); rs
    }
    /// Verbundene Knopfgruppe; die gewählte Taste wird rund und drückt die Nachbarn zur Seite.
    pub fn seg(&mut self, k: Id, r: Rect, items: &[(Option<char>, &str)], sel: usize) -> Option<usize> {
        let n = items.len(); let gap = 3.0; let mut out = None; let mut ws = vec![];
        for (i, _) in items.iter().enumerate() { let q = id((k, i)); let held = self.press.is_some_and(|p| p.id == q); ws.push(1.0 + 0.10 * self.on(sub(q, 5), i == sel, Sp::FAST) + 0.12 * self.on(sub(q, 6), held, Sp::FAST)); }
        let tot: f32 = ws.iter().sum(); let av = r.w - gap * (n as f32 - 1.0); let mut x = r.x; let t = self.th;
        for (i, (icn, lab)) in items.iter().enumerate() {
            let q = id((k, i)); let w = av * ws[i] / tot; let b = rect(x, r.y, w, r.h); x += w + gap; let rs = self.hit(q, b, Cursor::Hand); let s = self.on(q, i == sel, Sp::STD).clamp(0.0, 1.0);
            let full = r.h * 0.5; let inner = lerp(7.0, full, s); let rad = [if i == 0 { full } else { inner }, if i == n - 1 { full } else { inner }, if i == n - 1 { full } else { inner }, if i == 0 { full } else { inner }];
            let bg = t.sc_highest.mix(t.primary, s); let fg = t.on_var.mix(t.on_primary, s); self.d.rrect(b, rad, bg); self.ink(q, b, inner, rs, fg);
            let st_ = st(13.0, 600); let tw = if lab.is_empty() { 0.0 } else { self.width(lab, st_) }; let iw = if icn.is_some() { if lab.is_empty() { 18.0 } else { 23.0 } } else { 0.0 }; let mut tx = b.cx() - (tw + iw).min(w - 10.0) * 0.5;
            if let Some(i) = icn { self.icon(*i, p2(tx + 9.0, b.cy()), 18.0, s, fg); tx += iw; } if !lab.is_empty() { self.label(lab, rect(tx, b.y, b.r() - tx - 5.0, b.h), st_, fg); }
            if rs.click && i != sel { out = Some(i); }
        }
        out
    }
    pub fn switch(&mut self, k: Id, r: Rect, v: &mut bool) -> bool {
        let b = rect(r.r() - 50.0, r.cy() - 15.0, 50.0, 30.0); let rs = self.hit(k, b, Cursor::Hand); let t = self.th; let s = self.on(k, *v, Sp::STD); let sc = s.clamp(0.0, 1.0); let p = self.on(sub(k, 1), rs.held, Sp::FAST);
        self.d.border(b, 15.0, 2.0 * (1.0 - sc), t.sc_highest.mix(t.primary, sc), t.outline); let d = lerp(15.0, 22.0, sc) + 4.0 * p; let c = p2(lerp(b.x + 15.0, b.r() - 15.0, s), b.cy());
        if rs.hover { self.d.blob(c, 18.0, Shape::CIRCLE, Shape::CIRCLE, 0.0, 0.0, t.primary.a(0.10)); }
        self.d.rect(rect(c.x - d * 0.5, c.y - d * 0.5, d, d), d * 0.5, t.outline.mix(t.on_primary, sc)); if sc > 0.3 { self.icon(ic::CHECK, c, 15.0 * sc, 1.0, t.primary); }
        if rs.click { *v = !*v; } rs.click
    }
    pub fn check(&mut self, k: Id, r: Rect, label: &str, v: &mut bool) -> bool {
        let rs = self.hit(k, r, Cursor::Hand); let t = self.th; let s = self.on(k, *v, Sp::FAST); let sc = s.clamp(0.0, 1.0); let b = rect(r.x, r.cy() - 9.0, 18.0, 18.0);
        self.d.border(b.scaled(0.9 + 0.1 * s), 5.0, 2.0 * (1.0 - sc) + 0.01, t.primary.a(sc), t.on_var); if sc > 0.05 { self.icon(ic::CHECK, b.center(), 16.0 * s, 1.0, t.on_primary); }
        self.label(label, rect(r.x + 27.0, r.y, r.w - 27.0, r.h), st(13.5, 450), t.on_surface); if rs.click { *v = !*v; } rs.click
    }
    /// Regler mit M3-Expressive-Griff (schmaler Balken, der beim Ziehen dünner wird).
    pub fn slider(&mut self, k: Id, r: Rect, v: &mut f64, lo: f64, hi: f64, step: f64) -> bool {
        let rs = self.hit(k, r, Cursor::Hand); let t = self.th; let mut ch = false; let tr = r.inset2(6.0, 0.0);
        if rs.held { let f = f64::from(((self.local_mouse().x - tr.x) / tr.w).clamp(0.0, 1.0)); let mut n = lo + f * (hi - lo); if step > 0.0 { n = (n / step).round() * step; } let n = n.clamp(lo, hi); if n != *v { *v = n; ch = true; } }
        let f = self.spring(k, (((*v - lo) / (hi - lo)) as f32).clamp(0.0, 1.0), Sp(0.9, 1600.0)); let p = self.on(sub(k, 1), rs.held, Sp::FAST); let x = tr.x + tr.w * f; let h = 14.0; let g = 6.0;
        self.d.rrect(rect(tr.x, r.cy() - h * 0.5, (x - tr.x - g).max(0.0), h), [7.0, 2.0, 2.0, 7.0], t.primary); self.d.rrect(rect(x + g, r.cy() - h * 0.5, (tr.r() - x - g).max(0.0), h), [2.0, 7.0, 7.0, 2.0], t.secondary_c);
        let w = lerp(4.0, 2.0, p); self.d.rect(rect(x - w * 0.5, r.cy() - 15.0, w, 30.0), w * 0.5, t.primary); ch
    }
    // ---- Laden -----------------------------------------------------------------------------------
    /// Wellenförmiger Ladebalken; ohne Anteil läuft er endlos.
    pub fn wave_bar(&mut self, k: Id, r: Rect, frac: Option<f32>, c: Col, track: Col) {
        self.anim = true; let th = 4.0; let t = self.t as f32; let ph = -(t * 5.2) % std::f32::consts::TAU; let len = 30.0; let rr = rect(r.x, r.cy() - 8.0, r.w, 16.0);
        match frac {
            Some(f) => { let f = self.spring_from(k, 0.0, f.clamp(0.0, 1.0), Sp(1.0, 90.0)).clamp(0.0, 1.0); let x = (r.w * f).max(th); let amp = 3.0 * smooth((f / 0.08).min(1.0)) * smooth(((1.0 - f) / 0.08).min(1.0)); self.d.wave(rr, amp, len, ph, th, 0.0, x, c); if x + 6.0 < r.w - th { self.d.rect(rect(r.x + x + 5.0, r.cy() - th * 0.5, r.w - x - 5.0, th), th * 0.5, track); self.d.rect(rect(r.r() - th, r.cy() - th * 0.5, th, th), th * 0.5, c); } }
            None => { let u = (t * 0.62).fract(); let e = |v: f32| smooth(v); let a = e(((u - 0.25) / 0.75).clamp(0.0, 1.0)) * 1.1 - 0.05; let b = e((u / 0.75).clamp(0.0, 1.0)) * 1.1; let (x0, x1) = ((a * r.w).clamp(0.0, r.w), (b * r.w).clamp(0.0, r.w));
                if x0 > 8.0 { self.d.rect(rect(r.x, r.cy() - th * 0.5, x0 - 5.0, th), th * 0.5, track); } if x1 < r.w - 8.0 { self.d.rect(rect(r.x + x1 + 5.0, r.cy() - th * 0.5, r.w - x1 - 5.0, th), th * 0.5, track); } if x1 - x0 > th { self.d.wave(rr, 3.0, len, ph, th, x0, x1, c); } }
        }
    }
    /// Kreisförmiger Fortschritt mit Welle.
    pub fn wave_ring(&mut self, k: Id, c: P2, radius: f32, frac: f32, thick: f32, col: Col, track: Col) {
        self.anim = true; let f = self.spring_from(k, 0.0, frac.clamp(0.0, 1.0), Sp(1.0, 90.0)); let ph = -(self.t as f32) * 3.0; let waves = (radius * 0.55).round().max(6.0); let gap = 0.28; let a0 = -std::f32::consts::FRAC_PI_2; let sw = f * std::f32::consts::TAU;
        self.d.arc(c, radius, thick, a0, sw, (radius * 0.05).min(1.6), waves, ph, col); let rest = std::f32::consts::TAU - sw - gap * 2.0; if rest > 0.05 { self.d.arc(c, radius - (radius * 0.05).min(1.6), thick, a0 + sw + gap, rest, 0.0, 0.0, 0.0, track); }
    }
    /// Der sich verwandelnde Lade-Indikator aus M3 Expressive.
    pub fn loader(&mut self, c: P2, radius: f32, col: Col, back: Option<Col>) {
        self.anim = true; let t = self.t as f32 / 0.65; let i = t.floor(); let f = t - i; let n = Shape::LOADER.len(); let (a, b) = (Shape::LOADER[i as usize % n], Shape::LOADER[(i as usize + 1) % n]);
        let e = 1.0 - (-7.0 * f).exp() * (9.0 * f).cos(); let rot = (i + e) * std::f32::consts::FRAC_PI_2 * 0.9 + self.t as f32 * 0.5;
        if let Some(b) = back { self.d.blob(c, radius * 1.42, Shape::CIRCLE, Shape::CIRCLE, 0.0, 0.0, b); } self.d.blob(c, radius, a, b, e.clamp(0.0, 1.0), rot, col);
    }
    // ---- Karten ------------------------------------------------------------------------------------
    pub fn card(&mut self, r: Rect, rad: f32, c: Col, elev: f32) { if elev > 0.01 { let s = self.th.shadow; self.d.shadow(r, rad, 5.0 + 16.0 * elev, 1.0 + 5.0 * elev, s.a(0.45 + 0.4 * elev)); } self.d.rect(r, rad, c); }
    pub fn divider(&mut self, x: f32, y: f32, w: f32) { let c = self.th.outline_var.a(0.6); self.d.rect(rect(x, y, w, 1.0), 0.0, c); }
    pub fn badge(&mut self, right: f32, cy: f32, icon: Option<char>, text: &str, fg: Col, bg: Col) -> f32 {
        let stl = st(11.0, 600); let w = self.width(text, stl) + if icon.is_some() { 27.0 } else { 14.0 }; let r = rect(right - w, cy - 10.0, w, 20.0); self.d.rect(r, 7.0, bg); let mut x = r.x + 7.0; if let Some(i) = icon { self.icon(i, p2(x + 5.5, cy), 13.0, 0.0, fg); x += 14.0; } self.label(text, rect(x, r.y, r.r() - x, r.h), stl, fg); w
    }
    /// Zahl, die beim Ändern weich hochzählt.
    pub fn count(&mut self, k: Id, v: f64, delay: f32) -> f64 { let a = self.age(sub(k, 0x77)); let on = a >= delay; if !on { self.anim = true; return 0.0; } let s = self.spring_from(k, 0.0, 1.0, Sp::NUM); let _ = s; f64::from(self.spring_from(sub(k, 1), 0.0, v as f32, Sp::NUM)).mul_add(1.0, 0.0) }
}

// ---- Textfeld ---------------------------------------------------------------------------------------
#[derive(Clone, Copy, Default)]
pub struct FOpt<'a> { pub label: &'a str, pub hint: &'a str, pub icon: Option<char>, pub multi: bool, pub bare: bool, pub size: f32, pub weight: u16, pub col: Option<Col>, pub right: bool, pub error: bool, pub suffix: &'a str, pub center: bool, pub clear: bool, pub style: Option<Style> }
#[derive(Clone, Copy, Default, Debug)]
pub struct FResp { pub changed: bool, pub submit: bool, pub cancel: bool, pub focused: bool, pub blur: bool }
fn prev_b(s: &str, i: usize) -> usize { s[..i].char_indices().next_back().map_or(0, |c| c.0) }
fn next_b(s: &str, i: usize) -> usize { s[i..].chars().next().map_or(i, |c| i + c.len_utf8()) }
fn word_l(s: &str, mut i: usize) -> usize { while i > 0 && !s[prev_b(s, i)..i].chars().all(char::is_alphanumeric) { i = prev_b(s, i); } while i > 0 && s[prev_b(s, i)..i].chars().all(char::is_alphanumeric) { i = prev_b(s, i); } i }
fn word_r(s: &str, mut i: usize) -> usize { while i < s.len() && !s[i..next_b(s, i)].chars().all(char::is_alphanumeric) { i = next_b(s, i); } while i < s.len() && s[i..next_b(s, i)].chars().all(char::is_alphanumeric) { i = next_b(s, i); } i }

impl Ui {
    fn edit_apply(&mut self, s: &mut String, multi: bool, out: &mut FResp) {
        let evs = std::mem::take(&mut self.text_evs); let e = &mut self.edit; let mut foc = 0;
        for ev in evs {
            e.blink = self.t; let sel = |e: &Edit| (e.caret.min(e.anchor), e.caret.max(e.anchor));
            let before = s.clone(); let bc = e.caret;
            let put = |e: &mut Edit, s: &mut String, t: &str| { let (a, b) = e.marked.take().unwrap_or(sel(e)); let t: String = if multi { t.replace('\r', "\n") } else { t.replace(['\n', '\r', '\t'], " ") }; s.replace_range(a..b, &t); e.caret = a + t.len(); e.anchor = e.caret; };
            match ev {
                TextEv::Insert(t) => { put(e, s, &t); }
                TextEv::Marked(t) => { let (a, b) = e.marked.take().unwrap_or(sel(e)); s.replace_range(a..b, &t); e.caret = a + t.len(); e.anchor = e.caret; e.marked = (!t.is_empty()).then_some((a, a + t.len())); }
                TextEv::Cmd(c) => {
                    let ext = c.contains("AndModifySelection"); let base = c.replace("AndModifySelection", ""); let (a, b) = sel(e); let has = a != b;
                    let line_start = |s: &str, i: usize| s[..i].rfind('\n').map_or(0, |x| x + 1); let line_end = |s: &str, i: usize| s[i..].find('\n').map_or(s.len(), |x| i + x);
                    let mv = match base.as_str() {
                        "moveLeft:" | "moveBackward:" => Some(if has && !ext { a } else { prev_b(s, e.caret) }), "moveRight:" | "moveForward:" => Some(if has && !ext { b } else { next_b(s, e.caret) }),
                        "moveWordLeft:" | "moveWordBackward:" => Some(word_l(s, e.caret)), "moveWordRight:" | "moveWordForward:" => Some(word_r(s, e.caret)),
                        "moveToBeginningOfLine:" | "moveToLeftEndOfLine:" | "moveToBeginningOfParagraph:" => Some(line_start(s, e.caret)), "moveToEndOfLine:" | "moveToRightEndOfLine:" | "moveToEndOfParagraph:" => Some(line_end(s, e.caret)),
                        "moveUp:" => Some(if multi { let ls = line_start(s, e.caret); if ls == 0 { 0 } else { let col = e.caret - ls; let p = line_start(s, ls - 1); let mut t = (p + col).min(ls - 1); while !s.is_char_boundary(t) { t -= 1; } t } } else { 0 }),
                        "moveDown:" => Some(if multi { let le = line_end(s, e.caret); if le == s.len() { le } else { let col = e.caret - line_start(s, e.caret); let mut t = (le + 1 + col).min(line_end(s, le + 1)); while !s.is_char_boundary(t) { t -= 1; } t } } else { s.len() }),
                        "moveToBeginningOfDocument:" | "scrollToBeginningOfDocument:" => Some(0), "moveToEndOfDocument:" | "scrollToEndOfDocument:" => Some(s.len()), _ => None };
                    if let Some(m) = mv { e.caret = m; if !ext { e.anchor = m; } continue; }
                    let del = |e: &mut Edit, s: &mut String, x: usize, y: usize| { s.replace_range(x..y, ""); e.caret = x; e.anchor = x; };
                    match base.as_str() {
                        "deleteBackward:" => { if has { del(e, s, a, b) } else { let p = prev_b(s, a); del(e, s, p, a) } } "deleteForward:" => { if has { del(e, s, a, b) } else { let n = next_b(s, a); del(e, s, a, n) } }
                        "deleteWordBackward:" => { let p = if has { a } else { word_l(s, a) }; del(e, s, p, b) } "deleteWordForward:" => { let n = if has { b } else { word_r(s, b) }; del(e, s, a, n) }
                        "deleteToBeginningOfLine:" => { let p = if has { a } else { line_start(s, a) }; del(e, s, p, b) } "deleteToEndOfLine:" | "deleteToEndOfParagraph:" => { let n = line_end(s, b); del(e, s, a, n) }
                        "insertNewline:" | "insertLineBreak:" | "insertNewlineIgnoringFieldEditor:" => { if multi { put(e, s, "\n") } else { out.submit = true; } } "submit" => out.submit = true,
                        "insertTab:" => foc = 1, "insertBacktab:" => foc = 2, "cancelOperation:" | "cancel:" => { out.cancel = true; self.field_esc = true; }
                        "selectAll:" => { e.anchor = 0; e.caret = s.len(); } "copy:" => { if has { crate::platform::set_clipboard(&s[a..b]); } } "cut:" => { if has { crate::platform::set_clipboard(&s[a..b]); del(e, s, a, b) } } "paste:" => { if let Some(t) = crate::platform::clipboard() { put(e, s, &t) } }
                        "undo:" => { if let Some((t, c)) = e.undo.pop() { *s = t; e.caret = c.min(s.len()); e.anchor = e.caret; out.changed = true; } continue; } _ => {}
                    }
                }
            }
            if *s != before { out.changed = true; e.undo.push((before, bc)); if e.undo.len() > 200 { e.undo.remove(0); } }
        }
        if foc > 0 { self.cycle_focus(foc == 2); }
    }
    pub fn field(&mut self, k: Id, r: Rect, s: &mut String, o: FOpt) -> FResp {
        let rs = self.hit(k, r, Cursor::Text); self.field_seen(k); let mut out = FResp::default(); let was = self.edit.id == k; let t = self.th;
        if rs.down { self.set_focus(k); } let fo = self.focus == k; out.focused = fo; let bk = sub(k, 0xB1); if self.on(bk, fo, Sp(1.0, 9e5)) > 0.0 && !fo && was { out.blur = true; self.put(bk, 0.0); self.edit.id = 0; }
        let size = o.style.map_or(if o.size > 0.0 { o.size } else { 14.5 }, |s| s.size); let stl = o.style.unwrap_or(st(size, if o.weight > 0 { o.weight } else { 450 })); let f = self.on(k, fo, Sp::FAST).clamp(0.0, 1.2); let up = self.on(sub(k, 1), fo || !s.is_empty(), Sp(0.9, 700.0)).clamp(0.0, 1.0); let accent = if o.error { t.error } else { t.primary };
        let mut tr = r;
        if !o.bare {
            let hv = self.on(sub(k, 2), rs.hover, Sp::FXS); let rad = lerp(12.0, 16.0, f); self.d.border(r, rad, 0.01 + 2.0 * f, t.sc_highest.mix(t.surface, 0.3 * f).mix(t.on_surface, 0.05 * hv), accent.a(f));
            if o.error && f < 0.5 { self.d.border(r, rad, 1.0, Col::CLEAR, t.error); }
            tr = r.inset2(14.0, 0.0); if let Some(i) = o.icon { self.icon(i, p2(tr.x + 8.0, r.cy()), 19.0, f, t.on_var.mix(accent, f.min(1.0))); tr.cut_l(26.0); }
            if o.clear && !s.is_empty() { let b = tr.cut_r(24.0); if self.ibtn(sub(k, 7), b.mid(24.0, 24.0).off(6.0, 0.0), ic::CLOSE, Kind::Text, false, "").click { s.clear(); out.changed = true; self.edit.caret = 0; self.edit.anchor = 0; self.set_focus(k); } }
            if !o.suffix.is_empty() { let w = self.width(o.suffix, st(13.0, 450)); let b = tr.cut_r(w + 4.0); self.label(o.suffix, b, st(13.0, 450), t.on_var); }
            if !o.label.is_empty() { let ls = lerp(size, 11.0, up); let ly = if o.multi { lerp(r.y + 24.0, r.y + 13.0, up) } else { lerp(r.cy(), r.y + 13.0, up) }; let lc = t.on_var.mix(accent, f.min(1.0)); let l = self.f.fit(o.label, st(size, 450), tr.w * size / ls); self.note(o.label, tr.x, ly + 4.0, l.w * ls / size); self.d.push_xf(Xf { s: ls / size, rot: 0.0, tx: tr.x, ty: ly }); self.f.draw(&mut self.d, &l, 0.0, l.cap * 0.5, lc); self.d.pop_xf(); tr = rect(tr.x, r.y + 17.0, tr.w, r.h - 20.0); if o.multi { tr = rect(tr.x, r.y + 22.0, tr.w, r.h - 28.0); } }
            else if o.multi { tr = tr.inset2(0.0, 10.0); }
        }
        if fo {
            if self.edit_fresh() { self.edit.caret = s.len(); self.edit.anchor = if rs.down { s.len() } else { 0 }; }
            let e = &mut self.edit; let l = s.len(); e.caret = e.caret.min(l); e.anchor = e.anchor.min(l); while !s.is_char_boundary(e.caret) { e.caret -= 1; } while !s.is_char_boundary(e.anchor) { e.anchor -= 1; }
            self.edit_apply(s, o.multi, &mut out);
        }
        let lh = size * 1.38; let col = o.col.unwrap_or(t.on_surface); self.d.push_clip(tr.inset2(-2.0, -1.0), 0.0); let m = self.local_mouse();
        // Zeilen als (Byte-Beginn, Text)
        let rows: Vec<(usize, String)> = if o.multi { let mut v = vec![]; let mut pos = 0; for para in s.split('\n') { let ws = self.f.wrap(para, stl, tr.w - 2.0); let mut p = pos; for w in ws.iter() { let at = s[p..].find(w.as_str()).map_or(p, |x| p + x); v.push((at, w.clone())); p = at + w.len(); } pos += para.len() + 1; } v } else { vec![(0, s.clone())] };
        let mut sx = 0.0;
        if !o.multi { let l = self.f.line(&rows[0].1, stl); if fo { let cx = l.x_at(self.edit.caret); let mut sc = self.edit.scroll; if cx - sc > tr.w - 2.0 { sc = cx - tr.w + 2.0; } if cx < sc { sc = cx; } sc = sc.clamp(0.0, (l.w - tr.w + 2.0).max(0.0)); self.edit.scroll = sc; sx = sc; } }
        let y0 = if o.multi { tr.y } else { tr.cy() - lh * 0.5 };
        let mut sy = 0.0; if o.multi && fo { let ci = rows.iter().rposition(|x| x.0 <= self.edit.caret).unwrap_or(0) as f32; let mut sc = self.edit.scroll; if (ci + 1.0) * lh > sc + tr.h { sc = (ci + 1.0) * lh - tr.h; } if ci * lh < sc { sc = ci * lh; } self.edit.scroll = sc; sy = sc; }
        let lead = |w: f32| if o.right { (tr.w - w - 1.0).max(0.0) } else if o.center { ((tr.w - w) * 0.5).max(0.0) } else { 0.0 };
        if fo && (rs.down || rs.drag) {
            let ri = (((m.y - y0 + sy) / lh).floor().max(0.0) as usize).min(rows.len() - 1); let l = self.f.line(&rows[ri].1, stl); let b = rows[ri].0 + l.byte_at(m.x - tr.x - lead(l.w) + sx); self.edit.caret = b; self.edit.blink = self.t;
            if rs.down { if !self.mods.shift { self.edit.anchor = b; } if self.press_clicks() == 2 { self.edit.anchor = word_l(s, next_b(s, b).min(s.len())); self.edit.caret = word_r(s, self.edit.anchor); } if self.press_clicks() >= 3 { self.edit.anchor = 0; self.edit.caret = s.len(); } } else if self.press_clicks() >= 2 { self.edit.caret = self.edit.caret.max(self.edit.anchor); }
        }
        if s.is_empty() && !o.hint.is_empty() && (o.label.is_empty() || fo) { let l = self.f.fit(o.hint, stl, tr.w); let x = tr.x + lead(l.w); self.note(o.hint, x, y0 + lh * 0.5, l.w); self.f.draw(&mut self.d, &l, x, y0 + lh * 0.5 + l.cap * 0.5, t.on_var.a(0.65)); }
        let (sa, sb) = (self.edit.caret.min(self.edit.anchor), self.edit.caret.max(self.edit.anchor)); let n = rows.len();
        for (i, (at, txt)) in rows.iter().enumerate() {
            let y = y0 + lh * i as f32 - sy; if y > tr.b() + lh || y < tr.y - lh * 2.0 { continue; } let l = self.f.line(txt, stl); let x = tr.x + lead(l.w) - sx; let end = at + txt.len();
            if fo && sa != sb && sb >= *at && sa <= end { let a = l.x_at(sa.max(*at) - at); let b = l.x_at(sb.min(end) - at); self.d.rect(rect(x + a, y, (b - a).max(2.0), lh), 3.0, accent.a(0.28)); }
            self.note(txt, x, y + lh * 0.5, l.w); self.f.draw(&mut self.d, &l, x, y + lh * 0.5 + l.cap * 0.5, col);
            let here = self.edit.caret >= *at && (self.edit.caret <= end) && (i + 1 == n || self.edit.caret < rows[i + 1].0);
            if fo && here { let cx = x + l.x_at(self.edit.caret - at); let k2 = sub(k, 0xCA); let cx = self.spring(k2, cx, Sp(1.0, 3600.0)); let bl = ((self.t - self.edit.blink) as f32 * 1.0).fract(); let vis = if self.t - self.edit.blink < 0.5 || bl < 0.55 { 1.0 } else { 0.0 }; self.d.rect(rect(cx - 0.75, y + 1.0, 2.0, lh - 2.0), 1.0, accent.a(vis)); let w = self.d.xf().apply(p2(cx, y)); self.ime_rect = rect(w.x, w.y, 2.0, lh);
                if let Some((ma, mb)) = self.edit.marked { let a = l.x_at(ma.saturating_sub(*at)); let b = l.x_at(mb.saturating_sub(*at)); self.d.rect(rect(x + a, y + lh - 1.5, b - a, 1.5), 0.0, col); } }
        }
        self.d.pop_clip(); out
    }
    pub fn press_clicks(&self) -> u8 { self.press.map_or(1, |p| p.clicks) }
}
