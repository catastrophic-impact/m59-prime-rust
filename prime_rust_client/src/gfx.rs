// A software framebuffer: ARGB pixels, rectangles, text, PNG output (so a frame can be looked at without a window).
use std::{collections::HashMap, sync::{atomic::{AtomicUsize, Ordering}, Mutex, OnceLock}};
pub struct Fb { pub w: usize, pub h: usize, pub px: Vec<u32> }
impl Fb {
    pub fn new(w: usize, h: usize) -> Fb { Fb { w, h, px: vec![0; w * h] } }
    pub fn dot(&mut self, x: i32, y: i32, c: u32) { if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h { self.px[y as usize * self.w + x as usize] = c; } }
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32) { for yy in y..y + h { for xx in x..x + w { self.dot(xx, yy, c); } } }
    /// text with the middle of its letters at y + 4; titles get their own font
    pub fn text(&mut self, x: i32, y: i32, s: &str, c: u32) { self.draw_text(x, y, s, c, false) }
    pub fn title(&mut self, x: i32, y: i32, s: &str, c: u32) { self.draw_text(x, y, s, c, true) }
    fn draw_text(&mut self, x: i32, y: i32, s: &str, c: u32, title: bool) {
        let (face, size) = face(title);
        let base = y + 4 + (size * 0.36).round() as i32;
        let mut pen = x as f32;
        let mut cache = GLYPHS.lock().unwrap();
        for ch in s.chars() {
            let (m, cover) = cache.get_or_insert_with(Default::default).entry((face * 1000 + size as usize, ch)).or_insert_with(|| faces()[face].rasterize(ch, size));
            let (x0, y0) = (pen.round() as i32 + m.xmin, base - m.height as i32 - m.ymin);
            for row in 0..m.height { for col in 0..m.width {
                let a = cover[row * m.width + col] as u32 * (c >> 24) / 255;
                let (px, py) = (x0 + col as i32, y0 + row as i32);
                if a == 0 || px < 0 || py < 0 || px as usize >= self.w || py as usize >= self.h { continue; }
                let d = &mut self.px[py as usize * self.w + px as usize];
                let under = (*d >> 24) * (255 - a) / 255; let out = a + under;
                let mix = |sh: u32| (((c >> sh & 255) * a + (*d >> sh & 255) * under) / out) << sh;
                *d = out << 24 | mix(16) | mix(8) | mix(0);
            } }
            pen += m.advance_width;
        }
    }
    /// a quest's "!" or "?" over someone's head (the web's .world-marker): bold sans glyph, black outline, soft glow in `glow` (0xRRGGBB);
    /// `x` is the middle, `y` the bottom of the glyph, `scale` 1.0 = 30 px
    pub fn marker(&mut self, x: i32, y: i32, s: &str, c: u32, glow: u32, scale: f32) {
        let size = 30.0 * scale;
        let mut cache = GLYPHS.lock().unwrap();
        let cache = cache.get_or_insert_with(Default::default);
        let key = 100_000 + size as usize;
        let mut total = 0.0; for ch in s.chars() { total += cache.entry((key, ch)).or_insert_with(|| faces()[1].rasterize(ch, size)).0.advance_width; }
        let mut pen = x as f32 - total / 2.0;
        for ch in s.chars() {
            let (m, cover) = cache.entry((key, ch)).or_insert_with(|| faces()[1].rasterize(ch, size)).clone();
            // emboldened by one pixel, padded for the outline and the glow
            let pad = 8usize; let (gw, gh) = (m.width + 1 + pad * 2, m.height + pad * 2);
            let mut fill = vec![0f32; gw * gh];
            for r in 0..m.height { for q in 0..m.width { let a = cover[r * m.width + q] as f32 / 255.0; for d in 0..2 { let i = (r + pad) * gw + q + pad + d; fill[i] = fill[i].max(a); } } }
            let spread = |src: &[f32], rad: i32| { let mut o = vec![0f32; gw * gh]; for r in 0..gh as i32 { for q in 0..gw as i32 { let mut v = 0f32; for dy in -rad..=rad { for dx in -rad..=rad { let (rr, qq) = (r + dy, q + dx); if rr >= 0 && qq >= 0 && (rr as usize) < gh && (qq as usize) < gw { v = v.max(src[rr as usize * gw + qq as usize]); } } } o[r as usize * gw + q as usize] = v; } } o };
            let outline = spread(&fill, 1);
            // soft glow: the picture blurred twice (box blur), brightened
            let blur = |src: &[f32]| { let mut o = vec![0f32; gw * gh]; for r in 0..gh as i32 { for q in 0..gw as i32 { let mut v = 0f32; for dy in -2..=2i32 { for dx in -2..=2i32 { let (rr, qq) = (r + dy, q + dx); if rr >= 0 && qq >= 0 && (rr as usize) < gh && (qq as usize) < gw { v += src[rr as usize * gw + qq as usize]; } } } o[r as usize * gw + q as usize] = v / 25.0; } } o };
            let halo: Vec<f32> = blur(&blur(&fill)).into_iter().map(|v| (v * 3.0).min(1.0)).collect();
            let (x0, y0) = (pen.round() as i32 + m.xmin - pad as i32, y - m.height as i32 - m.ymin - pad as i32);
            for r in 0..gh { for q in 0..gw {
                let i = r * gw + q; let (px, py) = (x0 + q as i32, y0 + r as i32);
                self.blend(px, py, (((halo[i] * 0.45 * (1.0 - outline[i])).clamp(0.0, 1.0) * 255.0) as u32) << 24 | glow);
                self.blend(px, py, ((outline[i] * 255.0) as u32) << 24);
                self.blend(px, py, ((fill[i] * (c >> 24) as f32) as u32) << 24 | (c & 0xffffff));
            } }
            pen += m.advance_width;
        }
    }
    /// one colour laid over the whole picture
    pub fn wash(&mut self, c: u32) { for y in 0..self.h as i32 { for x in 0..self.w as i32 { self.blend(x, y, c); } } }
    pub fn blend(&mut self, x: i32, y: i32, c: u32) {
        let a = c >> 24;
        if a == 0 || x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.h { return; }
        let d = &mut self.px[y as usize * self.w + x as usize];
        let under = (*d >> 24) * (255 - a) / 255; let out = a + under;
        let mix = |sh: u32| (((c >> sh & 255) * a + (*d >> sh & 255) * under) / out) << sh;
        *d = out << 24 | mix(16) | mix(8) | mix(0);
    }
    /// a window, button or slot in the chosen look; what it is follows from the fill the plain look would use
    pub fn frame(&mut self, b: [i32; 4], fill: u32) {
        let [x0, y0, w, h] = b;
        let panel = (0xc0..0xff).contains(&(fill >> 24));
        let window = panel && w >= 120 && h >= 60;
        let look = look();
        if look == 0 { self.rect(x0, y0, w, h, PLAIN_EDGE); self.rect(x0 + 1, y0 + 1, w - 2, h - 2, fill); return; }
        let sleek = look == 1;
        let r = if !sleek { 1.0 } else if window { 12.0 } else { (w.min(h) as f32 / 4.0).min(5.0) };
        let dist = |x: i32, y: i32, dy: i32| {
            let (qx, qy) = ((x as f32 + 0.5 - x0 as f32 - w as f32 / 2.0).abs() - w as f32 / 2.0 + r, (y as f32 + 0.5 - (y0 + dy) as f32 - h as f32 / 2.0).abs() - h as f32 / 2.0 + r);
            qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
        };
        if window {
            for y in y0 - 8..y0 + h + 18 { for x in x0 - 12..x0 + w + 12 {
                if dist(x, y, 0) <= 0.0 { continue; }
                let t = 1.0 - (dist(x, y, 6) / 12.0).clamp(0.0, 1.0);
                self.blend(x, y, ((t * t * 150.0) as u32) << 24);
            } }
        }
        let (edge, thick) = match (sleek, panel) { (true, true) => (0xffc9a24a, 1.0), (true, false) => (0xff6e5a2e, 1.0), (false, true) => (0xffa08a58, 2.0), (false, false) => (0xff8a7a55, 1.0) };
        let body = match fill {
            _ if panel => 0xdd14110d,
            0xff15130f => if sleek { 0x70000000 } else { 0x8c000000 },
            0xff3c5a7a => if sleek { 0xff6b5418 } else { 0xff5c1c12 },
            PLAIN_EDGE => if sleek { 0xff4a3c18 } else { 0xff4a3f28 },
            c => c,
        };
        let stone = STONE.get().and_then(|s| s.as_ref()).filter(|_| panel && !sleek);
        for y in y0..y0 + h { for x in x0..x0 + w {
            let d = dist(x, y, 0);
            let cover = (0.5 - d).clamp(0.0, 1.0);
            if cover == 0.0 { continue; }
            let inner = (x - x0).min(y - y0).min(x0 + w - 1 - x).min(y0 + h - 1 - y);
            let mut c = match stone { Some((sw, sh, px)) => px[y as usize % sh * sw + x as usize % sw], None => body };
            if stone.is_some() && window && inner == 5 { c = 0xff3a3020; }
            if d > -thick { c = edge; }
            let c = (((c >> 24) as f32 * cover) as u32) << 24 | c & 0xffffff;
            // a window covers what was there; a button or slot lies on its window
            if panel && cover == 1.0 { self.dot(x, y, c); } else { self.blend(x, y, c); }
        } }
    }
    /// an uncompressed PNG (stored deflate blocks): big, but needs no library
    pub fn png(&self) -> Vec<u8> {
        let mut raw = Vec::with_capacity((self.w * 3 + 1) * self.h);
        for y in 0..self.h { raw.push(0); for x in 0..self.w { let p = self.px[y * self.w + x]; raw.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8]); } }
        let mut z = vec![0x78, 0x01]; let mut chunks = raw.chunks(65535).peekable();
        while let Some(c) = chunks.next() { z.push(if chunks.peek().is_none() { 1 } else { 0 }); z.extend_from_slice(&(c.len() as u16).to_le_bytes()); z.extend_from_slice(&(!(c.len() as u16)).to_le_bytes()); z.extend_from_slice(c); }
        let (mut a, mut b) = (1u32, 0u32); for &v in &raw { a = (a + v as u32) % 65521; b = (b + a) % 65521; } z.extend_from_slice(&((b << 16) | a).to_be_bytes());
        let mut out = vec![0x89, b'P', b'N', b'G', 13, 10, 26, 10];
        let mut ihdr = vec![]; ihdr.extend_from_slice(&(self.w as u32).to_be_bytes()); ihdr.extend_from_slice(&(self.h as u32).to_be_bytes()); ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
        for (k, d) in [(b"IHDR", ihdr), (b"IDAT", z), (b"IEND", vec![])] { out.extend_from_slice(&(d.len() as u32).to_be_bytes()); let mut body = k.to_vec(); body.extend_from_slice(&d); out.extend_from_slice(&body); out.extend_from_slice(&crc32(&body).to_be_bytes()); }
        out
    }
}
// The three looks of windows: plain, sleek (round, gold edge), old school (the original game's stone, ui/bkgnd.bmp).
pub const LOOKS: [&str; 3] = ["plain", "sleek", "old school"];
const PLAIN_EDGE: u32 = 0xff6b6055;
static LOOK: AtomicUsize = AtomicUsize::new(1);
static STONE: OnceLock<Option<(usize, usize, Vec<u32>)>> = OnceLock::new();
pub fn look() -> usize { LOOK.load(Ordering::Relaxed) }
pub fn set_look(i: usize) {
    LOOK.store(i, Ordering::Relaxed);
    if let Some(f) = file("look.txt") { if let Err(e) = std::fs::write(&f, LOOKS[i]) { eprintln!("{}: {e}", f.display()); } }
}
/// the outline of things that draw their own inside, like the chat box
pub fn edge() -> u32 { [PLAIN_EDGE, 0xffc9a24a, 0xffa08a58][look()] }
/// an 8-bit BMP with a palette, bottom row first, at half brightness, so grey text reads on it
fn stone(b: &[u8]) -> Option<(usize, usize, Vec<u32>)> {
    let int = |at: usize| Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize);
    let (at, w, h) = (int(10)?, int(18)?, int(22)?);
    let stride = (w + 3) & !3;
    let data = b.get(at..at + stride * h).filter(|_| w > 0 && h > 0)?;
    Some((w, h, (0..w * h).map(|i| { let k = 54 + data[(h - 1 - i / w) * stride + i % w] as usize * 4; let c = |j: usize| *b.get(k + j).unwrap_or(&0) as u32 / 2; 0xff00_0000 | c(2) << 16 | c(1) << 8 | c(0) }).collect()))
}
// The three fonts: gothic titles + book text, gothic titles + modern text, modern everything. init() loads them, before any text is drawn.
pub const STYLES: [&str; 3] = ["gothic + book", "gothic + modern", "modern"];
static STYLE: AtomicUsize = AtomicUsize::new(0);
static FACES: OnceLock<[fontdue::Font; 3]> = OnceLock::new();
static GLYPHS: Mutex<Option<HashMap<(usize, char), (fontdue::Metrics, Vec<u8>)>>> = Mutex::new(None);
fn faces() -> &'static [fontdue::Font; 3] { FACES.get().expect("gfx::init was not called") }
/// which of the faces (serif, sans, gothic) and how large
fn face(title: bool) -> (usize, f32) {
    match (style(), title) { (0, false) => (0, 13.0), (_, false) => (1, 13.0), (2, true) => (1, 15.0), (_, true) => (2, 18.0) }
}
fn file(name: &str) -> Option<std::path::PathBuf> { Some(std::env::current_exe().ok()?.parent()?.join(name)) }
pub fn init(assets: &str) {
    let load = |b: &[u8]| fontdue::Font::from_bytes(b, fontdue::FontSettings::default());
    let serif = load(include_bytes!("../fonts/NotoSerif-Regular.ttf")).unwrap();
    let sans = load(include_bytes!("../fonts/NotoSans-Regular.ttf")).unwrap();
    let path = format!("{assets}/ui/heidelb1.ttf");
    let gothic = match std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| load(&b).map_err(String::from)) {
        Ok(f) => f,
        Err(e) => { eprintln!("{path}: {e} (titles use the modern font)"); load(include_bytes!("../fonts/NotoSans-Regular.ttf")).unwrap() }
    };
    let _ = FACES.set([serif, sans, gothic]);
    let _ = STONE.set(std::fs::read(format!("{assets}/ui/bkgnd.bmp")).ok().and_then(|b| stone(&b)));
    let saved = file("look.txt").and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
    LOOK.store(LOOKS.iter().position(|s| *s == saved.trim()).unwrap_or(1), Ordering::Relaxed);
    let saved = file("font.txt").and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
    STYLE.store(STYLES.iter().position(|s| *s == saved.trim()).unwrap_or(0), Ordering::Relaxed);
}
pub fn style() -> usize { STYLE.load(Ordering::Relaxed) }
pub fn set_style(i: usize) {
    STYLE.store(i, Ordering::Relaxed);
    if let Some(f) = file("font.txt") { if let Err(e) = std::fs::write(&f, STYLES[i]) { eprintln!("{}: {e}", f.display()); } }
}
fn measure(s: &str, title: bool) -> i32 {
    let (f, size) = face(title);
    s.chars().map(|c| faces()[f].metrics(c, size).advance_width).sum::<f32>().ceil() as i32
}
pub fn width(s: &str) -> i32 { measure(s, false) }
pub fn title_width(s: &str) -> i32 { measure(s, true) }
fn fit_in(s: &str, px: i32, title: bool) -> &str {
    if measure(s, title) <= px { return s; }
    let mut end = 0;
    for (i, ch) in s.char_indices() { if measure(&s[..i + ch.len_utf8()], title) > px { break; } end = i + ch.len_utf8(); }
    &s[..end]
}
/// the longest start of the text that fits in this many pixels
pub fn fit(s: &str, px: i32) -> &str { fit_in(s, px, false) }
pub fn fit_title(s: &str, px: i32) -> &str { fit_in(s, px, true) }
/// the longest end of the text that fits, for a field being typed into
pub fn tail(s: &str, px: i32) -> &str {
    let mut start = 0;
    for (i, _) in s.char_indices() { start = i; if measure(&s[i..], false) <= px { return &s[i..]; } }
    &s[start..]
}
/// words broken into lines no wider than this
pub fn wrap(text: &str, px: i32) -> Vec<String> {
    let mut lines = vec![];
    for para in text.split('\n') {
        let mut line = String::new();
        for word in para.split_whitespace() {
            if !line.is_empty() && width(&format!("{line} {word}")) > px { lines.push(std::mem::take(&mut line)); }
            if !line.is_empty() { line.push(' '); }
            line += word;
        }
        lines.push(line);
    }
    lines
}
fn crc32(d: &[u8]) -> u32 { let mut c = 0xffff_ffffu32; for &b in d { c ^= b as u32; for _ in 0..8 { c = if c & 1 == 1 { (c >> 1) ^ 0xedb8_8320 } else { c >> 1 }; } } !c }
