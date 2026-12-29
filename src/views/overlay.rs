//! Auswahl über dem Bildschirm: Bereich mit Lupe, Fenster, ganzer Bildschirm und die große Aufnahmeleiste.
use super::*;
#[derive(Clone, Copy, PartialEq, Debug)] pub enum Grab { New(P2), Move(P2, Rect), Edge(i8, i8, Rect), /// Leertaste gehalten: verschiebt den gerade aufgezogenen Bereich
    Slide(P2, P2) }
fn span(a: P2, b: P2) -> Rect { rect(a.x.min(b.x), a.y.min(b.y), (a.x - b.x).abs(), (a.y - b.y).abs()) }
fn dim(ui: &mut Ui, all: Rect, hole: Option<Rect>, c: Col) { match hole { None => ui.d.rect(all, 0.0, c), Some(h) => { ui.d.rect(rect(all.x, all.y, all.w, h.y - all.y), 0.0, c); ui.d.rect(rect(all.x, h.b(), all.w, all.b() - h.b()), 0.0, c); ui.d.rect(rect(all.x, h.y, h.x - all.x, h.h), 0.0, c); ui.d.rect(rect(h.r(), h.y, all.r() - h.r(), h.h), 0.0, c); } } }

pub fn draw(a: &mut App, w: &W, ui: &mut Ui, disp: u32, all: Rect) {
    let Some(p) = &a.pick else { return }; let (bar, video, mode, wait) = (p.bar, p.video, p.mode, p.wait); let th = ui.th; let Some(scr) = pf::screens().into_iter().find(|s| s.id == disp) else { return }; let org = p2(scr.r.x, scr.r.y);
    if ui.inside { ui.wake_next(); } // Bildtakt durchlaufen lassen: Neustarten kostet bei jeder Bewegung ein Bild
    // Der Zeiger entscheidet, welcher Bildschirm gerade Tasten bekommt.
    if !wait && ui.inside && !w.is_key() && !win::back() { w.make_key(); }
    // Die Leiste liegt auf Ebene 3; ihre Tasten müssen dort abgefragt werden, sonst gelten sie als verdeckt. Escape gilt auch über den offenen Optionen.
    let sp = ui.mods; let lay = std::mem::replace(&mut ui.layer, u8::MAX); let esc = ui.key(kc::ESC, Mods::default()); ui.layer = 3; let ok = ui.key(kc::RET, sp) || ui.key(kc::ENTER, sp); ui.layer = lay;
    if esc { if let Some(p) = &mut a.pick { if p.options { p.options = false; } else if p.drag.take().is_some() && !bar { p.sel = None; ui.cancel_press(); } else { pf::later(App::end_pick); return; } } }
    if ui.take_key(kc::SPACE) { if let Some(p) = &mut a.pick { match p.drag { Some(Grab::New(s)) => p.drag = Some(Grab::Slide(ui.mouse, s)), None => { p.mode = if mode == Mode::Window { Mode::Region } else { Mode::Window }; p.wins = crate::capture::windows(); p.hover = None; } _ => {} } } }
    let k = id(("auswahl", disp)); let fade = ui.enter(k, 0.0, Sp(1.0, 900.0)).clamp(0.0, 1.0); ui.d.push_alpha(fade); let m = ui.mouse;
    let mut commit: Option<(Mode, Option<u32>, Option<(u32, Rect)>)> = None; let base = ui.hit(k, all, if mode == Mode::Region { Cursor::Cross } else { Cursor::Hand }); if base.down { if let Some(p) = &mut a.pick { p.options = false; } }
    match mode {
        Mode::Screen => { let on = ui.inside; let s = ui.on(sub(k, 3), on, Sp::STD).clamp(0.0, 1.0); dim(ui, all, None, Col::BLACK.a(0.30 * (1.0 - s))); let r = all.inset(5.0); ui.d.border(r, 18.0, 5.0, th.primary.a(0.10 * s), th.primary.a(s)); if on && !bar { pill(ui, all.center(), &scr.name, 18.0, th.primary, th.on_primary); } if base.click || ok && on { commit = Some((Mode::Screen, Some(disp), None)); } }
        Mode::Window => {
            let g = p2(m.x + org.x, m.y + org.y); let p = a.pick.as_mut().unwrap(); let h = if ui.inside && !p.options { p.wins.iter().find(|x| x.r.has(g)).cloned() } else { None }; if ui.inside { p.hover = h.as_ref().map(|h| h.id); } let on = h.is_some(); let vis = ui.on(sub(k, 4), on, Sp::FXS).clamp(0.0, 1.0);
            let r = h.as_ref().map_or_else(|| all.inset(all.w * 0.2), |h| h.r.off(-org.x, -org.y)); let q = if vis < 0.05 { r } else { ui.glide(sub(k, 5), r, Sp(0.72, 520.0)) }; dim(ui, all, (vis > 0.05).then_some(q.and(all)), Col::BLACK.a(0.34)); ui.d.border(q, 14.0, 4.0, th.primary.a(0.20 * vis), th.primary.a(vis));
            if let Some(h) = &h { let c = q.and(all).center(); let b = pill(ui, c, &h.app, 17.0, th.primary.a(vis), th.on_primary.a(vis)); if !h.title.is_empty() && h.title != h.app { let l = ui.f.fit(&h.title, st(12.5, 500), 320.0).w; let t = rect(c.x - l * 0.5 - 10.0, b.b() + 6.0, l + 20.0, 24.0); ui.d.rect(t, 12.0, th.inv.a(0.9 * vis)); ui.label_c(&h.title, t.inset2(10.0, 0.0), st(12.5, 500), th.on_inv.a(vis)); } if base.click || ok && ui.inside { commit = Some((Mode::Window, Some(h.id), None)); } }
        }
        Mode::Region => region(a, ui, disp, all, k, base, bar, video, ok, &mut commit, scr.scale),
    }
    ui.d.pop_alpha(); if !bar && a.pick.as_ref().is_some_and(|p| p.drag.is_none()) { hint(ui, all, k, video, mode); }
    if bar { toolbar(a, ui, all, k, disp, &mut commit); }
    if let Some((m, t, r)) = commit { let alt = ui.mods.alt; pf::later(move |a| a.commit(m, t, r, alt)); ui.wake_next(); }
}
fn hint(ui: &mut Ui, all: Rect, k: Id, video: bool, mode: Mode) { let age = ui.age(sub(k, 0x41)); let e = ui.enter(sub(k, 0x40), 0.5, Sp::STD) * (1.0 - smooth((age - 5.0) / 0.5)); if e < 0.01 { return; } if age < 5.6 { ui.wake_next(); } let th = ui.th; let t = match (mode, video) { (Mode::Region, false) => "Ziehen zum Auswählen  ·  Leertaste: Fenster  ·  C: Farbe kopieren  ·  Esc: abbrechen", (Mode::Region, true) => "Bereich zum Aufnehmen aufziehen  ·  Leertaste: Fenster  ·  Esc: abbrechen", (Mode::Window, false) => "Fenster anklicken  ·  mit ⌥ Schatten umschalten  ·  Leertaste: Bereich", _ => "Anklicken  ·  Esc: abbrechen" }; ui.d.push_alpha(e.clamp(0.0, 1.0)); pill(ui, p2(all.cx(), all.b() - 70.0 + 24.0 * (1.0 - e)), &pf::t(t), 13.5, th.inv.a(0.94), th.on_inv); ui.d.pop_alpha(); }

