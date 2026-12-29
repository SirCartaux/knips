//! X11: Bildschirm und Fenster lesen, Fensterformen, Tastenkürzel. Alles läuft über eine eigene Verbindung neben der von winit.
use super::*;
use crate::{encode::Pix, ffi::now, platform::keys, record::Source};
use std::sync::Mutex;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use x11rb::{connection::Connection, protocol::{composite::{self, ConnectionExt as _}, damage::{self, ConnectionExt as _}, shape::{self, ConnectionExt as _}, shm::{self, ConnectionExt as _}, xfixes::ConnectionExt as _, xproto::{self, *}, Event}, rust_connection::RustConnection, CURRENT_TIME, NONE};
x11rb::atom_manager! { pub Atoms: AtomsCookie { _NET_CLIENT_LIST_STACKING, _NET_WM_NAME, _NET_WM_STATE, _NET_WM_STATE_HIDDEN, _NET_WM_WINDOW_TYPE, _NET_WM_WINDOW_TYPE_DOCK, _NET_WM_WINDOW_TYPE_DESKTOP, _NET_WM_WINDOW_TYPE_DND, _NET_FRAME_EXTENTS, _GTK_FRAME_EXTENTS, _NET_ACTIVE_WINDOW, _NET_WORKAREA, _NET_CURRENT_DESKTOP, UTF8_STRING, WM_STATE, XdndAware, XdndProxy, XdndSelection, XdndTypeList, XdndEnter, XdndPosition, XdndStatus, XdndLeave, XdndDrop, XdndFinished, XdndActionCopy, TARGETS, KNIPS_ZEIT, URIS: b"text/uri-list", } }
pub struct X { pub c: RustConnection, pub root: Window32, pub at: Atoms, pub num: usize }
type Window32 = xproto::Window; type Fenster = winit::window::Window;
fn e(x: impl std::fmt::Display) -> String { format!("X11: {x}") }
impl X { pub fn new() -> Result<X, String> { let (c, num) = x11rb::connect(None).map_err(e)?; let s = &c.setup().roots[num]; let root = s.root; let at = Atoms::new(&c).map_err(e)?.reply().map_err(e)?; let _ = c.composite_query_version(0, 4).map(|r| r.reply()); let _ = c.xfixes_query_version(5, 0).map(|r| r.reply()); let _ = c.damage_query_version(1, 1).map(|r| r.reply()); Ok(X { c, root, at, num }) } }
/// Gemeinsame Verbindung für kurze Fragen.
pub fn x() -> Option<&'static X> { static C: OnceLock<Option<X>> = OnceLock::new(); C.get_or_init(|| X::new().ok()).as_ref() }
fn id(w: &Fenster) -> Window32 { match w.window_handle().map(|h| h.as_raw()) { Ok(RawWindowHandle::Xlib(h)) => h.window as u32, Ok(RawWindowHandle::Xcb(h)) => h.window.get(), _ => NONE } }
pub fn composited() -> bool { x().is_some_and(|x| x.c.intern_atom(false, format!("_NET_WM_CM_S{}", x.num).as_bytes()).ok().and_then(|r| r.reply().ok()).and_then(|a| x.c.get_selection_owner(a.atom).ok()?.reply().ok()).is_some_and(|o| o.owner != NONE)) }
impl X {
    fn list(&self, w: Window32, p: u32, t: impl Into<u32>) -> Vec<u32> { self.c.get_property(false, w, p, t.into(), 0, 4096).ok().and_then(|r| r.reply().ok()).and_then(|r| r.value32().map(|v| v.collect())).unwrap_or_default() }
    fn text(&self, w: Window32, p: u32, t: u32) -> String { self.c.get_property(false, w, p, t, 0, 1024).ok().and_then(|r| r.reply().ok()).map(|r| String::from_utf8_lossy(&r.value).into_owned()).unwrap_or_default() }
    fn app(&self, w: Window32) -> String { let s = self.text(w, AtomEnum::WM_CLASS.into(), AtomEnum::STRING.into()); let s = s.split('\0').filter(|s| !s.is_empty()).next_back().unwrap_or("").to_string(); let mut c = s.rsplit('.').next().unwrap_or("").chars(); c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str()) }
    /// Lage auf dem Schirm mit dem Rahmen des Fensterverwalters, ohne den unsichtbaren Schattenrand mancher Programme.
    fn bounds(&self, w: Window32) -> Option<[i32; 4]> { let g = self.c.get_geometry(w).ok()?.reply().ok()?; let t = self.c.translate_coordinates(w, self.root, 0, 0).ok()?.reply().ok()?; let mut r = [i32::from(t.dst_x), i32::from(t.dst_y), i32::from(g.width), i32::from(g.height)]; let f = |p: u32| { let v = self.list(w, p, AtomEnum::CARDINAL); (v.len() == 4).then(|| [v[0] as i32, v[1] as i32, v[2] as i32, v[3] as i32]) }; if let Some(b) = f(self.at._GTK_FRAME_EXTENTS) { r = [r[0] + b[0], r[1] + b[2], r[2] - b[0] - b[1], r[3] - b[2] - b[3]]; } else if let Some(b) = f(self.at._NET_FRAME_EXTENTS) { r = [r[0] - b[0], r[1] - b[2], r[2] + b[0] + b[1], r[3] + b[2] + b[3]]; } Some(r) }
    /// Oberstes Fenster, in das der Fensterverwalter `w` gesteckt hat.
    fn top(&self, w: Window32) -> Window32 { let mut w = w; while let Some(t) = self.c.query_tree(w).ok().and_then(|r| r.reply().ok()) { if t.parent == t.root || t.parent == NONE { break; } w = t.parent; } w }
}
fn screen_rect() -> [i32; 4] { x().map_or([0, 0, 1, 1], |x| { let s = &x.c.setup().roots[x.num]; x.c.get_geometry(x.root).ok().and_then(|r| r.reply().ok()).map_or([0, 0, i32::from(s.width_in_pixels), i32::from(s.height_in_pixels)], |g| [0, 0, i32::from(g.width), i32::from(g.height)]) }) }

