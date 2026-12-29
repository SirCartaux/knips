//! Einstellungen und Verlauf. Alles liegt als lesbares JSON im Datenordner.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Auswahlwerte mit Beschriftung.
macro_rules! choice { ($(#[$m:meta])* $n:ident { $($v:ident = $l:literal),* $(,)? } $d:ident) => {
    $(#[$m])* #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)] pub enum $n { $($v),* }
    impl $n { pub const ALL: &'static [$n] = &[$($n::$v),*]; pub fn label(self) -> &'static str { match self { $($n::$v => $l),* } } #[allow(dead_code)] pub fn idx(self) -> usize { Self::ALL.iter().position(|x| *x == self).unwrap_or(0) } }
    impl Default for $n { fn default() -> $n { $n::$d } }
}; }
choice!(ThemeMode { System = "System", Light = "Hell", Dark = "Dunkel" } System);
choice!(Accent { System = "Wie das System", Violet = "Violett", Blue = "Blau", Teal = "Türkis", Green = "Grün", Yellow = "Gelb", Orange = "Orange", Red = "Rot", Pink = "Pink" } System);
choice!(ImgFormat { Auto = "Automatisch", Webp = "WebP", Jxl = "JPEG XL", Png = "PNG", Heic = "HEIC", Jpeg = "JPEG" } Auto);
choice!(ImgQuality { Exact = "Bitgenau", Smart = "Schlau", Small = "Sparsam" } Smart);
choice!(Codec { Hevc = "HEVC", Av1 = "AV1", Raw = "Aus" } Hevc);
choice!(VidQuality { Best = "Makellos", High = "Ausgewogen", Small = "Sparsam" } Best);
choice!(Effort { Quick = "Zügig", Hard = "Gründlich", Max = "Maximal" } Hard);
choice!(VidScale { Full = "Alle Pixel", Half = "Halbe Auflösung" } Full);
choice!(ClipMode { Off = "Nichts", Image = "Bild", File = "Datei" } Off);
choice!(ClickAct { Edit = "Bearbeiten", Open = "Öffnen", Reveal = "Im Ordner zeigen" } Edit);
choice!(Corner { BottomRight = "Unten rechts", BottomLeft = "Unten links", TopRight = "Oben rechts", TopLeft = "Oben links" } BottomRight);
choice!(DragAs { Png = "Als PNG", Saved = "Gespeicherte Datei" } Png);
choice!(Sub { None = "Keine", Month = "Je Monat", Day = "Je Tag" } None);

impl ImgFormat {
    /// Formate, die dieses System schreiben kann. HEIC gibt es nur mit den Bordmitteln von macOS.
    pub fn here() -> &'static [ImgFormat] { if cfg!(mac) { Self::ALL } else { &[ImgFormat::Auto, ImgFormat::Webp, ImgFormat::Jxl, ImgFormat::Png, ImgFormat::Jpeg] } }
}
impl Accent {
    pub fn seed(self) -> Option<crate::gfx::Col> { let h = match self { Accent::System => return None, Accent::Violet => 0x6750A4, Accent::Blue => 0x0B57D0, Accent::Teal => 0x00796B, Accent::Green => 0x2E7D32, Accent::Yellow => 0xB58900, Accent::Orange => 0xE8710A, Accent::Red => 0xC5221F, Accent::Pink => 0xC2185B }; Some(crate::gfx::Col::hex(h)) }
}

/// Alles, was sich per Tastenkürzel auslösen lässt.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Action { Region, Window, Screen, Toolbar, RecordRegion, RecordScreen, RegionClip, ScreenClip, Pause, Repeat }
impl Action {
    pub const ALL: [Action; 10] = [Action::Screen, Action::Region, Action::Window, Action::Toolbar, Action::RecordRegion, Action::RecordScreen, Action::ScreenClip, Action::RegionClip, Action::Repeat, Action::Pause];
    pub fn label(self) -> &'static str { match self { Action::Region => "Bereich fotografieren", Action::Window => "Fenster fotografieren", Action::Screen => "Ganzen Bildschirm fotografieren", Action::Toolbar => "Aufnahmeleiste öffnen", Action::RecordRegion => "Bereich aufnehmen / stoppen", Action::RecordScreen => "Bildschirm aufnehmen / stoppen", Action::RegionClip => "Bereich nur in die Zwischenablage", Action::ScreenClip => "Bildschirm nur in die Zwischenablage", Action::Pause => "Aufnahme pausieren", Action::Repeat => "Letzten Bereich noch einmal" } }
}
/// Tastenkürzel: virtueller Tastencode, Cocoa-Umschalter und das gedruckte Zeichen.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Combo { pub code: u16, pub cmd: bool, pub shift: bool, pub alt: bool, pub ctrl: bool, pub ch: String }
impl Combo {
    pub fn new(code: u16, m: &str, ch: &str) -> Combo { Combo { code, cmd: m.contains('c'), shift: m.contains('s'), alt: m.contains('a'), ctrl: m.contains('t'), ch: ch.into() } }
    #[cfg(not(mac))] pub fn text(&self) -> String { let mut o = String::new(); for (on, n) in [(self.cmd, "Strg+"), (self.ctrl, if cfg!(windows) { "Win+" } else { "Super+" }), (self.shift, "Umschalt+"), (self.alt, "Alt+")] { if on { o.push_str(n); } } o + &self.ch.to_uppercase() }
    #[cfg(mac)] pub fn text(&self) -> String { format!("{}{}{}{}{}", if self.ctrl { "⌃" } else { "" }, if self.alt { "⌥" } else { "" }, if self.shift { "⇧" } else { "" }, if self.cmd { "⌘" } else { "" }, if self.ch.chars().count() == 1 { self.ch.to_uppercase() } else { self.ch.clone() }) }
}
/// Apples Belegung (⇧⌘3/4/5). Nur sinnvoll, wenn Knips sie übernehmen darf.
pub fn apple_keys() -> Vec<(Action, Combo)> { vec![(Action::Screen, Combo::new(20, "cs", "3")), (Action::Region, Combo::new(21, "cs", "4")), (Action::Toolbar, Combo::new(23, "cs", "5")), (Action::RecordRegion, Combo::new(22, "cs", "6")), (Action::ScreenClip, Combo::new(20, "cst", "3")), (Action::RegionClip, Combo::new(21, "cst", "4"))] }
/// Vorgabe: ⇧⌥4 sofort ein Bereich, ⇧⌥5 die Leiste mit allen Möglichkeiten; 3 und 6 passend dazu. Apples Kürzel bleiben frei.
pub fn own_keys() -> Vec<(Action, Combo)> { apple_keys().into_iter().map(|(a, mut c)| { c.cmd = !cfg!(mac) && c.ctrl; c.ctrl &= cfg!(mac); c.alt = true; (a, c) }).collect() }

#[derive(Clone, PartialEq, Serialize, Deserialize)] #[serde(default)]
pub struct General { pub welcomed: bool, pub login: bool, /// Auch ohne offenes Fenster im Dock; hieß früher `dock` und war an
    pub dock_always: bool, pub sounds: bool, pub replace_apple: bool, pub keys: Vec<(Action, Combo)>, pub theme: ThemeMode, pub accent: Accent, pub animations: bool }
impl Default for General { fn default() -> Self { General { welcomed: false, login: false, dock_always: !cfg!(mac), sounds: true, replace_apple: false, keys: own_keys(), theme: ThemeMode::System, accent: Accent::System, animations: true } } }
#[derive(Clone, PartialEq, Serialize, Deserialize)] #[serde(default)]
pub struct Shots { pub folder: Option<String>, pub format: ImgFormat, pub quality: ImgQuality, pub effort: Effort, pub cursor: bool, pub shadow: bool, pub freeze: bool, pub loupe: bool, pub delay: u32 }
impl Default for Shots { fn default() -> Self { Shots { folder: None, format: ImgFormat::Auto, quality: ImgQuality::Smart, effort: Effort::Hard, cursor: false, shadow: true, freeze: true, loupe: true, delay: 0 } } }
#[derive(Clone, PartialEq, Serialize, Deserialize)] #[serde(default)]
pub struct Videos { pub folder: Option<String>, pub codec: Codec, pub quality: VidQuality, pub effort: Effort, pub fps: u32, pub scale: VidScale, pub cursor: bool, pub clicks: bool, pub system_audio: bool, pub mic: Option<String>, pub split_mic: bool, pub delay: u32, pub only_ac: bool, /// Auch Videos ersetzen, deren große Fassung schon irgendwo abgelegt wurde
    pub swap_dragged: bool }
impl Default for Videos { fn default() -> Self { Videos { folder: None, codec: Codec::Hevc, quality: VidQuality::Best, effort: Effort::Hard, fps: 60, scale: VidScale::Full, cursor: true, clicks: false, system_audio: true, mic: None, split_mic: false, delay: 3, only_ac: false, swap_dragged: false } } }
#[derive(Clone, PartialEq, Serialize, Deserialize)] #[serde(default)]
pub struct After { pub clip: ClipMode, pub thumb: bool, pub edit: bool, pub reveal: bool }
impl Default for After { fn default() -> Self { After { clip: ClipMode::Off, thumb: true, edit: false, reveal: false } } }
#[derive(Clone, PartialEq, Serialize, Deserialize)] #[serde(default)]
pub struct Thumb { pub secs: u32, pub corner: Corner, pub size: f64, pub click: ClickAct, pub drag_as: DragAs, pub close_after_drag: bool, pub wait_job: bool }
impl Default for Thumb { fn default() -> Self { Thumb { secs: 6, corner: Corner::BottomRight, size: 240.0, click: ClickAct::Edit, drag_as: DragAs::Png, close_after_drag: true, wait_job: true } } }
#[derive(Clone, PartialEq, Serialize, Deserialize)] #[serde(default)]
pub struct Names { pub shot: String, pub video: String, pub sub: Sub }
impl Default for Names { fn default() -> Self { Names { shot: "Foto {datum} {zeit}".into(), video: "Aufnahme {datum} {zeit}".into(), sub: Sub::None } } }
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)] #[serde(default)]
pub struct Settings { pub general: General, pub shots: Shots, pub videos: Videos, pub after_shot: After, pub after_video: After, pub thumb: Thumb, pub names: Names, /// Zuletzt gewählter Bereich in globalen Punkten: Bildschirm, x, y, b, h
    pub last_region: Option<(u32, f32, f32, f32, f32)>, pub bar_video: bool, pub bar_target: u8 }

pub use crate::platform::home;
impl Settings {
    pub fn folder(&self, video: bool) -> PathBuf { let f = if video { &self.videos.folder } else { &self.shots.folder }; f.as_ref().map_or_else(|| crate::platform::media(video).join("Knips"), PathBuf::from) }
    /// Freier Zielpfad ohne Endung nach Namensmuster und Unterordner.
    pub fn target(&self, video: bool, app: &str, t: chrono::DateTime<chrono::Local>) -> PathBuf {
        let mut d = self.folder(video); match self.names.sub { Sub::None => {} Sub::Month => d.push(t.format("%Y-%m").to_string()), Sub::Day => d.push(t.format("%Y-%m-%d").to_string()) }
        let pat = if video { &self.names.video } else { &self.names.shot }; d.join(fill_name(pat, app, t))
    }
}
pub fn fill_name(pat: &str, app: &str, t: chrono::DateTime<chrono::Local>) -> String {
    let s = pat.replace("{datum}", &t.format("%Y-%m-%d").to_string()).replace("{zeit}", &t.format("%H.%M.%S").to_string()).replace("{app}", app).replace("{jahr}", &t.format("%Y").to_string()).replace("{monat}", &t.format("%m").to_string()).replace("{tag}", &t.format("%d").to_string());
    let s: String = s.chars().filter(|c| !matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}')).map(|c| if matches!(c, '/' | ':' | '\0' | '\n') || cfg!(windows) && matches!(c, '\\' | '<' | '>' | '"' | '|' | '?' | '*' | '\t' | '\r') { '-' } else { c }).collect(); let s = s.split_whitespace().collect::<Vec<_>>().join(" "); let s = s.trim_start_matches('.').trim(); let s = if cfg!(windows) { s.trim_end_matches(['.', ' ']) } else { s };
    if s.is_empty() { t.format("Knips %Y-%m-%d %H.%M.%S").to_string() } else { s.chars().take(180).collect() }
}
/// Hängt „ 2“, „ 3“ … an, bis der Name frei ist. `taken` meldet Namen, die erst noch entstehen.
pub fn free_path(base: &Path, ext: &str, taken: impl Fn(&Path) -> bool) -> PathBuf {
    let d = base.parent().unwrap_or(Path::new("/")); let n = base.file_name().unwrap_or_default().to_string_lossy();
    (1..).map(|i| d.join(if i == 1 { format!("{n}.{ext}") } else { format!("{n} {i}.{ext}") })).find(|p| !p.exists() && !taken(p)).unwrap()
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)] pub enum State { /// Wartet auf die Kompression oder läuft gerade.
    Work, Done, Failed }
