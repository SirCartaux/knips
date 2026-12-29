//! Videoaufnahme: Bilder vom System in fester Bildrate an ffmpeg (x264, fast verlustfrei), Ton daneben. Beim Beenden entsteht eine MP4; die gründliche Kompression folgt danach (video.rs).
use crate::{ffi::now, film, gfx::Rect, platform::{self as pf, sys}};
use std::{fs::File, io::{BufWriter, Read, Write}, path::{Path, PathBuf}, process::{Child, Stdio}, sync::{atomic::{AtomicBool, AtomicU32, Ordering}, mpsc::{sync_channel, SyncSender}, Arc, Mutex}, time::Duration};

/// Was aufgenommen wird. Bereich in Punkten relativ zum Bildschirm.
#[derive(Clone, Debug)] pub enum Target { Display(u32, Option<Rect>), Window(u32) }
#[derive(Clone)] pub struct Opt { pub target: Target, pub fps: u32, pub half: bool, pub cursor: bool, pub clicks: bool, pub audio: bool, pub mic: Option<String>, pub keep: Vec<u32>, pub out: PathBuf }
/// Bildquelle des Systems. `grab` füllt BGRA dicht gepackt; false heißt: seit dem letzten Mal nichts Neues.
pub trait Source { fn size(&self) -> (usize, usize); fn grab(&mut self, to: &mut Vec<u8>) -> Result<bool, String>; /// Pixelposition der Bildecke auf dem Schirm, für die Klickringe
    fn origin(&self) -> Option<(i32, i32)>; }

#[derive(Default)] struct Clock { t0: Option<f64>, lost: f64, pause: Option<f64> }
impl Clock { fn time(&self, t: f64) -> f64 { self.t0.map_or(0.0, |z| (self.pause.unwrap_or(t).min(t) - z - self.lost).max(0.0)) } }
struct Shared { clock: Mutex<Clock>, level: AtomicU32, dead: Mutex<Option<String>>, stop: AtomicBool, wake: Box<dyn Fn() + Send + Sync> }
impl Shared { fn die(&self, e: String) { let mut d = self.dead.lock().unwrap(); if d.is_none() { *d = Some(e); } drop(d); (self.wake)(); } }
pub struct Rec { sh: Arc<Shared>, video: std::thread::JoinHandle<Result<f64, String>>, audio: Vec<std::thread::JoinHandle<()>>, tracks: Vec<(PathBuf, u32)>, pub out: PathBuf, pub size: (usize, usize) }

