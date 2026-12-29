//! Schriften ohne Systemdienst: swash formt und rastert, fehlende Zeichen kommen aus den installierten Schriften.
use super::text::*;
use std::collections::HashMap;
use swash::{scale::{image::Content, Render, ScaleContext, Source, StrikeWith}, shape::{Direction, ShapeContext}, text::Script, zeno::{Format, Vector}, FontRef};

static SANS: &[u8] = include_bytes!("../../assets/GoogleSans.ttf"); static ICON: &[u8] = include_bytes!("../../assets/icons.ttf");
enum Src { Base(FKey), Fall(usize) }
/// Schriftdatei; geladene bleiben bis zum Programmende im Speicher.
#[derive(Clone, Copy)] struct Face { data: &'static [u8], index: u32 }
impl Face { fn font(self) -> Option<FontRef<'static>> { FontRef::from_index(self.data, self.index as usize) } }
pub struct Back { on: bool, srcs: Vec<Src>, ids: HashMap<FKey, u32>, db: Option<fontdb::Database>, falls: Vec<(fontdb::ID, Face)>, pick: HashMap<char, Option<usize>>, shape: ShapeContext, scale: ScaleContext }
fn var(k: FKey) -> Vec<(&'static str, f32)> { match k.fam { Fam::Sans => vec![("wght", f32::from(k.weight.clamp(400, 700)))], Fam::Icon => vec![("FILL", f32::from(k.fill) / 8.0)] } }
/// Schriften, die zuerst gefragt werden, wenn ein Zeichen fehlt.
const FIRST: [&str; 22] = ["Segoe UI", "Segoe UI Symbol", "Segoe UI Emoji", "Noto Color Emoji", "Apple Color Emoji", "Noto Sans", "DejaVu Sans", "Noto Sans Symbols", "Noto Sans Symbols 2", "Yu Gothic UI", "Microsoft YaHei UI", "Malgun Gothic", "Noto Sans CJK SC", "Noto Sans CJK JP", "Noto Sans CJK KR", "WenQuanYi Micro Hei", "Nirmala UI", "Leelawadee UI", "Ebrima", "Gadugi", "Arial Unicode MS", "Arial"];
fn emoji(c: char) -> bool { matches!(c as u32, 0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2B00..=0x2BFF) }
impl Back {
    fn with(on: bool) -> Back { Back { on, srcs: vec![], ids: HashMap::new(), db: None, falls: vec![], pick: HashMap::new(), shape: ShapeContext::new(), scale: ScaleContext::new() } }
    pub fn empty() -> Back { Back::with(false) }
    pub fn new() -> Back { Back::with(true) }
    fn base(&mut self, k: FKey) -> u32 { if let Some(i) = self.ids.get(&k) { return *i; } let id = self.srcs.len() as u32; self.srcs.push(Src::Base(k)); self.ids.insert(k, id); id }
    fn face(&self, id: u32) -> (Face, Vec<(&'static str, f32)>) { match &self.srcs[id as usize] { Src::Base(k) => (Face { data: if k.fam == Fam::Sans { SANS } else { ICON }, index: 0 }, var(*k)), Src::Fall(i) => (self.falls[*i].1, vec![]) } }
    /// Quelle für ein Zeichen, das die Hausschrift nicht kennt.
    fn fallback(&mut self, c: char) -> Option<u32> {
        let hit = if let Some(p) = self.pick.get(&c) { *p } else {
            let known = |f: &Face| f.font().is_some_and(|f| f.charmap().map(c) != 0); let mut p = if emoji(c) { None } else { self.falls.iter().position(|f| known(&f.1)) };
            if p.is_none() {
                let db = self.db.get_or_insert_with(|| { let mut d = fontdb::Database::new(); d.load_system_fonts(); d }); let mut l: Vec<(usize, fontdb::ID)> = db.faces().filter(|f| f.style == fontdb::Style::Normal).map(|f| { let n = f.families.first().map_or("", |f| f.0.as_str()); let r = FIRST.iter().position(|x| *x == n).unwrap_or(FIRST.len()); let r = if emoji(c) && n.contains("Emoji") { 0 } else { r + 1 }; (r * 2000 + usize::from(f.weight.0.abs_diff(500)), f.id) }).collect(); l.sort_by_key(|x| x.0);
                let id = l.into_iter().map(|x| x.1).find(|id| db.with_face_data(*id, |d, i| FontRef::from_index(d, i as usize).is_some_and(|f| f.charmap().map(c) != 0)).unwrap_or(false));
                if let Some(id) = id { p = self.falls.iter().position(|f| f.0 == id).or_else(|| { let f = db.with_face_data(id, |d, i| Face { data: Vec::leak(d.to_vec()), index: i })?; self.falls.push((id, f)); Some(self.falls.len() - 1) }); }
            }
            self.pick.insert(c, p); p };
        let i = hit?; Some(self.srcs.iter().position(|s| matches!(s, Src::Fall(x) if *x == i)).unwrap_or_else(|| { self.srcs.push(Src::Fall(i)); self.srcs.len() - 1 }) as u32)
    }
    pub fn shape(&mut self, text: &str, s: Style) -> Line {
        let none = Line { gl: vec![], w: 0.0, asc: s.size, desc: 0.0, cap: s.size * 0.7, size: s.size, carets: vec![(0, 0.0), (text.len(), 0.0)] }; if !self.on { return none; } let base = self.base(s.key()); let (face, vars) = self.face(base); let Some(font) = face.font() else { return none };
        let map = font.charmap(); let m = { let b = self.shape.builder(font).variations(vars.iter().copied()).size(s.size).build(); b.metrics() };
        // In Abschnitte gleicher Schrift teilen; Verbinder und Varianten bleiben beim Zeichen davor.
        let mut parts: Vec<(usize, usize, u32, bool)> = vec![]; for (i, c) in text.char_indices() {
            let glue = matches!(c, '\u{200D}' | '\u{FE00}'..='\u{FE0F}' | '\u{0300}'..='\u{036F}' | '\u{1F3FB}'..='\u{1F3FF}') || i > 0 && text[..i].ends_with('\u{200D}'); let rtl = matches!(c as u32, 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF); let e = i + c.len_utf8();
            if let (true, Some(p)) = (glue, parts.last_mut()) { p.1 = e; continue; } let id = if map.map(c) != 0 || c.is_control() { base } else { self.fallback(c).unwrap_or(base) }; let rtl = rtl || c == ' ' && parts.last().is_some_and(|p| p.3); let id = if c == ' ' { parts.last().map_or(base, |p| p.2) } else { id };
            match parts.last_mut() { Some(p) if p.2 == id && p.3 == rtl => p.1 = e, _ => parts.push((i, e, id, rtl)) } }
        let mut gl: Vec<Gl> = Vec::with_capacity(text.len()); let mut at = vec![f32::NAN; text.len() + 1]; let mut x = 0f32; let mut n = 0f32;
        for (a, e, id, rtl) in parts {
            let (face, vars) = self.face(id); let Some(font) = face.font() else { continue }; let color = id != base && { let p = font.color_palettes().next().is_some(); p || font.color_strikes().next().is_some() }; let t = &text[a..e]; let script = if rtl { t.chars().map(swash::text::Codepoint::script).find(|s| !matches!(s, Script::Common | Script::Inherited)).unwrap_or(Script::Arabic) } else { t.chars().map(swash::text::Codepoint::script).find(|s| !matches!(s, Script::Common | Script::Inherited)).unwrap_or(Script::Latin) };
            let mut b = self.shape.builder(font).script(script).direction(if rtl { Direction::RightToLeft } else { Direction::LeftToRight }).variations(vars.iter().copied()).size(s.size).build(); b.add_str(t);
            b.shape_with(|c| { let src = a + c.source.start as usize; let x0 = x; for g in c.glyphs { gl.push(Gl { font: id, g: g.id, x: x + g.x + n * s.track, y: g.y, color }); x += g.advance; n += 1.0; }
                // Schreibmarken: Ligaturen gleichmäßig teilen
                let len = (c.source.end - c.source.start) as usize; let cs: Vec<usize> = text.get(src..src + len).map_or(vec![], |t| t.char_indices().map(|q| q.0).collect()); let k = cs.len().max(1) as f32; for (i, q) in cs.iter().enumerate() { at[src + q] = if rtl { x - (x - x0) * i as f32 / k } else { x0 + (x - x0) * i as f32 / k }; } });
        }
        let w = x + s.track * n; let mut carets = Vec::with_capacity(text.len() + 1); let mut last = 0.0; for (k, (b, _)) in text.char_indices().enumerate() { if !at[b].is_nan() { last = at[b]; } carets.push((b, last + k as f32 * s.track)); } carets.push((text.len(), w));
        Line { gl, w, asc: m.ascent, desc: m.descent, cap: if m.cap_height > 0.0 { m.cap_height } else { s.size * 0.7 }, size: s.size, carets }
    }
    pub fn glyph(&mut self, gl: &Gl, px_size: f32, sub: u8) -> Option<Bitmap> {
        let (face, vars) = self.face(gl.font); let font = face.font()?; let mut sc = self.scale.builder(font).size((px_size * 8.0).round() / 8.0).hint(false).variations(vars.iter().copied()).build();
        let i = Render::new(&[Source::ColorOutline(0), Source::ColorBitmap(StrikeWith::BestFit), Source::Outline]).format(Format::Alpha).offset(Vector::new(f32::from(sub) * 0.25, 0.0)).render(&mut sc, gl.g)?; let (w, h) = (i.placement.width as usize, i.placement.height as usize); if w == 0 || h == 0 || w > ATLAS || h > ATLAS { return None; }
        let bunt = i.content == Content::Color; // Ein Rand von einem Punkt, damit beim Filtern nichts abgeschnitten wird
        let bpp = if gl.color { 4 } else { 1 }; let (ow, oh) = (w + 2, h + 2); let mut px = vec![0u8; ow * oh * bpp];
        for y in 0..h { for x in 0..w { let d = ((y + 1) * ow + x + 1) * bpp; let s = y * w + x; match (gl.color, bunt) { (true, true) => { let p = &i.data[s * 4..s * 4 + 4]; let a = u32::from(p[3]); for k in 0..3 { px[d + k] = (u32::from(p[k]) * a / 255) as u8; } px[d + 3] = p[3]; } (true, false) => px[d..d + 4].fill(i.data[s]), (false, true) => px[d] = i.data[s * 4 + 3], (false, false) => px[d] = i.data[s] } } }
        // Bunte Zeichen gibt es nur in wenigen festen Größen, sie werden auf die gewünschte gebracht.
        Some(Bitmap { x: i.placement.left as f32 - 1.0, y: -(i.placement.top as f32) - 1.0, w: ow, h: oh, px })
    }
}