// ---- Fenster ----
static BEFORE: Mutex<Option<(Window32, Window32)>> = Mutex::new(None);
/// Tastatur zum Fenster. Knips' Leisten verwaltet kein Fensterverwalter, ihnen gibt Knips sie selbst und später zurück.
pub fn focus(w: &Fenster) { let Some(x) = x() else { return }; let w = id(w); let own = x.c.get_window_attributes(w).ok().and_then(|r| r.reply().ok()).is_some_and(|a| a.override_redirect); if own { if let Some(f) = x.c.get_input_focus().ok().and_then(|r| r.reply().ok()) { if f.focus != w && f.focus > 1 { BEFORE.lock().unwrap().get_or_insert((w, f.focus)); } } let _ = x.c.set_input_focus(InputFocus::PARENT, w, CURRENT_TIME); } else { let m = ClientMessageEvent::new(32, w, x.at._NET_ACTIVE_WINDOW, [2, 0, 0, 0, 0]); let _ = x.c.send_event(false, x.root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, m); } let _ = x.c.flush(); }
pub fn gone(w: &Fenster) { let Some(x) = x() else { return }; let w = id(w); let mut b = BEFORE.lock().unwrap(); if let Some((o, f)) = *b { if o == w { *b = None; let now = x.c.get_input_focus().ok().and_then(|r| r.reply().ok()).map_or(0, |f| f.focus); if now <= 1 || now == w { let _ = x.c.set_input_focus(InputFocus::PARENT, f, CURRENT_TIME); let _ = x.c.flush(); } } } }
pub fn placed(w: &Fenster, r: [i32; 4], k: Kind) { if !k.panel() || wayland() && matches!(k, Kind::Overlay(_)) { return; } if let Some(x) = x() { let _ = x.c.configure_window(id(w), &ConfigureWindowAux::new().x(r[0]).y(r[1]).width(r[2].max(1) as u32).height(r[3].max(1) as u32).stack_mode(StackMode::ABOVE)); let _ = x.c.flush(); } }
fn rects(r: &[[i32; 4]]) -> Vec<Rectangle> { r.iter().filter(|r| r[2] > 0 && r[3] > 0).map(|r| Rectangle { x: r[0] as i16, y: r[1] as i16, width: r[2] as u16, height: r[3] as u16 }).collect() }
pub fn input_shape(w: &Fenster, r: &[[i32; 4]]) { if let Some(x) = x() { let _ = x.c.shape_rectangles(shape::SO::SET, shape::SK::INPUT, ClipOrdering::UNSORTED, id(w), 0, 0, &rects(r)); let _ = x.c.flush(); } }
/// Zusammenhängende sichtbare Stücke eines Bildes (RGBA oder BGRA), zeilenweise.
pub fn outline(px: &[u8], w: usize, min: u8) -> Vec<Rectangle> { let mut o: Vec<Rectangle> = vec![]; let mut last: Vec<(usize, usize, usize)> = vec![]; for (y, row) in px.chunks_exact(w * 4).enumerate() { let mut run: Vec<(usize, usize)> = vec![]; let mut s = None; for x in 0..=w { let on = x < w && row[x * 4 + 3] >= min; match (on, s) { (true, None) => s = Some(x), (false, Some(a)) => { run.push((a, x)); s = None; } _ => {} } }
    if run.len() == last.len() && run.iter().zip(&last).all(|(a, b)| (a.0, a.1) == (b.0, b.1)) { for l in &last { o[l.2].height += 1; } } else { last = run.into_iter().map(|(a, b)| { o.push(Rectangle { x: a as i16, y: y as i16, width: (b - a) as u16, height: 1 }); (a, b, o.len() - 1) }).collect(); } } o }
