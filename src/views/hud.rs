//! Aufnahmeleiste, Countdown und Rahmen um den aufgenommenen Bereich.
use super::*;
pub fn draw(a: &mut App, w: &W, ui: &mut Ui, all: Rect) {
    let th = ui.th; let k = id("leiste"); let e = ui.enter(k, 0.0, Sp(0.62, 420.0)); let counting = a.count.is_some(); if counting { a.count_step(); if a.count.is_none() { return; } }
    if ui.key(kc::ESC, Mods::default()) && counting { a.count_stop(); return; }
    let bw = if counting { 330.0 } else { 404.0 }; let pw = ui.spring(sub(k, 1), bw, Sp::STD); let r = rect(all.cx() - pw * 0.5, all.b() - 82.0 + 90.0 * (1.0 - e), pw, 62.0); ui.card(r, 31.0, th.sc, 0.9);
    if counting {
        ui.icon(ic::TIMER, p2(r.x + 32.0, r.cy()), 22.0, 1.0, th.primary); ui.label("Gleich geht’s los", rect(r.x + 54.0, r.y, 130.0, r.h), st(14.5, 600), th.on_surface); if ui.btn(sub(k, 2), rect(r.r() - 148.0, r.cy() - 21.0, 84.0, 42.0), "Sofort", None, crate::ui::Kind::Filled) { a.count_go(); return; } if ui.ibtn(sub(k, 3), rect(r.r() - 56.0, r.cy() - 21.0, 42.0, 42.0), ic::CLOSE, crate::ui::Kind::Tonal, false, "").click { a.count_stop(); } ui.wake_next(); return;
    }
    let Some(s) = &mut a.rec else { return }; let (t, paused, lvl) = s.rec.as_ref().map_or((0.0, false, 0.0), |r| (r.time(), r.paused(), r.level())); s.level = s.level * 0.8 + lvl * 0.2; let (lv, ready, sound) = (s.level, s.rec.is_some(), s.opt.audio || s.opt.mic.is_some());
    // Der Punkt atmet rot, solange aufgenommen wird.
    let pu = if ui.reduce { 0.5 } else { 0.5 - 0.5 * (ui.t * std::f64::consts::TAU / 1.7).cos() as f32 }; let c = p2(r.x + 34.0, r.cy()); if !ready { ui.loader(c, 12.0, th.primary, None); } else if paused { ui.icon(ic::PAUSE, c, 24.0, 1.0, th.on_var); } else { ui.wake_next(); ui.d.blob(c, 12.0 + 6.0 * pu, Shape::COOKIE9, Shape::COOKIE9, 0.0, ui.t as f32 * 0.6, th.error.a(0.22)); ui.d.blob(c, 8.0 + 2.0 * pu, Shape::CIRCLE, Shape::COOKIE9, pu, ui.t as f32 * 0.6, th.error); }
    let tc = if paused { th.on_var } else { th.on_surface.mix(th.error, 0.35 + 0.4 * pu) }; ui.label(&fmt_time(t), rect(r.x + 60.0, r.y, 74.0, r.h), st(20.0, 700), tc);
    let wv = rect(r.x + 136.0, r.cy() - 10.0, 60.0, 20.0); if ready && !paused { let am = if sound { 1.0 + 7.0 * lv } else { 1.0 }; ui.d.wave(wv, am, 20.0, -(ui.t as f32 * 7.0) % std::f32::consts::TAU, 3.5, 0.0, wv.w, if sound { th.primary } else { th.outline_var }); } else { ui.d.rect(rect(wv.x, wv.cy() - 1.75, wv.w, 3.5), 1.75, th.outline_var); }
    let mut x = r.r() - 12.0; let mut put = |ui: &mut Ui, w: f32| { let _ = &ui; x -= w; let q = rect(x, r.cy() - 21.0, w, 42.0); x -= 6.0; q };
    let q = put(ui, 62.0); let kk = sub(k, 9); let rs = ui.hit(kk, q, Cursor::Hand); let h = ui.spring(kk ^ 1, if rs.hover { 1.0 } else { 0.0 }, Sp::BOUNCY); let p = ui.on(kk ^ 2, rs.held, Sp::FAST); let rad = lerp(21.0, 13.0, h.max(p).clamp(0.0, 1.0)); ui.d.rect(q.scaled(1.0 + 0.04 * h - 0.05 * p), rad, th.error); ui.ink(kk, q, rad, rs, th.on_error); ui.icon(ic::STOP, q.center(), 24.0 + 2.0 * h, 1.0, th.on_error); let stop = rs.click;
    let q = put(ui, 42.0); let pause = ui.ibtn(sub(k, 10), q, if paused { ic::PLAY_ARROW } else { ic::PAUSE }, crate::ui::Kind::Tonal, paused, "").click; let q = put(ui, 42.0); let trash = ui.ibtn(sub(k, 11), q, ic::DELETE, crate::ui::Kind::Text, false, "").click;
    if stop { a.stop_rec(false); } else if pause { a.pause_rec(); } else if trash { a.stop_rec(true); } let _ = w;
}
/// Countdown-Blüte oder Rahmen um den Bereich. Für Klicks durchlässig und nie im Bild.
pub fn frame(a: &mut App, _w: &W, ui: &mut Ui, all: Rect) {
    let th = ui.th; let k = id("rahmen");
    if let Some(c) = &a.count {
        let left = (c.until - now()).max(0.0); let n = left.ceil().max(1.0); let f = (n - left) as f32; let turn = (c.total - n) as f32; let i = (n as usize) % Shape::LOADER.len(); let (s0, s1) = (Shape::LOADER[(i + 1) % Shape::LOADER.len()], Shape::LOADER[i]); let e = 1.0 - (-7.0 * f).exp() * (9.0 * f).cos(); let pop = ui.enter(k, 0.0, Sp::BOUNCY);
        ui.wake_next(); let m = all.center(); let rad = 92.0 * pop * (1.0 - 0.06 * f); ui.d.shadow(rect(m.x - rad, m.y - rad, rad * 2.0, rad * 2.0), rad, 26.0, 8.0, th.shadow); ui.d.blob(m, rad, s0, s1, e.clamp(0.0, 1.0), (turn + e) * 0.7, th.primary);
        let z = 1.0 + 0.35 * (-6.0 * f).exp(); ui.d.push_xf(Xf::about(m, z, 0.0)); ui.label_c(&format!("{n:.0}"), all, st(84.0, 700), th.on_primary); ui.d.pop_xf(); return;
    }
    let Some(s) = &a.rec else { return }; if s.region.is_none() { return; } let r = all.inset(5.0); let e = ui.enter(sub(k, 1), 0.0, Sp::STD).clamp(0.0, 1.0); let paused = s.rec.as_ref().is_some_and(|r| r.paused()); let c = if paused { th.outline } else { th.error }.a(e); ui.d.border(r, 6.0, 1.5, Col::CLEAR, c.a(0.55)); let l = 26.0f32.min(r.w * 0.3).min(r.h * 0.3);
    for (x, y, h, v) in [(r.x, r.y, 1.0, 1.0), (r.r(), r.y, -1.0, 1.0), (r.x, r.b(), 1.0, -1.0), (r.r(), r.b(), -1.0, -1.0)] { ui.d.line(p2(x, y), p2(x + l * h, y), 4.5, c, 0.0, 0.0); ui.d.line(p2(x, y), p2(x, y + l * v), 4.5, c, 0.0, 0.0); }
}
