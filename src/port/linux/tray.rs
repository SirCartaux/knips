//! Symbol im Infobereich nach dem StatusNotifier-Standard (KDE, Xfce, Cinnamon, GNOME mit Erweiterung).
use super::*;
use crate::{app::App, model::Action, platform::{post, tray_click, tray_icon}};
use ksni::{blocking::{Handle, TrayMethods}, menu::StandardItem, Icon, MenuItem, ToolTip};
use std::sync::{atomic::AtomicU64, Mutex};
struct Sym { text: String, mode: u8 }
static HANDLE: Mutex<Option<Handle<Sym>>> = Mutex::new(None); static AT: AtomicU64 = AtomicU64::new(0);
fn here(x: i32, y: i32) { let (x, y) = if (x, y) == (0, 0) { mouse().unwrap_or((0, 0)) } else { (x, y) }; AT.store(u64::from(x as u32) << 32 | u64::from(y as u32), Ordering::Relaxed); }
impl ksni::Tray for Sym {
    fn id(&self) -> String { "com.cartaux.knips".into() } fn title(&self) -> String { "Knips".into() } fn tool_tip(&self) -> ToolTip { ToolTip { title: self.text.clone(), ..Default::default() } }
    fn icon_pixmap(&self) -> Vec<Icon> { [22usize, 32, 48].into_iter().map(|n| Icon { width: n as i32, height: n as i32, data: tray_icon(n, self.mode).chunks_exact(4).flat_map(|p| [p[3], p[0], p[1], p[2]]).collect() }).collect() }
    fn activate(&mut self, x: i32, y: i32, _: Option<String>) { here(x, y); tray_click(false); } fn secondary_activate(&mut self, x: i32, y: i32, _: Option<String>) { here(x, y); tray_click(true); }
    /// Rechtsklick zeigt überall das Menü des Desktops; GNOME zeigt es auch beim Linksklick.
    fn menu(&self) -> Vec<MenuItem<Self>> {
        fn it(l: &str, f: impl Fn(&mut App) + Send + Sync + Clone + 'static) -> MenuItem<Sym> { StandardItem { label: l.into(), activate: Box::new(move |_: &mut Sym, _| { let f = f.clone(); post(move |a| f(a)); }), ..Default::default() }.into() } let act = |x: Action| it(x.label(), move |a| a.action(x));
        if self.mode != 0 { return vec![it("Aufnahme stoppen", |a| a.stop_rec(false)), it(if self.mode == 1 { "Pause" } else { "Fortsetzen" }, App::pause_rec), MenuItem::Separator, it("Knips öffnen", |a| a.open_main(None))]; }
        vec![it("Knips öffnen", |a| a.open_main(None)), it("Schnellmenü", |a| { here(0, 0); a.status_clicked(true); }), MenuItem::Separator, act(Action::Region), act(Action::Window), act(Action::Screen), act(Action::Toolbar), MenuItem::Separator, act(Action::RecordRegion), act(Action::RecordScreen), MenuItem::Separator, it("Einstellungen", |a| a.open_main(Some(1))), it("Knips beenden", |_| crate::platform::quit())]
    }
}
pub fn start() { if crate::platform::dry() { return; } std::thread::spawn(|| match (Sym { text: "Knips".into(), mode: 0 }).assume_sni_available(true).spawn() { Ok(h) => *HANDLE.lock().unwrap() = Some(h), Err(e) => eprintln!("Infobereich: {e}") }); }
pub fn tray(t: &str, mode: u8) { let t = t.to_string(); std::thread::spawn(move || if let Some(h) = &*HANDLE.lock().unwrap() { h.update(|s| { s.text = t; s.mode = mode; }); }); }
pub fn tray_rect() -> Option<[i32; 4]> { let v = AT.load(Ordering::Relaxed); (v != 0).then(|| [(v >> 32) as u32 as i32 - 11, v as u32 as i32 - 11, 22, 22]) }
