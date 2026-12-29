//! Hauptfenster: Navigation, Verlauf nach Tagen, Ersparnis und die Begrüßung.
use super::*;
use chrono::{Datelike, Local, NaiveDate, TimeZone};
use std::{cell::RefCell, collections::{HashMap, HashSet}};
use crate::ui::Kind as K;
const NAV: [(char, &str); 7] = [(ic::PHOTO_LIBRARY, "Aufnahmen"), (ic::TUNE, "Allgemein"), (ic::PHOTO_CAMERA, "Fotos"), (ic::VIDEOCAM, "Videos"), (ic::PICTURE_IN_PICTURE_ALT, "Nach der Aufnahme"), (ic::KEYBOARD, "Kürzel"), (ic::PALETTE, "Aussehen")];
pub fn main(a: &mut App, w: &W, ui: &mut Ui, all: Rect) {
    let th = ui.th; if !a.set.general.welcomed || !a.allowed { return welcome(a, ui, all); }
    ui.d.rect(all, 0.0, th.bg); let mut r = all; let nav = r.cut_l(232.0); let top = if cfg!(mac) { 58.0 } else { 26.0 }; // auf dem Mac liegen darüber die Fensterknöpfe
    let k = id("haupt"); let turn = ui.spring(sub(k, 77), a.tab as f32 * 0.9, Sp(0.5, 160.0)); logo(ui, p2(nav.x + 40.0, nav.y + top + 20.0), 17.0, turn, th.primary, th.on_primary); ui.label("Knips", rect(nav.x + 68.0, nav.y + top, 140.0, 40.0), st(24.0, 700), th.on_surface);
    let y0 = nav.y + top + 60.0; let at = |i: usize| y0 + i as f32 * 46.0 + if i > 0 { 30.0 } else { 0.0 }; let py = ui.spring(k, at(a.tab), Sp(0.7, 520.0)); ui.d.rect(rect(nav.x + 14.0, py, nav.w - 20.0, 42.0), 21.0, th.primary_c); ui.label("Einstellungen", rect(nav.x + 30.0, at(1) - 27.0, 160.0, 22.0), st(12.5, 700), th.on_var);
    for (i, (icn, l)) in NAV.iter().enumerate() { let q = rect(nav.x + 14.0, at(i), nav.w - 20.0, 42.0); let kk = id((k, l)); let rs = ui.hit(kk, q, Cursor::Hand); let s = ui.on(kk ^ 1, a.tab == i, Sp::STD).clamp(0.0, 1.0); let h = ui.on(kk ^ 2, rs.hover, Sp::BOUNCY); ui.ink(kk, q, 21.0, rs, th.on_surface); let c = th.on_var.mix(th.on_primary_c, s); ui.icon(*icn, p2(q.x + 24.0, q.cy()), 20.0 + 1.5 * h, s, c); ui.label(l, rect(q.x + 46.0, q.y, q.w - 50.0, q.h), st(14.0, if a.tab == i { 700 } else { 500 }), c); if rs.click && a.tab != i { a.tab = i; a.fields.clear(); a.key_rec = None; ui.set_focus(0); } }
    savings(a, ui, rect(nav.x + 14.0, all.b() - 122.0, nav.w - 20.0, 106.0), sub(k, 9));
    let r = rect(r.x, r.y + 8.0, r.w - 8.0, r.h - 16.0); ui.d.rect(r, 28.0, th.sc_low); ui.d.push_clip(r, 28.0); if a.tab == 0 { grid(a, w, ui, r); } else { settings::draw(a, w, ui, r); } ui.d.pop_clip();
}
/// Knips-Zeichen: Keksblüte mit Blende.
pub fn logo(ui: &mut Ui, c: P2, r: f32, t: f32, bg: Col, fg: Col) { ui.d.blob(c, r, Shape::COOKIE9, Shape::COOKIE9, 0.0, t, bg); ui.d.blob(c, r * 0.56, Shape::CIRCLE, Shape::CIRCLE, 0.0, 0.0, fg); ui.d.blob(c, r * 0.33, Shape::COOKIE4, Shape::COOKIE4, 0.0, -t, bg); }
fn savings(a: &App, ui: &mut Ui, r: Rect, k: Id) { let (mut b, mut n) = (0u64, 0u64); for e in &a.log { if e.state == State::Done && !e.temp && e.after > 0 { b += e.before; n += e.after.min(e.before); } } if b == 0 || r.y < 480.0 { return; } let th = ui.th; let fr = 1.0 - n as f32 / b as f32; ui.d.rect(r, 24.0, th.sc); let c = p2(r.x + 42.0, r.cy()); let f = ui.enter(k, 0.2, Sp::SLOW).clamp(0.0, 1.0) * fr; { use std::f32::consts::{FRAC_PI_2, TAU}; let sw = f * TAU; ui.d.arc(c, 24.0, 5.0, -FRAC_PI_2, sw.max(0.01), 1.2, 13.0, -f * 9.0, th.primary); let rest = TAU - sw - 0.56; if rest > 0.05 { ui.d.arc(c, 22.8, 5.0, sw - FRAC_PI_2 + 0.28, rest, 0.0, 0.0, 0.0, th.primary_c); } } ui.label_c(&format!("{:.0}%", f * 100.0), rect(c.x - 24.0, c.y - 10.0, 48.0, 20.0), st(12.0, 700), th.on_surface); let v = ui.count(sub(k, 2), (b - n) as f64, 0.2); ui.label(&fmt_size(v as u64), rect(r.x + 82.0, r.cy() - 25.0, r.w - 88.0, 28.0), st(20.0, 700), th.on_surface); ui.label("Speicher gespart", rect(r.x + 82.0, r.cy() + 2.0, r.w - 88.0, 20.0), st(12.0, 500), th.on_var); }
const MONTHS: [&str; 12] = ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"];
const DAYS: [&str; 7] = ["Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag", "Sonntag"];
/// Überschrift eines Tages: groß, was man sofort versteht, klein daneben das genaue Datum. Dazu das Jahr, wenn es eine eigene Überschrift braucht.
/// Aktueller Monat und aktuelles Jahr fallen weg: „Heute“, „Gestern“, „Vorgestern“, Wochentag, „Vor 12 Tagen“.
fn day_head(n: i32, today: i32) -> (String, String, Option<i32>) {
    let of = |n| NaiveDate::from_num_days_from_ce_opt(n).unwrap_or_default(); let (d, h) = (of(n), of(today)); let date = format!("{}. {}", d.day(), MONTHS[d.month0() as usize]); let wd = DAYS[d.weekday().num_days_from_monday() as usize];
    match today - n {
        0 => ("Heute".into(), date, None), 1 => ("Gestern".into(), date, None), 2 => ("Vorgestern".into(), date, None), 3..=6 => (wd.into(), date, None),
        k if k > 0 && (d.year(), d.month()) == (h.year(), h.month()) => (format!("Vor {k} Tagen"), format!("{wd}, {date}"), None),
        _ => (date, wd.into(), (d.year() != h.year()).then_some(d.year())),
    }
}
/// Kalendertag eines Zeitpunkts. Gemerkt, weil die Galerie das in jedem Bild für jede Aufnahme braucht.
fn day_no(t: i64, today: i32) -> i32 { thread_local! { static C: RefCell<(i32, HashMap<i64, i32>)> = RefCell::new((0, HashMap::new())); } C.with_borrow_mut(|c| { if c.0 != today { *c = (today, HashMap::new()); } *c.1.entry(t).or_insert_with(|| Local.timestamp_opt(t, 0).single().unwrap_or_else(Local::now).num_days_from_ce()) }) }

