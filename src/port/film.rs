//! Videos abspielen, Einzelbilder holen und schneiden, alles über das mitgelieferte ffmpeg.
use crate::{app::App, encode::{self, Pix}, ffi::now, gfx::{draw::Tex, metal, Rect}, platform::{self as pf, sys}, ui::Ui, video};
use std::{collections::VecDeque, io::Read, path::{Path, PathBuf}, process::{Child, Command, Stdio}, sync::{atomic::{AtomicU64, Ordering}, Arc, Condvar, Mutex}, time::Duration};

pub fn cmd() -> Option<Command> { let mut c = Command::new(video::tool()?); c.args(["-hide_banner", "-nostdin", "-loglevel", "error"]).stdin(Stdio::null()).stderr(Stdio::null()); video::quiet(&mut c); Some(c) }
/// Einzelbild an der Stelle `at`, höchstens `max` Punkte Kantenlänge.
pub fn still(p: &Path, at: f64, max: u32) -> Option<Pix> {
    let run = |at: f64| -> Option<Pix> { let o = cmd()?.args(["-ss", &format!("{:.3}", at.max(0.0)), "-i"]).arg(p).args(["-an", "-frames:v", "1", "-vf", &format!("scale=w='min({max},iw)':h='min({max},ih)':force_original_aspect_ratio=decrease:flags=area,format=rgb24"), "-c:v", "ppm", "-f", "image2pipe", "pipe:1"]).stdout(Stdio::piped()).output().ok()?; ppm(&o.stdout) };
    run(at).or_else(|| if at > 0.0 { run((at - 0.5).max(0.0)) } else { None })
}
fn ppm(b: &[u8]) -> Option<Pix> { let mut at = 0; let mut word = || { while b.get(at)?.is_ascii_whitespace() { at += 1; } let s = at; while !b.get(at)?.is_ascii_whitespace() { at += 1; } std::str::from_utf8(&b[s..at]).ok() }; if word()? != "P6" { return None; } let (w, h): (usize, usize) = (word()?.parse().ok()?, word()?.parse().ok()?); word()?; let px: Vec<u8> = b.get(at + 1..at + 1 + w * h * 3)?.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(); Some(Pix { w, h, px, alpha: false, icc: vec![] }) }
pub fn frame_png(f: &Path, at: f64, w: f64, to: &Path) -> bool { still(f, at, (w * 2.0) as u32).and_then(|p| encode::png(&p, 0).ok()).is_some_and(|b| std::fs::write(to, b).is_ok()) }
/// Schneidet ohne neues Kodieren; die Schnittkante sitzt über eine Schnittliste genau.
pub fn export(src: &Path, to: &Path, from: f64, end: f64, then: impl FnOnce(Result<(), String>) + Send + 'static) {
    let _ = std::fs::remove_file(to); let (src, to) = (src.to_path_buf(), to.to_path_buf());
    std::thread::spawn(move || { let r = (|| { let mut c = cmd().ok_or("Der Videokompressor fehlt in der App")?; let o = c.args(["-y", "-ss", &format!("{from:.4}"), "-i"]).arg(&src).args(["-t", &format!("{:.4}", end - from), "-map", "0:v:0", "-map", "0:a?", "-c", "copy", "-map_metadata", "0", "-movflags", "+faststart", "-f", "mp4"]).arg(&to).stderr(Stdio::piped()).output().map_err(|e| e.to_string())?; if o.status.success() && to.metadata().is_ok_and(|m| m.len() > 0) { Ok(()) } else { Err(String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("Schneiden fehlgeschlagen").to_string()) } })(); then(r); });
}