/// Schreibt ein vormultipliziertes BGRA-Bild ins Fenster, in Streifen, die in eine Anfrage passen.
pub fn put(c: &impl Connection, d: Drawable, gc: Gcontext, depth: u8, w: usize, h: usize, px: &[u8]) -> Result<(), String> { let rows = ((c.maximum_request_bytes().min(4 << 20) - 64) / (w * 4)).clamp(1, h.max(1)); for (i, b) in px.chunks(rows * w * 4).enumerate() { c.put_image(ImageFormat::Z_PIXMAP, d, gc, w as u16, (b.len() / (w * 4)) as u16, 0, (i * rows) as i16, 0, depth, b).map_err(e)?; } c.flush().map_err(e) }
/// Übergibt ein im Speicher gezeichnetes Bild (RGBA, vormultipliziert) ans Fenster.
pub fn paint(w: &Fenster, pw: usize, ph: usize, px: &[u8]) {
    let Some(x) = x() else { return }; let d = id(w); let Some(g) = x.c.get_geometry(d).ok().and_then(|r| r.reply().ok()) else { return }; if pw == 0 || ph == 0 { return; } let b: Vec<u8> = px.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], p[3]]).collect();
    if !composited() { let _ = x.c.shape_rectangles(shape::SO::SET, shape::SK::BOUNDING, ClipOrdering::UNSORTED, d, 0, 0, &outline(&b, pw, 110)); } if let Ok(gc) = x.c.generate_id() { let _ = x.c.create_gc(gc, d, &CreateGCAux::new()); if let Err(e) = put(&x.c, d, gc, g.depth, pw, ph, &b) { eprintln!("{e}"); } let _ = x.c.free_gc(gc); let _ = x.c.flush(); }
}
pub fn work(r: [i32; 4]) -> [i32; 4] {
    // Leisten melden ihren Platz am Rand des ganzen Schirms; zählen soll nur, was diesen Bildschirm betrifft.
    let Some(x) = x() else { return r }; let d = x.list(x.root, x.at._NET_CURRENT_DESKTOP, AtomEnum::CARDINAL).first().copied().unwrap_or(0) as usize; let v = x.list(x.root, x.at._NET_WORKAREA, AtomEnum::CARDINAL); let Some(w) = v.get(d * 4..d * 4 + 4) else { return r }; let w = [w[0] as i32, w[1] as i32, w[2] as i32, w[3] as i32]; let (a, b) = (r[0].max(w[0]), r[1].max(w[1])); let (c, d) = ((r[0] + r[2]).min(w[0] + w[2]), (r[1] + r[3]).min(w[1] + w[3])); if c - a > r[2] / 2 && d - b > r[3] / 2 { [a, b, c - a, d - b] } else { r }
}
fn pointer() -> Option<QueryPointerReply> { let x = x()?; x.c.query_pointer(x.root).ok()?.reply().ok() }
pub fn mouse() -> Option<(i32, i32)> { pointer().map(|p| (p.root_x.into(), p.root_y.into())) }
pub fn pressed() -> Option<(bool, i32, i32)> { if wayland() { return None; } pointer().map(|p| (p.mask.contains(KeyButMask::BUTTON1), p.root_x.into(), p.root_y.into())) }
pub fn front() -> String { x().and_then(|x| x.list(x.root, x.at._NET_ACTIVE_WINDOW, AtomEnum::WINDOW).first().copied().filter(|w| *w != NONE).map(|w| x.app(w))).unwrap_or_default() }
pub fn windows() -> Vec<(u32, String, String, [i32; 4])> {
    if wayland() { return vec![(0, "Fenster".into(), "Dein Desktop fragt gleich, welches".into(), screen_rect())]; } let Some(x) = x() else { return vec![] }; let mut l = x.list(x.root, x.at._NET_CLIENT_LIST_STACKING, AtomEnum::WINDOW); if l.is_empty() { l = x.c.query_tree(x.root).ok().and_then(|r| r.reply().ok()).map(|t| t.children).unwrap_or_default(); }
    l.into_iter().rev().filter_map(|w| { let a = x.c.get_window_attributes(w).ok()?.reply().ok()?; if a.map_state != MapState::VIEWABLE || a.override_redirect || x.list(w, x.at._NET_WM_STATE, AtomEnum::ATOM).contains(&x.at._NET_WM_STATE_HIDDEN) { return None; } let t = x.list(w, x.at._NET_WM_WINDOW_TYPE, AtomEnum::ATOM); if t.contains(&x.at._NET_WM_WINDOW_TYPE_DOCK) || t.contains(&x.at._NET_WM_WINDOW_TYPE_DESKTOP) { return None; } let r = x.bounds(w).filter(|r| r[2] >= 40 && r[3] >= 40)?; let mut n = x.text(w, x.at._NET_WM_NAME, x.at.UTF8_STRING); if n.is_empty() { n = x.text(w, AtomEnum::WM_NAME.into(), AtomEnum::STRING.into()); } Some((w, x.app(w), n, r)) }).collect()
}