pub fn start(opt: Opt, wake: impl Fn() + Send + Sync + 'static, then: impl FnOnce(Result<Rec, String>) + Send + 'static) {
    // Lage auf dem Hauptthread bestimmen, solange die Bildschirmliste sicher stimmt
    let area = match &opt.target { Target::Display(d, r) => match pf::screens().into_iter().find(|s| s.id == *d) { Some(s) => sys::Area::Screen(pf::px_of(s.r), r.map(|r| pf::px_of(r.off(s.r.x, s.r.y))), s.name), None => return then(Err("Bildschirm nicht gefunden".into())) }, Target::Window(w) => sys::Area::Window(*w) };
    let sc = match &opt.target { Target::Display(d, _) => pf::screens().iter().find(|s| s.id == *d).map_or(1.0, |s| s.scale), Target::Window(_) => pf::screens().iter().map(|s| s.scale).fold(1.0, f32::max) }; let half = if opt.half { (1.0f32 / sc).max(0.5) } else { 1.0 };
    std::thread::spawn(move || {
        let sh = Arc::new(Shared { clock: Mutex::default(), level: AtomicU32::new(0), dead: Mutex::new(None), stop: AtomicBool::new(false), wake: Box::new(wake) }); let stem = opt.out.with_extension(""); let mut tracks = vec![]; let mut audio = vec![];
        let (tx, rx) = std::sync::mpsc::channel(); let s2 = sh.clone(); let o2 = opt.clone(); let mkv = opt.out.with_extension("mkv"); let m2 = mkv.clone(); let video = std::thread::Builder::new().name("aufnahme".into()).spawn(move || film_loop(&area, &o2, half, &m2, &s2, &tx)).expect("Thread");
        let size = match rx.recv() { Ok(Ok(s)) => s, Ok(Err(e)) => { let _ = std::fs::remove_file(&mkv); return then(Err(e)); } Err(_) => return then(Err("Die Aufnahme brach sofort ab".into())) };
        for (on, name, mic, ch) in [(opt.audio, "ton", None, 2u32), (opt.mic.is_some(), "mikro", Some(opt.mic.clone().unwrap_or_default()), 1)] { if !on { continue; } let f = stem.with_extension(format!("{name}.f32")); let Ok(w) = File::create(&f) else { continue }; tracks.push((f, ch)); let sh = sh.clone(); audio.push(std::thread::spawn(move || { let mut t = Track { w: BufWriter::with_capacity(1 << 16, w), n: 0, ch: ch as usize }; let s = sh.clone(); if let Err(e) = sys::listen(mic.as_deref(), &sh.stop, &mut |at, b| { let l = loud(b); s.level.store(l.to_bits(), Ordering::Relaxed); let c = s.clock.lock().unwrap(); if c.pause.is_none() && c.t0.is_some() { let t2 = c.time(at); drop(c); t.put(t2, b); } }) { eprintln!("Ton: {e}"); } let end = sh.clock.lock().unwrap().time(now()); t.pad((end * 48000.0) as u64); let _ = t.w.flush(); })); }
        if opt.audio { pf::STILL.store(true, Ordering::Relaxed); } then(Ok(Rec { sh, video, audio, tracks, out: opt.out, size }));
    });
}
struct Track { w: BufWriter<File>, n: u64, ch: usize }
impl Track {
    fn pad(&mut self, to: u64) { while self.n < to { let k = (to - self.n).min(4096) as usize; let _ = self.w.write_all(&vec![0u8; k * self.ch * 4]); self.n += k as u64; } }
    /// Legt Ton an seine Stelle: Lücken werden still, Überhang fällt weg.
    fn put(&mut self, t: f64, b: &[f32]) { let at = (t * 48000.0) as i64; let d = at - self.n as i64; if d > 1440 { self.pad(at as u64); } let skip = if d < -4800 { (-d) as usize } else { 0 }; let b = b.get(skip * self.ch..).unwrap_or(&[]); let mut o = Vec::with_capacity(b.len() * 4); for v in b { o.extend_from_slice(&v.to_le_bytes()); } let _ = self.w.write_all(&o); self.n += (b.len() / self.ch) as u64; }
}
fn loud(v: &[f32]) -> f32 { if v.is_empty() { return 0.0; } let r = (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt(); if r.is_finite() { ((20.0 * r.max(1e-6).log10() + 60.0) / 60.0).clamp(0.0, 1.0) } else { 0.0 } }

fn encoder(w: usize, h: usize, fps: u32, to: &Path) -> Result<Child, String> { film::cmd().ok_or("Der Videokompressor fehlt in der App")?.args(["-y", "-f", "rawvideo", "-pix_fmt", "nv12", "-s", &format!("{w}x{h}"), "-r", &fps.to_string(), "-color_range", "tv", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-i", "pipe:0", "-c:v", "libx264", "-preset", "ultrafast", "-crf", "10", "-g", &(fps * 2).to_string(), "-pix_fmt", "yuv420p", "-color_range", "tv", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-f", "matroska"]).arg(to).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().map_err(|e| format!("ffmpeg startet nicht: {e}")) }
fn film_loop(area: &sys::Area, opt: &Opt, half: f32, to: &Path, sh: &Arc<Shared>, up: &std::sync::mpsc::Sender<Result<(usize, usize), String>>) -> Result<f64, String> {
    let no = |e: String| { let _ = up.send(Err(e.clone())); Err(e) }; let mut src = match sys::source(area, opt.cursor, opt.fps) { Ok(s) => s, Err(e) => return no(e) }; let (sw, shh) = src.size(); let even = |v: usize| ((v as f32 * half / 2.0).floor() as usize * 2).max(16); let (w, h) = (even(sw), even(shh));
    let mut raw = vec![]; let t = now(); loop { match src.grab(&mut raw) { Ok(true) => break, Ok(false) => { if now() - t > 6.0 { return no("Es kam kein Bild an".into()); } std::thread::sleep(Duration::from_millis(5)); } Err(e) => return no(e) } }
    let mut enc = match encoder(w, h, opt.fps, to) { Ok(e) => e, Err(e) => return no(e) }; let mut pipe = enc.stdin.take().unwrap(); let mut err = enc.stderr.take().unwrap(); let et = std::thread::spawn(move || { let mut s = String::new(); let _ = err.read_to_string(&mut s); s });
    // Schreiben im eigenen Thread; drei Bilder Vorrat fangen kurze Stockungen des Encoders ab.
    let (tx, rx) = sync_channel::<(Arc<Vec<u8>>, u32)>(3); let wt = std::thread::spawn(move || { for (b, n) in rx { for _ in 0..n { if pipe.write_all(&b).is_err() { return false; } } } true }); let put = |tx: &SyncSender<(Arc<Vec<u8>>, u32)>, b: &Arc<Vec<u8>>, n: u32| tx.send((b.clone(), n)).is_ok();
    let fps = f64::from(opt.fps); let mut rings: Vec<(f64, i32, i32)> = vec![]; let mut was = false; let mut last = Arc::new(nv12(&raw, sw, shh, w, h)); let mut dirty = false; let mut slot = 0u64; let mut late = 0u64; sh.clock.lock().unwrap().t0 = Some(now()); let _ = up.send(Ok((w, h))); if !put(&tx, &last, 1) { sh.die("Der Encoder nimmt nichts an".into()); }
    let mut buf = raw.clone();
    while !sh.stop.load(Ordering::Acquire) {
        let (t, paused) = { let c = sh.clock.lock().unwrap(); (c.time(now()), c.pause.is_some()) }; let due = (slot + 1) as f64 / fps; if paused || t < due { std::thread::sleep(Duration::from_secs_f64(if paused { 0.02 } else { (due - t).min(0.02) })); continue; }
        match src.grab(&mut raw) { Ok(true) => dirty = true, Ok(false) => {} Err(e) => { sh.die(e); break; } }
        if opt.clicks && opt.cursor { if let (Some((down, x, y)), Some(o)) = (sys::pressed(), src.origin()) { if down { if !was { rings.push((f64::MAX, x - o.0, y - o.1)); } if let Some(r) = rings.last_mut() { (r.1, r.2) = (x - o.0, y - o.1); } dirty = true; } else if was { if let Some(r) = rings.last_mut() { r.0 = now(); } } was = down; } if !rings.is_empty() { dirty = true; rings.retain(|r| r.0 == f64::MAX || now() - r.0 < 0.3); } }
        if dirty { last = Arc::new(if rings.is_empty() { nv12(&raw, sw, shh, w, h) } else { buf.clone_from(&raw); for r in &rings { ring(&mut buf, sw, shh, r.1, r.2, if r.0 == f64::MAX { 0.0 } else { ((now() - r.0) / 0.3) as f32 }); } nv12(&buf, sw, shh, w, h) }); dirty = !rings.is_empty(); }
        // Versäumte Bilder werden wiederholt: feste Bildrate, die jedes Schnittprogramm versteht.
        let to = ((sh.clock.lock().unwrap().time(now()) * fps) as u64).max(slot + 1); let n = (to - slot).min(600) as u32; late += u64::from(n - 1); if !put(&tx, &last, n) { sh.die("Der Encoder ist ausgestiegen".into()); break; } slot += u64::from(n);
    }
    let len = { let c = sh.clock.lock().unwrap(); c.time(now()) }; let end = (len * fps) as u64; if end > slot + 1 { let n = (end - slot - 1).min(600) as u32; put(&tx, &last, n); slot += u64::from(n); } drop(tx); drop(src); let ok = wt.join().unwrap_or(false); let st = enc.wait(); let e = et.join().unwrap_or_default(); if std::env::var_os("KNIPS_STATS").is_some() { eprintln!("Aufnahme: {} Bilder, {late} wiederholt, {w}×{h}", slot + 1); }
    if ok && st.is_ok_and(|s| s.success()) { Ok((slot + 1) as f64 / fps) } else { Err(e.lines().last().unwrap_or("Der Encoder ist ausgestiegen").to_string()) }
}
/// Weicher Ring um einen Klick, der beim Loslassen ausläuft.
fn ring(px: &mut [u8], w: usize, h: usize, cx: i32, cy: i32, k: f32) { let r = 20.0 + 14.0 * k; let a = 0.75 * (1.0 - k); let m = r as i32 + 4; for y in (cy - m).max(0)..(cy + m).min(h as i32) { for x in (cx - m).max(0)..(cx + m).min(w as i32) { let d = (((x - cx).pow(2) + (y - cy).pow(2)) as f32).sqrt(); let c = (2.5 - (d - r).abs()).clamp(0.0, 1.0) * a + if d < r { 0.16 * (1.0 - k) } else { 0.0 }; if c > 0.0 { let i = (y as usize * w + x as usize) * 4; for (v, t) in px[i..i + 3].iter_mut().zip([0x65u8, 0x8A, 0xFF]) { *v = (f32::from(*v) + (f32::from(t) - f32::from(*v)) * c) as u8; } } } } }
/// BGRA → NV12 (BT.709, Videobereich), bei Bedarf gleich verkleinert. Verteilt sich auf mehrere Kerne.
pub fn nv12(px: &[u8], sw: usize, sh: usize, w: usize, h: usize) -> Vec<u8> {
    let mut o = vec![0u8; w * h * 3 / 2]; let (ys, uv) = o.split_at_mut(w * h); let n = std::thread::available_parallelism().map_or(2, usize::from).clamp(1, 6); let rows = (h / 2).div_ceil(n); let same = w <= sw && h <= sh && sw - w < 2 && sh - h < 2; let (fx, fy) = (sw as f32 / w as f32, sh as f32 / h as f32); let xs: Vec<(usize, usize)> = (0..w).map(|x| { let a = (x as f32 * fx) as usize; (a.min(sw - 1), (((x + 1) as f32 * fx).ceil() as usize).clamp(a + 1, sw)) }).collect();
    std::thread::scope(|s| for (i, (y, c)) in ys.chunks_mut(rows * 2 * w).zip(uv.chunks_mut(rows * w)).enumerate() { let xs = &xs; s.spawn(move || {
        let mut l = vec![0u8; w * 8]; for j in 0..c.len() / w { let y0 = (i * rows + j) * 2;
            let (a, b): (&[u8], &[u8]) = if same { (&px[y0 * sw * 4..][..w * 4], &px[(y0 + 1) * sw * 4..][..w * 4]) } else { for k in 0..2 { let r0 = ((y0 + k) as f32 * fy) as usize; let r1 = (((y0 + k + 1) as f32 * fy).ceil() as usize).clamp(r0 + 1, sh); for (x, (p, q)) in xs.iter().enumerate() { let mut t = [0u32; 3]; let mut m = 0; for r in r0..r1 { for v in px[(r * sw + p) * 4..(r * sw + q) * 4].chunks_exact(4) { for c in 0..3 { t[c] += u32::from(v[c]); } m += 1; } } for c in 0..3 { l[(k * w + x) * 4 + c] = (t[c] / m) as u8; } } } let (a, b) = l.split_at(w * 4); (a, b) };
            let (y1, y2) = y[j * 2 * w..(j * 2 + 2) * w].split_at_mut(w); for (d, p) in y1.iter_mut().zip(a.chunks_exact(4)).chain(y2.iter_mut().zip(b.chunks_exact(4))) { *d = ((i32::from(p[2]) * 11966 + i32::from(p[1]) * 40254 + i32::from(p[0]) * 4064 + (16 << 16) + 32768) >> 16) as u8; }
            for ((d, p), q) in c[j * w..(j + 1) * w].chunks_exact_mut(2).zip(a.chunks_exact(8)).zip(b.chunks_exact(8)) { let s = |k: usize| i32::from(p[k]) + i32::from(p[k + 4]) + i32::from(q[k]) + i32::from(q[k + 4]); let (b, g, r) = (s(0), s(1), s(2)); d[0] = ((-6596 * r - 22189 * g + 28784 * b + (128 << 18) + (1 << 17)) >> 18).clamp(0, 255) as u8; d[1] = ((28784 * r - 26145 * g - 2639 * b + (128 << 18) + (1 << 17)) >> 18).clamp(0, 255) as u8; } }
    }); }); o
}
/// Fügt Bild und Ton zur fertigen Datei zusammen.
fn mux(mkv: &Path, tracks: &[(PathBuf, u32)], out: &Path) -> Result<(), String> {
    let mut c = film::cmd().ok_or("Der Videokompressor fehlt in der App")?; c.arg("-y").arg("-i").arg(mkv); for (f, ch) in tracks { c.args(["-f", "f32le", "-ar", "48000", "-ac", &ch.to_string(), "-i"]).arg(f); } c.args(["-map", "0:v:0"]); for i in 0..tracks.len() { c.args(["-map", &format!("{}:a:0", i + 1)]); } c.args(["-c:v", "copy", "-tag:v", "avc1", "-c:a", "aac"]); for (i, t) in tracks.iter().enumerate() { c.args([format!("-b:a:{i}"), if t.1 == 2 { "256k" } else { "128k" }.to_string()]); }
    let o = c.args(["-movflags", "+faststart", "-f", "mp4"]).arg(out).stderr(Stdio::piped()).output().map_err(|e| e.to_string())?; if o.status.success() && out.metadata().is_ok_and(|m| m.len() > 0) { Ok(()) } else { Err(String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("Die Datei ließ sich nicht abschließen").to_string()) }
}
/// Rettet die Zwischenstufe einer abgebrochenen Aufnahme samt Ton.
pub fn rescue(f: &Path) -> Option<PathBuf> { if f.extension().is_none_or(|e| e != "mkv") { return None; } let stem = f.with_extension(""); let t: Vec<(PathBuf, u32)> = [("ton", 2), ("mikro", 1)].into_iter().map(|(n, c)| (stem.with_extension(format!("{n}.f32")), c)).filter(|x| x.0.metadata().is_ok_and(|m| m.len() > 0)).collect(); let out = stem.with_extension("mp4"); let r = mux(f, &t, &out); if r.is_ok() { let _ = std::fs::remove_file(f); for x in t { let _ = std::fs::remove_file(x.0); } } r.ok().map(|()| out) }
impl Rec {
    pub fn time(&self) -> f64 { self.sh.clock.lock().unwrap().time(now()) }
    pub fn level(&self) -> f32 { f32::from_bits(self.sh.level.load(Ordering::Relaxed)) }
    pub fn paused(&self) -> bool { self.sh.clock.lock().unwrap().pause.is_some() }
    /// Vom System oder durch einen Schreibfehler beendet?
    pub fn dead(&self) -> Option<String> { self.sh.dead.lock().unwrap().clone() }
    pub fn toggle_pause(&self) { let mut c = self.sh.clock.lock().unwrap(); let t = now(); match c.pause.take() { Some(p) => c.lost += t - p, None => c.pause = Some(t) } }
    /// Hält an und schließt die Datei; `then` läuft auf einem fremden Thread mit der Dauer in Sekunden.
    pub fn stop(self, then: impl FnOnce(Result<f64, String>) + Send + 'static) {
        std::thread::spawn(move || { self.sh.stop.store(true, Ordering::Release); let r = self.video.join().unwrap_or(Err("Die Aufnahme brach ab".into())); for a in self.audio { let _ = a.join(); } pf::STILL.store(false, Ordering::Relaxed); let mkv = self.out.with_extension("mkv"); let r = r.and_then(|s| mux(&mkv, &self.tracks, &self.out).map(|()| s)); if r.is_ok() { let _ = std::fs::remove_file(&mkv); for t in &self.tracks { let _ = std::fs::remove_file(&t.0); } } then(r); });
    }
}
/// Verfügbare Mikrofone (Kennung, Name).
pub fn mics() -> Vec<(String, String)> { sys::mics() }
/// 0 = noch nicht gefragt, 3 = erlaubt, sonst verweigert.
pub fn mic_state() -> isize { sys::mic_state() }
pub fn ask_mic(then: impl Fn(bool) + 'static) { then(true); }
#[cfg(test)] mod tests { use super::*;
    #[test] fn grey_and_red() { let g: Vec<u8> = [128u8, 128, 128, 255].repeat(64); let o = nv12(&g, 8, 8, 8, 8); assert!(o[..64].iter().all(|v| (125..=127).contains(v)) && o[64..].iter().all(|v| *v == 128)); let r: Vec<u8> = [0u8, 0, 255, 255].repeat(64 * 4); let o = nv12(&r, 16, 16, 8, 8); assert!((61..=64).contains(&o[0]) && (101..=103).contains(&o[64]) && (239..=241).contains(&o[65]), "{:?}", &o[62..68]); }
}