const FPS: f64 = 60.0; const VOR: usize = 12; const BILD: Tex = 0x3000_0000;
struct St { play: bool, pos: f64, t0: Option<f64>, soon: VecDeque<(f64, Vec<u8>)>, now: Option<Vec<u8>>, seek: Option<f64>, dead: bool }
struct Sh { st: Mutex<St>, cv: Condvar, run: AtomicU64, file: PathBuf, w: usize, h: usize, secs: f64 }
impl Sh {
    fn time(&self, s: &St) -> f64 { match (s.play, s.t0) { (true, Some(t)) => (s.pos + now() - t).min(self.secs), _ => s.pos } }
    fn live(&self, n: u64) -> bool { self.run.load(Ordering::Acquire) == n }
    fn video(&self, at: f64) -> Option<Child> { cmd()?.args(["-ss", &format!("{at:.3}"), "-i"]).arg(&self.file).args(["-an", "-vf", &format!("fps={FPS},scale={}:{}:flags=fast_bilinear,format=rgba", self.w, self.h), "-c:v", "rawvideo", "-f", "rawvideo", "pipe:1"]).stdout(Stdio::piped()).spawn().ok() }
}
/// Beendet den Dekodierer in jedem Fall mit.
struct Kill(Child); impl Drop for Kill { fn drop(&mut self) { let _ = self.0.kill(); let _ = self.0.wait(); } }
pub struct Player(Arc<Sh>);
impl Player {
    pub fn open(p: &Path, w: u32, h: u32, secs: f64) -> Option<Player> {
        video::tool()?; let f = (1600.0 / f64::from(w.max(h).max(1))).min(1.0); let e = |v: u32| ((f64::from(v) * f / 2.0).round() as usize * 2).max(2); let s = Arc::new(Sh { st: Mutex::new(St { play: false, pos: 0.0, t0: None, soon: VecDeque::new(), now: None, seek: Some(0.0), dead: false }), cv: Condvar::new(), run: AtomicU64::new(1), file: p.into(), w: e(w), h: e(h), secs });
        // Sucht Einzelbilder, solange die Wiedergabe steht. Von mehreren Wünschen zählt nur der letzte.
        let t = s.clone(); std::thread::spawn(move || loop { let at = { let mut g = t.st.lock().unwrap(); loop { if g.dead { return; } if let Some(a) = g.seek.take() { break a; } g = t.cv.wait(g).unwrap(); } }; let mut b = vec![0u8; t.w * t.h * 4]; let ok = t.video(at.min((t.secs - 0.05).max(0.0))).map(Kill).is_some_and(|mut c| c.0.stdout.take().is_some_and(|mut o| o.read_exact(&mut b).is_ok())); if ok { let mut g = t.st.lock().unwrap(); if !g.play { g.now = Some(b); drop(g); pf::post(|_| pf::win::request_all()); } } }); Some(Player(s))
    }
    pub fn play(&self, on: bool) {
        let s = &self.0; let mut g = s.st.lock().unwrap(); if g.play == on { return; } let at = s.time(&g); g.pos = if on && at >= s.secs - 0.05 { 0.0 } else { at }; g.play = on; g.t0 = None; g.soon.clear(); let n = s.run.fetch_add(1, Ordering::AcqRel) + 1; let at = g.pos; drop(g); s.cv.notify_all(); if !on { return; } let s = s.clone();
        std::thread::spawn(move || { let mut c = match s.video(at) { Some(c) => Kill(c), None => return }; let mut o = c.0.stdout.take().unwrap(); let mut i = 0u64;
            loop { let mut b = vec![0u8; s.w * s.h * 4]; let ok = o.read_exact(&mut b).is_ok(); let mut g = s.st.lock().unwrap(); if !s.live(n) { return; }
                if i == 0 { if !ok { g.play = false; return; } g.t0 = Some(now()); let s2 = s.clone(); std::thread::spawn(move || sound(&s2, n, at)); }
                if !ok { break; } g.soon.push_back((at + i as f64 / FPS, b)); i += 1; if i == 1 { drop(g); pf::post(|_| pf::win::request_all()); g = s.st.lock().unwrap(); } while g.soon.len() >= VOR && s.live(n) { g = s.cv.wait_timeout(g, Duration::from_millis(100)).unwrap().0; } if !s.live(n) { return; } }
            loop { std::thread::sleep(Duration::from_millis(15)); let mut g = s.st.lock().unwrap(); if !s.live(n) { return; } if s.time(&g) >= at + i as f64 / FPS - 0.01 || s.time(&g) >= s.secs - 0.01 { g.pos = s.secs; g.play = false; g.t0 = None; drop(g); pf::post(|_| pf::win::request_all()); return; } } });
    }
    pub fn playing(&self) -> bool { self.0.st.lock().unwrap().play }
    pub fn time(&self) -> f64 { let g = self.0.st.lock().unwrap(); self.0.time(&g) }
    pub fn seek(&self, t: f64) { let was = self.playing(); if was { self.play(false); } let mut g = self.0.st.lock().unwrap(); g.pos = t.clamp(0.0, self.0.secs); if !was { g.seek = Some(g.pos); } drop(g); self.0.cv.notify_all(); if was { self.play(true); } }
    pub fn show(&self, a: &mut App, ui: &mut Ui, r: Rect) {
        let s = &self.0; let mut g = s.st.lock().unwrap(); if g.play { let t = s.time(&g) + 0.004; let mut hit = false; while g.soon.front().is_some_and(|f| f.0 <= t) { g.now = g.soon.pop_front().map(|f| f.1); hit = true; } if hit { s.cv.notify_all(); } ui.wake_next(); } let px = g.now.take(); drop(g);
        if let Some(p) = px { match a.gpu.tex.get(&BILD).filter(|t| (t.t.width() as usize, t.t.height() as usize) == (s.w, s.h)) { Some(t) => metal::refill(&a.gpu.dev, t, &p), None => { let t = metal::rgba_tex(&a.gpu.dev, s.w, s.h, &p); a.gpu.tex.insert(BILD, t); } } } if a.gpu.tex.contains_key(&BILD) { ui.d.image(BILD, r, 12.0, [0.0, 0.0, 1.0, 1.0], 1.0); }
    }
}
fn sound(s: &Sh, n: u64, at: f64) {
    if pf::dry() { return; } let Some(c) = cmd().and_then(|mut c| c.args(["-ss", &format!("{at:.3}"), "-i"]).arg(&s.file).args(["-vn", "-ac", "2", "-ar", "48000", "-c:a", "pcm_f32le", "-f", "f32le", "pipe:1"]).stdout(Stdio::piped()).spawn().ok()) else { return }; let mut c = Kill(c); let Some(mut o) = c.0.stdout.take() else { return };
    let mut skip = true; sys::stream(&mut |b: &mut [f32]| { if !s.live(n) { return false; } let mut r = vec![0u8; b.len() * 4]; if skip { skip = false; let g = s.st.lock().unwrap(); let late = ((s.time(&g) - at).max(0.0) * 48000.0) as usize * 8; drop(g); let _ = std::io::copy(&mut (&mut o).take(late as u64), &mut std::io::sink()); } let mut k = 0; while k < r.len() { match o.read(&mut r[k..]) { Ok(m) if m > 0 => k += m, _ => break } } for (d, q) in b.iter_mut().zip(r.chunks_exact(4)) { *d = f32::from_le_bytes([q[0], q[1], q[2], q[3]]); } k > 0 });
}
impl Drop for Player { fn drop(&mut self) { self.0.run.fetch_add(1, Ordering::AcqRel); self.0.st.lock().unwrap().dead = true; self.0.cv.notify_all(); } }