/// Eine Aufnahme im Verlauf.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub id: u64, pub video: bool, /// Unix-Sekunden
    pub at: i64, pub w: u32, pub h: u32, #[serde(default)] pub secs: f64, #[serde(default)] pub app: String,
    /// Endgültige Datei. Bei Fotos erst nach der Kompression gesetzt.
    pub path: Option<PathBuf>, /// Unkomprimierte Zwischenstufe im Cache
    #[serde(default)] pub raw: Option<PathBuf>, /// Zielpfad ohne Endung
    #[serde(default)] pub base: PathBuf,
    /// Größe ohne Knips (Foto: schnelles PNG, Video: Hardware-Kodierung) und Endgröße
    #[serde(default)] pub before: u64, #[serde(default)] pub after: u64, pub state: State, #[serde(default)] pub note: String, /// Mikrofon und Systemton noch zu einer Spur mischen
    #[serde(default)] pub mix: bool,
    /// Nur für die Zwischenablage: erscheint als Karte, aber nicht im Verlauf.
    #[serde(skip)] pub temp: bool,
}
impl Entry {
    /// Die Datei, die sich jetzt schon benutzen lässt.
    pub fn file(&self) -> Option<&Path> { self.path.as_deref().or(self.raw.as_deref()) }
    pub fn name(&self) -> String { self.path.as_ref().unwrap_or(&self.base).file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned()) }
    pub fn saved(&self) -> f32 { if self.before == 0 || self.state != State::Done { 0.0 } else { 1.0 - self.after as f32 / self.before as f32 } }
}
pub fn fmt_size(b: u64) -> String { let b = b as f64; let (v, u) = if b >= 1e9 { (b / 1e9, "GB") } else if b >= 1e6 { (b / 1e6, "MB") } else { (b / 1e3, "KB") }; if u == "KB" || v >= 100.0 { format!("{v:.0} {u}") } else { format!("{v:.1} {u}").replace('.', ",") } }
pub fn fmt_time(s: f64) -> String { let s = s.max(0.0) as u64; if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) } }

