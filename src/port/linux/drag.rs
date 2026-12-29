//! Ziehen in andere Programme nach dem XDND-Protokoll. Knips fragt die Maus selbst ab, statt sie zu greifen: So läuft die Oberfläche weiter.
use super::{x11::{outline, put, X}, *};
use crate::ffi::now;
use winit::raw_window_handle as _;
use x11rb::{connection::Connection, protocol::{shape::{self, ConnectionExt as _}, xproto::*, Event}, wrapper::ConnectionExt as _, CURRENT_TIME, NONE};
type Win = x11rb::protocol::xproto::Window;
fn e(x: impl std::fmt::Display) -> String { format!("Ziehen: {x}") }
/// Durchsichtiges Bild, das der Maus folgt.
struct Ghost { w: Win, gc: Gcontext, cm: Colormap }
impl Ghost {
    fn new(x: &X, q: &Pull, at: (i32, i32)) -> Result<Ghost, String> {
        let c = &x.c; let s = &c.setup().roots[x.num]; let v = s.allowed_depths.iter().find(|d| d.depth == 32).and_then(|d| d.visuals.iter().find(|v| v.class == VisualClass::TRUE_COLOR)).ok_or("Ziehen: keine durchsichtigen Fenster")?.visual_id; let (w, cm, gc) = (c.generate_id().map_err(e)?, c.generate_id().map_err(e)?, c.generate_id().map_err(e)?);
        c.create_colormap(ColormapAlloc::NONE, cm, x.root, v).map_err(e)?; c.create_window(32, w, x.root, at.0 as i16, at.1 as i16, q.w as u16, q.h as u16, 0, WindowClass::INPUT_OUTPUT, v, &CreateWindowAux::new().background_pixel(0).border_pixel(0).colormap(cm).override_redirect(1)).map_err(e)?.check().map_err(e)?; c.change_property32(PropMode::REPLACE, w, x.at._NET_WM_WINDOW_TYPE, AtomEnum::ATOM, &[x.at._NET_WM_WINDOW_TYPE_DND]).map_err(e)?;
        c.shape_rectangles(shape::SO::SET, shape::SK::INPUT, ClipOrdering::UNSORTED, w, 0, 0, &[]).map_err(e)?; if !composited() { c.shape_rectangles(shape::SO::SET, shape::SK::BOUNDING, ClipOrdering::UNSORTED, w, 0, 0, &outline(&q.px, q.w, 110)).map_err(e)?; } c.create_gc(gc, w, &CreateGCAux::new()).map_err(e)?; c.map_window(w).map_err(e)?; put(c, w, gc, 32, q.w, q.h, &q.px)?; Ok(Ghost { w, gc, cm })
    }
    fn to(&self, x: &X, at: (i32, i32)) { let _ = x.c.configure_window(self.w, &ConfigureWindowAux::new().x(at.0).y(at.1).stack_mode(StackMode::ABOVE)); let _ = x.c.flush(); }
    fn close(self, x: &X) { let _ = x.c.free_gc(self.gc); let _ = x.c.destroy_window(self.w); let _ = x.c.free_colormap(self.cm); let _ = x.c.flush(); }
}
/// Fenster unter der Maus, das Dateien annimmt: (Fenster, Empfänger der Nachrichten, Fassung des Protokolls).
fn target(x: &X, px: i32, py: i32) -> Option<(Win, Win, u32)> {
    let get = |w: Win, p: u32| x.c.get_property(false, w, p, AtomEnum::ANY, 0, 1).ok()?.reply().ok()?.value32()?.next(); let probe = |w: Win| { let to = get(w, x.at.XdndProxy).filter(|q| get(*q, x.at.XdndProxy) == Some(*q)).unwrap_or(w); get(to, x.at.XdndAware).filter(|v| *v >= 3).map(|v| (w, to, v.min(5))) };
    let mut w = x.root; let mut hit = None; for _ in 0..32 { let t = x.c.translate_coordinates(x.root, w, px as i16, py as i16).ok()?.reply().ok()?; if t.child == NONE { break; } w = t.child; if let Some(h) = probe(w) { hit = Some(h); break; } } hit.or_else(|| probe(x.root))
}
pub fn drag(_: &winit::window::Window, l: Vec<Pull>, lifted: impl Fn() + Send + 'static, done: impl Fn(bool) + Send + 'static) { let from = win::press_at(); std::thread::spawn(move || { let ok = run(&l, from, &lifted).unwrap_or_else(|e| { eprintln!("{e}"); lifted(); false }); done(ok); }); }
fn run(l: &[Pull], from: (i32, i32), lifted: &dyn Fn()) -> Result<bool, String> {
    let x = X::new()?; let c = &x.c; let at = &x.at; let q = l.first().ok_or("nichts zu ziehen")?; let src = c.generate_id().map_err(e)?; c.create_window(0, src, x.root, -10, -10, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &CreateWindowAux::new().override_redirect(1).event_mask(EventMask::PROPERTY_CHANGE)).map_err(e)?.check().map_err(e)?;
    // Uhr des Servers: viele Programme lehnen Ziehvorgänge ohne gültigen Zeitstempel ab.
    c.change_property32(PropMode::REPLACE, src, at.XdndAware, AtomEnum::ATOM, &[5]).map_err(e)?; c.change_property32(PropMode::REPLACE, src, at.XdndTypeList, AtomEnum::ATOM, &[at.URIS]).map_err(e)?; c.flush().map_err(e)?; let mut t0 = CURRENT_TIME; let lim = now() + 0.5; while now() < lim { match c.poll_for_event().map_err(e)? { Some(Event::PropertyNotify(p)) => { t0 = p.time; break; } Some(_) => {} None => std::thread::sleep(Duration::from_millis(1)) } } let s0 = now(); let time = || if t0 == CURRENT_TIME { t0 } else { t0.wrapping_add(((now() - s0) * 1000.0) as u32) };
    c.set_selection_owner(src, at.XdndSelection, t0).map_err(e)?; let ghost = Ghost::new(&x, q, (q.x, q.y)).map_err(|m| eprintln!("{m}")).ok(); lifted(); let (dx, dy) = (from.0 - q.x, from.1 - q.y);
    let uris: String = l.iter().map(|p| uri(&p.file) + "\r\n").collect(); let send = |(w, to, _): (Win, Win, u32), ty: u32, d: [u32; 5]| { let _ = c.send_event(false, to, EventMask::NO_EVENT, ClientMessageEvent::new(32, w, ty, d)); let _ = c.flush(); };
    let (mut over, mut open, mut yes, mut sent, mut told): (Option<(Win, Win, u32)>, bool, bool, f64, (i32, i32)) = (None, false, false, 0.0, (i32::MIN, 0)); let mut drop: Option<f64> = None; let mut out = false; let mut pos = from; let end;
    'los: loop {
        while let Some(ev) = c.poll_for_event().map_err(e)? { match ev {
            Event::ClientMessage(m) => { let d = m.data.as_data32(); if m.type_ == at.XdndStatus && over.is_some_and(|o| o.0 == d[0]) { open = false; yes = d[1] & 1 != 0; } else if m.type_ == at.XdndFinished && drop.is_some() { end = over.is_none_or(|o| o.2 < 5 || d[1] & 1 != 0); break 'los; } }
            Event::SelectionRequest(r) => { let p = if r.property == NONE { r.target } else { r.property }; let ok = if r.target == at.TARGETS { c.change_property32(PropMode::REPLACE, r.requestor, p, AtomEnum::ATOM, &[at.TARGETS, at.URIS]).is_ok() } else if r.target == at.URIS { c.change_property8(PropMode::REPLACE, r.requestor, p, at.URIS, uris.as_bytes()).is_ok() } else { false }; let _ = c.send_event(false, r.requestor, EventMask::NO_EVENT, SelectionNotifyEvent { response_type: SELECTION_NOTIFY_EVENT, sequence: 0, time: r.time, requestor: r.requestor, selection: r.selection, target: r.target, property: if ok { p } else { NONE } }); let _ = c.flush(); } _ => {} } }
        if let Some(t) = drop { if now() - t > 12.0 { end = false; break; } std::thread::sleep(Duration::from_millis(4)); continue; }
        let p = c.query_pointer(x.root).map_err(e)?.reply().map_err(e)?; let held = p.mask.contains(KeyButMask::BUTTON1); let esc = c.query_keymap().map_err(e)?.reply().map_err(e)?.keys[1] & 2 != 0;
        if held && !out { pos = (p.root_x.into(), p.root_y.into()); if let Some(g) = &ghost { g.to(&x, (pos.0 - dx, pos.1 - dy)); } }
        if esc { if let Some(o) = over { send(o, at.XdndLeave, [src, 0, 0, 0, 0]); } end = false; break; } out |= !held;
        if !open || now() - sent > 1.0 {
            let t = if out { over } else { target(&x, pos.0, pos.1) }; if t != over { if let Some(o) = over { send(o, at.XdndLeave, [src, 0, 0, 0, 0]); } over = t; yes = false; open = false; told = (i32::MIN, 0); if let Some(o) = over { send(o, at.XdndEnter, [src, o.2 << 24, at.URIS, 0, 0]); } }
            match over { Some(o) if told != pos => { send(o, at.XdndPosition, [src, 0, (pos.0 as u32) << 16 | pos.1 as u32 & 0xFFFF, time(), at.XdndActionCopy]); told = pos; open = true; sent = now(); }
                Some(o) if out => { if yes { send(o, at.XdndDrop, [src, 0, time(), 0, 0]); drop = Some(now()); if let Some(g) = &ghost { let _ = c.unmap_window(g.w); let _ = c.flush(); } } else { send(o, at.XdndLeave, [src, 0, 0, 0, 0]); end = false; break; } } None if out => { end = false; break; } _ => {} }
        } std::thread::sleep(Duration::from_millis(if out { 3 } else { 7 }));
    }
    // Ohne Ziel fliegt das Bild an seinen Platz zurück.
    if let Some(g) = ghost { if !end { let a = (pos.0 - dx, pos.1 - dy); let t = now(); if drop.is_some() { let _ = c.map_window(g.w); } loop { let k = ((now() - t) / 0.26).min(1.0); let f = 1.0 - (1.0 - k).powi(3); g.to(&x, (a.0 + (f64::from(q.x - a.0) * f) as i32, a.1 + (f64::from(q.y - a.1) * f) as i32)); if k >= 1.0 { break; } std::thread::sleep(Duration::from_millis(7)); } } g.close(&x); } let _ = c.destroy_window(src); let _ = c.flush(); Ok(end)
}
