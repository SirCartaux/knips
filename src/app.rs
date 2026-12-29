//! Anwendungszustand und Abläufe: auswählen, aufnehmen, ablegen, komprimieren.
use crate::{capture::{self, CgImg, Shot}, encode::{self, Pix}, ffi::now, gfx::{icons as ic, *}, model::*, platform::{self as pf, win::{self, Kind, W}, Klang}, record::{self, Rec, Target}, ui::*, video::{self, Ctl}, views};
use std::{collections::HashMap, path::{Path, PathBuf}, sync::{mpsc::{channel, Sender}, Arc, Mutex}};

pub type Act = Box<dyn FnOnce(&mut App)>;
pub struct MItem { pub icon: char, pub label: String, pub danger: bool, pub check: Option<bool>, pub sep: bool, pub act: Option<Act> }
pub fn mi(icon: char, label: impl Into<String>, act: impl FnOnce(&mut App) + 'static) -> MItem { MItem { icon, label: label.into(), danger: false, check: None, sep: false, act: Some(Box::new(act)) } }
pub fn msep() -> MItem { MItem { icon: ' ', label: String::new(), danger: false, check: None, sep: true, act: None } }
impl MItem { pub fn danger(mut self) -> Self { self.danger = true; self } pub fn check(mut self, b: bool) -> Self { self.check = Some(b); self } }
pub struct Menu { pub win: u64, pub at: P2, pub items: Vec<MItem>, pub uid: u64, pub closing: bool }
pub struct Snack { pub text: String, pub icon: char, pub err: bool, pub act: Option<(String, Act)>, pub uid: u64, pub until: f64 }

#[derive(Clone, Copy, PartialEq, Debug)] pub enum Mode { Screen, Window, Region }
/// Offene Auswahl über den Bildschirmen.
pub struct Pick {
    pub video: bool, pub mode: Mode, /// Mit Aufnahmeleiste (⇧⌥5) oder sofort (⇧⌥4)
    pub bar: bool, pub clip: bool, pub shots: Vec<Shot>, /// Bildschirm und Bereich in dessen Punkten
    pub sel: Option<(u32, Rect)>, pub drag: Option<views::overlay::Grab>, pub wins: Vec<capture::WinInfo>, pub hover: Option<u32>, pub front: String, pub born: f64, pub options: bool, /// Das eingefrorene Bild ist noch unterwegs
    pub wait: bool,
}
/// Countdown vor der Aufnahme.
pub struct Count { pub until: f64, pub total: f64, pub act: Option<Act>, pub shown: u32 }
pub struct Session { pub rec: Option<Rec>, pub id: u64, pub app: String, pub region: Option<Rect>, pub opt: record::Opt, pub born: f64, pub stopping: bool, /// Die Datei wird gerade abgeschlossen
    pub ending: bool, pub level: f32 }
/// Vorschaukarte in der Ecke.
pub struct Card { pub id: u64, pub left: f64, pub gone: Option<f64>, pub swipe: f32, pub throw: f32, pub drag: u8 }
#[derive(Clone, Copy, Default)] pub struct Prog { pub frac: f32, pub started: bool }
struct ImgJob { id: u64, pix: Option<Pix>, raw: PathBuf, base: PathBuf, shots: Shots, replace: Option<PathBuf> }
struct VidJob { mark: Option<Vec<u8>>, id: u64, src: PathBuf, tmp: PathBuf, set: Videos, secs: f64, mix: bool, ctl: Arc<Ctl> }

pub struct App {
    /// Wann das Schnellmenü zuletzt zuging: derselbe Klick soll es nicht gleich wieder öffnen
    pub tray_shut: f64,     pub gpu: metal::Gpu, pub fonts: Fonts, pub img: Images, pub store: Store, pub set: Settings, saved: Settings, pub log: Vec<Entry>, log_dirty: bool, pub stats: bool,
    pub th: Theme, th_from: Theme, th_to: Theme, th_t: f64, forced: Option<Option<bool>>, sys: (bool, Col, f64),
    pub tab: usize, pub fields: HashMap<u64, String>, pub key_rec: Option<Action>, /// Kürzel ruhen, während ein neues eingegeben wird
    pub keys_off: bool, pub bad_keys: Vec<Action>, pub picks: views::gallery::Picks, pub menu: Option<Menu>, pub snacks: Vec<Snack>, uids: u64, pub mics: Vec<(String, String)>, pub allowed: bool, asked: bool,
    pub pick: Option<Pick>, pub count: Option<Count>, pub rec: Option<Session>, pub cards: Vec<Card>, pub edit: Option<Box<views::editor::Editor>>,
    pub prog: Arc<Mutex<HashMap<u64, Prog>>>, pub ctls: HashMap<u64, Arc<Ctl>>, img_tx: Sender<ImgJob>, vid_tx: Sender<VidJob>, pub quitting: bool, last_id: u64, pub drag_tmp: Vec<PathBuf>, /// Lesezeichen laufender Videos: findet umbenannte oder verschobene Dateien wieder
    marks: HashMap<u64, Vec<u8>>, /// Was gerade gezogen wird, und große Videos, die beim Komprimieren schon abgelegt wurden
    drag_ids: Vec<u64>, kept: Vec<u64>, /// Zeitpunkt der Auswahl, die noch auf ihr Bild wartet
    opening: f64,
}
fn sound(set: &Settings, k: Klang) { if set.general.sounds { pf::sound(k); } }

impl App {
    pub fn new() -> App {
        let store = Store::new(); let set: Settings = store.load("einstellungen.json"); let log: Vec<Entry> = store.load("verlauf.json"); let gpu = metal::Gpu::new(); let img = Images::new(gpu.dev.clone(), Arc::new(pf::wake));
        let sys = (pf::system_dark(), pf::system_accent(), now()); let th = Theme::new(sys.1, sys.0); let prog: Arc<Mutex<HashMap<u64, Prog>>> = Arc::default();
        let (img_tx, irx) = channel::<ImgJob>(); let (vid_tx, vrx) = channel::<VidJob>(); let p = prog.clone();
        std::thread::Builder::new().name("bildkompression".into()).spawn(move || for j in irx { p.lock().unwrap().insert(j.id, Prog { frac: 0.0, started: true }); let r = pf::pool(|| image_job(&j)); pf::post(move |a| a.img_done(j.id, r, j.raw, j.replace)); }).expect("Thread");
        let p = prog.clone(); std::thread::Builder::new().name("videokompression".into()).spawn(move || for j in vrx {
            while j.set.only_ac && !pf::on_ac() && !j.ctl.cancelled() { std::thread::sleep(std::time::Duration::from_secs(2)); } p.lock().unwrap().insert(j.id, Prog { frac: 0.0, started: true }); let p2 = p.clone(); let id = j.id; let last = Mutex::new(0.0);
            let src = if j.src.exists() { j.src.clone() } else { j.mark.as_deref().and_then(pf::resolve).unwrap_or(j.src.clone()) }; let r = video::compress(&src, &j.tmp, &j.set, j.set.fps, j.secs, j.mix, &j.ctl, &move |f| { p2.lock().unwrap().insert(id, Prog { frac: f, started: true }); let mut l = last.lock().unwrap(); if now() - *l > 0.2 { *l = now(); pf::wake(); } }); pf::post(move |a| { if a.ctls.get(&j.id).is_some_and(|c| !Arc::ptr_eq(c, &j.ctl)) { return; } a.vid_done(j.id, r, j.src, j.tmp, j.mix); }); // Ein abgelöster Auftrag beendet nicht seinen Nachfolger
        }).expect("Thread");
        let last_id = log.iter().map(|e| e.id).max().unwrap_or(0);
        App { tray_shut: -9.0, gpu, fonts: Fonts::new(), img, saved: set.clone(), tab: 0, set, store, log, log_dirty: false, stats: std::env::var_os("KNIPS_STATS").is_some(), th, th_from: th, th_to: th, th_t: 0.0, forced: None, sys, fields: HashMap::new(), key_rec: None, keys_off: false, bad_keys: vec![], picks: Default::default(), menu: None, snacks: vec![], uids: 1, mics: vec![], allowed: capture::allowed(), asked: false, pick: None, count: None, rec: None, cards: vec![], edit: None, prog, ctls: HashMap::new(), img_tx, vid_tx, quitting: false, last_id, drag_tmp: vec![], marks: HashMap::new(), drag_ids: vec![], kept: vec![], opening: 0.0 }
    }
    /// Läuft einmal, sobald die Ereignisschleife steht.
    pub fn start(&mut self) {
        if self.stats { eprintln!("Aufnahmerecht: {}", self.allowed); } win::status("", 0); if self.allowed { capture::prepare(); } self.resume(); self.apply_keys(); self.log.retain(|e| e.file().is_some_and(|f| f.exists() || pf::away(f))); if !self.set.general.welcomed || !self.allowed { self.open_main(None); } else { let hidden = std::env::args().any(|a| a == "--hintergrund"); if !hidden && self.set.general.dock_always { self.open_main(None); } }
    }
    pub fn uid(&mut self) -> u64 { self.uids += 1; self.uids }
    fn new_id(&mut self) -> u64 { self.last_id = (chrono::Utc::now().timestamp_millis() as u64).max(self.last_id + 1); self.last_id }
    pub fn entry(&self, id: u64) -> Option<&Entry> { self.log.iter().find(|e| e.id == id) }
    fn entry_mut(&mut self, id: u64) -> Option<&mut Entry> { self.log_dirty = true; self.log.iter_mut().find(|e| e.id == id) }
    pub fn progress(&self, id: u64) -> Option<Prog> { self.prog.lock().unwrap().get(&id).copied() }
    // ---- Meldungen, Menüs ----------------------------------------------------------------------------------
    pub fn snack(&mut self, icon: char, text: impl Into<String>) { self.snack_act(icon, text, false, None); }
    pub fn fail(&mut self, text: impl Into<String>) { let t = text.into(); eprintln!("Fehler: {t}"); pf::beep(); if win::find(Kind::Main).is_none() && win::find(Kind::Editor).is_none() { self.open_main(None); } self.snack_act(ic::ERROR, t, true, None); }
    pub fn snack_act(&mut self, icon: char, text: impl Into<String>, err: bool, act: Option<(String, Act)>) { let uid = self.uid(); self.snacks.push(Snack { text: text.into(), icon, err, act, uid, until: now() + if err { 9.0 } else { 5.0 } }); if self.snacks.len() > 3 { self.snacks.remove(0); } pf::wake(); }
    pub fn open_menu(&mut self, win: u64, at: P2, items: Vec<MItem>) { let uid = self.uid(); self.menu = Some(Menu { win, at, items, uid, closing: false }); }
    // ---- Fenster --------------------------------------------------------------------------------------------------
    pub fn open_main(&mut self, tab: Option<usize>) { if let Some(t) = tab { self.tab = t; self.fields.clear(); } self.close_tray(); let w = win::find(Kind::Main).unwrap_or_else(|| win::open(self, Kind::Main, rect(200.0, 140.0, 1060.0, 720.0))); w.show(true); }
    pub fn close_window(&mut self, k: Kind) { if k == Kind::Editor { self.edit = None; } self.key_rec = None; self.menu = None; win::close(k); }
    pub fn close_tray(&mut self) { if win::find(Kind::Tray).is_some() { self.tray_shut = crate::ffi::now(); win::close(Kind::Tray); } }
    /// Klick auf das Symbol in Menüleiste oder Infobereich: links das Hauptfenster, rechts das Schnellmenü. Während einer Aufnahme stoppen beide.
    pub fn status_clicked(&mut self, right: bool) {
        if self.rec.is_some() { return self.stop_rec(false); } if !right { return self.open_main(None); } if win::find(Kind::Tray).is_some() { return self.close_tray(); } if crate::ffi::now() - self.tray_shut < 0.35 { return; }
        let (w, h) = (348.0, 470.0); let s = pf::screens(); let b = win::status_rect().unwrap_or(s.first().map_or(Rect::default(), |s| rect(s.r.r() - 40.0, s.r.y, 30.0, 24.0))); let v = s.iter().find(|s| s.r.has(b.center())).map_or(b, |s| s.vis);
        let x = (b.cx() - w * 0.5).clamp(v.x + 4.0, (v.r() - w - 4.0).max(v.x + 4.0)); let y = if b.cy() > v.cy() { v.b().min(b.y) - h + 16.0 } else { b.b() - 6.0 }; let t = win::open(self, Kind::Tray, rect(x, y, w, h)); t.show(true);
    }
    pub fn screens_changed(&mut self) { capture::forget(); if self.allowed { capture::prepare(); } if self.pick.is_some() { self.end_pick(); } self.place_cards(); }
    pub fn menu_cmd(&mut self, t: u32) { match t { win::M_SETTINGS => self.open_main(Some(1)), win::M_CLOSE => { if let Some(k) = win::all().iter().find(|w| w.is_key()).map(|w| w.kind) { if !k.panel() { self.close_window(k); } } } t if t >= win::M_ACT => if let Some(a) = Action::ALL.get((t - win::M_ACT) as usize) { self.action(*a); }, _ => {} } }
    // ---- Tastenkürzel --------------------------------------------------------------------------------------------------
    pub fn apply_keys(&mut self) {
        self.keys_off = false; if pf::dry() { return; } let p = self.store.dir.join("geliehen.json"); let known: Vec<i32> = std::fs::read(&p).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default(); let v = pf::keys::lend(self.set.general.replace_apple, &known);
        if v.is_empty() { let _ = std::fs::remove_file(&p); } else { self.store.save("geliehen.json", &v); } self.bad_keys = pf::keys::set(&self.set.general.keys);
    }
    pub fn action(&mut self, a: Action) {
        self.close_tray(); if self.key_rec.is_some() || self.quitting { return; }
        if self.rec.is_some() { match a { Action::Pause => { self.pause_rec(); return; } Action::RecordRegion | Action::RecordScreen | Action::Toolbar => { self.stop_rec(false); return; } _ => {} } }
        if self.count.is_some() { self.count = None; win::close(Kind::Frame); win::close(Kind::Hud); return; }
        if self.pick.is_some() { let bar = self.pick.as_ref().is_some_and(|p| p.bar); self.end_pick(); if bar == (a == Action::Toolbar) { return; } }
        if !self.ready() { return; } let here = self.screen_here();
        match a {
            Action::Region => self.begin(false, Mode::Region, false, false), Action::RegionClip => self.begin(false, Mode::Region, false, true), Action::Window => self.begin(false, Mode::Window, false, false), Action::RecordRegion => self.begin(true, Mode::Region, false, false),
            Action::Toolbar => { let (v, m) = (self.set.bar_video, [Mode::Screen, Mode::Window, Mode::Region][(self.set.bar_target as usize).min(2)]); self.begin(v, m, true, false); }
            Action::Screen => self.shoot_screens(false), Action::ScreenClip => self.shoot_screens(true), Action::RecordScreen => { let o = self.rec_opt(Target::Display(here.id, None)); self.countdown(here.id, here.r.center(), self.set.videos.delay, move |a| a.record(o, here.id, None, String::new())); } Action::Pause => pf::beep(),
            Action::Repeat => match self.set.last_region { Some((d, x, y, w, h)) if pf::screens().iter().any(|s| s.id == d) => self.shoot_region(d, rect(x, y, w, h), false), _ => self.begin(false, Mode::Region, false, false) },
        }
    }
    /// Fehlt das Aufnahmerecht, führt das Hauptfenster durch die Freigabe.
    fn ready(&mut self) -> bool { if !self.allowed { self.allowed = capture::allowed(); } if !self.allowed { self.ask_right(); self.open_main(Some(0)); } self.allowed }
    pub fn ask_right(&mut self) { if pf::dry() { return; } pf::ask_right(!std::mem::replace(&mut self.asked, true)); }
    pub fn screen_here(&self) -> pf::Scr { let m = pf::mouse(); let s = pf::screens(); s.iter().find(|s| s.r.has(m)).or(s.first()).cloned().unwrap_or(pf::Scr { id: 0, r: Rect::default(), vis: Rect::default(), scale: 2.0, hz: 60.0, name: String::new() }) }
    // ---- Auswahl ------------------------------------------------------------------------------------------------------------
    pub fn begin(&mut self, video: bool, mode: Mode, bar: bool, clip: bool) {
        if self.pick.is_some() { return; }
        // Wählt der Desktop das Fenster selbst aus, entfällt Knips' eigene Auswahl.
        if mode == Mode::Window && !bar && pf::own_picker() { self.pick = Some(Pick { video, mode, bar, clip, sel: None, drag: None, wins: capture::windows(), hover: None, front: pf::front_app(), born: now(), wait: false, options: false, shots: vec![] }); return self.commit(mode, Some(0), None, false); }
        let ids: Vec<u32> = pf::screens().iter().map(|s| s.id).collect(); let front = pf::front_app();
        // Das Fadenkreuz steht sofort; das eingefrorene Bild rutscht darunter, sobald macOS es liefert. Knips' eigene Fenster sind darin ausgeblendet.
        let freeze = !video && !bar && self.set.shots.freeze; let t = now(); if freeze && !pf::ERST_BILD { let cur = self.set.shots.cursor; capture::displays(ids.clone(), cur, win::keep_ids(), move |r| pf::post(move |a| a.frozen(t, r))); }
        // Ohne durchsichtige Auswahl kommt zuerst das Bild, dann das Fenster darüber.
        if pf::ERST_BILD { let cur = self.set.shots.cursor && !video; self.opening = t; capture::displays(ids, cur, win::keep_ids(), move |r| pf::post(move |a| { if a.opening != t { return; } a.opening = 0.0; match r { Ok(v) => { a.open_pick(video, mode, bar, clip, front, t, false); if let Some(p) = &mut a.pick { p.shots = v.clone(); } for s in &v { if let Some(w) = win::find(Kind::Overlay(s.display)) { w.backdrop(Some(&s.img)); } } } Err(e) => a.fail(format!("Der Bildschirm ließ sich nicht aufnehmen: {e}")) } })); return; }
        self.open_pick(video, mode, bar, clip, front, t, freeze); if self.stats { eprintln!("Auswahl offen nach {:.0} ms", (now() - t) * 1e3); }
    }
    fn frozen(&mut self, t: f64, r: Result<Vec<Shot>, String>) {
        let stats = self.stats; let Some(p) = self.pick.as_mut().filter(|p| p.born == t) else { return }; p.wait = false; let v = match r { Ok(v) => v, Err(e) => { self.end_pick(); return self.fail(format!("Der Bildschirm ließ sich nicht aufnehmen: {e}")); } }; if stats { eprintln!("Eingefroren nach {:.0} ms", (now() - t) * 1e3); }
        for s in &v { if let Some(w) = win::find(Kind::Overlay(s.display)) { w.backdrop(Some(&s.img)); } } p.shots = v; if let Some(w) = win::find(Kind::Overlay(self.screen_here().id)) { w.show(true); } win::request_all();
    }
    fn open_pick(&mut self, video: bool, mode: Mode, bar: bool, clip: bool, front: String, born: f64, wait: bool) {
        let sel = if bar { self.set.last_region.map(|(d, x, y, w, h)| (d, rect(x, y, w, h))).filter(|s| pf::screens().iter().any(|c| c.id == s.0)) } else { None };
        self.pick = Some(Pick { video, mode, bar, clip, sel, drag: None, wins: capture::windows(), hover: None, front, born, wait, options: false, shots: vec![] });
        let here = self.screen_here().id; for s in pf::screens() { let w = win::open(self, Kind::Overlay(s.id), s.r); w.show(s.id == here && !wait); }
    }
    pub fn end_pick(&mut self) { self.pick = None; for w in win::all() { if matches!(w.kind, Kind::Overlay(_)) { win::close_id(w.id); } } }
    /// Auswahl bestätigen: Foto machen oder Aufnahme starten.
    pub fn commit(&mut self, mode: Mode, target: Option<u32>, region: Option<(u32, Rect)>, no_shadow: bool) {
        let Some(mut p) = self.pick.take() else { return }; self.end_pick(); if p.bar { self.set.bar_video = p.video; self.set.bar_target = match mode { Mode::Screen => 0, Mode::Window => 1, Mode::Region => 2 }; }
        if let Some((d, r)) = region { self.set.last_region = Some((d, r.x, r.y, r.w, r.h)); } let app = |i: Option<u32>| i.and_then(|i| p.wins.iter().find(|w| w.id == i)).map_or(p.front.clone(), |w| w.app.clone()); let delay = if p.bar { if p.video { self.set.videos.delay } else { self.set.shots.delay } } else if p.video { self.set.videos.delay } else { 0 }; if delay > 0 { p.shots.clear(); }
        if p.video {
            let (t, d, at, r, name) = match mode { Mode::Screen => { let d = target.unwrap_or_else(|| self.screen_here().id); (Target::Display(d, None), d, None, None, app(None)) } Mode::Window => { let Some(w) = target.and_then(|i| p.wins.iter().find(|w| w.id == i)) else { return }; let d = pf::screens().iter().find(|s| s.r.has(w.r.center())).map_or(self.screen_here().id, |s| s.id); (Target::Window(w.id), d, Some(w.r.center()), None, w.app.clone()) } Mode::Region => { let Some((d, r)) = region else { return }; (Target::Display(d, Some(r)), d, None, Some(r), app(None)) } };
            let o = self.rec_opt(t); let sr = pf::screens().iter().find(|s| s.id == d).map_or(Rect::default(), |s| s.r); let at = at.unwrap_or(r.map_or(sr.center(), |r| p2(sr.x + r.cx(), sr.y + r.cy()))); return self.countdown(d, at, delay, move |a| a.record(o, d, r, name));
        }
        match mode {
            Mode::Region => { let Some((d, r)) = region else { return }; if let Some(s) = p.shots.iter().find(|s| s.display == d) { if let Some(i) = cut(s, r) { self.take(i, app(None), p.clip); } } else { let at = pf::screens().iter().find(|s| s.id == d).map_or(p2(0.0, 0.0), |s| p2(s.r.x + r.cx(), s.r.y + r.cy())); let clip = p.clip; self.countdown(d, at, delay, move |a| a.shoot_region(d, r, clip)); } }
            Mode::Window => { let Some(i) = target else { return }; let name = app(Some(i)); let (cur, sh, clip) = (self.set.shots.cursor, self.set.shots.shadow != no_shadow, p.clip); let at = p.wins.iter().find(|w| w.id == i).map_or(p2(0.0, 0.0), |w| w.r.center()); self.countdown(self.screen_here().id, at, delay, move |_| capture::window(i, cur, sh, move |r| pf::post(move |a| match r { Ok(i) => a.take(i, name, clip), Err(e) => a.fail(format!("Das Fenster ließ sich nicht aufnehmen: {e}")) }))); }
            Mode::Screen => { let d = target.unwrap_or_else(|| self.screen_here().id); let clip = p.clip; if let Some(s) = p.shots.iter().find(|s| s.display == d) { let i = s.img.dup(); self.take(i, app(None), clip); } else { let r = pf::screens().iter().find(|s| s.id == d).map_or(Rect::default(), |s| s.r); self.countdown(d, r.center(), delay, move |a| a.shoot(vec![d], None, clip)); } }
        }
    }
    fn shoot_screens(&mut self, clip: bool) { let ids = pf::screens().iter().map(|s| s.id).collect(); self.shoot(ids, None, clip); }
    fn shoot_region(&mut self, d: u32, r: Rect, clip: bool) { self.shoot(vec![d], Some(r), clip); }
    fn shoot(&mut self, ids: Vec<u32>, r: Option<Rect>, clip: bool) { let app = pf::front_app(); capture::displays(ids, self.set.shots.cursor, win::keep_ids(), move |x| pf::post(move |a| match x { Ok(v) => for s in v { let i = r.map_or_else(|| Some(s.img.dup()), |r| cut(&s, r)); if let Some(i) = i { a.take(i, app.clone(), clip); } }, Err(e) => a.fail(format!("Der Bildschirm ließ sich nicht aufnehmen: {e}")) })); }
    /// Zeigt den Countdown und führt danach aus. Ohne Wartezeit sofort.
    pub fn countdown(&mut self, screen: u32, at: P2, secs: u32, act: impl FnOnce(&mut App) + 'static) {
        if secs == 0 { return act(self); } let Some(s) = pf::screens().into_iter().find(|s| s.id == screen) else { return act(self) }; if !pf::dry() { pf::keys::esc(true); } self.count = Some(Count { until: now() + f64::from(secs), total: f64::from(secs), act: Some(Box::new(act)), shown: 0 });
        win::close(Kind::Frame); let c = p2(at.x.clamp(s.r.x + 130.0, s.r.r() - 130.0), at.y.clamp(s.r.y + 130.0, s.r.b() - 130.0)); let w = win::open(self, Kind::Frame, rect(c.x - 130.0, c.y - 130.0, 260.0, 260.0)); w.show(false); self.open_hud(&s, None);
    }
    pub fn count_step(&mut self) { let Some(c) = &mut self.count else { return }; let left = c.until - now(); let n = left.ceil().max(0.0) as u32; if n != c.shown && n > 0 { c.shown = n; sound(&self.set, Klang::Tick); } if left <= 0.0 { self.count_go(); } }
    pub fn count_go(&mut self) { if let Some(mut c) = self.count.take() { pf::keys::esc(false); win::close(Kind::Frame); win::close(Kind::Hud); if let Some(f) = c.act.take() { pf::later(f); } } }
    pub fn count_stop(&mut self) { pf::keys::esc(false); self.count = None; win::close(Kind::Frame); win::close(Kind::Hud); }
    fn open_hud(&mut self, s: &pf::Scr, keep_off: Option<Rect>) { win::close(Kind::Hud); let (w, h) = (460.0, 110.0); let x = s.vis.cx() - w * 0.5; let Some(r) = [s.vis.b() - h - 6.0, s.vis.y + 6.0].into_iter().map(|y| rect(x, y, w, h)).find(|r| !keep_off.is_some_and(|k| k.hits(*r))) else { return }; let v = win::open(self, Kind::Hud, r); v.show(false); }
    // ---- Foto ablegen ------------------------------------------------------------------------------------------------------------
    /// Nimmt ein fertiges Bild an: Rohfassung sichern, Zwischenablage, Karte, dann Kompression.
    pub fn take(&mut self, img: CgImg, app: String, clip: bool) {
        sound(&self.set, Klang::Foto); let id = self.new_id(); let (w, h) = img.size(); let raw = self.store.cache.join(format!("{id}.png")); let base = self.set.target(false, &app, chrono::Local::now()); let after = self.set.after_shot.clone();
        std::thread::spawn(move || {
            let r = pf::pool(|| { let p = img.pix().ok_or("Bild nicht lesbar")?; let b = encode::png(&p, 0)?; std::fs::write(&raw, &b).map_err(|e| format!("Zwischenspeicher: {e}"))?; Ok::<_, String>((p, b)) });
            pf::post(move |a| match r {
                Err(e) => a.fail(format!("Das Foto ließ sich nicht sichern: {e}")),
                Ok((p, b)) => {
                    a.log_dirty = true; a.log.insert(0, Entry { id, video: false, at: chrono::Utc::now().timestamp(), w: w as u32, h: h as u32, secs: 0.0, app, path: None, raw: Some(raw.clone()), base: base.clone(), before: b.len() as u64, after: 0, state: State::Work, note: String::new(), temp: clip, mix: false });
                    if clip || after.clip == ClipMode::Image { pf::clip_png(&b); } if !clip { a.queue_img(id, Some(p), raw, base, None); } if after.thumb || clip { a.add_card(id); } if after.edit && !clip { a.open_editor(id); }
                }
            });
        });
    }
    fn queue_img(&mut self, id: u64, pix: Option<Pix>, raw: PathBuf, base: PathBuf, replace: Option<PathBuf>) { self.prog.lock().unwrap().insert(id, Prog { frac: 0.0, started: false }); let _ = self.img_tx.send(ImgJob { id, pix, raw, base, shots: self.set.shots.clone(), replace }); }
    fn img_done(&mut self, id: u64, r: Result<(PathBuf, u64, &'static str), String>, raw: PathBuf, replace: Option<PathBuf>) {
        self.prog.lock().unwrap().remove(&id); let after = self.set.after_shot.clone(); let Some(e) = self.entry_mut(id) else { if let Ok((p, ..)) = r { let _ = std::fs::remove_file(p); } let _ = std::fs::remove_file(raw); return };
        match r { Ok((p, n, note)) => { if let Some(o) = replace.filter(|o| *o != p) { let _ = pf::trash(&o); } e.path = Some(p.clone()); e.after = n; e.state = State::Done; e.note = note.into(); self.img.invalidate(&p); if after.clip == ClipMode::File { pf::clip_files(&[&p]); } if after.reveal { pf::reveal(&[&p]); } }
            Err(m) => { e.state = State::Failed; e.note = m.clone(); let raw = raw.clone(); self.fail(format!("Kompression fehlgeschlagen: {m}. Das Original liegt unter {}", raw.display())); } }
        self.save();
    }
    /// Bearbeitetes Foto neu ablegen: als Kopie oder anstelle der bisherigen Datei (die alte wandert in den Papierkorb).
    pub fn put_edited(&mut self, id: u64, p: Pix, copy: bool) {
        let Some(old) = self.entry(id).cloned() else { return }; let nid = if copy { self.new_id() } else { id }; let u = self.uid(); let raw = self.store.cache.join(format!("{nid}-{u}.png")); let (w, h) = (p.w as u32, p.h as u32); let base = old.path.as_ref().map_or(old.base.clone(), |p| p.with_file_name(p.file_stem().unwrap_or_default()));
        if !copy { if let Some(c) = self.prog.lock().unwrap().get(&id) { if c.started { eprintln!("Kompression der alten Fassung läuft noch; die neue folgt danach"); } } }
        std::thread::spawn(move || { let r = encode::png(&p, 0).and_then(|b| std::fs::write(&raw, &b).map(|()| b.len()).map_err(|e| e.to_string())); pf::post(move |a| match r { Err(e) => a.fail(format!("Sichern fehlgeschlagen: {e}")), Ok(n) => {
            let rep = if copy { a.log_dirty = true; a.log.insert(0, Entry { id: nid, at: chrono::Utc::now().timestamp(), path: None, raw: Some(raw.clone()), base: base.clone(), before: n as u64, after: 0, state: State::Work, note: String::new(), temp: false, w, h, ..old }); None } else { let Some(e) = a.entry_mut(nid) else { return }; e.w = w; e.h = h; let o = e.path.take(); let old_raw = e.raw.replace(raw.clone()); e.state = State::Work; e.before = n as u64; e.temp = false; if let Some(r) = old_raw { let _ = std::fs::remove_file(r); } o };
            a.queue_img(nid, Some(p), raw, base, rep); a.snack(ic::CHECK_CIRCLE, if copy { "Als neue Aufnahme gesichert" } else { "Gesichert" }); } }); });
    }
    /// Gekürztes Video einsetzen: als Kopie oder anstelle der bisherigen Datei (die alte wandert in den Papierkorb).
    pub fn put_trimmed(&mut self, id: u64, f: PathBuf, secs: f64, copy: bool, again: bool) {
        if !copy && self.ctls.contains_key(&id) { return pf::later(move |a| a.put_trimmed(id, f, secs, copy, again)); } let Some(old) = self.entry(id).cloned() else { return }; let Some(p) = old.path.clone() else { return }; let part = old.after.max(1) as f64 / old.before.max(1) as f64; let n = f.metadata().map_or(0, |m| m.len()); let to = if copy { free_path(&p.with_extension(""), "mp4", |_| false) } else { if let Err(e) = pf::trash(&p) { return self.fail(format!("Die alte Fassung ließ sich nicht weglegen: {e}")); } p };
        if let Err(e) = std::fs::rename(&f, &to).or_else(|_| std::fs::copy(&f, &to).map(|_| { let _ = std::fs::remove_file(&f); })) { return self.fail(format!("Sichern fehlgeschlagen: {e}")); } self.img.invalidate(&to); let before = (n as f64 / part) as u64; self.log_dirty = true;
        let i = if copy { let i = self.new_id(); self.log.insert(0, Entry { id: i, at: chrono::Utc::now().timestamp(), path: Some(to), secs, before, after: n, state: State::Done, ..old.clone() }); i } else { if let Some(e) = self.entry_mut(id) { e.secs = secs; e.before = before; e.after = n; e.state = State::Done; } self.edit = None; self.close_window(Kind::Editor); id }; if again { self.queue_vid(i, old.mix); } self.snack(ic::CHECK_CIRCLE, if copy { "Als neue Aufnahme gesichert" } else { "Gekürzt" }); self.save();
    }
    // ---- Vorschaukarten ----------------------------------------------------------------------------------------------------------------
    pub fn add_card(&mut self, id: u64) { let secs = if self.set.thumb.secs == 0 { f64::INFINITY } else { f64::from(self.set.thumb.secs) }; self.cards.retain(|c| c.id != id); self.cards.insert(0, Card { id, left: secs, gone: None, swipe: 0.0, throw: 0.0, drag: 0 }); if self.cards.len() > 5 { let t = now(); if let Some(c) = self.cards[5..].iter_mut().find(|c| c.gone.is_none()) { c.gone = Some(t); } } self.place_cards(); }
    pub fn place_cards(&mut self) {
        if self.cards.is_empty() { win::close(Kind::Thumb); return; } let s = self.screen_here(); let w = self.set.thumb.size as f32 + 56.0; let v = s.vis; let c = self.set.thumb.corner; let x = if matches!(c, Corner::BottomRight | Corner::TopRight) { v.r() - w } else { v.x }; let r = rect(x, v.y, w, v.h);
        match win::find(Kind::Thumb) { Some(t) => { if self.cards.len() == 1 { t.set_rect(r); } t.request(); } None => { let t = win::open(self, Kind::Thumb, r); t.show(false); } }
    }
    /// Aufräumen, sobald eine Karte weg ist: reine Zwischenablage-Fotos hinterlassen nichts.
    pub fn card_gone(&mut self, id: u64) { self.cards.retain(|c| c.id != id); if self.entry(id).is_some_and(|e| e.temp) { self.forget(id); } self.drop_raw(); if self.cards.is_empty() { pf::later(App::place_cards); } }
    pub fn keep_temp(&mut self, id: u64) { let Some(e) = self.entry_mut(id) else { return }; if !e.temp { return; } e.temp = false; let (raw, base) = (e.raw.clone(), e.base.clone()); if let Some(raw) = raw { self.queue_img(id, None, raw, base, None); } }
    fn forget(&mut self, id: u64) { if let Some(i) = self.log.iter().position(|e| e.id == id) { let e = self.log.remove(i); if let Some(r) = e.raw { let _ = std::fs::remove_file(r); } self.log_dirty = true; } }
    /// Rohfassungen fertiger Aufnahmen löschen, die keine Karte und kein Editor mehr braucht.
    fn drop_raw(&mut self) { let busy: Vec<u64> = self.cards.iter().map(|c| c.id).chain(self.edit.as_ref().map(|e| e.id)).collect(); for e in &mut self.log { if e.state == State::Done && !busy.contains(&e.id) { if let Some(r) = e.raw.take() { let _ = std::fs::remove_file(r); self.log_dirty = true; } } } }
    // ---- Aktionen auf Aufnahmen -------------------------------------------------------------------------------------------------------------
    pub fn delete(&mut self, id: u64) { self.delete_many(&[id]); }
    /// Legt Aufnahmen in den Papierkorb; „Widerrufen“ holt alle zusammen zurück.
    pub fn delete_many(&mut self, ids: &[u64]) {
        let mut back: Vec<(Entry, PathBuf, PathBuf)> = vec![]; let (mut n, mut bad) = (0, None);
        for id in ids.iter().copied() {
            let Some(e) = self.entry(id).cloned() else { continue }; let gone = match e.path.as_ref().filter(|p| p.exists()).map(|p| pf::trash(p)) { Some(Err(m)) => { bad = Some(m); continue; } r => r.and_then(Result::ok) };
            if let Some(c) = self.ctls.remove(&id) { c.cancel(); } let t = now(); if let Some(c) = self.cards.iter_mut().find(|c| c.id == id) { c.gone = Some(t); } if self.edit.as_ref().is_some_and(|e| e.id == id) { self.close_window(Kind::Editor); } self.forget(id); n += 1; if let (Some(from), Some(to)) = (gone, e.path.clone()) { back.push((e, from, to)); }
        }
        if n > 0 { sound(&self.set, Klang::Papierkorb); self.save(); let t = if n == 1 { "In den Papierkorb gelegt".to_string() } else { format!("{n} Aufnahmen in den Papierkorb gelegt") }; let act = (!back.is_empty()).then(|| ("Widerrufen".to_string(), Box::new(move |a: &mut App| a.bring_back(back)) as Act)); self.snack_act(ic::DELETE, t, false, act); }
        if let Some(m) = bad { self.fail(format!("Löschen fehlgeschlagen: {m}")); }
    }
    fn bring_back(&mut self, l: Vec<(Entry, PathBuf, PathBuf)>) {
        for (e, from, to) in l { if to.exists() { self.fail(format!("Zurückholen fehlgeschlagen: „{}“ gibt es dort inzwischen wieder", to.file_name().unwrap_or_default().to_string_lossy())); continue; } if let Err(m) = pf::restore(&from, &to) { self.fail(format!("Zurückholen fehlgeschlagen: {m}")); continue; }
            let (id, mix, again) = (e.id, e.mix, e.video && e.state == State::Work); self.log.push(Entry { raw: None, state: State::Done, ..e }); self.log.sort_by_key(|e| std::cmp::Reverse(e.at)); self.log_dirty = true; if again { self.queue_vid(id, mix); } }
    }
    /// Eine Aufnahme landet als Bild in der Zwischenablage, mehrere als Dateien.
    pub fn copy_many(&mut self, ids: &[u64]) { if let [i] = ids { return self.copy(*i); } let f: Vec<PathBuf> = ids.iter().filter_map(|i| self.entry(*i)?.file().map(Path::to_path_buf)).filter(|f| f.exists()).collect(); if f.is_empty() { return; } pf::clip_files(&f); self.snack(ic::CONTENT_COPY, format!("{} Dateien kopiert", f.len())); }
    pub fn copy(&mut self, id: u64) {
        let Some(e) = self.entry(id) else { return }; let Some(f) = e.file().map(Path::to_path_buf) else { return }; let video = e.video; if video { pf::clip_files(&[&f]); self.snack(ic::CONTENT_COPY, "Video kopiert"); return; }
        if f.extension().is_some_and(|x| x == "png") { if let Ok(b) = std::fs::read(&f) { pf::clip_png(&b); self.snack(ic::CONTENT_COPY, "Bild kopiert"); } return; }
        std::thread::spawn(move || { let r = encode::read(&f).ok_or("Datei nicht lesbar".to_string()).and_then(|p| encode::png(&p, 0)); pf::post(move |a| match r { Ok(b) => { pf::clip_png(&b); a.snack(ic::CONTENT_COPY, "Bild kopiert"); } Err(e) => a.fail(format!("Kopieren fehlgeschlagen: {e}")) }); });
    }
    pub fn save_copy(&mut self, id: u64) { let Some(f) = self.entry(id).and_then(|e| e.file()).map(Path::to_path_buf) else { return }; let n = self.entry(id).map_or(String::new(), Entry::name); let ext = f.extension().map_or("png".into(), |e| e.to_string_lossy().into_owned()); let n = if Path::new(&n).extension().is_some_and(|e| e.to_string_lossy() == ext) { n } else { format!("{n}.{ext}") }; pf::save_as(&n, move |a, to| match std::fs::copy(&f, &to) { Ok(_) => a.snack(ic::SAVE_AS, "Kopie gesichert"), Err(e) => a.fail(format!("Kopie fehlgeschlagen: {e}")) }); }
    pub fn click_entry(&mut self, id: u64, act: ClickAct) { let Some(e) = self.entry(id) else { return }; let f = e.file().map(Path::to_path_buf); match act { ClickAct::Edit => self.open_editor(id), ClickAct::Open => if let Some(f) = f { pf::open_path(&f); }, ClickAct::Reveal => if let Some(f) = f { pf::reveal(&[&f]); } } }
    pub fn open_editor(&mut self, id: u64) { self.open_view(id, false, true); }
    /// Öffnet eine Aufnahme groß. `peek`: aus der Hauptansicht, dann schließt die Leertaste wieder. `play`: Videos laufen sofort los.
    pub fn open_view(&mut self, id: u64, peek: bool, play: bool) {
        if self.entry(id).is_none() { return; } if self.edit.as_ref().is_some_and(|e| e.id != id && e.unsaved()) { self.keep_edit(); return; } self.keep_temp(id);
        if self.edit.as_ref().is_none_or(|e| e.id != id) { match views::editor::Editor::new(self, id) { Ok(e) => self.edit = Some(Box::new(e)), Err(e) => return self.fail(e) } } if let Some(e) = &mut self.edit { e.peek = peek; if play { e.start(); } }
        let w = win::find(Kind::Editor).unwrap_or_else(|| win::open(self, Kind::Editor, rect(240.0, 120.0, 1180.0, 800.0))); w.show(true);
    }
    /// Leertaste in der Hauptansicht: Vorschau auf, noch einmal: wieder zu.
    pub fn peek(&mut self, id: u64) { if self.edit.as_ref().is_some_and(|e| e.id == id && e.peek) && win::find(Kind::Editor).is_some() { self.end_peek(); } else { self.open_view(id, true, true); } }
    /// Schließt die Vorschau und gibt der Hauptansicht die Tastatur zurück. Ungesicherte Änderungen gehen dabei nie verloren.
    pub fn end_peek(&mut self) { if self.edit.as_ref().is_some_and(|e| e.unsaved()) { self.keep_edit(); return; } self.close_window(Kind::Editor); if let Some(w) = win::find(Kind::Main).filter(|w| w.visible()) { w.show(true); } }
    fn keep_edit(&mut self) { if let Some(w) = win::find(Kind::Editor) { w.show(true); } self.snack(ic::SAVE, pf::t("Hier ist noch etwas ungesichert: ⌘S sichert, ⌘W verwirft.")); }
    /// Datei zum Ziehen bereitstellen. Fotos auf Wunsch als PNG, das jedes Programm versteht. Die PNG liegt dauerhaft
    /// im Zielordner, weil Schnittprogramme nur auf Dateien verweisen; wird sie nirgends abgelegt, verschwindet sie wieder.
    pub fn drag_file(&mut self, id: u64) -> Option<PathBuf> { self.drag_files(&[id]).pop().map(|x| x.1) }
    pub fn drag_files(&mut self, ids: &[u64]) -> Vec<(u64, PathBuf)> {
        self.drag_ids = ids.to_vec(); self.drag_tmp.clear(); let d = self.set.folder(false).join("PNG zum Weitergeben"); let is_png = |p: &Path| p.extension().is_some_and(|x| x == "png"); let (mut out, mut todo, mut lost) = (vec![], vec![], 0);
        for id in ids.iter().copied() {
            let Some(e) = self.entry(id).cloned() else { continue }; let Some(f) = e.file().map(Path::to_path_buf).filter(|f| f.exists()) else { lost += 1; continue }; if e.video || self.set.thumb.drag_as == DragAs::Saved && e.path.is_some() || e.path.as_ref().is_some_and(|p| is_png(p)) { out.push((id, f)); continue; }
            let stem = e.path.as_ref().map_or_else(|| e.name(), |p| p.file_stem().unwrap_or_default().to_string_lossy().into_owned()); let to = d.join(format!("{stem}.png")); if to.exists() { out.push((id, to)); } else { todo.push((id, e.raw.filter(|r| r.exists()), f, to)); }
        }
        if !todo.is_empty() { if let Err(m) = std::fs::create_dir_all(&d) { self.fail(format!("Ordner nicht anlegbar: {m}")); return vec![]; }
            // Mehrere Fotos wandeln alle Kerne gemeinsam um
            let n = std::thread::available_parallelism().map_or(4, usize::from).min(todo.len()); let next = std::sync::atomic::AtomicUsize::new(0); let done = Mutex::new(vec![]); std::thread::scope(|s| for _ in 0..n { s.spawn(|| pf::pool(|| while let Some((id, raw, f, to)) = todo.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) { let ok = match raw { Some(r) => std::fs::copy(r, to).is_ok(), None => encode::read(f).and_then(|p| encode::png(&p, 0).ok()).is_some_and(|b| std::fs::write(to, b).is_ok()) }; done.lock().unwrap().push((*id, to.clone(), ok)); })); });
            let mut bad = 0; for (id, to, ok) in done.into_inner().unwrap() { if ok { self.drag_tmp.push(to.clone()); out.push((id, to)); } else { let _ = std::fs::remove_file(&to); bad += 1; } } if bad > 0 { self.fail("Die PNG-Fassung ließ sich nicht schreiben"); } }
        if lost > 0 { self.fail(if lost == 1 { "Die Datei gibt es nicht mehr".to_string() } else { format!("{lost} Dateien gibt es nicht mehr") }); } out.sort_by_key(|x| ids.iter().position(|i| *i == x.0)); out
    }
    /// Wurde ein Video abgelegt, solange nur die große Fassung da war, bleibt es dabei: Womöglich verweist jetzt ein anderes Programm darauf.
    pub fn drag_done(&mut self, dropped: bool) {
        for i in std::mem::take(&mut self.drag_ids) { if dropped && !self.set.videos.swap_dragged && self.ctls.contains_key(&i) { self.kept.push(i); if let Some(c) = self.ctls.get(&i) { c.cancel(); } } }
        for p in std::mem::take(&mut self.drag_tmp) { if !dropped { let _ = std::fs::remove_file(&p); if let Some(d) = p.parent() { let _ = std::fs::remove_dir(d); } } }
    }
    // ---- Videoaufnahme -------------------------------------------------------------------------------------------------------------------------
    pub fn rec_opt(&mut self, target: Target) -> record::Opt { let v = &self.set.videos; record::Opt { target, fps: v.fps, half: v.scale == VidScale::Half, cursor: v.cursor, clicks: v.clicks, audio: v.system_audio, mic: v.mic.clone(), keep: win::keep_ids(), out: PathBuf::new() } }
    pub fn record(&mut self, mut o: record::Opt, screen: u32, region: Option<Rect>, app: String) {
        if self.rec.is_some() { return; } if o.mic.is_some() && record::mic_state() != 3 { if record::mic_state() == 0 { record::ask_mic(move |ok| { let (o, app) = (o.clone(), app.clone()); pf::post(move |a| { let mut o = o; if !ok { o.mic = None; } a.record(o, screen, region, app); }); }); return; } o.mic = None; self.snack(ic::MIC_OFF, "Kein Zugriff auf das Mikrofon. Die Aufnahme läuft ohne."); }
        let id = self.new_id(); o.out = self.store.cache.join(format!("{id}.mp4")); for c in self.ctls.values() { c.hold(true); } self.rec = Some(Session { rec: None, id, app, region, opt: o.clone(), born: now(), stopping: false, ending: false, level: 0.0 }); let Some(s) = pf::screens().into_iter().find(|s| s.id == screen) else { return };
        if let Some(r) = region { let f = win::open(self, Kind::Frame, rect(s.r.x + r.x, s.r.y + r.y, r.w, r.h).inset(-10.0)); f.show(false); }
        // Wo Knips' Leisten mit aufs Bild kämen, weicht die Anzeige aus oder entfällt; Symbol und Kürzel stoppen die Aufnahme genauso.
        let area = if pf::OWN_HIDDEN || matches!(o.target, Target::Window(_)) { None } else { Some(region.map_or(s.r, |r| r.off(s.r.x, s.r.y))) }; self.open_hud(&s, area);
        let t0 = now(); record::start(o, pf::wake, move |r| pf::post(move |a| match r { Ok(rec) => { if a.stats { eprintln!("Aufnahme läuft nach {:.0} ms", (now() - t0) * 1e3); } sound(&a.set, Klang::Start); match &mut a.rec { Some(s) if s.id == id && !s.stopping => s.rec = Some(rec), _ => { let f = rec.out.clone(); rec.stop(move |_| { let _ = std::fs::remove_file(f); }); if a.rec.as_ref().is_some_and(|s| s.id == id) { a.rec_over(); } } } } Err(e) => { if a.rec.as_ref().is_none_or(|s| s.id != id) { return; } a.rec_over(); a.fail(format!("Die Aufnahme ließ sich nicht starten: {e}")); } }));
    }
    fn rec_over(&mut self) { self.rec = None; win::close(Kind::Frame); win::close(Kind::Hud); win::status("", 0); for c in self.ctls.values() { c.hold(false); } }
    pub fn pause_rec(&mut self) { if let Some(r) = self.rec.as_ref().and_then(|s| s.rec.as_ref()) { r.toggle_pause(); } }
    /// Beendet die Aufnahme; `discard` verwirft sie.
    pub fn stop_rec(&mut self, discard: bool) {
        let Some(s) = &mut self.rec else { return }; if s.stopping { return; } s.stopping = true; let Some(rec) = s.rec.take() else { return }; s.ending = true; let (id, app, size, mic) = (s.id, s.app.clone(), rec.size, s.opt.mic.is_some() && s.opt.audio); let f = rec.out.clone(); win::close(Kind::Frame);
        rec.stop(move |r| pf::post(move |a| { a.rec_over(); sound(&a.set, Klang::Ende); if discard { let _ = std::fs::remove_file(&f); a.snack(ic::DELETE, "Aufnahme verworfen"); return; } match r { Ok(secs) => a.take_video(id, f, secs, size, app, mic), Err(e) => a.fail(format!("Aufnahme: {e}{}", if f.exists() { format!(" Der Rest liegt unter {}", f.display()) } else { String::new() })) } }));
    }
    /// Legt die Hardware-Fassung sofort im Zielordner ab; die kleine Fassung ersetzt sie später unter gleichem Namen.
    fn take_video(&mut self, id: u64, f: PathBuf, secs: f64, size: (usize, usize), app: String, two: bool) {
        let base = self.set.target(true, &app, chrono::Local::now()); if let Some(d) = base.parent() { let _ = std::fs::create_dir_all(d); } let to = free_path(&base, "mp4", |_| false); let path = match std::fs::rename(&f, &to).or_else(|_| std::fs::copy(&f, &to).map(|_| { let _ = std::fs::remove_file(&f); })) { Ok(()) => to, Err(e) => { self.fail(format!("Der Zielordner nimmt nichts an ({e}). Das Video liegt unter {}", f.display())); f } };
        let n = path.metadata().map_or(0, |m| m.len()); let after = self.set.after_video.clone(); let mix = two && !self.set.videos.split_mic; self.log_dirty = true;
        self.log.insert(0, Entry { id, video: true, at: chrono::Utc::now().timestamp(), w: size.0 as u32, h: size.1 as u32, secs, app, path: Some(path.clone()), raw: None, base, before: n, after: n, state: State::Done, note: String::new(), temp: false, mix });
        if after.clip != ClipMode::Off { pf::clip_files(&[&path]); } if after.reveal { pf::reveal(&[&path]); } if after.thumb { self.add_card(id); } if after.edit { self.open_view(id, false, false); } if self.set.videos.codec != Codec::Raw || mix { self.queue_vid(id, mix); } self.save();
    }
    pub fn queue_vid(&mut self, id: u64, mix: bool) { let set = self.set.videos.clone(); let tmp = self.store.cache.join(format!("{id}-klein.mp4")); let ctl = Arc::new(Ctl::default()); if self.rec.is_some() { ctl.hold(true); } let Some(e) = self.entry_mut(id) else { return }; let Some(src) = e.path.clone() else { return }; e.state = State::Work; let secs = e.secs; if self.quitting { return; } let mark = pf::bookmark(&src); if let Some(m) = &mark { self.marks.insert(id, m.clone()); } self.ctls.insert(id, ctl.clone()); self.prog.lock().unwrap().insert(id, Prog::default()); let _ = self.vid_tx.send(VidJob { mark, id, src, tmp, set, secs, mix, ctl }); }
    fn vid_done(&mut self, id: u64, r: Result<(), String>, src: PathBuf, tmp: PathBuf, mix: bool) {
        self.prog.lock().unwrap().remove(&id); self.ctls.remove(&id); let mark = self.marks.remove(&id); if self.quitting && r.is_err() { return; } let src = if src.exists() { src } else { mark.as_deref().and_then(pf::resolve).filter(|p| !p.to_string_lossy().contains("/.Trash")).unwrap_or(src) };
        let Some(e) = self.entry_mut(id) else { let _ = std::fs::remove_file(tmp); return }; e.state = State::Done; if src.exists() { e.path = Some(src.clone()); }
        if let Some(n) = self.kept.iter().position(|k| *k == id) { self.kept.remove(n); let _ = std::fs::remove_file(&tmp); if let Some(e) = self.entry_mut(id) { e.note = "große Fassung behalten".into(); } self.snack_act(ic::COMPRESS, "Schon weitergegeben: Die große Fassung bleibt.", false, Some(("Trotzdem verkleinern".into(), Box::new(move |a: &mut App| a.queue_vid(id, mix))))); self.save(); return; }
        let Some(e) = self.entry_mut(id) else { return };
        match r {
            Err(m) if m == video::CANCEL => e.note = "nicht nachkomprimiert".into(), Err(m) => { e.note = m.clone(); self.fail(format!("Videokompression fehlgeschlagen: {m}. Die Aufnahme selbst ist unversehrt.")); }
            Ok(()) => { let (a, b) = (src.metadata().map_or(0, |m| m.len()), tmp.metadata().map_or(0, |m| m.len()));
                if a == 0 { e.note = "wurde verschoben, daher unverändert".into(); let _ = std::fs::remove_file(&tmp); }
                else if b >= a && !mix { e.note = "war schon klein genug".into(); let _ = std::fs::remove_file(&tmp); }
                else { match swap_in(&tmp, &src) { Ok(()) => { e.after = b; e.note = String::new(); self.img.invalidate(&src); } Err(m) => { e.note = m.clone(); self.fail(format!("Die kleine Fassung ließ sich nicht einsetzen: {m}")); } } } }
        }
        self.save();
    }
    // ---- Takt und Sicherung ---------------------------------------------------------------------------------------------------------------------------
    pub fn save(&mut self) { if self.set != self.saved { self.store.save("einstellungen.json", &self.set); self.saved = self.set.clone(); } if std::mem::take(&mut self.log_dirty) { let v: Vec<&Entry> = self.log.iter().filter(|e| !e.temp).collect(); self.store.save("verlauf.json", &v); } }
    pub fn tick(&mut self) {
        let t = now(); if self.keys_off && self.key_rec.is_none() { self.apply_keys(); } if t - self.sys.2 > 1.5 && !pf::dry() { let s = (pf::system_dark(), pf::system_accent()); if s != (self.sys.0, self.sys.1) { win::request_all(); } self.sys = (s.0, s.1, t); } if !self.allowed && capture::allowed() { self.allowed = true; win::request_all(); }
        if let Some(s) = &self.rec { let st = s.rec.as_ref().map(|r| (r.time(), r.paused(), r.dead())); if let Some((s, p, dead)) = st { win::status(&fmt_time(s), if p { 2 } else { 1 }); if let Some(e) = dead { eprintln!("Aufnahme endete: {e}"); self.stop_rec(false); } } }
        // Antwortet macOS nicht, wartet Knips nicht ewig.
        if let Some(s) = self.rec.as_ref().filter(|s| s.rec.is_none() && !s.ending && t - s.born > 8.0) { let quiet = s.stopping; self.rec_over(); if !quiet { self.fail(pf::t("macOS hat die Aufnahme nicht gestartet. Bitte versuch es noch einmal.")); } }
        if self.pick.as_ref().is_some_and(|p| p.wait && t - p.born > 1.5) { if let Some(p) = &mut self.pick { p.wait = false; } if let Some(w) = win::find(Kind::Overlay(self.screen_here().id)) { w.show(true); } }
        if self.snacks.iter().any(|s| t > s.until) || !self.prog.lock().unwrap().is_empty() { win::request_all(); } if self.edit.is_none() && self.cards.is_empty() { self.drop_raw(); } if self.set != self.saved || self.log_dirty { self.save(); }
        if self.quitting && self.prog.lock().unwrap().is_empty() && self.rec.is_none() { self.save(); pf::quit_now(); }
    }
    /// Unterbrochene Kompressionen vom letzten Mal fortsetzen und verwaiste Zwischenstufen retten.
    fn resume(&mut self) {
        let todo: Vec<Entry> = self.log.iter().filter(|e| e.state == State::Work).cloned().collect(); for e in todo { if e.video { if e.path.as_ref().is_some_and(|p| p.exists()) { self.queue_vid(e.id, e.mix); } } else if let Some(r) = e.raw.filter(|r| r.exists()) { self.queue_img(e.id, None, r, e.base, e.path); } }
        let known: Vec<PathBuf> = self.log.iter().filter_map(|e| e.raw.clone()).collect(); let Ok(rd) = std::fs::read_dir(&self.store.cache) else { return };
        for f in rd.flatten().map(|f| f.path()) { if known.contains(&f) { continue; } if f.extension().is_some_and(|e| e == "mkv") { std::thread::spawn(move || if let Some(o) = record::rescue(&f) { pf::post(move |a| a.rescued(&o)); }); continue; } let n = f.file_stem().unwrap_or_default().to_string_lossy().into_owned(); let is = |x: &str| f.extension().is_some_and(|e| e == x); if is("png") || n.ends_with("-klein") { let _ = std::fs::remove_file(&f); } else if is("mp4") && f.metadata().is_ok_and(|m| m.len() > 4096) { self.rescued(&f); } }
    }
    fn rescued(&mut self, f: &Path) { let to = free_path(&self.set.folder(true).join("Gerettete Aufnahme"), "mp4", |_| false); if let Some(d) = to.parent() { let _ = std::fs::create_dir_all(d); } if std::fs::rename(f, &to).or_else(|_| std::fs::copy(f, &to).map(|_| { let _ = std::fs::remove_file(f); })).is_ok() { self.snack(ic::RESTART_ALT, "Eine unterbrochene Aufnahme wurde gerettet und liegt im Videoordner"); } }
    /// true = sofort beenden. Sonst laufen noch Fotos oder eine Aufnahme zu Ende; Videos setzen beim nächsten Start fort.
    pub fn begin_quit(&mut self) -> bool { self.save(); for c in self.ctls.values() { c.cancel(); } let vids: Vec<u64> = self.ctls.keys().copied().collect(); { let mut p = self.prog.lock().unwrap(); for v in &vids { p.remove(v); } } if self.rec.is_some() { self.stop_rec(false); } let wait = self.rec.is_some() || !self.prog.lock().unwrap().is_empty(); self.quitting = wait; !wait }
    pub fn last_words(&mut self) { pf::keys::clear(); if !pf::dry() { pf::keys::lend(false, &[]); let _ = std::fs::remove_file(self.store.dir.join("geliehen.json")); } }
    // ---- Bild ---------------------------------------------------------------------------------------------------------------------------------------------
    fn look(&mut self, t: f64) {
        let g = &self.set.general; let dark = match g.theme { ThemeMode::System => self.sys.0, ThemeMode::Light => false, ThemeMode::Dark => true }; let forced = match g.theme { ThemeMode::System => None, ThemeMode::Light => Some(false), ThemeMode::Dark => Some(true) }; if self.forced != Some(forced) { self.forced = Some(forced); pf::set_appearance(forced); }
        let to = Theme::new(g.accent.seed().unwrap_or(self.sys.1), dark); if to != self.th_to { self.th_from = self.th; self.th_to = to; self.th_t = t; } let k = ((t - self.th_t) / 0.35).clamp(0.0, 1.0) as f32; self.th = if k >= 1.0 || !g.animations { self.th_to } else { self.th_from.mix(&self.th_to, smooth(k)) };
    }
    pub fn frame(&mut self, w: &W, ui: &mut Ui, t: f64) {
        if self.img.pump(&mut self.gpu) { win::request_all(); } self.look(t); ui.th = self.th; ui.reduce = !self.set.general.animations; ui.begin(t); if self.th != self.th_to { ui.wake_next(); }
        ui.blocked = false; if let Some(ok) = ui.drag_done { self.drag_done(ok); } views::draw(self, w, ui); ui.end();
    }
}
/// Schneidet einen Bereich in Punkten pixelgenau aus.
pub fn cut(s: &Shot, r: Rect) -> Option<CgImg> { let (w, h) = s.img.size(); let f = |v: f32| (v * s.scale).round().max(0.0) as usize; let (x, y) = (f(r.x).min(w - 1), f(r.y).min(h - 1)); let (x2, y2) = (f(r.r()).clamp(x + 1, w), f(r.b()).clamp(y + 1, h)); s.img.crop(x, y, x2 - x, y2 - y) }
/// Komprimiert und schreibt ein Foto. Der Name bleibt frei, bis die Datei fertig daliegt.
fn image_job(j: &ImgJob) -> Result<(PathBuf, u64, &'static str), String> {
    let own; let p = match &j.pix { Some(p) => p, None => { own = encode::read(&j.raw).ok_or("Rohfassung nicht lesbar")?; &own } }; let o = encode::best(p, j.shots.format, j.shots.quality, j.shots.effort)?; let d = j.base.parent().ok_or("Kein Zielordner")?; std::fs::create_dir_all(d).map_err(|e| format!("Zielordner: {e}"))?;
    let to = match &j.replace { Some(r) if r.extension().is_some_and(|e| e == o.ext) => { let _ = pf::trash(r); r.clone() } _ => free_path(&j.base, o.ext, |_| false) }; let t = to.with_extension(format!("{}.teil", o.ext)); std::fs::write(&t, &o.bytes).and_then(|()| std::fs::rename(&t, &to)).map_err(|e| { let _ = std::fs::remove_file(&t); format!("Schreiben: {e}") })?; Ok((to, o.bytes.len() as u64, o.note))
}
/// Ersetzt `dst` in einem Schritt durch `src` und behält die Zeitstempel. Über Laufwerksgrenzen hinweg wird zuerst daneben kopiert.
fn swap_in(src: &Path, dst: &Path) -> Result<(), String> {
    let t = dst.with_extension("mp4.teil"); if std::fs::rename(src, &t).is_err() { std::fs::copy(src, &t).map_err(|e| { let _ = std::fs::remove_file(&t); e.to_string() })?; let _ = std::fs::remove_file(src); }
    pf::alike(dst, &t);
    std::fs::rename(&t, dst).map_err(|e| e.to_string())
}
