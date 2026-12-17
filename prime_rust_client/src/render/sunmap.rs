// Where the sun reaches the floors under open sky (web client sunShadow.ts): each texel of a map over the room marches a ray toward the sun.
// Baked on a thread for this game hour and the next; the two are the red and green of one texture, mixed by the fraction of the hour.
use crate::formats::roo::{Room, Sector};
use miniquad::*;
use std::{collections::HashMap, sync::{mpsc, Arc}};
const TEXEL: f64 = 128.0; const MAX_SIZE: f64 = 1024.0; const MIN_CELL: f64 = 256.0; const MAX_CELLS: f64 = 384.0;
const STEP: f64 = 96.0; const REACH: f64 = 24.0 * 1024.0; const LIFT: f64 = 24.0; const MIN_SIN: f64 = 0.04;
#[derive(Clone)] pub struct Map { pub data: Vec<u8>, pub width: usize, pub height: usize, pub x0: f64, pub y0: f64, pub texel: f64 }
struct Grid { top: Vec<f64>, walls: Vec<Vec<u32>>, tris: Vec<[f64; 9]>, cols: i64, rows: i64, cell: f64, highest: f64, min: (f64, f64) }
fn extent(room: &Room) -> Option<(f64, f64, f64, f64)> {
    let mut e = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for w in &room.walls { e = (e.0.min(w.x0).min(w.x1), e.1.min(w.y0).min(w.y1), e.2.max(w.x0).max(w.x1), e.3.max(w.y0).max(w.y1)); }
    if e.0 <= e.2 { Some(e) } else { None }
}
fn sector(room: &Room, x: f64, y: f64) -> Option<&Sector> { room.sector_at(x, y).filter(|&s| s != 0).map(|s| &room.sectors[s as usize - 1]) }
fn grid(room: &Room, tris: Vec<[f64; 9]>, e: (f64, f64, f64, f64)) -> Grid {
    let cell = MIN_CELL.max(((e.2 - e.0).max(e.3 - e.1) / MAX_CELLS).ceil());
    let (cols, rows) = (((e.2 - e.0) / cell).ceil() as i64 + 1, ((e.3 - e.1) / cell).ceil() as i64 + 1);
    let mut top = vec![f64::NEG_INFINITY; (cols * rows) as usize];
    let mut walls = vec![vec![]; (cols * rows) as usize];
    for (ti, t) in tris.iter().enumerate() {
        let lo = |k: usize| t[k].min(t[k + 3]).min(t[k + 6]);
        let hi = |k: usize| t[k].max(t[k + 3]).max(t[k + 6]);
        let c = |v: f64, min: f64| ((v - min) / cell).floor() as i64;
        for cy in c(lo(1), e.1).max(0)..=c(hi(1), e.1).min(rows - 1) {
            for cx in c(lo(0), e.0).max(0)..=c(hi(0), e.0).min(cols - 1) {
                let i = (cy * cols + cx) as usize;
                walls[i].push(ti as u32); top[i] = top[i].max(hi(2));
            }
        }
    }
    for cy in 0..rows { for cx in 0..cols {
        for (fx, fy) in [(0.5, 0.5), (0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            let (x, y) = (e.0 + (cx as f64 + fx) * cell, e.1 + (cy as f64 + fy) * cell);
            let Some(s) = sector(room, x, y) else { continue };
            let i = (cy * cols + cx) as usize;
            top[i] = top[i].max(if s.ceiling_type == 0 { s.floor_at(x, y) } else { s.ceiling_at(x, y) });
        }
    } }
    let highest = top.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    Grid { top, walls, tris, cols, rows, cell, highest, min: (e.0, e.1) }
}
fn hits(t: &[f64; 9], p: [f64; 3], q: [f64; 3]) -> bool {
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let cross = |a: [f64; 3], b: [f64; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let a = [t[0], t[1], t[2]];
    let (e1, e2, d) = (sub([t[3], t[4], t[5]], a), sub([t[6], t[7], t[8]], a), sub(q, p));
    let h = cross(d, e2);
    let det = dot(e1, h);
    if det.abs() < 1e-9 { return false; }
    let (f, s) = (1.0 / det, sub(p, a));
    let u = f * dot(s, h);
    if !(0.0..=1.0).contains(&u) { return false; }
    let k = cross(s, e1);
    let v = f * dot(d, k);
    if v < 0.0 || u + v > 1.0 { return false; }
    (0.0..=1.0).contains(&(f * dot(e2, k)))
}
fn reaches(room: &Room, g: &Grid, px: f64, py: f64, start: &Sector, dir: [f64; 3]) -> bool {
    let horiz = dir[0].hypot(dir[1]);
    let (sx, sy, sz) = if horiz > 1e-6 { (dir[0] / horiz * STEP, dir[1] / horiz * STEP, dir[2] / horiz * STEP) } else { (0.0, 0.0, f64::INFINITY) };
    let mut p = [px, py, start.floor_at(px, py) + LIFT];
    let cell_of = |x: f64, y: f64| (((x - g.min.0) / g.cell).floor() as i64, ((y - g.min.1) / g.cell).floor() as i64);
    let c = cell_of(px, py);
    let mut cell = (c.1 * g.cols + c.0) as usize;
    for _ in 0..(REACH / STEP).ceil() as usize {
        if p[2] > g.highest { break; }
        let n = [p[0] + sx, p[1] + sy, p[2] + sz];
        let (cx, cy) = cell_of(n[0], n[1]);
        if cx < 0 || cy < 0 || cx >= g.cols || cy >= g.rows { break; }
        let last = cell;
        cell = (cy * g.cols + cx) as usize;
        if p[2] > g.top[cell] && p[2] > g.top[last] { p = n; continue; }
        if g.walls[cell].iter().chain(if last != cell { g.walls[last].iter() } else { [].iter() }).any(|&w| hits(&g.tris[w as usize], p, n)) { return false; }
        if let Some(s) = sector(room, n[0], n[1]) {
            if n[2] < s.floor_at(n[0], n[1]) { return false; }
            if s.ceiling_type != 0 { let c = s.ceiling_at(n[0], n[1]); if p[2] <= c && n[2] > c { return false; } }
        }
        p = n;
    }
    true
}
fn bake(room: &Room, g: &Grid, e: (f64, f64, f64, f64), hour: i32) -> Map {
    let texel = TEXEL.max(((e.2 - e.0).max(e.3 - e.1) / MAX_SIZE).ceil());
    let (width, height) = (((e.2 - e.0) / texel).ceil() as usize + 1, ((e.3 - e.1) / texel).ceil() as usize + 1);
    let mut data = vec![0u8; width * height];
    let dir = super::moods::sun_at(hour as f32).map(|v| v as f64);
    if dir[2] >= MIN_SIN {
        for ty in 0..height { for tx in 0..width {
            let (px, py) = (e.0 + (tx as f64 + 0.5) * texel, e.1 + (ty as f64 + 0.5) * texel);
            let Some(s) = sector(room, px, py).filter(|s| s.ceiling_type == 0) else { continue };
            if reaches(room, g, px, py, s, dir) { data[ty * width + tx] = 255; }
        } }
    }
    Map { data, width, height, x0: e.0, y0: e.1, texel }
}
struct Job { room: Arc<Room>, ask: mpsc::Sender<i32>, done: mpsc::Receiver<(i32, Map)> }
/// The sun maps of the room we are in
pub struct Sun { job: Option<Job>, key: (u32, u32), maps: HashMap<i32, Map>, asked: Vec<i32>, shown: Option<(i32, i32)>, pub texture: TextureId, pub rect: [f32; 4], pub ready: bool, hour: i32 }
impl Sun {
    pub fn new(ctx: &mut dyn RenderingBackend) -> Sun { Sun { job: None, key: (0, 0), maps: HashMap::new(), asked: vec![], shown: None, texture: ctx.new_texture_from_rgba8(1, 1, &[255; 4]), rect: [0.0, 0.0, 1.0, 1.0], ready: false, hour: 12 } }
    /// the room was (re)built: `tris` are its walls as drawn, without the mostly see-through ones
    pub fn room(&mut self, key: (u32, u32), room: &Room, tris: Vec<[f64; 9]>) {
        // a door moving rebuilds every frame: the old maps stay until the new ones are baked
        if key.0 != self.key.0 { self.maps.clear(); self.ready = false; }
        else if self.job.as_ref().map_or(false, |j| j.room.sectors.iter().zip(&room.sectors).all(|(a, b)| a.floor_height == b.floor_height && a.ceiling_height == b.ceiling_height)) { return; }
        self.key = key; self.job = None; self.asked.clear(); self.shown = None;
        let Some(e) = extent(room).filter(|_| room.sectors.iter().any(|s| s.ceiling_type == 0)) else { self.ready = false; return };
        let room = Arc::new(room.clone());
        let ((ask, asks), (out, done)) = (mpsc::channel::<i32>(), mpsc::channel());
        let r = room.clone();
        std::thread::spawn(move || {
            let mut g = None;
            for hour in asks {
                let g = g.get_or_insert_with(|| grid(&r, tris.clone(), e));
                if out.send((hour, bake(&r, g, e, hour))).is_err() { break; }
            }
        });
        self.job = Some(Job { room, ask, done });
    }
    pub fn update(&mut self, ctx: &mut dyn RenderingBackend, hour: f32) {
        let Some(j) = &self.job else { return };
        let h0 = hour as i32 % 24; let h1 = (h0 + 1) % 24;
        self.hour = h0;
        while let Ok((h, m)) = j.done.try_recv() { self.maps.insert(h, m); self.shown = None; }
        self.maps.retain(|h, _| *h == h0 || *h == h1);
        self.asked.retain(|h| *h == h0 || *h == h1);
        for h in [h0, h1] { if !self.asked.contains(&h) { self.asked.push(h); let _ = j.ask.send(h); } }
        let Some(m0) = self.maps.get(&h0) else { self.ready = false; return };
        let second = if self.maps.contains_key(&h1) { h1 } else { h0 };
        if self.shown == Some((h0, second)) { return; }
        let m1 = &self.maps[&second];
        let data: Vec<u8> = m0.data.iter().zip(&m1.data).flat_map(|(&a, &b)| [a, b, 0, 255]).collect();
        ctx.delete_texture(self.texture);
        self.texture = ctx.new_texture_from_data_and_format(&data, TextureParams { width: m0.width as u32, height: m0.height as u32, min_filter: FilterMode::Linear, mag_filter: FilterMode::Linear, ..Default::default() });
        self.rect = [m0.x0 as f32, m0.y0 as f32, (1.0 / (m0.width as f64 * m0.texel)) as f32, (1.0 / (m0.height as f64 * m0.texel)) as f32];
        (self.shown, self.ready) = (Some((h0, second)), true);
    }
    /// how sunlit (0..1) the floor is at (x, y); 1 while there is no map
    pub fn at(&self, x: f64, y: f64) -> f32 {
        let Some(m) = self.maps.get(&self.hour) else { return 1.0 };
        let (tx, ty) = (((x - m.x0) / m.texel).floor(), ((y - m.y0) / m.texel).floor());
        if tx < 0.0 || ty < 0.0 || tx >= m.width as f64 || ty >= m.height as f64 { return 1.0; }
        m.data[ty as usize * m.width + tx as usize] as f32 / 255.0
    }
}