pub struct Store { pub dir: PathBuf, pub cache: PathBuf }
impl Store {
    pub fn new() -> Store { let e = std::env::var_os("KNIPS_DATA_DIR").map(PathBuf::from); let (d, c) = crate::platform::places(); let dir = e.clone().unwrap_or(d); let cache = e.map_or(c, |d| d.join("cache")); let _ = std::fs::create_dir_all(&dir); let _ = std::fs::create_dir_all(&cache); Store { dir, cache } }
    /// Liest eine JSON-Datei. Eine beschädigte Datei wird beiseitegelegt statt überschrieben.
    pub fn load<T: Default + for<'a> Deserialize<'a>>(&self, n: &str) -> T {
        let p = self.dir.join(n); let Ok(b) = std::fs::read(&p) else { return T::default() };
        serde_json::from_slice(&b).unwrap_or_else(|e| { eprintln!("{n} ist beschädigt: {e}"); let _ = std::fs::rename(&p, self.dir.join(format!("{n}.defekt"))); T::default() })
    }
    pub fn save<T: Serialize>(&self, n: &str, v: &T) { let p = self.dir.join(n); let t = self.dir.join(format!("{n}.neu")); let r = serde_json::to_vec_pretty(v).map_err(std::io::Error::other).and_then(|b| std::fs::write(&t, b)).and_then(|()| std::fs::rename(&t, &p)); if let Err(e) = r { eprintln!("{n}: {e}"); } }
}
#[cfg(test)] mod tests {
    use super::*; use chrono::TimeZone;
    #[test] fn names() {
        let t = chrono::Local.with_ymd_and_hms(2026, 12, 29, 9, 5, 7).unwrap();
        assert_eq!(fill_name("Foto {datum} {zeit}", "", t), "Foto 2026-12-29 09.05.07"); assert_eq!(fill_name("{app} a/b:c", "Safari", t), "Safari a-b-c"); assert_eq!(fill_name("{app}", "", t), "Knips 2026-12-29 09.05.07"); assert_eq!(fill_name("../..", "", t), if cfg!(windows) { "-" } else { "-.." }); assert_eq!(fill_name("{app}", "\u{200E}WhatsApp", t), "WhatsApp");
        let d = std::env::temp_dir().join(format!("knips-n-{}", std::process::id())); std::fs::create_dir_all(&d).unwrap(); std::fs::write(d.join("a.png"), "").unwrap(); assert_eq!(free_path(&d.join("a"), "png", |_| false), d.join("a 2.png")); assert_eq!(free_path(&d.join("v1.2"), "png", |_| false), d.join("v1.2.png")); std::fs::remove_dir_all(&d).unwrap();
    }
    #[test] fn old_settings_load() { let s: Settings = serde_json::from_str(r#"{"shots":{"cursor":true}}"#).unwrap(); assert!(s.shots.cursor && s.shots.freeze && s.thumb.secs == 6); }
    #[cfg(mac)] #[test] fn wanted_keys() { let k = own_keys(); let g = |a| k.iter().find(|x| x.0 == a).unwrap().1.text(); assert_eq!(g(Action::Region), "⌥⇧4"); assert_eq!(g(Action::Toolbar), "⌥⇧5"); }
    #[test] fn sizes() { assert_eq!(fmt_size(401_000), "401 KB"); assert_eq!(fmt_size(1_667_940), "1,7 MB"); assert_eq!(fmt_time(65.4), "1:05"); }
}
