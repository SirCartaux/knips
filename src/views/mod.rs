//! Ansichten: verteilt je Fenster und zeichnet, was überall gleich ist (Menü, Meldungen, Hinweise).
pub mod editor; pub mod gallery; pub mod hud; pub mod overlay; pub mod settings; pub mod thumb; pub mod tray;
use crate::{app::*, ffi::now, gfx::{icons as ic, *}, model::*, platform::{self as pf, win::{self, Kind, W}}, ui::*};

pub fn draw(a: &mut App, w: &W, ui: &mut Ui) {
    let all = rect(0.0, 0.0, ui.size.x, ui.size.y);
    if a.menu.as_ref().is_some_and(|m| m.win == w.id && !m.closing) { ui.blocked = true; }
    w.paint_backdrop(a, ui, all);
    match w.kind { Kind::Main => gallery::main(a, w, ui, all), Kind::Editor => editor::draw(a, w, ui, all), Kind::Overlay(d) => overlay::draw(a, w, ui, d, all), Kind::Thumb => thumb::draw(a, w, ui, all), Kind::Hud => hud::draw(a, w, ui, all), Kind::Frame => hud::frame(a, w, ui, all), Kind::Tray => tray::draw(a, w, ui, all) }
    ui.blocked = false; menu(a, w, ui, all); if !w.kind.panel() { snacks(a, ui, all); } tip(ui, all);
}
/// Kurzer Hinweis in einer Pille.
pub fn pill(ui: &mut Ui, c: P2, text: &str, size: f32, bg: Col, fg: Col) -> Rect { let s = st(size, 600); let w = ui.width(text, s) + size * 2.0; let r = rect(c.x - w * 0.5, c.y - size * 1.15, w, size * 2.3); ui.d.rect(r, r.h * 0.5, bg); ui.label_c(text, r, s, fg); r }
fn menu(a: &mut App, w: &W, ui: &mut Ui, all: Rect) {
    let Some(m) = &a.menu else { return }; if m.win != w.id { return; } let (uid, closing, at) = (m.uid, m.closing, m.at); let k = id(("menu", uid)); let e = ui.spring_from(k, 0.0, if closing { 0.0 } else { 1.0 }, if closing { Sp::FX } else { Sp(0.78, 700.0) }); if closing && e < 0.03 { a.menu = None; return; }
    ui.set_layer(20); let th = ui.th; let mut mw = 180f32; for i in &m.items { mw = mw.max(ui.width(&i.label, st(14.0, 500)) + 84.0); } let mh: f32 = 12.0 + m.items.iter().map(|i| if i.sep { 9.0 } else { 38.0 }).sum::<f32>();
    let bg = ui.hit(sub(k, 1), all, Cursor::Arrow); let x = at.x.min(all.r() - mw - 10.0).max(8.0); let y = if at.y + mh > all.b() - 8.0 { (at.y - mh).max(8.0) } else { at.y }; let r = rect(x, y, mw, mh); let up = y < at.y;
    ui.d.push_alpha(e.min(1.0)); ui.d.push_xf(Xf::about(p2(at.x.clamp(r.x, r.r()), if up { r.b() } else { r.y }), 0.86 + 0.14 * e, 0.0)); ui.card(r, 18.0, th.sc, 1.0); ui.hit(sub(k, 2), r, Cursor::Arrow); let mut y = r.y + 6.0; let mut act = None;
    for (n, i) in a.menu.as_mut().unwrap().items.iter_mut().enumerate() {
        if i.sep { ui.divider(r.x + 14.0, y + 4.0, r.w - 28.0); y += 9.0; continue; } let q = rect(r.x + 6.0, y, r.w - 12.0, 38.0); y += 38.0; let kk = id((k, n)); let rs = ui.hit(kk, q, Cursor::Hand); let fg = if i.danger { th.error } else { th.on_surface }; let sel = i.check == Some(true); if sel { ui.d.rect(q, 13.0, th.tertiary_c); } ui.ink(kk, q, 13.0, rs, fg);
        let hv = ui.on(kk ^ 1, rs.hover, Sp::BOUNCY); let c = if sel { th.on_tertiary_c } else if i.danger { th.error } else { th.on_var }; if i.check != Some(false) { ui.icon(if sel { ic::CHECK } else { i.icon }, p2(q.x + 20.0, q.cy()), 19.0 + 1.5 * hv, hv.clamp(0.0, 1.0), c); } ui.label(&i.label, rect(q.x + 42.0, q.y, q.w - 50.0, q.h), st(14.0, 500), if sel { th.on_tertiary_c } else { fg }); if rs.click && !closing { act = i.act.take(); }
    }
    ui.d.pop_xf(); ui.d.pop_alpha(); let esc = ui.key_any(kc::ESC, Mods::default()); let m = a.menu.as_mut().unwrap(); if act.is_some() || bg.down || bg.rclick || esc { m.closing = true; ui.wake_next(); } if let Some(f) = act { f(a); } ui.set_layer(0);
}
fn snacks(a: &mut App, ui: &mut Ui, all: Rect) {
    let t = now(); let mut y = all.b() - 22.0; let mut run = None; let mut dead = vec![]; ui.set_ghost_layer(); let th = ui.th;
    for i in (0..a.snacks.len()).rev() {
        let s = &a.snacks[i]; let k = id(("snack", s.uid)); let out = t > s.until; let e = ui.spring_from(k, 0.0, if out { 0.0 } else { 1.0 }, Sp::STD); if out && e < 0.02 { dead.push(s.uid); continue; }
        let (bg, fg) = if s.err { (th.error_c, th.on_error_c) } else { (th.inv, th.on_inv) }; let bw = s.act.as_ref().map_or(0.0, |x| ui.width(&x.0, st(14.0, 700)) + 34.0); let tw = ui.width(&s.text, st(14.0, 500)).min(all.w - 200.0 - bw); let lines = ui.para_h(&s.text, tw + 1.0, st(14.0, 500), 19.0); let (w, h) = (tw + 72.0 + bw, lines + 29.0);
        let r = rect(all.cx() - w * 0.5, y - h + 40.0 * (1.0 - e), w, h); y -= (h + 8.0) * e.clamp(0.0, 1.0); ui.d.push_alpha(e.clamp(0.0, 1.0)); ui.d.push_xf(Xf::about(r.center(), 0.9 + 0.1 * e, 0.0)); ui.card(r, 16.0, bg, 0.7); ui.hit(sub(k, 1), r, Cursor::Arrow); ui.icon(s.icon, p2(r.x + 26.0, r.cy()), 20.0, 1.0, if s.err { th.error } else { th.inv_primary }); ui.para(&s.text, r.x + 48.0, r.y + 14.0, tw + 1.0, st(14.0, 500), 19.0, fg);
        if let Some((l, _)) = &s.act { let b = rect(r.r() - bw - 4.0, r.cy() - 18.0, bw, 36.0); let rs = ui.hit(sub(k, 2), b, Cursor::Hand); ui.ink(sub(k, 2), b, 18.0, rs, th.inv_primary); ui.label_c(l, b, st(14.0, 700), th.inv_primary); if rs.click { run = Some(i); } } ui.d.pop_xf(); ui.d.pop_alpha();
    }
    if let Some(i) = run { a.snacks[i].until = 0.0; if let Some((_, f)) = a.snacks[i].act.take() { f(a); } } if !dead.is_empty() { a.snacks.retain(|s| !dead.contains(&s.uid)); } ui.layer = 0;
}
fn tip(ui: &mut Ui, all: Rect) { let Some((r, t, k)) = ui.tip.take() else { return }; ui.set_ghost_layer(); let th = ui.th; let e = ui.enter(id(("tip", k)), 0.0, Sp::STD); let w = ui.width(&t, st(12.5, 500)) + 22.0; let x = (r.cx() - w * 0.5).clamp(6.0, (all.r() - w - 6.0).max(6.0)); let y = if r.b() + 40.0 > all.b() { r.y - 36.0 } else { r.b() + 8.0 }; let q = rect(x, y, w, 28.0); ui.d.push_alpha(e.clamp(0.0, 1.0)); ui.d.push_xf(Xf::about(q.center(), 0.85 + 0.15 * e, 0.0)); ui.d.rect(q, 9.0, th.inv); ui.label_c(&t, q, st(12.5, 500), th.on_inv); ui.d.pop_xf(); ui.d.pop_alpha(); ui.layer = 0; }
/// Bild mittig beschnitten in eine Fläche legen.
pub fn cover(i: Img, r: Rect) -> [f32; 4] { let (a, b) = (i.w / i.h, r.w / r.h); if a > b { let f = b / a; [0.5 - f * 0.5, 0.0, 0.5 + f * 0.5, 1.0] } else { let f = a / b; [0.0, 0.5 - f * 0.5, 1.0, 0.5 + f * 0.5] } }
/// Menü einer Aufnahme, gleich in Karte, Verlauf und Schnellmenü.
pub fn entry_menu(a: &mut App, w: &W, at: P2, i: u64) {
    let Some(e) = a.entry(i).cloned() else { return }; let main = w.kind == Kind::Main; let mut v = vec![mi(ic::EDIT, if e.video { "Ansehen und kürzen" } else { "Bearbeiten" }, move |a| a.open_view(i, main, true)), mi(ic::OPEN_IN_NEW, "Öffnen", move |a| a.click_entry(i, ClickAct::Open)), mi(ic::FOLDER_OPEN, &*pf::t("Im Finder zeigen"), move |a| a.click_entry(i, ClickAct::Reveal)), msep(), mi(ic::CONTENT_COPY, "Kopieren", move |a| a.copy(i))];
    if let Some(p) = e.path.clone() { v.push(mi(ic::TEXT_SNIPPET, "Dateipfad kopieren", move |a| { pf::set_clipboard(&p.to_string_lossy()); a.snack(ic::CONTENT_COPY, "Pfad kopiert"); })); } v.push(mi(ic::SAVE_AS, "Kopie sichern unter …", move |a| a.save_copy(i)));
    if e.video && a.ctls.contains_key(&i) { v.push(mi(ic::CANCEL, "Kompression abbrechen", move |a| if let Some(c) = a.ctls.get(&i) { c.cancel(); })); } else if e.video && e.path.is_some() { v.push(mi(ic::COMPRESS, "Noch einmal komprimieren", move |a| a.queue_vid(i, false))); } v.push(msep()); v.push(mi(ic::DELETE, "In den Papierkorb", move |a| a.delete(i)).danger()); a.open_menu(w.id, at, v); ui_wake(w);
}
fn ui_wake(w: &W) { w.request(); }
/// So liegt ein Bild gerade im Fenster: Textur, Fläche, Eckenradius, Ausschnitt.
pub type Pic = (Img, Rect, f32, [f32; 4]);
/// Zieht eine Aufnahme als Datei aus dem Fenster. An der Maus hängt genau das Bild, das eben noch hier lag, in gleicher Größe.
/// Gezeichnet wird mit den Schriften des Fensters: `a.fonts` ist während eines Bildes nur ein leerer Platzhalter.
pub fn drag_out(a: &mut App, w: &W, ui: &mut Ui, l: &[(u64, Pic)]) -> bool {
    if w.dragging() { return false; } let files = a.drag_files(&l.iter().map(|x| x.0).collect::<Vec<_>>()); if files.is_empty() { return false; } let sc = w.scale(); let mut items: Vec<win::DragItem> = vec![];
    for (i, f) in files { let Some((_, (img, r, rad, uv))) = l.iter().find(|x| x.0 == i).copied() else { continue }; let size = p2(r.w.ceil(), r.h.ceil()); let r = rect(r.x, r.y, size.x, size.y); if let Some(p) = items.iter().find(|p| p.r == r) { let px = p.px.clone(); items.push(win::DragItem { file: f, px, r }); continue; } let mut d = Draw::default(); d.image(img.tex, rect(0.0, 0.0, r.w, r.h), rad, uv, 1.0); items.push(win::DragItem { file: f, px: std::rc::Rc::new(a.gpu.offscreen(&d, &mut ui.f, (size.x, size.y), sc, [0.0; 4])), r }); }
    let ok = w.start_drag(&items); if !ok { a.drag_done(false); } ok
}
/// Menü für mehrere ausgewählte Aufnahmen.
pub fn many_menu(a: &mut App, w: &W, at: P2, l: Vec<u64>) { let (x, y, z) = (l.clone(), l.clone(), l); a.open_menu(w.id, at, vec![mi(ic::FOLDER_OPEN, &*pf::t("Im Finder zeigen"), move |a| { let f: Vec<_> = x.iter().filter_map(|i| a.entry(*i)?.path.clone()).collect(); pf::reveal(&f); }), mi(ic::CONTENT_COPY, format!("{} Dateien kopieren", y.len()), move |a| a.copy_many(&y)), msep(), mi(ic::DELETE, format!("{} in den Papierkorb", z.len()), move |a| a.delete_many(&z)).danger()]); }