fn region(a: &mut App, ui: &mut Ui, disp: u32, all: Rect, k: Id, base: Resp, bar: bool, video: bool, ok: bool, commit: &mut Option<(Mode, Option<u32>, Option<(u32, Rect)>)>, scale: f32) {
    let th = ui.th; let m = p2(ui.mouse.x.clamp(0.0, all.w), ui.mouse.y.clamp(0.0, all.h)); let mods = ui.mods; let min = 6.0; let p = a.pick.as_mut().unwrap(); let snap = |v: f32| (v * scale).round() / scale;
    let from = ui.down_pos(); let from = p2(from.x.clamp(0.0, all.w), from.y.clamp(0.0, all.h)); if base.down { p.drag = Some(Grab::New(from)); if bar || p.sel.is_some() { p.sel = None; } }
    let mut sel = p.sel.filter(|s| s.0 == disp).map(|s| s.1);
    // Griffe des stehenden Bereichs (nur mit Leiste)
    if let (true, Some(r)) = (bar, sel) { if !matches!(p.drag, Some(Grab::New(_) | Grab::Slide(..))) {
        let b = ui.hit(sub(k, 6), r, Cursor::Grab); if b.down { p.drag = Some(Grab::Move(from, r)); } if b.dbl { *commit = Some((Mode::Region, None, Some((disp, r)))); }
        for (i, (h, v)) in [(-1i8, 0i8), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)].into_iter().enumerate() { let c = p2(match h { -1 => r.x, 1 => r.r(), _ => r.cx() }, match v { -1 => r.y, 1 => r.b(), _ => r.cy() }); let q = if h == 0 { rect(r.x + 14.0, c.y - 8.0, (r.w - 28.0).max(0.0), 16.0) } else if v == 0 { rect(c.x - 8.0, r.y + 14.0, 16.0, (r.h - 28.0).max(0.0)) } else { rect(c.x - 14.0, c.y - 14.0, 28.0, 28.0) }; let s = ui.hit(id((k, "griff", i)), q, match (h, v) { (_, 0) => Cursor::ResizeH, (0, _) => Cursor::ResizeV, _ => Cursor::Resize2 }); if s.down { p.drag = Some(Grab::Edge(h, v, r)); } }
    } }
    let down = ui.press_pos().is_some(); let rel = !down && p.drag.is_some();
    if let (Some(g), true) = (p.drag, down || rel) {
        let r = match g {
            Grab::New(s) => { let mut e = m; if mods.shift { let d = (e.x - s.x).abs().max((e.y - s.y).abs()); e = p2(s.x + d * (e.x - s.x).signum(), s.y + d * (e.y - s.y).signum()); } let mut r = span(s, e); if mods.alt { r = rect(s.x - r.w, s.y - r.h, r.w * 2.0, r.h * 2.0); } r }
            Grab::Slide(from, s) => { let d = p2(m.x - from.x, m.y - from.y); let n = p2(s.x + d.x, s.y + d.y); if ui.space_up() { p.drag = Some(Grab::New(n)); } span(n, m) }
            Grab::Move(s, r) => rect((r.x + m.x - s.x).clamp(0.0, (all.w - r.w).max(0.0)), (r.y + m.y - s.y).clamp(0.0, (all.h - r.h).max(0.0)), r.w, r.h),
            Grab::Edge(h, v, r) => { let (mut x, mut y, mut x2, mut y2) = (r.x, r.y, r.r(), r.b()); if h < 0 { x = m.x; } if h > 0 { x2 = m.x; } if v < 0 { y = m.y; } if v > 0 { y2 = m.y; } span(p2(x, y), p2(x2, y2)) }
        }.and(all); let r = { let (x, y) = (snap(r.x), snap(r.y)); rect(x, y, snap(r.r()) - x, snap(r.b()) - y) };
        if ui.inside || sel.is_some() || down { sel = (r.w >= 1.0 && r.h >= 1.0).then_some(r); p.sel = sel.map(|r| (disp, r)); }
        if rel { p.drag = None; if sel.is_none_or(|r| r.w < min || r.h < min) { p.sel = None; sel = None; } else if !bar { *commit = sel.map(|r| (Mode::Region, None, Some((disp, r)))); } }
    }
    if ok { if let Some(r) = sel { *commit = Some((Mode::Region, None, Some((disp, r)))); } else if !bar && ui.inside { *commit = Some((Mode::Screen, Some(disp), None)); } }
    let on = ui.on(sub(k, 7), sel.is_some(), Sp::FX).clamp(0.0, 1.0); dim(ui, all, sel, Col::BLACK.a(if bar { 0.34 } else { 0.10 + 0.28 * on }));
    if let Some(r) = sel {
        ui.d.border(r.inset(-2.0), 3.0, 2.0, Col::CLEAR, if video { th.error } else { th.primary }); let big = r.w > 60.0 && r.h > 60.0;
        if bar && big { for (x, y) in [(r.x, r.y), (r.r(), r.y), (r.x, r.b()), (r.r(), r.b())] { ui.d.blob(p2(x, y), 9.0, Shape::COOKIE4, Shape::COOKIE4, 0.0, 0.0, Col::WHITE); ui.d.blob(p2(x, y), 6.5, Shape::COOKIE4, Shape::COOKIE4, 0.0, 0.0, th.primary); } for (x, y, h) in [(r.cx(), r.y, true), (r.cx(), r.b(), true), (r.x, r.cy(), false), (r.r(), r.cy(), false)] { let q = if h { rect(x - 13.0, y - 3.5, 26.0, 7.0) } else { rect(x - 3.5, y - 13.0, 7.0, 26.0) }; ui.d.rect(q.inset(-1.5), 5.0, Col::WHITE); ui.d.rect(q, 3.5, th.primary); } }
        let t = format!("{} × {}", (r.w * scale).round(), (r.h * scale).round()); let y = if r.y > 40.0 { r.y - 22.0 } else { r.y + 22.0 }; let hw = ui.width(&t, st(13.0, 600)) * 0.5 + 13.0; pill(ui, p2((r.x + hw).min(all.w - hw).max(hw), y), &t, 13.0, th.inv, th.on_inv);
    }
    if !bar && ui.inside {
        // Der Systemzeiger ist dem Bild immer etwas voraus. Bei Tempo treten die Linien zurück, sonst sähe man sie hinterherlaufen.
        let s = p2(ui.spring(sub(k, 0x50), m.x, Sp(1.0, 900.0)), ui.spring(sub(k, 0x51), m.y, Sp(1.0, 900.0))); let calm = 1.0 - smooth((((s.x - m.x).powi(2) + (s.y - m.y).powi(2)).sqrt() - 20.0) / 50.0);
        let g = Col::WHITE.a(0.55 * calm); let d = Col::BLACK.a(0.35 * calm); let px = 1.0 / scale; if sel.is_none() && calm > 0.01 { ui.d.rect(rect(0.0, m.y + px, all.w, px), 0.0, d); ui.d.rect(rect(m.x + px, 0.0, px, all.h), 0.0, d); ui.d.rect(rect(0.0, m.y, all.w, px), 0.0, g); ui.d.rect(rect(m.x, 0.0, px, all.h), 0.0, g); } loupe(a, ui, disp, all, k, m, scale); }
}
/// Pixellupe mit Farbwert. `C` kopiert die Farbe.
fn loupe(a: &mut App, ui: &mut Ui, disp: u32, all: Rect, k: Id, m: P2, scale: f32) {
    if !a.set.shots.loupe { return; } let Some(s) = a.pick.as_ref().and_then(|p| p.shots.iter().find(|s| s.display == disp)).cloned() else { return }; let th = ui.th; let e = ui.enter(sub(k, 0x60), 0.0, Sp::FAST); let (w, h) = s.img.size(); let (cx, cy) = (((m.x * scale) as isize).min(w as isize - 1), ((m.y * scale) as isize).min(h as isize - 1)); const N: isize = 15; let half = N / 2;
    let Some(px) = s.peek(cx - half, cy - half, N as usize) else { ui.wake_next(); return }; let z = 9.0; let d = N as f32 * z; let fx = if m.x + d + 40.0 > all.w { -1.0 } else { 1.0 }; let fy = if m.y + d + 74.0 > all.h { -1.0 } else { 1.0 };
    let ox = ui.spring(sub(k, 0x61), fx, Sp::STD); let oy = ui.spring(sub(k, 0x62), fy, Sp::STD); let c = p2(m.x + ox * (d * 0.5 + 22.0), m.y + oy * (d * 0.5 + 22.0)); let g = |v: f32| (v * scale).round() / scale; let r = rect(g(c.x - d * 0.5), g(c.y - d * 0.5), d, d); let c = r.center();
    ui.d.push_xf(Xf::about(m, 0.6 + 0.4 * e, 0.0)); let sh = th.shadow; ui.d.shadow(r, d * 0.5, 18.0, 4.0, sh); ui.d.blob(c, d * 0.5 + 6.0, Shape::COOKIE12, Shape::COOKIE12, 0.0, (m.x + m.y) * 0.0015, th.primary); ui.d.push_clip(r, d * 0.5); let mid = s.srgb(cx.max(0) as usize, cy.max(0) as usize).unwrap_or([0; 3]);
    for y in 0..N { for x in 0..N { let v = px[(y * N + x) as usize]; let col = Col { r: f32::from(v[0]) / 255.0, g: f32::from(v[1]) / 255.0, b: f32::from(v[2]) / 255.0, a: 1.0 }; ui.d.rect(rect(r.x + x as f32 * z, r.y + y as f32 * z, z + 0.3, z + 0.3), 0.0, col); } }
    ui.d.pop_clip(); let q = rect(r.x + half as f32 * z, r.y + half as f32 * z, z, z); ui.d.border(q.inset(-1.5), 2.5, 1.5, Col::CLEAR, Col::BLACK.a(0.6)); ui.d.border(q.inset(-0.5), 2.0, 1.2, Col::CLEAR, Col::WHITE);
    let hex = format!("#{:02X}{:02X}{:02X}", mid[0], mid[1], mid[2]); let mid = Col::hex(u32::from_be_bytes([0, mid[0], mid[1], mid[2]])); let b = rect(c.x - 48.0, r.b() - 12.0, 96.0, 26.0); ui.d.rect(b, 13.0, th.inv); ui.d.rect(rect(b.x + 6.0, b.y + 6.0, 14.0, 14.0), 5.0, mid); ui.label(&hex, rect(b.x + 26.0, b.y, 66.0, 26.0), st(12.5, 600), th.on_inv); ui.d.pop_xf();
    if ui.key(8, Mods::default()) { pf::set_clipboard(&hex); if a.set.general.sounds { pf::sound(pf::Klang::Plopp); } a.snack(ic::COLORIZE, format!("Farbe {hex} kopiert")); pf::later(App::end_pick); }
}
/// Schwebende Leiste mit allen Möglichkeiten (⇧⌥5).
fn toolbar(a: &mut App, ui: &mut Ui, all: Rect, k: Id, disp: u32, commit: &mut Option<(Mode, Option<u32>, Option<(u32, Rect)>)>) {
    let here = ui.inside || !win::all().iter().any(|w| matches!(w.kind, Kind::Overlay(d) if d != disp)) || a.screen_here().id == disp; let e = ui.spring_from(sub(k, 0x70), 0.0, if here { 1.0 } else { 0.0 }, Sp(0.7, 420.0)); if e < 0.01 { return; }
    let p = a.pick.as_mut().unwrap(); let th = ui.th; let (video, mode) = (p.video, p.mode); let go = if video { "Aufnehmen" } else { "Auslösen" }; let gw = ui.width(go, st(16.0, 700)) + 78.0; let w = (gw + 716.0).min(all.w - 24.0); let vis = pf::screens().iter().find(|s| s.id == disp).map_or(all, |s| s.vis.off(-s.r.x, -s.r.y)); let r = rect(all.cx() - w * 0.5, vis.b() - 104.0 + 130.0 * (1.0 - e), w, 76.0);
    ui.set_layer(3); ui.card(r, 38.0, th.sc, 1.0); ui.hit(sub(k, 0x71), r, Cursor::Arrow); let mut q = r.inset2(12.0, 12.0);
    let b = q.cut_l(44.0); if ui.ibtn(sub(k, 0x72), b.mid(42.0, 42.0), ic::CLOSE, Kind_::Text, false, "Schließen (Esc)").click { pf::later(App::end_pick); } q.cut_l(6.0);
    if let Some(i) = ui.seg(sub(k, 0x73), q.cut_l(206.0).mid(206.0, 46.0), &[(Some(ic::PHOTO_CAMERA), "Foto"), (Some(ic::VIDEOCAM), "Video")], usize::from(video)) { p.video = i == 1; } q.cut_l(14.0);
    let m = [Mode::Screen, Mode::Window, Mode::Region]; if let Some(i) = ui.seg(sub(k, 0x74), q.cut_l(356.0).mid(356.0, 46.0), &[(Some(ic::SCREENSHOT_MONITOR), "Bildschirm"), (Some(ic::SELECT_WINDOW), "Fenster"), (Some(ic::SCREENSHOT_REGION), "Bereich")], m.iter().position(|x| *x == mode).unwrap_or(0)) { p.mode = m[i]; p.drag = None; if m[i] == Mode::Window { p.wins = crate::capture::windows(); } } q.cut_l(10.0);
    if ui.ibtn(sub(k, 0x75), q.cut_l(46.0).mid(46.0, 46.0), ic::TUNE, Kind_::Tonal, p.options, "Optionen").click { p.options = !p.options; }
    let f = rect(r.r() - gw - 10.0, r.cy() - 28.0, gw, 56.0); let kk = sub(k, 0x76); let rs = ui.hit(kk, f, Cursor::Hand); let hv = ui.spring(kk ^ 1, if rs.hover { 1.0 } else { 0.0 }, Sp::BOUNCY); let pr = ui.on(kk ^ 2, rs.held, Sp::FAST); let (bg, fg) = if video { (th.error, th.on_error) } else { (th.primary, th.on_primary) }; let bg = { let c = ui.on(kk ^ 3, video, Sp::FXS).clamp(0.0, 1.0); th.primary.mix(bg, c) }; let rad = lerp(28.0, 16.0, pr.max(hv * 0.5).clamp(0.0, 1.0)); ui.d.push_xf(Xf::about(f.center(), 1.0 + 0.03 * hv - 0.04 * pr, 0.0)); ui.d.rect(f, rad, bg); ui.ink(kk, f, rad, rs, fg);
    let t = ui.t as f32; let c = p2(f.x + 32.0, f.cy()); if rs.hover { ui.wake_next(); } ui.d.blob(c, 15.0, Shape::CIRCLE, Shape::COOKIE9, hv.clamp(0.0, 1.0), if rs.hover { t * 1.2 } else { 0.0 }, fg); ui.d.blob(c, 9.0, Shape::CIRCLE, Shape::CIRCLE, 0.0, 0.0, bg); ui.label(go, rect(f.x + 56.0, f.y, f.w - 60.0, f.h), st(16.0, 700), fg); ui.d.pop_xf();
    if rs.click { match mode { Mode::Screen => *commit = Some((mode, Some(disp), None)), Mode::Region => match p.sel { Some(s) => *commit = Some((mode, None, Some(s))), None => { ui.kick(kk ^ 1, 14.0); pf::haptic(); } }, Mode::Window => { ui.kick(kk ^ 1, 14.0); } } }
    let msg = match mode { Mode::Region if p.sel.is_none() => "Ziehe einen Bereich auf", Mode::Window => "Klicke das gewünschte Fenster an", Mode::Screen => "Klicke auf den Bildschirm oder rechts auf den Knopf", _ => "" }; if !msg.is_empty() && !p.options { pill(ui, p2(all.cx(), r.y - 24.0), msg, 13.5, th.inv.a(0.94), th.on_inv); }
    let open = p.options; let o = ui.on(sub(k, 0x77), open, if open { Sp(0.72, 560.0) } else { Sp::FX }); if o > 0.02 { options(a, ui, sub(k, 0x78), r, o); } ui.set_layer(0);
}
use crate::ui::Kind as Kind_;
fn options(a: &mut App, ui: &mut Ui, k: Id, r: Rect, o: f32) {
    let video = a.pick.as_ref().is_some_and(|p| p.video); let th = ui.th; let n = if video { 6 } else { 3 }; let (w, h) = (440.0, n as f32 * 54.0 + 28.0); let c = rect((r.cx() - w * 0.5 + 60.0).max(10.0), r.y - h - 12.0, w, h); ui.d.push_alpha(o.clamp(0.0, 1.0)); ui.d.push_xf(Xf::about(p2(c.cx(), c.b()), 0.85 + 0.15 * o, 0.0)); ui.set_layer(4); ui.card(c, 28.0, th.sc, 1.0); ui.hit(k, c, Cursor::Arrow);
    let mut y = c.y + 14.0; let mut row = |ui: &mut Ui, icon: char, t: &str| { let q = rect(c.x + 20.0, y, c.w - 40.0, 54.0); y += 54.0; ui.icon(icon, p2(q.x + 12.0, q.cy()), 21.0, 0.0, th.on_var); ui.label(t, rect(q.x + 36.0, q.y, 190.0, q.h), st(14.5, 600), th.on_surface); q };
    let d = if video { &mut a.set.videos.delay } else { &mut a.set.shots.delay }; let all = [0u32, 3, 5, 10]; let q = row(ui, ic::TIMER, "Selbstauslöser"); if let Some(i) = ui.seg(sub(k, 1), rect(q.r() - 220.0, q.cy() - 18.0, 220.0, 36.0), &[(None, "Aus"), (None, "3 s"), (None, "5 s"), (None, "10 s")], all.iter().position(|x| x == d).unwrap_or(0)) { *d = all[i]; }
    let sw = |ui: &mut Ui, i: u64, q: Rect, v: &mut bool| ui.switch(sub(k, i), rect(q.r() - 52.0, q.cy() - 16.0, 52.0, 32.0), v);
    if video { let v = &mut a.set.videos; let q = row(ui, ic::SPEED, "Bilder pro Sekunde"); let f = [30u32, 60, 120]; if let Some(i) = ui.seg(sub(k, 2), rect(q.r() - 190.0, q.cy() - 18.0, 190.0, 36.0), &[(None, "30"), (None, "60"), (None, "120")], f.iter().position(|x| *x == v.fps).unwrap_or(1)) { v.fps = f[i]; } let q = row(ui, ic::VOLUME_UP, "Systemton"); sw(ui, 3, q, &mut v.system_audio); let q = row(ui, ic::MIC, "Mikrofon"); let mut m = v.mic.is_some(); if sw(ui, 4, q, &mut m) { v.mic = m.then(String::new); } let q = row(ui, ic::ARROW_SELECTOR_TOOL, "Mauszeiger"); sw(ui, 5, q, &mut v.cursor); let q = row(ui, ic::ADS_CLICK, "Klicks hervorheben"); sw(ui, 6, q, &mut v.clicks); }
    else { let q = row(ui, ic::ARROW_SELECTOR_TOOL, "Mauszeiger"); sw(ui, 7, q, &mut a.set.shots.cursor); let q = row(ui, ic::SHADOW, "Schatten bei Fenstern"); sw(ui, 8, q, &mut a.set.shots.shadow); }
    ui.d.pop_xf(); ui.d.pop_alpha();
}
