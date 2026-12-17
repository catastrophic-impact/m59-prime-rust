// Enhanced Lighting's work on the room's shape: shaded corners, a map baked on a thread (web client roomAo.ts), and lights that stop at walls,
// which surfaces each still light can see (lightOcclusion.ts).
use super::objects::Light;
use crate::formats::roo::Room;
use miniquad::*;
use std::{collections::HashMap, sync::mpsc};
type P3 = (f64, f64, f64);
fn walls_near(room: &Room, x: f64, y: f64, reach: f64) -> Vec<u32> {
    room.walls.iter().enumerate().filter(|(_, w)| w.x0.max(w.x1) >= x - reach && w.x0.min(w.x1) <= x + reach && w.y0.max(w.y1) >= y - reach && w.y0.min(w.y1) <= y + reach).map(|(i, _)| i as u32).collect()
}
/// whether the line from a to b passes no wall that blocks it; walls crossed within `slack` of a don't count
fn sees(room: &Room, a: P3, b: P3, walls: &[u32], slack: f64) -> bool {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx.hypot(dy);
    let min_t = (slack / if len == 0.0 { 1.0 } else { len }).max(1e-6);
    walls.iter().all(|&i| {
        let w = &room.walls[i as usize];
        let (ex, ey) = (w.x1 - w.x0, w.y1 - w.y0);
        let den = dx * ey - dy * ex;
        if den.abs() < 1e-9 { return true; }
        let (fx, fy) = (w.x0 - a.0, w.y0 - a.1);
        let (t, u) = ((fx * ey - fy * ex) / den, (fx * dy - fy * dx) / den);
        if t <= min_t || t >= 1.0 - 1e-6 || !(0.0..=1.0).contains(&u) { return true; }
        if w.pos_sector == 0 || w.neg_sector == 0 { return false; }
        let (s1, s2) = (&room.sectors[w.pos_sector as usize - 1], &room.sectors[w.neg_sector as usize - 1]);
        let (cx, cy, cz) = (a.0 + t * dx, a.1 + t * dy, a.2 + t * (b.2 - a.2));
        cz >= s1.floor_at(cx, cy).max(s2.floor_at(cx, cy)) && cz <= s1.ceiling_at(cx, cy).min(s2.ceiling_at(cx, cy))
    })
}
const RADIUS: f64 = 384.0; const TEXEL: f64 = 128.0; const MAX_SIZE: f64 = 1024.0; const FULL_STEP: f64 = 256.0;
struct Ao { data: Vec<u8>, width: u32, height: u32, rect: [f32; 4] }
fn bake(room: &Room) -> Option<Ao> {
    let mut e = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for w in &room.walls { e = (e.0.min(w.x0).min(w.x1), e.1.min(w.y0).min(w.y1), e.2.max(w.x0).max(w.x1), e.3.max(w.y0).max(w.y1)); }
    if e.0 > e.2 { return None; }
    let texel = TEXEL.max(((e.2 - e.0).max(e.3 - e.1) / MAX_SIZE).ceil());
    let (width, height) = (((e.2 - e.0) / texel).ceil() as usize + 1, ((e.3 - e.1) / texel).ceil() as usize + 1);
    let mut data = vec![0u8; width * height * 4];
    let cell = |v: f64, min: f64| ((v - min) / RADIUS).floor() as i64;
    let mut cells: HashMap<(i64, i64), Vec<u32>> = HashMap::new();
    for (i, w) in room.walls.iter().enumerate() {
        for cy in cell(w.y0.min(w.y1) - RADIUS, e.1)..=cell(w.y0.max(w.y1) + RADIUS, e.1) {
            for cx in cell(w.x0.min(w.x1) - RADIUS, e.0)..=cell(w.x0.max(w.x1) + RADIUS, e.0) { cells.entry((cx, cy)).or_default().push(i as u32); }
        }
    }
    for ty in 0..height { for tx in 0..width {
        let (px, py) = (e.0 + (tx as f64 + 0.5) * texel, e.1 + (ty as f64 + 0.5) * texel);
        let Some(nearby) = cells.get(&(cell(px, e.0), cell(py, e.1))) else { continue };
        let Some(here) = room.sector_at(px, py).filter(|&s| s != 0) else { continue };
        let s = &room.sectors[here as usize - 1];
        let (floor, ceiling) = (s.floor_at(px, py), s.ceiling_at(px, py));
        let (mut floor_lit, mut ceiling_lit) = (1.0f64, 1.0f64);
        for &i in nearby {
            let w = &room.walls[i as usize];
            let (ex, ey) = (w.x1 - w.x0, w.y1 - w.y0);
            let len2 = ex * ex + ey * ey;
            if len2 == 0.0 { continue; }
            let u = (((px - w.x0) * ex + (py - w.y0) * ey) / len2).clamp(0.0, 1.0);
            let (qx, qy) = (w.x0 + u * ex, w.y0 + u * ey);
            let d = (px - qx).hypot(py - qy);
            if d >= RADIUS { continue; }
            let other = if w.pos_sector == here { w.neg_sector } else if w.neg_sector == here { w.pos_sector } else { continue };
            let o = if other == 0 { None } else { Some(&room.sectors[other as usize - 1]) };
            let rise = o.map_or(FULL_STEP, |o| o.floor_at(qx, qy) - floor);
            let drop = o.map_or(FULL_STEP, |o| ceiling - o.ceiling_at(qx, qy));
            if rise <= 16.0 && drop <= 16.0 { continue; }
            if !sees(room, (px, py, floor + 8.0), (qx, qy, floor + 8.0), nearby, 0.0) { continue; }
            let near = (1.0 - d / RADIUS).powi(2);
            if rise > 16.0 { floor_lit *= 1.0 - near * (rise / FULL_STEP).min(1.0); }
            if drop > 16.0 { ceiling_lit *= 1.0 - near * (drop / FULL_STEP).min(1.0); }
        }
        let k = (ty * width + tx) * 4;
        (data[k], data[k + 1], data[k + 3]) = (((1.0 - floor_lit) * 255.0).round() as u8, ((1.0 - ceiling_lit) * 255.0).round() as u8, 255);
    } }
    Some(Ao { data, width: width as u32, height: height as u32, rect: [e.0 as f32, e.1 as f32, (1.0 / (width as f64 * texel)) as f32, (1.0 / (height as f64 * texel)) as f32] })
}
/// The corner map of the room we are in
pub struct Corners { job: Option<mpsc::Receiver<Option<Ao>>>, epoch: u32, pub texture: TextureId, pub rect: [f32; 4] }
impl Corners {
    pub fn new(ctx: &mut dyn RenderingBackend) -> Corners { Corners { job: None, epoch: 0, texture: ctx.new_texture_from_rgba8(1, 1, &[0, 0, 0, 255]), rect: [0.0, 0.0, 1.0, 1.0] } }
    pub fn room(&mut self, ctx: &mut dyn RenderingBackend, epoch: u32, room: &Room) {
        if epoch == self.epoch { return; }
        self.epoch = epoch;
        ctx.delete_texture(self.texture);
        self.texture = ctx.new_texture_from_rgba8(1, 1, &[0, 0, 0, 255]);
        let (out, done) = mpsc::channel();
        let room = room.clone();
        std::thread::spawn(move || { let _ = out.send(bake(&room)); });
        self.job = Some(done);
    }
    pub fn update(&mut self, ctx: &mut dyn RenderingBackend) {
        let Some(Ok(done)) = self.job.as_ref().map(|j| j.try_recv()) else { return };
        self.job = None;
        let Some(a) = done else { return };
        ctx.delete_texture(self.texture);
        self.texture = ctx.new_texture_from_data_and_format(&a.data, TextureParams { width: a.width, height: a.height, min_filter: FilterMode::Linear, mag_filter: FilterMode::Linear, ..Default::default() });
        self.rect = a.rect;
    }
}
/// which of a mesh's triangles (three vertices each) a light at `l` can light
fn visible(room: &Room, verts: &[[f32; 20]], l: P3, reach: f64, walls: &[u32]) -> Vec<bool> {
    verts.chunks_exact(3).map(|t| {
        let p = |i: usize| [t[i][0] as f64, t[i][1] as f64, t[i][2] as f64];
        let (a, b, c) = (p(0), p(1), p(2));
        let at = [l.0, l.1, l.2];
        for k in 0..3 { if a[k].min(b[k]).min(c[k]) > at[k] + reach || a[k].max(b[k]).max(c[k]) < at[k] - reach { return false; } }
        let n = [t[0][12] as f64, t[0][13] as f64, t[0][14] as f64];
        let m = [(a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0, (a[2] + b[2] + c[2]) / 3.0];
        if n[0] * (l.0 - m[0]) + n[1] * (l.1 - m[1]) + n[2] * (l.2 - m[2]) < -64.0 { return false; }
        let pull = |q: [f64; 3]| [q[0] + (m[0] - q[0]) * 0.25, q[1] + (m[1] - q[1]) * 0.25, q[2] + (m[2] - q[2]) * 0.25];
        [m, pull(a), pull(b), pull(c)].iter().any(|s| sees(room, l, (s[0] + n[0] * 4.0, s[1] + n[1] * 4.0, s[2] + n[2] * 4.0), walls, 192.0))
    }).collect()
}
type Key = (i64, i64, i64);
/// For each still light's place, which triangles of each mesh it sees
#[derive(Default)] pub struct Occlusion { seen: HashMap<Key, Vec<Vec<bool>>>, key: Vec<Option<Key>> }
impl Occlusion {
    pub fn reset(&mut self) { self.seen.clear(); self.key.clear(); }
    /// the two 16-bit masks of every vertex of every mesh, when they have changed; `still` says which lights stay put
    pub fn masks(&mut self, room: &Room, meshes: &[&Vec<[f32; 20]>], lights: &[Light], on: bool) -> Option<Vec<Vec<[f32; 2]>>> {
        let keys: Vec<Option<Key>> = lights.iter().map(|l| (on && l.still).then(|| (l.x.round() as i64, l.y.round() as i64, l.z.round() as i64))).collect();
        if keys == self.key { return None; }
        for (k, l) in keys.iter().zip(lights) {
            let Some(k) = k else { continue };
            if self.seen.contains_key(k) { continue; }
            // kept inside its sector: a tall sprite's light can be above a low ceiling
            let z = room.sector_at(l.x, l.y).filter(|&s| s != 0).map_or(l.z, |s| { let s = &room.sectors[s as usize - 1]; l.z.min(s.ceiling_at(l.x, l.y) - 8.0).max(s.floor_at(l.x, l.y) + 8.0) });
            let reach = l.scale / 2.0;
            let walls = walls_near(room, l.x, l.y, reach);
            self.seen.insert(*k, meshes.iter().map(|m| visible(room, m, (l.x, l.y, z), reach, &walls)).collect());
        }
        self.seen.retain(|k, _| keys.contains(&Some(*k)));
        let out = meshes.iter().enumerate().map(|(mi, m)| {
            let mut v = vec![[65535.0f32; 2]; m.len()];
            for t in 0..m.len() / 3 {
                let mut bits = [0xffffu32; 2];
                for (i, k) in keys.iter().enumerate() {
                    let Some(k) = k else { continue };
                    if !self.seen[k][mi][t] { bits[i / 16] &= !(1 << (i % 16)); }
                }
                for j in 0..3 { v[t * 3 + j] = [bits[0] as f32, bits[1] as f32]; }
            }
            v
        }).collect();
        self.key = keys;
        Some(out)
    }
}