// ---- Bilder lesen ----
/// Speicherbereich, den sich Knips und der X-Server teilen: spart bei jedem Bild das Kopieren durch die Leitung.
struct Shm { seg: shm::Seg, p: *mut u8, n: usize }
/// Liest Bildpunkte als BGRA; `alpha` bleibt nur bei Fenstern mit eigener Deckkraft erhalten.
struct Reader { x: X, shm: Option<Shm> } unsafe impl Send for Reader {}
impl Drop for Reader { fn drop(&mut self) { self.free(); } }
impl Reader {
    fn new() -> Result<Reader, String> { Ok(Reader { x: X::new()?, shm: None }) }
    fn free(&mut self) { if let Some(s) = self.shm.take() { let _ = self.x.c.shm_detach(s.seg); let _ = self.x.c.flush(); unsafe { libc::shmdt(s.p.cast()); } } }
    fn room(&mut self, n: usize) -> bool { if self.shm.as_ref().is_some_and(|s| s.n >= n) { return true; } self.free(); unsafe { let i = libc::shmget(libc::IPC_PRIVATE, n, libc::IPC_CREAT | 0o600); if i < 0 { return false; } let p = libc::shmat(i, std::ptr::null(), 0); let ok = p as isize != -1 && self.x.c.generate_id().is_ok_and(|seg| { let ok = self.x.c.shm_attach(seg, i as u32, false).is_ok_and(|r| r.check().is_ok()); if ok { self.shm = Some(Shm { seg, p: p.cast(), n }); } ok }); libc::shmctl(i, libc::IPC_RMID, std::ptr::null_mut()); if !ok && p as isize != -1 { libc::shmdt(p); } ok } }
    fn read(&mut self, d: Drawable, r: [i32; 4], to: &mut Vec<u8>) -> Result<u8, String> {
        let n = (r[2] * r[3] * 4) as usize; to.clear(); let depth = if self.room(n) { let s = self.shm.as_ref().unwrap(); let q = self.x.c.shm_get_image(d, r[0] as i16, r[1] as i16, r[2] as u16, r[3] as u16, !0, ImageFormat::Z_PIXMAP.into(), s.seg, 0).map_err(e)?.reply().map_err(e)?; to.extend_from_slice(unsafe { std::slice::from_raw_parts(s.p, n) }); q.depth } else { let q = self.x.c.get_image(ImageFormat::Z_PIXMAP, d, r[0] as i16, r[1] as i16, r[2] as u16, r[3] as u16, !0).map_err(e)?.reply().map_err(e)?; if q.data.len() < n { return Err("X11: unbekanntes Bildformat".into()); } to.extend_from_slice(&q.data[..n]); q.depth };
        // Bildschirme mit 10 Bit je Farbe auf 8 Bit bringen
        if depth == 30 { for p in to.chunks_exact_mut(4) { let v = u32::from_le_bytes([p[0], p[1], p[2], p[3]]); p.copy_from_slice(&[(v >> 2) as u8, (v >> 12) as u8, (v >> 22) as u8, 255]); } } else if depth != 32 { for p in to.chunks_exact_mut(4) { p[3] = 255; } } Ok(depth)
    }
    /// Malt den Mauszeiger dazu; `o` ist die linke obere Ecke des Bildes auf dem Schirm.
    fn cursor(&self, o: (i32, i32), w: usize, h: usize, px: &mut [u8]) { let Some(c) = self.x.c.xfixes_get_cursor_image().ok().and_then(|r| r.reply().ok()) else { return }; let (cx, cy) = (i32::from(c.x) - i32::from(c.xhot) - o.0, i32::from(c.y) - i32::from(c.yhot) - o.1); let cw = i32::from(c.width).max(1); for (i, v) in c.cursor_image.iter().enumerate() { let (x, y) = (cx + i as i32 % cw, cy + i as i32 / cw); if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 { continue; } let p = &mut px[(y as usize * w + x as usize) * 4..][..4]; let a = v >> 24; for (k, s) in [(0, v & 255), (1, v >> 8 & 255), (2, v >> 16 & 255)] { p[k] = (s + u32::from(p[k]) * (255 - a) / 255).min(255) as u8; } } }
}
fn pix(w: usize, h: usize, mut b: Vec<u8>, alpha: bool) -> Pix { for p in b.chunks_exact_mut(4) { p.swap(0, 2); let a = u32::from(p[3]); if alpha && a != 0 && a != 255 { for v in &mut p[..3] { *v = ((u32::from(*v) * 255 + a / 2) / a).min(255) as u8; } } } Pix { w, h, px: b, alpha, icc: vec![] } }
pub fn grab(l: &[[i32; 4]], cursor: bool) -> Result<Vec<Pix>, String> { if wayland() { return portal::grab(l, screen_rect(), cursor); } let mut r = Reader::new()?; l.iter().map(|a| { let mut b = vec![]; r.read(r.x.root, *a, &mut b)?; if cursor { r.cursor((a[0], a[1]), a[2] as usize, a[3] as usize, &mut b); } Ok(pix(a[2] as usize, a[3] as usize, b, false)) }).collect() }
/// Inhalt eines Fensters, auch wenn andere darüberliegen.
struct Live { r: Reader, w: Window32, top: Window32, pm: Option<Pixmap>, size: (u16, u16), cut: [i32; 4] }
impl Live {
    fn new(w: Window32) -> Result<Live, String> { let r = Reader::new()?; let top = r.x.top(w); let fresh = r.x.c.composite_redirect_window(top, composite::Redirect::AUTOMATIC).map_err(e)?.check().is_ok(); if fresh && !composited() { std::thread::sleep(Duration::from_millis(150)); } let mut l = Live { r, w, top, pm: None, size: (0, 0), cut: [0; 4] }; l.fit()?; Ok(l) }
    /// Neues Bildlager holen, wenn das Fenster seine Größe geändert hat.
    fn fit(&mut self) -> Result<(), String> { let c = &self.r.x.c; let gone = |_| "Das Fenster wurde geschlossen".to_string(); let g = c.get_geometry(self.top).map_err(e)?.reply().map_err(gone)?; if self.pm.is_none() || (g.width, g.height) != self.size { let id = c.generate_id().map_err(e)?; c.composite_name_window_pixmap(self.top, id).map_err(e)?.check().map_err(gone)?; if let Some(o) = self.pm.replace(id) { let _ = c.free_pixmap(o); } self.size = (g.width, g.height); } let b = self.r.x.bounds(self.w).ok_or("Das Fenster wurde geschlossen")?; let t = c.translate_coordinates(self.top, self.r.x.root, 0, 0).map_err(e)?.reply().map_err(gone)?; let (x, y) = ((b[0] - i32::from(t.dst_x)).max(0), (b[1] - i32::from(t.dst_y)).max(0)); self.cut = [x, y, b[2].min(i32::from(g.width) - x), b[3].min(i32::from(g.height) - y)]; if self.cut[2] < 1 || self.cut[3] < 1 { return Err("Das Fenster ist nicht sichtbar".into()); } Ok(()) }
    fn org(&self) -> (i32, i32) { self.r.x.bounds(self.w).map_or((0, 0), |b| (b[0], b[1])) }
}
pub fn grab_window(w: u32, cursor: bool) -> Result<Pix, String> { if wayland() { return portal::pick(); } let mut l = Live::new(w)?; let mut b = vec![]; let d = l.r.read(l.pm.unwrap(), l.cut, &mut b)?; let (w, h) = (l.cut[2] as usize, l.cut[3] as usize); if cursor { let o = l.org(); l.r.cursor(o, w, h, &mut b); } Ok(pix(w, h, b, d == 32)) }

