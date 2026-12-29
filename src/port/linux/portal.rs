//! Portale des Desktops (xdg-desktop-portal): Unter Wayland führt nur dieser Weg zu Bildschirm, Fenstern und Tastenkürzeln.
use super::*;
use crate::{encode::Pix, platform::keys, record::Source};
use std::{collections::HashMap, os::fd::IntoRawFd, sync::Mutex};
use zbus::{blocking::{Connection, Proxy}, zvariant::{ObjectPath, OwnedFd, OwnedObjectPath, OwnedValue, Value}};
type Opt<'a> = HashMap<&'a str, Value<'a>>; type Out = HashMap<String, OwnedValue>;
const DEST: &str = "org.freedesktop.portal.Desktop"; const PATH: &str = "/org/freedesktop/portal/desktop";
fn bus() -> Option<&'static Connection> { static C: OnceLock<Option<Connection>> = OnceLock::new(); C.get_or_init(|| { let c = Connection::session().ok()?; let o: Opt = HashMap::new(); let _ = c.call_method(Some(DEST), PATH, Some("org.freedesktop.host.portal.Registry"), "Register", &("com.cartaux.knips", o)); Some(c) }).as_ref() }
fn portal(n: &'static str) -> Option<Proxy<'static>> { Proxy::new(bus()?, DEST, PATH, format!("org.freedesktop.portal.{n}")).ok() }
fn token() -> String { static N: AtomicU32 = AtomicU32::new(1); format!("knips{}_{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)) }
/// Ruft eine Portalfunktion auf und wartet auf die Antwort, auch wenn der Nutzer erst einen Dialog beantworten muss.
fn ask<B: serde::Serialize + zbus::zvariant::DynamicType>(p: &Proxy, m: &str, body: impl FnOnce(String) -> B) -> Result<Out, String> {
    let c = p.connection(); let t = token(); let me = c.unique_name().map(|n| n.trim_start_matches(':').replace('.', "_")).unwrap_or_default(); let r = Proxy::new(c, DEST, format!("{PATH}/request/{me}/{t}"), "org.freedesktop.portal.Request").map_err(|e| e.to_string())?; let mut l = r.receive_signal("Response").map_err(|e| e.to_string())?;
    p.call_method(m, &body(t)).map_err(|e| match e { zbus::Error::MethodError(n, d, _) => format!("{}: {}", n, d.unwrap_or_default()), e => e.to_string() })?; let a = l.next().ok_or("Das Portal antwortet nicht")?; let (code, out): (u32, Out) = a.body().deserialize().map_err(|e| e.to_string())?; match code { 0 => Ok(out), 1 => Err("Abgebrochen".into()), _ => Err("Der Desktop hat die Aufnahme abgelehnt".into()) }
}
fn text(o: &Out, k: &str) -> Option<String> { o.get(k).and_then(|v| match &**v { Value::Str(s) => Some(s.to_string()), Value::ObjectPath(p) => Some(p.to_string()), _ => None }) }
fn num(v: Value) -> Option<u32> { match v { Value::U32(n) => Some(n), Value::Value(v) => num(*v), _ => None } }
/// (dunkel, Akzentfarbe), soweit der Desktop sie nennt.
pub fn look() -> (Option<bool>, Option<u32>) {
    let Some(p) = portal("Settings") else { return (None, None) }; let get = |k: &str| p.call::<_, _, OwnedValue>("Read", &("org.freedesktop.appearance", k)).ok(); let d = get("color-scheme").and_then(|v| num(v.into())).and_then(|n| match n { 1 => Some(true), 2 => Some(false), _ => None });
    fn rgb(v: Value) -> Option<u32> { match v { Value::Value(v) => rgb(*v), Value::Structure(s) => { let f: Vec<f64> = s.fields().iter().filter_map(|f| if let Value::F64(x) = f { Some(*x) } else { None }).collect(); (f.len() == 3 && f.iter().all(|x| (0.0..=1.0).contains(x))).then(|| f.iter().fold(0, |a, x| a << 8 | (x * 255.0).round() as u32)) } _ => None } } (d, get("accent-color").and_then(|v| rgb(v.into())))
}
pub fn show_items(u: &[String]) -> bool { bus().is_some_and(|c| c.call_method(Some("org.freedesktop.FileManager1"), "/org/freedesktop/FileManager1", Some("org.freedesktop.FileManager1"), "ShowItems", &(u, "")).is_ok()) }

// ---- Standbild ----
fn screenshot(interactive: bool) -> Result<Pix, String> {
    let p = portal("Screenshot").ok_or("Kein Portal für Bildschirmfotos (xdg-desktop-portal)")?; let o = ask(&p, "Screenshot", |t| { let o: Opt = HashMap::from([("handle_token", Value::from(t)), ("interactive", Value::from(interactive)), ("modal", Value::from(false))]); ("", o) })?; let u = text(&o, "uri").ok_or("Das Portal liefert kein Bild")?;
    let raw = u.strip_prefix("file://").unwrap_or(&u).as_bytes(); let mut v = vec![]; let mut i = 0; while i < raw.len() { let h = (raw[i] == b'%').then(|| raw.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok())).flatten(); v.push(h.unwrap_or(raw[i])); i += if h.is_some() { 3 } else { 1 }; } let f = PathBuf::from(<std::ffi::OsString as std::os::unix::ffi::OsStringExt>::from_vec(v));
    // Das Portal legt die Datei nur für uns ab; Knips speichert selbst.
    let p = crate::encode::read(&f).ok_or("Das Bild des Portals ist nicht lesbar"); let _ = std::fs::remove_file(&f); Ok(p?)
}
/// Ein Bild über den ganzen Schreibtisch, daraus die einzelnen Bildschirme.
pub fn grab(l: &[[i32; 4]], all: [i32; 4], _cursor: bool) -> Result<Vec<Pix>, String> { let p = screenshot(false)?; let k = p.w as f64 / f64::from(all[2].max(1)); let f = |v: i32| (f64::from(v) * k).round() as usize; Ok(l.iter().map(|r| p.crop(f(r[0]), f(r[1]), f(r[2]), f(r[3])).settle()).collect()) }
/// Fensterfoto: Der Desktop zeigt seinen eigenen Auswahldialog.
pub fn pick() -> Result<Pix, String> { screenshot(true) }

// ---- Aufnahme ----
#[repr(C)] struct Raw { _p: [u8; 0] }
unsafe extern "C" { fn knips_pw_open(fd: i32, node: u32, fps: u32) -> *mut Raw; fn knips_pw_grab(t: *mut Raw, to: *mut u8, cap: usize, w: *mut i32, h: *mut i32) -> i32; fn knips_pw_close(t: *mut Raw); }
struct Cast { t: *mut Raw, ses: OwnedObjectPath, buf: Vec<u8>, have: (usize, usize), cut: [usize; 4], next: bool } unsafe impl Send for Cast {}
impl Drop for Cast { fn drop(&mut self) { unsafe { knips_pw_close(self.t); } close(&self.ses); } }
fn close(s: &OwnedObjectPath) { if let Some(c) = bus() { let _ = c.call_method(Some(DEST), s, Some("org.freedesktop.portal.Session"), "Close", &()); } }
impl Cast { fn pull(&mut self) -> Result<bool, String> { let (mut w, mut h) = (0, 0); loop { match unsafe { knips_pw_grab(self.t, self.buf.as_mut_ptr(), self.buf.len(), &mut w, &mut h) } { 0 => return Ok(false), 1 => { self.have = (w as usize, h as usize); return Ok(true); } 2 => self.buf = vec![0; w as usize * h as usize * 4], _ => return Err("Der Desktop hat die Aufnahme beendet".into()) } } } }
impl Source for Cast {
    fn size(&self) -> (usize, usize) { (self.cut[2], self.cut[3]) }
    fn grab(&mut self, to: &mut Vec<u8>) -> Result<bool, String> { if !std::mem::take(&mut self.next) && !self.pull()? { return Ok(false); } let [x, y, w, h] = self.cut; let (sw, sh) = self.have; to.clear(); to.resize(w * h * 4, 0); let n = w.min(sw.saturating_sub(x)) * 4; if n > 0 { for r in 0..h.min(sh.saturating_sub(y)) { let a = ((y + r) * sw + x) * 4; to[r * w * 4..][..n].copy_from_slice(&self.buf[a..a + n]); } } Ok(true) }
    fn origin(&self) -> Option<(i32, i32)> { None }
}
/// Freigaben merken, damit der Desktop nicht bei jeder Aufnahme neu fragt.
fn tokens() -> PathBuf { crate::platform::places().0.join("freigaben.json") }
pub fn source(a: &Area, cursor: bool, fps: u32) -> Result<Box<dyn Source>, String> {
    let p = portal("ScreenCast").ok_or("Kein Portal für Bildschirmaufnahmen (xdg-desktop-portal)")?; let o = ask(&p, "CreateSession", |t| { let o: Opt = HashMap::from([("handle_token", Value::from(t)), ("session_handle_token", Value::from(token()))]); (o,) })?; let ses = OwnedObjectPath::try_from(text(&o, "session_handle").ok_or("Das Portal öffnet keine Sitzung")?).map_err(|e| e.to_string())?;
    let run = || -> Result<(u32, i32), String> {
        let (kind, key) = match a { Area::Screen(_, _, n) => (1u32, n.clone()), Area::Window(_) => (2, String::new()) }; let modes: u32 = p.get_property("AvailableCursorModes").unwrap_or(1); let cm = if cursor && modes & 2 != 0 { 2u32 } else { 1 }; let v: u32 = p.get_property("version").unwrap_or(1); let mut keep: HashMap<String, String> = std::fs::read(tokens()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default(); let sp: ObjectPath = ses.as_ref();
        ask(&p, "SelectSources", |t| { let mut o: Opt = HashMap::from([("handle_token", Value::from(t)), ("types", Value::from(kind)), ("multiple", Value::from(false))]); if modes & cm != 0 { o.insert("cursor_mode", Value::from(cm)); } if v >= 4 && kind == 1 { o.insert("persist_mode", Value::from(2u32)); if let Some(k) = keep.get(&key) { o.insert("restore_token", Value::from(k.clone())); } } (sp.clone(), o) })?;
        let o = ask(&p, "Start", |t| { let o: Opt = HashMap::from([("handle_token", Value::from(t))]); (sp.clone(), "", o) })?; if let Some(t) = text(&o, "restore_token") { keep.insert(key, t); if let Ok(b) = serde_json::to_vec(&keep) { let _ = std::fs::write(tokens(), b); } }
        let s = o.get("streams").ok_or("Das Portal liefert kein Bild")?.try_clone().map_err(|e| e.to_string())?; let s: Vec<(u32, Out)> = s.try_into().map_err(|e: zbus::zvariant::Error| e.to_string())?; let node = s.first().ok_or("Nichts ausgewählt")?.0; let none: Opt = HashMap::new(); let fd: OwnedFd = p.call("OpenPipeWireRemote", &(sp, none)).map_err(|e| e.to_string())?; Ok((node, std::os::fd::OwnedFd::from(fd).into_raw_fd()))
    };
    let (node, fd) = match run() { Ok(v) => v, Err(e) => { close(&ses); return Err(e); } }; let t = unsafe { knips_pw_open(fd, node, fps) }; if t.is_null() { close(&ses); return Err("PipeWire fehlt oder antwortet nicht".into()); }
    let mut c = Cast { t, ses, buf: vec![], have: (0, 0), cut: [0; 4], next: true }; let t0 = crate::ffi::now(); while !c.pull()? { if crate::ffi::now() - t0 > 6.0 { return Err("Der Desktop schickt keine Bilder".into()); } std::thread::sleep(Duration::from_millis(3)); }
    let (w, h) = c.have; c.cut = [0, 0, w, h]; if let Area::Screen(s, Some(r), _) = a { let (kx, ky) = (w as f64 / f64::from(s[2].max(1)), h as f64 / f64::from(s[3].max(1))); let x = ((f64::from(r[0] - s[0]) * kx).round().max(0.0) as usize).min(w - 1); let y = ((f64::from(r[1] - s[1]) * ky).round().max(0.0) as usize).min(h - 1); c.cut = [x, y, ((f64::from(r[2]) * kx).round() as usize).clamp(1, w - x), ((f64::from(r[3]) * ky).round() as usize).clamp(1, h - y)]; } Ok(Box::new(c))
}

// ---- Tastenkürzel ----
pub fn keys_work() -> bool { static W: OnceLock<bool> = OnceLock::new(); *W.get_or_init(|| portal("GlobalShortcuts").is_some_and(|p| p.get_property::<u32>("version").is_ok())) }
/// Meldet die Kürzel beim Desktop an. Er fragt beim ersten Mal nach und merkt sich die Antwort.
pub fn hotkeys(k: &[Combo]) {
    static NOW: Mutex<(Vec<Combo>, u32)> = Mutex::new((vec![], 0)); static SES: Mutex<Option<OwnedObjectPath>> = Mutex::new(None); let n = { let mut g = NOW.lock().unwrap(); if k.is_empty() || g.0 == k { return; } g.0 = k.to_vec(); g.1 += 1; g.1 }; let names: Vec<(String, String)> = (0..k.len()).filter_map(keys::name).collect(); let k = k.to_vec();
    std::thread::spawn(move || { let r = (|| -> Result<(), String> {
        if !keys_work() { return Err("Der Desktop vergibt keine Tastenkürzel".into()); } let p = portal("GlobalShortcuts").ok_or("kein Portal")?; if let Some(s) = SES.lock().unwrap().take() { close(&s); } let o = ask(&p, "CreateSession", |t| { let o: Opt = HashMap::from([("handle_token", Value::from(t)), ("session_handle_token", Value::from(token()))]); (o,) })?; let ses = OwnedObjectPath::try_from(text(&o, "session_handle").ok_or("keine Sitzung")?).map_err(|e| e.to_string())?; *SES.lock().unwrap() = Some(ses.clone()); let l = p.receive_signal("Activated").map_err(|e| e.to_string())?;
        let v: Vec<(String, Opt)> = names.iter().zip(&k).map(|((id, d), c)| { let mut t = String::new(); for (on, m) in [(c.cmd, "CTRL+"), (c.alt, "ALT+"), (c.shift, "SHIFT+"), (c.ctrl, "LOGO+")] { if on { t += m; } } (id.clone(), HashMap::from([("description", Value::from(d.clone())), ("preferred_trigger", Value::from(t + &c.ch.to_lowercase()))])) }).collect();
        ask(&p, "BindShortcuts", |t| { let o: Opt = HashMap::from([("handle_token", Value::from(t))]); (ses.as_ref(), v, "", o) })?; for m in l { if NOW.lock().unwrap().1 != n { return Ok(()); } let b = m.body(); let Ok((s, id, _, _)) = b.deserialize::<(ObjectPath, String, u64, Out)>() else { continue }; if s == ses.as_ref() { if let Some(i) = names.iter().position(|x| x.0 == id) { keys::fired(i); } } } Ok(())
    })(); if let Err(e) = r { eprintln!("Tastenkürzel: {e}"); } });
}
