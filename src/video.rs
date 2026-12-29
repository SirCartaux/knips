//! Gründliche Videokompression über das mitgelieferte ffmpeg (x265 / SVT-AV1) in einem eigenen, niedrig priorisierten Prozess.
use crate::model::{Codec, Effort, VidQuality, Videos};
use std::{io::{BufRead, BufReader, Read}, os::unix::process::CommandExt, path::{Path, PathBuf}, process::{Command, Stdio}, sync::{atomic::{AtomicBool, AtomicI32, Ordering}, Arc}};

/// Steuerung einer laufenden Kompression.
#[derive(Default)] pub struct Ctl { pid: AtomicI32, cancel: AtomicBool, hold: AtomicBool }
impl Ctl {
    pub fn cancel(&self) { self.cancel.store(true, Ordering::Release); let p = self.pid.load(Ordering::Acquire); if p > 0 { unsafe { libc::kill(p, libc::SIGCONT); libc::kill(p, libc::SIGTERM); } } }
    pub fn cancelled(&self) -> bool { self.cancel.load(Ordering::Acquire) }
    /// Friert den Encoder ein, damit eine neue Aufnahme die ganze Rechenleistung hat.
    pub fn hold(&self, on: bool) { if self.hold.swap(on, Ordering::AcqRel) != on { let p = self.pid.load(Ordering::Acquire); if p > 0 { unsafe { libc::kill(p, if on { libc::SIGSTOP } else { libc::SIGCONT }); } } } }
    pub fn held(&self) -> bool { self.hold.load(Ordering::Acquire) }
}
pub fn tool() -> Option<PathBuf> {
    let me = std::env::current_exe().ok()?; let b = me.parent()?.join("ffmpeg"); if b.exists() { return Some(b); }
    let v = Path::new(env!("CARGO_MANIFEST_DIR")).join("vendor/ffmpeg"); v.exists().then_some(v)
}
/// Kodierparameter. Die Werte stammen aus Messungen mit echten Bildschirmaufnahmen (siehe README).
pub fn args(v: &Videos, fps: u32) -> Vec<String> {
    let s = |x: &[&str]| x.iter().map(|x| (*x).to_string()).collect::<Vec<_>>();
    match v.codec {
        Codec::Av1 => { let crf = match v.quality { VidQuality::Best => 24, VidQuality::High => 32, VidQuality::Small => 40 }; let p = match v.effort { Effort::Quick => 7, Effort::Hard => 4, Effort::Max => 2 };
            let mut a = s(&["-c:v", "libsvtav1", "-pix_fmt", "yuv420p10le", "-svtav1-params", "tune=0:scm=1:enable-overlays=1"]); a.extend(["-crf".into(), crf.to_string(), "-preset".into(), p.to_string(), "-g".into(), (fps * 10).to_string()]); a }
        _ => { let crf = match v.quality { VidQuality::Best => 18, VidQuality::High => 22, VidQuality::Small => 27 }; let p = match v.effort { Effort::Quick => "medium", Effort::Hard => "slow", Effort::Max => "slower" };
            let mut a = s(&["-c:v", "libx265", "-pix_fmt", "yuv420p10le", "-tag:v", "hvc1", "-preset", p]); a.extend(["-crf".into(), crf.to_string(), "-x265-params".into(), format!("keyint={}:min-keyint=1:aq-mode=3:psy-rd=1.0:psy-rdoq=0.5:no-sao=1:log-level=error", fps * 10)]); a }
    }
}
/// Komprimiert `src` nach `dst`. `mix` mischt Mikrofon und Systemton zu einer Spur.
pub fn compress(src: &Path, dst: &Path, v: &Videos, fps: u32, secs: f64, mix: bool, ctl: &Arc<Ctl>, prog: &dyn Fn(f32)) -> Result<(), String> {
    let t = tool().ok_or("Der Videokompressor fehlt in der App")?; let mut c = Command::new(t); c.args(["-hide_banner", "-nostdin", "-y", "-loglevel", "error", "-progress", "pipe:1", "-stats_period", "0.25", "-i"]).arg(src);
    if mix { c.args(["-filter_complex", "[0:a:0][0:a:1]amix=inputs=2:duration=longest:normalize=0[a]", "-map", "0:v:0", "-map", "[a]", "-c:a", "aac_at", "-b:a", "256k"]); } else { c.args(["-map", "0:v:0", "-map", "0:a?", "-c:a", "copy"]); }
    if v.codec == Codec::Raw { c.args(["-c:v", "copy", "-tag:v", "hvc1"]); } else { c.args(args(v, fps)); }
    c.args(["-color_primaries", "bt709", "-color_trc", "bt709", "-colorspace", "bt709", "-map_metadata", "0", "-movflags", "+faststart", "-video_track_timescale", &(fps * 1000).to_string(), "-f", "mp4"]).arg(dst); c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    unsafe { c.pre_exec(|| { libc::setpriority(libc::PRIO_PROCESS, 0, 12); Ok(()) }); }
    if ctl.cancelled() { return Err(CANCEL.into()); }
    let mut ch = c.spawn().map_err(|e| format!("ffmpeg startet nicht: {e}"))?; ctl.pid.store(ch.id() as i32, Ordering::Release); if ctl.cancelled() { ctl.cancel(); } if ctl.held() { unsafe { libc::kill(ch.id() as i32, libc::SIGSTOP); } }
    let mut err = ch.stderr.take().unwrap(); let et = std::thread::spawn(move || { let mut s = String::new(); let _ = err.read_to_string(&mut s); s });
    for l in BufReader::new(ch.stdout.take().unwrap()).lines().map_while(Result::ok) { if let Some(u) = l.strip_prefix("out_time_us=").and_then(|x| x.trim().parse::<f64>().ok()) { prog((u / 1e6 / secs.max(0.01)).clamp(0.0, 1.0) as f32); } }
    let st = ch.wait(); ctl.pid.store(0, Ordering::Release); let e = et.join().unwrap_or_default();
    if ctl.cancelled() { let _ = std::fs::remove_file(dst); return Err(CANCEL.into()); }
    match st { Ok(s) if s.success() && dst.metadata().is_ok_and(|m| m.len() > 0) => Ok(()), _ => { let _ = std::fs::remove_file(dst); Err(e.lines().last().unwrap_or("Die Kompression ist fehlgeschlagen").to_string()) } }
}
pub const CANCEL: &str = "Abgebrochen";