// ---- Laufende Aufnahme ----
struct Film { l: Option<Live>, r: Option<Reader>, area: [i32; 4], cursor: bool, dmg: damage::Damage, w: usize, h: usize, at: (i32, i32), first: bool, buf: Vec<u8> }
impl Film { fn rd(&mut self) -> &mut Reader { match &mut self.l { Some(l) => &mut l.r, None => self.r.as_mut().unwrap() } } }
impl Source for Film {
    fn size(&self) -> (usize, usize) { (self.w, self.h) }
    fn grab(&mut self, to: &mut Vec<u8>) -> Result<bool, String> {
        // Nur lesen, wenn sich etwas getan hat: Der Server meldet Änderungen, die Maus fragen wir selbst.
        let dmg = self.dmg; let cur = self.cursor; let r = self.rd(); let mut new = false; while let Some(ev) = r.x.c.poll_for_event().map_err(e)? { new |= matches!(ev, Event::DamageNotify(_)); } if new { let _ = r.x.c.damage_subtract(dmg, NONE, NONE); } let m = if cur { let p = r.x.c.query_pointer(r.x.root).map_err(e)?.reply().map_err(e)?; (i32::from(p.root_x), i32::from(p.root_y)) } else { (0, 0) }; if !new && !self.first && m == self.at { return if self.l.as_ref().is_some_and(|l| l.r.x.c.get_geometry(l.w).ok().and_then(|r| r.reply().ok()).is_none()) { Err("Das Fenster wurde geschlossen".into()) } else { Ok(false) }; } self.at = m; self.first = false;
        let (w, h) = (self.w, self.h); if let Some(l) = &mut self.l { l.fit()?; let c = l.cut; let o = l.org(); let pm = l.pm.unwrap(); let mut b = std::mem::take(&mut self.buf); l.r.read(pm, c, &mut b)?; if cur { l.r.cursor(o, c[2] as usize, c[3] as usize, &mut b); } let (cw, ch) = (c[2] as usize, c[3] as usize); if (cw, ch) == (w, h) { std::mem::swap(to, &mut b); } else { to.clear(); to.resize(w * h * 4, 0); for y in 0..ch.min(h) { let n = cw.min(w) * 4; to[y * w * 4..][..n].copy_from_slice(&b[y * cw * 4..][..n]); } } self.buf = b; } else { let a = self.area; let r = self.r.as_mut().unwrap(); let root = r.x.root; r.read(root, a, to)?; if cur { r.cursor((a[0], a[1]), w, h, to); } } Ok(true)
    }
    fn origin(&self) -> Option<(i32, i32)> { Some(self.l.as_ref().map_or((self.area[0], self.area[1]), Live::org)) }
}
pub fn source(a: &Area, cursor: bool, fps: u32) -> Result<Box<dyn Source>, String> {
    if wayland() { return portal::source(a, cursor, fps); } let (l, r, area, d) = match a { Area::Screen(s, r, _) => { let rd = Reader::new()?; let root = rd.x.root; (None, Some(rd), r.unwrap_or(*s), root) } Area::Window(w) => { let l = Live::new(*w)?; let (c, t) = (l.cut, l.top); (Some(l), None, c, t) } };
    let c = &l.as_ref().map_or_else(|| r.as_ref().unwrap(), |l| &l.r).x.c; let dmg = c.generate_id().map_err(e)?; c.damage_create(dmg, d, damage::ReportLevel::NON_EMPTY).map_err(e)?.check().map_err(e)?; Ok(Box::new(Film { l, r, w: area[2] as usize, h: area[3] as usize, area, cursor, dmg, at: (0, 0), first: true, buf: vec![] }))
}

