//! Bilder und Vorschauen: Dekodieren immer im Hintergrund, der Hauptthread wartet nie.
use super::{bilder, draw::Tex, metal::*};
use crate::ffi::now;
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}, sync::{mpsc::{channel, Receiver, Sender}, Arc, Condvar, Mutex}};

#[derive(Clone, Copy)]
pub struct Img { pub tex: Tex, pub w: f32, pub h: f32, pub born: f64 }
enum Slot { Loading, Ready(Img, u64), Failed(f64) }
type Key = (PathBuf, u32);
struct Q { stack: Mutex<Vec<Key>>, cv: Condvar }
type Done = (Key, Option<(SendTex, u32, u32)>);
pub struct Images { slots: HashMap<Key, Slot>, q: Arc<Q>, rx: Receiver<Done>, next: Tex, tick: u64, bytes: usize, wanted: HashSet<Key> }

const IMG_EXT: &[&str] = &["png", "jpg", "jpeg", "heic", "heif", "tif", "tiff", "gif", "bmp", "webp", "icns", "psd", "avif", "jxl"];
pub fn is_image(p: &Path) -> bool { ext(p).is_some_and(|e| IMG_EXT.contains(&e.as_str())) }
pub fn ext(p: &Path) -> Option<String> { p.extension().map(|e| e.to_string_lossy().to_lowercase()) }

impl Images {
    pub fn new(dev: Device, wake: Arc<dyn Fn() + Send + Sync>) -> Images {
        let q = Arc::new(Q { stack: Mutex::new(vec![]), cv: Condvar::new() }); let (tx, rx) = channel(); let dev = Arc::new(SendDev(dev));
        for i in 0..4 {
            let (q, tx, dev, wake): (_, Sender<Done>, _, _) = (q.clone(), tx.clone(), dev.clone(), wake.clone());
            std::thread::Builder::new().name(format!("bild-{i}")).spawn(move || loop {
                let key = { let mut s = q.stack.lock().unwrap(); loop { if let Some(k) = s.pop() { break k; } s = q.cv.wait(s).unwrap(); } };
                let r = crate::platform::pool(|| bilder::load(&key.0, key.1).map(|(w, h, px)| (SendTex(rgba_tex(&dev.0, w, h, &px)), w as u32, h as u32)));
                if tx.send((key, r)).is_err() { return; } wake();
            }).unwrap();
        }
        Images { slots: HashMap::new(), q, rx, next: 100, tick: 0, bytes: 0, wanted: HashSet::new() }
    }
    /// Fertige Bilder übernehmen; liefert true, wenn sich etwas geändert hat.
    pub fn pump(&mut self, gpu: &mut Gpu) -> bool {
        self.tick += 1; let mut any = false;
        while let Ok((k, r)) = self.rx.try_recv() {
            any = true; self.wanted.remove(&k);
            let s = match r { Some((t, w, h)) => { self.next += 1; gpu.tex.insert(self.next, t.0); self.bytes += (w * h * 4) as usize; Slot::Ready(Img { tex: self.next, w: w as f32, h: h as f32, born: now() }, self.tick) } None => Slot::Failed(now()) };
            self.slots.insert(k, s);
        }
        if self.bytes > 384 << 20 { // selten: die am längsten ungenutzten Bilder freigeben
            let mut v: Vec<(u64, Key, Tex, usize)> = self.slots.iter().filter_map(|(k, s)| if let Slot::Ready(i, t) = s { (self.tick.saturating_sub(*t) > 30).then(|| (*t, k.clone(), i.tex, (i.w * i.h * 4.0) as usize)) } else { None }).collect();
            v.sort_by_key(|x| x.0);
            for (_, k, t, b) in v { if self.bytes < 256 << 20 { break; } self.slots.remove(&k); gpu.tex.remove(&t); self.bytes -= b; }
        }
        any
    }
    /// Liefert das Bild oder fordert es an. `max` ist die Kantenlänge in Pixeln.
    pub fn get(&mut self, p: &Path, max: u32) -> Option<Img> {
        let k = (p.to_path_buf(), max); let t = self.tick;
        match self.slots.get_mut(&k) { Some(Slot::Ready(i, u)) => { *u = (*u).max(t); return Some(*i); } Some(Slot::Loading) => return None, Some(Slot::Failed(at)) if now() - *at < 30.0 => return None, _ => {} }
        self.slots.insert(k.clone(), Slot::Loading); self.wanted.insert(k.clone()); self.q.stack.lock().unwrap().push(k); self.q.cv.notify_one(); None
    }
    pub fn failed(&self, p: &Path, max: u32) -> bool { matches!(self.slots.get(&(p.to_path_buf(), max)), Some(Slot::Failed(_))) }
    pub fn loading(&self) -> usize { self.wanted.len() }
    pub fn invalidate(&mut self, p: &Path) { self.slots.retain(|k, _| k.0 != p); }
}