/// Auswahl wie im Finder.
#[derive(Default)] pub struct Picks { pub on: HashSet<u64>, /// zuletzt angefasst: Ziel der Leertaste
    pub focus: Option<u64>, /// Anfang eines Bereichs mit ⇧
    anchor: Option<u64>, /// Aufziehen eines Rahmens: Startpunkt im Inhalt und die Auswahl davor
    band: Option<(P2, HashSet<u64>)> }
impl Picks {
    pub fn only(&mut self, i: u64) { self.on = HashSet::from([i]); self.focus = Some(i); self.anchor = Some(i); }
    fn clear(&mut self) { self.on.clear(); self.focus = None; self.anchor = None; }
    fn range(&mut self, order: &[u64], i: u64, add: bool) { let at = |x: Option<u64>| x.and_then(|x| order.iter().position(|o| *o == x)); let Some(b) = at(Some(i)) else { return }; let Some(a) = at(self.anchor) else { return self.only(i) }; if !add { self.on.clear(); } self.on.extend(&order[a.min(b)..=a.max(b)]); self.focus = Some(i); }
    /// Maustaste gedrückt. Eine schon ausgewählte Aufnahme behält ohne Zusatztaste die ganze Auswahl, damit sich alle zusammen ziehen lassen.
    fn press(&mut self, order: &[u64], i: u64, cmd: bool, shift: bool) { if shift { self.range(order, i, cmd); } else if cmd { if self.on.remove(&i) { if self.focus == Some(i) { self.focus = order.iter().find(|o| self.on.contains(o)).copied(); } } else { self.on.insert(i); self.focus = Some(i); } self.anchor = Some(i); } else if self.on.contains(&i) { self.focus = Some(i); } else { self.only(i); } }
    /// Verschwundene Aufnahmen vergessen.
    fn tidy(&mut self, order: &[u64]) { if self.on.is_empty() && self.focus.is_none() { return; } let all: HashSet<u64> = order.iter().copied().collect(); self.on.retain(|i| all.contains(i)); for x in [&mut self.focus, &mut self.anchor] { if x.is_some_and(|i| !all.contains(&i)) { *x = None; } } }
}
/// Nachbar für die Pfeiltasten. Hoch und runter suchen die nächste Reihe, auch über Überschriften und halb volle Reihen hinweg.
fn next_to(rs: &[Rect], at: usize, code: u16) -> usize {
    match code { kc::LEFT => at.saturating_sub(1), kc::RIGHT => (at + 1).min(rs.len() - 1), _ => {
        let c = rs[at]; let down = code == kc::DOWN; let row = rs.iter().map(|r| r.y).filter(|y| if down { *y > c.y + 1.0 } else { *y < c.y - 1.0 }).min_by(|a, b| (a - c.y).abs().total_cmp(&(b - c.y).abs())); let Some(y) = row else { return at };
        (0..rs.len()).filter(|n| (rs[*n].y - y).abs() < 1.0).min_by(|a, b| (rs[*a].x - c.x).abs().total_cmp(&(rs[*b].x - c.x).abs())).unwrap_or(at) } }
}
fn grid(a: &mut App, w: &W, ui: &mut Ui, r: Rect) {
    let th = ui.th; let k = id("galerie"); let mut top = r; let bar = top.cut_t(84.0); let tw = ui.label("Aufnahmen", rect(bar.x + 28.0, bar.y + 22.0, 260.0, 40.0), st(28.0, 700), th.on_surface); let mut x = bar.r() - 24.0;
    for (l, icn, kind, act) in [("Leiste", ic::TUNE, K::Tonal, Action::Toolbar), ("Filmen", ic::VIDEOCAM, K::Tonal, Action::RecordRegion), ("Foto", ic::PHOTO_CAMERA, K::Filled, Action::Region)].into_iter().rev() { let bw = ui.btn_w(l, Some(icn)); x -= bw; if ui.btn(id((k, l)), rect(x, bar.y + 21.0, bw, 42.0), l, Some(icn), kind) { pf::later(move |a| a.action(act)); } x -= 8.0; }
    let v: Vec<Entry> = a.log.iter().filter(|e| !e.temp).cloned().collect(); if v.is_empty() { a.picks.clear(); empty(a, ui, top); return; } let order: Vec<u64> = v.iter().map(|e| e.id).collect(); let mut pk = std::mem::take(&mut a.picks); pk.tidy(&order);
    let many = ui.on(sub(k, 30), pk.on.len() > 1, Sp::FAST).clamp(0.0, 1.0); if many > 0.01 && pk.on.len() > 1 { let n: u64 = v.iter().filter(|e| pk.on.contains(&e.id)).map(|e| e.after).sum(); ui.label(&format!("{} ausgewählt  ·  {}", pk.on.len(), fmt_size(n)), rect(bar.x + 44.0 + tw, bar.y + 28.0, (x - bar.x - 56.0 - tw).max(0.0), 32.0), st(13.0, 500), th.on_var.a(many)); }
    // Aufteilung: Jahre, Tage und Kacheln, in Inhaltskoordinaten
    let off = ui.scroll(k, top); let pad = 24.0; let g = 12.0; let iw = top.w - pad * 2.0; let cols = ((iw + g) / 232.0).floor().max(1.0); let cw = (iw - g * (cols - 1.0)) / cols; let ch = cw * 0.64 + 48.0; let today = Local::now().num_days_from_ce();
    let mut rs: Vec<Rect> = Vec::with_capacity(v.len()); let mut heads: Vec<(f32, String, Option<String>)> = vec![]; let (mut y, mut col, mut cur, mut year) = (0.0f32, 0.0f32, i32::MIN, None);
    for e in &v { let d = day_no(e.at, today); if d != cur { if col > 0.0 { y += ch + g; col = 0.0; } if cur != i32::MIN { y += 10.0; } cur = d; let (t, s, yr) = day_head(d, today); if yr.is_some() && yr != year { heads.push((y, yr.unwrap().to_string(), None)); y += 36.0; } year = yr; heads.push((y, t, Some(s))); y += 36.0; } rs.push(rect(top.x + pad + col * (cw + g), y, cw, ch)); col += 1.0; if col >= cols { col = 0.0; y += ch + g; } } if col > 0.0 { y += ch + g; }
    let base = top.y + 4.0 - off; let m = ui.mouse; let md = ui.mods; let add = md.cmd || md.shift;
    // Tasten
    if ui.focus == 0 && ui.is_top() && ui.take_key(kc::SPACE) { if let Some(i) = pk.focus { pf::later(move |a| a.peek(i)); } } if ui.key(kc::RET, Mods::default()) { if let Some(i) = pk.focus { pf::later(move |a| a.open_view(i, true, true)); } }
    let chosen = |pk: &Picks| order.iter().filter(|i| pk.on.contains(i)).copied().collect::<Vec<_>>(); for m in std::mem::take(&mut ui.menu_cmds) { let c = chosen(&pk); match m { win::M_ALL => { pk.on = order.iter().copied().collect(); pk.focus = pk.focus.or(order.first().copied()); pk.anchor = pk.anchor.or(pk.focus); } win::M_COPY if !c.is_empty() => a.copy_many(&c), win::M_DELETE if !c.is_empty() => a.delete_many(&c), _ => {} } }
    for code in [kc::LEFT, kc::RIGHT, kc::UP, kc::DOWN] { for shift in [false, true] { if ui.key(code, Mods { shift, ..Mods::default() }) { let n = pk.focus.and_then(|f| order.iter().position(|o| *o == f)).map_or(0, |n| next_to(&rs, n, code)); if shift { pk.range(&order, order[n], false); } else { pk.only(order[n]); } ui.reveal(k, rs[n].y + 4.0, ch); } } }
    // Freie Fläche: abwählen oder einen Rahmen aufziehen
    ui.d.push_clip(top, 0.0); let bg = ui.hit(sub(k, 31), top, Cursor::Arrow); if bg.down { ui.set_focus(0); if !add { pk.clear(); } pk.band = Some((p2(m.x, m.y - base), pk.on.clone())); }
    let mut band = None; if !bg.held { pk.band = None; } else if let (true, Some((p, old))) = (bg.drag, &pk.band) {
        let c = p2(m.x, m.y.clamp(top.y, top.b()) - base); let q = rect(p.x.min(c.x), p.y.min(c.y), (p.x - c.x).abs(), (p.y - c.y).abs()); let hits: HashSet<u64> = rs.iter().zip(&order).filter(|(r, _)| r.x < q.r() && r.r() > q.x && r.y < q.b() && r.b() > q.y).map(|x| *x.1).collect(); let on: HashSet<u64> = old.symmetric_difference(&hits).copied().collect();
        if on != pk.on { pk.on = on; let near = |i: &&u64| order.iter().position(|o| o == *i); pk.anchor = hits.iter().min_by_key(near).copied(); pk.focus = pk.anchor.or(pk.on.iter().min_by_key(near).copied()); } band = Some(q);
        let push = (m.y - (top.b() - 28.0)).max(0.0) - ((top.y + 28.0) - m.y).max(0.0); if push != 0.0 { let o = ui.scroll_state(k).off; ui.scroll_to(k, o + push.clamp(-60.0, 60.0) * 2.5); ui.wake_next(); }
    }
    for (hy, t, s) in &heads { let hy = base + hy; if hy + 34.0 < top.y || hy > top.b() { continue; } let q = rect(top.x + pad + 4.0, hy, iw - 8.0, 30.0); match s { None => { ui.label(t, q, st(19.0, 700), th.on_surface); } Some(s) => { let tw = ui.label(t, q, st(14.5, 700), th.primary); ui.label(s, rect(q.x + tw + 9.0, q.y + 0.5, q.w - tw - 9.0, q.h), st(12.0, 500), th.on_var.a(0.72)); } } }
    for (n, e) in v.iter().enumerate() {
        let q0 = rs[n].off(0.0, base); let kk = id((k, e.id)); if q0.b() < top.y - 100.0 || q0.y > top.b() + 100.0 { continue; }
        let q = ui.glide(kk ^ 1, q0.off(0.0, off), Sp::STD).off(0.0, -off); let en = ui.enter(kk ^ 2, (n as f32 * 0.02).min(0.3), Sp::STD); let rsp = ui.hit(kk, q, Cursor::Hand); let h = ui.spring(kk ^ 3, if rsp.hover { 1.0 } else { 0.0 }, Sp::BOUNCY); let p = ui.on(kk ^ 4, rsp.held, Sp::FAST); let sel = ui.on(kk ^ 5, pk.on.contains(&e.id), Sp::FAST).clamp(0.0, 1.0);
        ui.d.push_alpha(en.clamp(0.0, 1.0)); ui.d.push_xf(Xf::about(q.center(), 0.9 + 0.1 * en - 0.02 * p, 0.0)); ui.d.rect(q, 22.0, th.sc.mix(th.primary_c, sel)); ui.ink(kk, q, 22.0, rsp, th.on_surface); let im = rect(q.x + 6.0, q.y + 6.0, q.w - 12.0, q.h - 54.0); ui.d.rect(im, 17.0, th.sc_high); let pic = e.file().and_then(|f| a.img.get(f, 640)); let al = if pic.is_some() { ui.enter(kk ^ 6, 0.0, Sp::FXS).clamp(0.0, 1.0) } else { 0.0 };
        match pic { Some(m) => { let c = cover(m, im); let z = 0.018 * h.max(0.0); let (cw, ch) = (c[2] - c[0], c[3] - c[1]); ui.d.image(m.tex, im, 17.0, [c[0] + cw * z, c[1] + ch * z, c[2] - cw * z, c[3] - ch * z], al) }, None => { let bad = e.file().is_none_or(|f| a.img.failed(f, 640)); if bad { ui.icon(ic::IMAGE, im.center(), 30.0, 0.0, th.outline); } else { ui.loader(im.center(), 14.0, th.primary, None); } } }
        if e.video { let t = fmt_time(e.secs); let bw = ui.width(&t, st(12.0, 700)) + 34.0; let b = rect(im.x + 8.0, im.b() - 32.0, bw, 24.0); ui.d.rect(b, 12.0, Col::BLACK.a(0.62)); ui.icon(ic::PLAY_ARROW, p2(b.x + 14.0, b.cy()), 16.0, 1.0, Col::WHITE); ui.label(&t, rect(b.x + 25.0, b.y, bw, 24.0), st(12.0, 700), Col::WHITE); }
        if sel > 0.01 && many > 0.01 { let c = p2(im.r() - 17.0, im.y + 17.0); let z = sel * many; ui.d.blob(c, 11.5 * z, Shape::COOKIE9, Shape::COOKIE9, 0.0, 0.0, th.primary); ui.icon(ic::CHECK, c, 15.0 * z, 1.0, th.on_primary); }
        let nm = e.path.as_ref().and_then(|p| p.file_stem()).map_or_else(|| e.name(), |s| s.to_string_lossy().into_owned()); ui.label(&nm, rect(q.x + 14.0, q.b() - 45.0, q.w - 28.0, 20.0), st(13.0, 600), th.on_surface);
        let line = rect(q.x + 14.0, q.b() - 26.0, q.w - 28.0, 18.0); let quiet = th.on_var.a(0.72);
        match a.progress(e.id) { Some(p) if p.started => { let t = if e.video { format!("{:.0} %", p.frac * 100.0) } else { "wird klein".into() }; let tw = ui.label(&t, line, st(11.5, 600), th.primary); ui.wave_bar(kk ^ 7, rect(line.x + tw + 10.0, line.y, line.w - tw - 10.0, line.h), if e.video { Some(p.frac) } else { None }, th.primary, th.primary_c); } Some(_) => { ui.label(if e.video { "wartet auf die Kompression" } else { "wartet" }, line, st(11.5, 500), th.on_var); }
            None if e.state == State::Failed => { ui.label("Kompression fehlgeschlagen", line, st(11.5, 500), th.error); }
            // Vorher grau, nachher grün, die Maße ganz leise rechts
            None => { let (old, new) = (fmt_size(e.before), fmt_size(e.after)); let mut x = line.x; if e.saved() > 0.005 && old != new { x += ui.label(&old, line, st(11.5, 500), quiet) + 7.0; x += ui.label(&new, rect(x, line.y, line.r() - x, line.h), st(11.5, 600), th.good); } else { x += ui.label(&new, line, st(11.5, 500), quiet); } let dim = format!("{} × {}", e.w, e.h); if ui.width(&dim, st(11.0, 450)) + 12.0 < line.r() - x { ui.label_r(&dim, line, st(11.0, 450), th.on_var.a(0.5)); } } }
        ui.d.pop_xf(); ui.d.pop_alpha(); let i = e.id;
        if rsp.down { ui.set_focus(0); pk.press(&order, i, md.cmd, md.shift); } if rsp.click && !add { pk.only(i); } if rsp.dbl && !add { pf::later(move |a| a.open_view(i, true, true)); }
        if rsp.rclick { if !pk.on.contains(&i) { pk.only(i); } let c = chosen(&pk); if c.len() > 1 { many_menu(a, w, m, c); } else { entry_menu(a, w, m, i); } }
        if let (true, Some(m), true) = (rsp.drag_start, pic, pk.on.contains(&i)) { // die ganze Auswahl mitnehmen, die angefasste Aufnahme zuerst
            let me: Pic = (m, im, 17.0, cover(m, im)); let mut l = vec![(i, me)]; for (n, e) in v.iter().enumerate() { if e.id != i && pk.on.contains(&e.id) { let q = rs[n].off(0.0, base); let q = rect(q.x + 6.0, q.y + 6.0, q.w - 12.0, q.h - 54.0); let seen = q.b() > top.y && q.y < top.b(); let t = if seen { e.file().and_then(|f| a.img.get(f, 640)) } else { None }; l.push((e.id, t.map_or(me, |t| (t, q, 17.0, cover(t, q))))); } } drag_out(a, w, ui, &l);
        }
    }
    if let Some(q) = band { let q = q.off(0.0, base); ui.d.border(q, 10.0f32.min(q.w * 0.5).min(q.h * 0.5), 1.5, th.primary.a(0.13), th.primary.a(0.75)); }
    ui.d.pop_clip(); ui.scroll_end(k, top, y + 20.0); a.picks = pk;
}
fn combo_of(a: &App, x: Action) -> String { a.set.general.keys.iter().find(|k| k.0 == x).map_or_else(|| "–".into(), |k| k.1.text()) }
fn empty(a: &App, ui: &mut Ui, r: Rect) { let th = ui.th; let e = ui.enter(id("leer"), 0.05, Sp(0.6, 260.0)); let c = p2(r.cx(), r.cy() - 70.0); ui.d.push_xf(Xf::about(c, 0.7 + 0.3 * e, 0.0)); { let t = if ui.reduce { 0.0 } else { ui.t as f32 * 0.25 }; ui.d.blob(c, 56.0, Shape::COOKIE9, Shape::COOKIE9, 0.0, t, th.primary_c); } ui.icon(ic::PHOTO_CAMERA, c, 46.0, 1.0, th.on_primary_c); ui.d.pop_xf(); if !ui.reduce { ui.wake_next(); } ui.label_c("Bereit zum Knipsen", rect(r.x, c.y + 72.0, r.w, 34.0), st(22.0, 700), th.on_surface); let t = format!("{} wählt sofort einen Bereich,  {} öffnet die Leiste mit allen Optionen.", combo_of(a, Action::Region), combo_of(a, Action::Toolbar)); ui.label_c(&t, rect(r.x, c.y + 108.0, r.w, 24.0), st(14.0, 450), th.on_var); }
fn welcome(a: &mut App, ui: &mut Ui, all: Rect) {
    let th = ui.th; ui.d.rect(all, 0.0, th.bg); let k = id("willkommen"); let r = all.mid(620.0, 560.0); let e = ui.enter(k, 0.0, Sp(0.6, 260.0)); if !ui.reduce { ui.wake_next(); } let c = p2(r.cx(), r.y + 78.0); ui.d.push_xf(Xf::about(c, 0.5 + 0.5 * e, (1.0 - e) * -1.2)); let t = if ui.reduce { 0.0 } else { ui.t as f32 * 0.25 }; logo(ui, c, 62.0, t, th.primary, th.on_primary); ui.d.pop_xf();
    ui.label_c("Hallo, ich bin Knips", rect(r.x, r.y + 158.0, r.w, 44.0), st(32.0, 700), th.on_surface); ui.label_c("Fotos und Videos vom Bildschirm: jedes Detail, kaum Speicherplatz.", rect(r.x, r.y + 202.0, r.w, 26.0), st(15.5, 450), th.on_var);
    let mut y = r.y + 252.0; let mut step = |ui: &mut Ui, n: u64, done: bool, icn: char, t: &str, s: &str| { let ee = ui.enter(sub(k, n + 40), 0.1 + 0.07 * n as f32, Sp::STD); let q = rect(r.x, y + 26.0 * (1.0 - ee), r.w, 84.0); y += 92.0; ui.d.push_alpha(ee.clamp(0.0, 1.0)); ui.d.rect(q, 26.0, th.sc_low); let o = ui.on(sub(k, n + 60), done, Sp::BOUNCY); let c = p2(q.x + 46.0, q.cy()); ui.d.blob(c, 24.0, Shape::CIRCLE, Shape::COOKIE9, o.clamp(0.0, 1.0), o * 0.7, th.primary_c.mix(th.primary, o.clamp(0.0, 1.0))); ui.icon(if done { ic::CHECK } else { icn }, c, 24.0, 1.0, th.on_primary_c.mix(th.on_primary, o.clamp(0.0, 1.0))); ui.label(t, rect(q.x + 86.0, q.y + 15.0, q.w - 260.0, 24.0), st(16.0, 700), th.on_surface); ui.para(s, q.x + 86.0, q.y + 39.0, q.w - 270.0, st(12.5, 450), 17.0, th.on_var); ui.d.pop_alpha(); q };
    let ok = a.allowed; let q = step(ui, 1, ok, ic::SECURITY, "Bildschirm sehen dürfen", if ok { "Erlaubt. Es kann losgehen." } else { "Schalte Knips in den Systemeinstellungen frei und starte es danach neu." }); if !ok { if ui.btn(sub(k, 1), rect(q.r() - 148.0, q.cy() - 38.0, 130.0, 36.0), "Freigeben", None, K::Filled) { a.ask_right(); } if ui.btn(sub(k, 2), rect(q.r() - 148.0, q.cy() + 2.0, 130.0, 36.0), "Neu starten", None, K::Tonal) { pf::relaunch(); } }
    let s = format!("{} knipst sofort einen Bereich, {} öffnet die Leiste mit allem. Alles änderbar.", combo_of(a, Action::Region), combo_of(a, Action::Toolbar)); step(ui, 2, true, ic::KEYBOARD, "Deine Kürzel", &s);
    if ui.btn_en(sub(k, 3), rect(r.cx() - 110.0, r.b() - 60.0, 220.0, 54.0), "Los geht’s", Some(ic::ROCKET_LAUNCH), K::Filled, ok) { a.set.general.welcomed = true; a.save(); }
}
#[cfg(test)] mod tests {
    use super::*;
    fn no(y: i32, m: u32, d: u32) -> i32 { NaiveDate::from_ymd_opt(y, m, d).unwrap().num_days_from_ce() }
    #[test] fn day_heads() {
        let t = no(2026, 12, 29); let h = |y, m, d| { let (a, b, c) = day_head(no(y, m, d), t); (a, b, c) };
        assert_eq!(h(2026, 12, 29), ("Heute".into(), "29. Dezember".into(), None)); assert_eq!(h(2026, 12, 28).0, "Gestern"); assert_eq!(h(2026, 12, 27).0, "Vorgestern"); assert_eq!(h(2026, 12, 25).0, "Freitag");
        assert_eq!(h(2026, 12, 17), ("Vor 12 Tagen".into(), "Donnerstag, 17. Dezember".into(), None)); assert_eq!(h(2026, 11, 14), ("14. November".into(), "Samstag".into(), None)); assert_eq!(h(2025, 11, 14), ("14. November".into(), "Freitag".into(), Some(2025)));
        // Über den Jahreswechsel bleibt „Gestern“ gestern und bekommt keine Jahreszahl
        assert_eq!(day_head(no(2026, 12, 31), no(2027, 1, 1)), ("Gestern".into(), "31. Dezember".into(), None)); assert_eq!(day_head(no(2026, 12, 20), no(2027, 1, 1)).2, Some(2026));
    }
    #[test] fn finder_picks() {
        let o = [1, 2, 3, 4, 5, 6]; let mut p = Picks::default(); let on = |p: &Picks| { let mut v: Vec<u64> = p.on.iter().copied().collect(); v.sort_unstable(); v };
        p.press(&o, 2, false, false); assert_eq!(on(&p), [2]); p.press(&o, 4, false, true); assert_eq!(on(&p), [2, 3, 4]); p.press(&o, 1, false, true); assert_eq!(on(&p), [1, 2]); // Bereich dreht sich um den Anker
        p.press(&o, 6, true, false); assert_eq!(on(&p), [1, 2, 6]); p.press(&o, 1, true, false); assert_eq!(on(&p), [2, 6]); p.press(&o, 2, false, false); assert_eq!(on(&p), [2, 6]); assert_eq!(p.focus, Some(2)); // bleibt zum Ziehen erhalten
        p.press(&o, 3, false, false); assert_eq!(on(&p), [3]); p.tidy(&[1, 2]); assert!(p.on.is_empty() && p.focus.is_none());
    }
    #[test] fn arrows_cross_groups() {
        // Heute zwei Aufnahmen, gestern drei: runter von der zweiten landet unter ihr, nicht drei Plätze weiter
        let r: Vec<Rect> = [(0.0, 0.0), (10.0, 0.0), (0.0, 50.0), (10.0, 50.0), (20.0, 50.0)].map(|(x, y)| rect(x, y, 9.0, 9.0)).to_vec();
        assert_eq!(next_to(&r, 1, kc::DOWN), 3); assert_eq!(next_to(&r, 4, kc::UP), 1); assert_eq!(next_to(&r, 0, kc::UP), 0); assert_eq!(next_to(&r, 4, kc::RIGHT), 4);
    }
}