// ---- Tastenkürzel ----
/// Tastencode des X-Servers: Kern-Code plus 8.
fn code(c: u16) -> u8 { let k = match keys::lage(c) { 0 => match c { 36 => 28, 48 => 15, 49 => 57, 51 => 14, 53 => 1, 65 => 83, 67 => 55, 69 => 78, 75 => 98, 76 => 96, 78 => 74, 82 => 82, 83 => 79, 84 => 80, 85 => 81, 86 => 75, 87 => 76, 88 => 77, 89 => 71, 91 => 72, 92 => 73, 96 => 63, 97 => 64, 98 => 65, 99 => 61, 100 => 66, 101 => 67, 103 => 87, 105 => 99, 109 => 68, 111 => 88, 114 => 110, 115 => 102, 116 => 104, 117 => 111, 118 => 62, 119 => 107, 120 => 60, 121 => 109, 122 => 59, 123 => 105, 124 => 106, 125 => 108, 126 => 103, _ => return 0 }, v => v }; (k + 8) as u8 }
struct Grabs { x: X, live: Mutex<Vec<(u8, u16, usize)>> }
pub fn grab_keys(k: &[Combo], esc: bool) -> Vec<usize> {
    static G: OnceLock<Option<Grabs>> = OnceLock::new(); if k.is_empty() && !esc && G.get().is_none() { return vec![]; }
    let Some(g) = G.get_or_init(|| { let g = X::new().ok().map(|x| Grabs { x, live: Mutex::default() }); std::thread::spawn(|| { while G.get().is_none() { std::thread::sleep(Duration::from_millis(5)); } if let Some(Some(g)) = G.get() { g.run(); } }); g }) else { return (0..k.len()).collect() };
    let mut live = g.live.lock().unwrap(); let any = [0u16, 2, 16, 18]; for (c, m, _) in live.drain(..) { for a in any { let _ = g.x.c.ungrab_key(c, g.x.root, ModMask::from(m | a)); } } let mut bad = vec![];
    let mut add = |i: usize, c: u8, m: u16| -> bool { if c == 0 { return false; } let r: Vec<_> = any.iter().filter_map(|a| g.x.c.grab_key(false, g.x.root, ModMask::from(m | a), c, GrabMode::ASYNC, GrabMode::ASYNC).ok()).collect(); let ok = r.into_iter().fold(true, |o, r| r.check().is_ok() && o); if ok { live.push((c, m, i)); } else { for a in any { let _ = g.x.c.ungrab_key(c, g.x.root, ModMask::from(m | a)); } } ok };
    for (i, c) in k.iter().enumerate() { let m = u16::from(c.shift) | u16::from(c.cmd) << 2 | u16::from(c.alt) << 3 | u16::from(c.ctrl) << 6; if !add(i, code(c.code), m) { bad.push(i); } } if esc { add(keys::ESC, 9, 0); } let _ = g.x.c.flush(); bad
}
impl Grabs { fn run(&self) { let mut up = (0u8, 0u32); while let Ok(ev) = self.x.c.wait_for_event() { match ev { Event::KeyRelease(k) => up = (k.detail, k.time), Event::KeyPress(k) => { if (k.detail, k.time) == up { continue; } /* gehaltene Taste */ let m = u16::from(k.state) & (1 | 4 | 8 | 64); let i = self.live.lock().unwrap().iter().find(|l| (l.0, l.1) == (k.detail, m)).map(|l| l.2); if let Some(i) = i { keys::fired(i); } } _ => {} } } } }
#[allow(dead_code)] fn _n() -> f64 { now() }
