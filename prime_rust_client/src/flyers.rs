// Flocks of birds crossing the sky by day, and bats in caves, dungeons, crypts and prisons (web client packages/render/src/flyers.ts).
// There is no art for them: the silhouettes are worked out here, four wing beats each, and drawn over the view, hidden behind walls. Seen by this client only.
use crate::{critters::Bats, game::Game, gfx::Fb};
use std::{f64::consts::{PI, TAU}, time::Instant};

const SQ: f64 = 1024.0;
/// about half as common as in the web client (owner)
const FLOCKS: usize = 1; const FLOCKS_PER_S: f64 = 0.06; const BATS_CAVE: usize = 4; const BATS_NIGHT: usize = 2;
/// cave bats stay over floors this close to the player's
const SAME_LEVEL: f64 = 1.2 * SQ;
const FRAME: usize = 64;
const BEAT: [usize; 4] = [0, 1, 2, 1];

struct Wings { x: f64, y: f64, z: f64, size: f64, phase: f64, rate: f64, glide: f64 }
struct Bird { wings: Wings, ox: f64, oy: f64, oz: f64, bob: f64 }
struct Flock { x: f64, y: f64, z: f64, vx: f64, vy: f64, birds: Vec<Bird> }
struct Bat { wings: Wings, vx: f64, vy: f64, turn: f64, above: f64 }
#[derive(Default)] pub struct Flyers {
    flocks: Vec<Flock>, bats: Vec<Bat>, sky: bool,
    /// how light and how solid each pixel is: four beats of a bird, then four of a bat
    atlas: Vec<(f32, f32)>,
    epoch: u32, last: Option<Instant>, seed: u64,
}

fn near_segment(a: (f64, f64), b: (f64, f64), x: f64, y: f64, r: f64) -> bool {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx * dx + dy * dy;
    let t = (((x - a.0) * dx + (y - a.1) * dy) / if len == 0.0 { 1.0 } else { len }).clamp(0.0, 1.0);
    (a.0 + t * dx - x).hypot(a.1 + t * dy - y) <= r
}
fn in_polygon(pts: &[(f64, f64)], x: f64, y: f64) -> bool {
    let (mut inside, mut j) = (false, pts.len() - 1);
    for (i, &(xi, yi)) in pts.iter().enumerate() {
        let (xj, yj) = pts[j];
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi { inside = !inside; }
        j = i;
    }
    inside
}
/// a bird from below, wing tips raised by `lift` px; how light it is at a point, 0 outside
fn bird(lift: f64, x: f64, y: f64) -> f64 {
    let (c, y0) = (32.0, 34.0);
    let dx = (x - c).abs();
    let (wx, wy, tx, ty) = (13.0, y0 - 1.0 - lift * 0.55, 29.0, y0 - lift);
    let inside = ((x - c) / 3.2).powi(2) + ((y - y0) / 7.0).powi(2) <= 1.0
        || (x - c).hypot(y - (y0 - 7.0)) <= 2.4
        || near_segment((c - 2.5, y0 + 6.0), (c, y0 + 10.0), x, y, 1.6) || near_segment((c + 2.5, y0 + 6.0), (c, y0 + 10.0), x, y, 1.6)
        || near_segment((3.0, y0 - 1.0), (wx, wy), dx, y, 2.6)
        || (0..=6).any(|k| { let t = k as f64 / 6.0; (dx - (wx + (tx - wx) * t)).hypot(y - (wy + (ty - wy) * t)) <= 2.4 - 1.6 * t });
    inside as i32 as f64
}
/// a bat: its wings lighter than its body, so they read against dark rock
fn bat(lift: f64, x: f64, y: f64) -> f64 {
    let (c, y0, body, wing) = (32.0, 32.0, 0.35, 1.0);
    let dx = (x - c).abs();
    if ((x - c) / 4.0).powi(2) + ((y - y0) / 6.0).powi(2) <= 1.0 { return body; }
    if in_polygon(&[(c - 4.0, y0 - 4.0), (c - 3.0, y0 - 11.0), (c - 1.0, y0 - 5.0)], x, y) || in_polygon(&[(c + 4.0, y0 - 4.0), (c + 3.0, y0 - 11.0), (c + 1.0, y0 - 5.0)], x, y) { return body; }
    let wrist = (15.0, y0 - 7.0 - lift * 0.7);
    let tip = y0 - 4.0 - lift;
    let finger = (21.0, y0 + 8.0 - lift * 0.4);
    if !in_polygon(&[(3.0, y0 - 4.0), wrist, (30.0, tip), (28.0, tip + 8.0), finger, (12.0, y0 + 11.0 - lift * 0.2), (3.0, y0 + 8.0)], dx, y) { return 0.0; }
    for (sx, sy) in [(25.0, tip + 11.0), (17.0, y0 + 12.0 - lift * 0.3), (8.0, y0 + 13.0 - lift * 0.1)] {
        if (dx - sx).hypot(y - sy) < 4.6 { return 0.0; }
    }
    if near_segment((3.0, y0 - 4.0), wrist, dx, y, 1.3) || near_segment(wrist, (30.0, tip), dx, y, 1.0) || near_segment(wrist, finger, dx, y, 0.8) { return body; }
    wing
}
fn atlas() -> Vec<(f32, f32)> {
    let mut px = Vec::with_capacity(8 * FRAME * FRAME);
    for (shape, lifts) in [(bird as fn(f64, f64, f64) -> f64, [12.0, 2.0, -9.0, 2.0]), (bat, [14.0, 2.0, -12.0, 2.0])] {
        for lift in lifts {
            for i in 0..FRAME * FRAME {
                let (mut n, mut tone) = (0, 0.0);
                for s in 0..16 {
                    let t = shape(lift, (i % FRAME) as f64 + ((s % 4) as f64 + 0.5) / 4.0, (i / FRAME) as f64 + ((s / 4) as f64 + 0.5) / 4.0);
                    if t > 0.0 { n += 1; tone += t; }
                }
                px.push((if n > 0 { (tone / n as f64) as f32 } else { 0.0 }, n as f32 / 16.0));
            }
        }
    }
    px
}
impl Flyers {
    fn rand(&mut self) -> f64 {
        if self.seed == 0 { self.seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64 | 1); }
        self.seed ^= self.seed << 13; self.seed ^= self.seed >> 7; self.seed ^= self.seed << 17;
        (self.seed >> 11) as f64 / (1u64 << 53) as f64
    }
    fn rnd(&mut self, lo: f64, hi: f64) -> f64 { lo + self.rand() * (hi - lo) }
    /// a flock from far off, crossing near overhead
    fn flock(&mut self, v: (f64, f64, f64)) -> Flock {
        let from = self.rand() * TAU;
        let (x, y) = (v.0 + from.cos() * 30.0 * SQ, v.1 + from.sin() * 30.0 * SQ);
        let (tx, ty) = (v.0 + self.rnd(-10.0, 10.0) * SQ, v.1 + self.rnd(-10.0, 10.0) * SQ);
        let speed = self.rnd(3.0, 5.0) * SQ / (tx - x).hypot(ty - y).max(1.0);
        let z = v.2 + self.rnd(9.0, 15.0) * SQ;
        let birds = (0..self.rnd(2.0, 8.0) as usize).map(|_| Bird {
            wings: Wings { x, y, z, size: self.rnd(450.0, 650.0), phase: self.rand(), rate: self.rnd(3.0, 4.5), glide: self.rand() * 2000.0 },
            ox: self.rnd(-2.0, 2.0) * SQ, oy: self.rnd(-2.0, 2.0) * SQ, oz: self.rnd(-1.0, 1.0) * SQ, bob: self.rand() * 10.0,
        }).collect();
        Flock { x, y, z, vx: (tx - x) * speed, vy: (ty - y) * speed, birds }
    }
    fn update(&mut self, g: &mut Game) {
        let dt = self.last.map_or(0.0, |t| t.elapsed().as_secs_f64() * 1000.0).min(100.0);
        self.last = Some(Instant::now());
        let on = crate::settings::on("flyers");
        if !g.in_room || self.epoch != g.room_epoch || !on {
            self.flocks.clear(); self.bats.clear();
            self.epoch = match g.live.as_ref() { Some(l) if on && g.in_room => { self.sky = l.room.sectors.iter().any(|s| s.ceiling_type == 0); g.room_epoch } _ => 0 };
            return;
        }
        let (Some(rm), Some(live)) = (g.room.as_ref(), g.live.as_ref()) else { return };
        if self.atlas.is_empty() { self.atlas = atlas(); }
        let kind = crate::critters::bats_of(&g.room_file.to_lowercase(), g.land.terrain(&g.room_file));
        let cave = kind == Some(Bats::Covered) || (kind == Some(Bats::Necropolis) && !self.sky);
        let hour = crate::critters::hour(g);
        let night = hour.map_or(false, |h| h >= 20 || h < 5);
        let flocks = if self.sky && !cave && !night { FLOCKS } else { 0 };
        let bats = if cave { BATS_CAVE } else if kind.is_some() && night { BATS_NIGHT } else { 0 };
        let v = (g.x, g.y, rm.floor_base(g.x, g.y).unwrap_or(g.z));
        let s = dt / 1000.0;
        for i in 0..self.flocks.len() {
            let mut f = std::mem::replace(&mut self.flocks[i], Flock { x: 0.0, y: 0.0, z: 0.0, vx: 0.0, vy: 0.0, birds: vec![] });
            f.x += f.vx * s; f.y += f.vy * s;
            for b in &mut f.birds {
                b.bob += s;
                let w = &mut b.wings;
                (w.x, w.y, w.z) = (f.x + b.ox, f.y + b.oy, f.z + b.oz + (b.bob * 1.3).sin() * 60.0);
                if w.glide > 0.0 { w.glide -= dt; } else {
                    let before = w.phase;
                    w.phase = (w.phase + w.rate * s) % 1.0;
                    if w.phase < before && self.rand() < 0.25 { w.glide = self.rnd(800.0, 2500.0); }
                }
            }
            self.flocks[i] = f;
        }
        // gone once well past us, heading away
        self.flocks.retain(|f| (f.x - v.0).hypot(f.y - v.1) < 34.0 * SQ || (f.x - v.0) * f.vx + (f.y - v.1) * f.vy < 0.0);
        if self.flocks.len() < flocks && self.rand() < s * FLOCKS_PER_S { let f = self.flock(v); self.flocks.push(f); }
        self.flocks.truncate(flocks);
        // where a bat flies at a point: about our head in a cave and never into the ceiling, over the floor outdoors
        let height = |x: f64, y: f64, above: f64| {
            let sector = &live.room.sectors[live.room.sector_at(x, y).filter(|&s| s != 0)? as usize - 1];
            let floor = sector.floor_at(x, y);
            if !cave { return if sector.ceiling_type != 0 { None } else { Some(floor + above) }; }
            let ceiling = sector.ceiling_at(x, y);
            if (floor - v.2).abs() > SAME_LEVEL || ceiling - floor < 0.9 * SQ { return None; }
            Some((floor + above).min(ceiling - 0.2 * SQ))
        };
        for i in 0..self.bats.len() {
            self.bats[i].turn -= dt;
            if self.bats[i].turn <= 0.0 {
                let w = &self.bats[i].wings;
                let (home, far) = ((v.1 - w.y).atan2(v.0 - w.x), (w.x - v.0).hypot(w.y - v.1) > 7.0 * SQ);
                let a = if far { home + self.rnd(-0.8, 0.8) } else { self.rand() * TAU };
                let speed = self.rnd(2.5, 5.0) * SQ;
                (self.bats[i].turn, self.bats[i].vx, self.bats[i].vy) = (self.rnd(150.0, 600.0), a.cos() * speed, a.sin() * speed);
            }
            let again = self.rnd(150.0, 400.0);
            let b = &mut self.bats[i];
            let (nx, ny) = (b.wings.x + b.vx * s, b.wings.y + b.vy * s);
            match height(nx, ny, b.above) {
                Some(z) => { (b.wings.x, b.wings.y) = (nx, ny); b.wings.z += (z - b.wings.z) * (s * 4.0).min(1.0); }
                None => (b.vx, b.vy, b.turn) = (-b.vx, -b.vy, again),
            }
            b.wings.phase = (b.wings.phase + b.wings.rate * s) % 1.0;
        }
        self.bats.retain(|b| (b.wings.x - v.0).hypot(b.wings.y - v.1) < 16.0 * SQ);
        if self.bats.len() < bats && self.rand() < s * 2.0 {
            // behind us if it can be
            for _ in 0..12 {
                let a = (g.angle + 2048) as f64 * TAU / 4096.0 + self.rnd(-1.2, 1.2);
                let r = self.rnd(3.0, 9.0) * SQ;
                let (x, y) = (v.0 + a.cos() * r, v.1 + a.sin() * r);
                let above = if cave { self.rnd(0.75, 1.3) * SQ } else { self.rnd(2.0, 4.0) * SQ };
                let Some(z) = height(x, y, above) else { continue };
                let wings = Wings { x, y, z, size: self.rnd(260.0, 380.0), phase: self.rand(), rate: self.rnd(9.0, 13.0), glide: 0.0 };
                self.bats.push(Bat { wings, vx: 0.0, vy: 0.0, turn: 0.0, above });
                break;
            }
        }
        self.bats.truncate(bats);
    }
    /// over the view; `project` and `zoom` as for nature
    pub fn draw(&self, fb: &mut Fb, light: f64, zoom: f64, project: impl Fn(f64, f64, f64) -> Option<(f32, f32, f32)>) {
        let k = 0.6 + 0.4 * light.clamp(0.0, 1.0);
        let birds = self.flocks.iter().flat_map(|f| f.birds.iter().map(|b| (&b.wings, 0, [0.1, 0.1, 0.12])));
        for (w, row, rgb) in birds.chain(self.bats.iter().map(|b| (&b.wings, 1, [0.29 * k, 0.23 * k, 0.19 * k]))) {
            let Some((sx, sy, depth)) = project(w.x, w.y, w.z) else { continue };
            let size = (w.size * zoom / depth as f64).min(240.0);
            if size < 1.0 { continue; }
            let frame = if w.glide > 0.0 { 1 } else { BEAT[(w.phase * 4.0) as usize % 4] };
            let cell = &self.atlas[(row * 4 + frame) * FRAME * FRAME..][..FRAME * FRAME];
            let (x0, y0) = (sx as f64 - size / 2.0, sy as f64 - size / 2.0);
            // a far one covers many of the picture's pixels with one of the screen's: average them
            let step = FRAME as f64 / size;
            let n = step.ceil().clamp(1.0, 8.0) as i32;
            for y in (y0.floor() as i32).max(0)..((y0 + size).ceil() as i32).min(fb.h as i32) {
                for x in (x0.floor() as i32).max(0)..((x0 + size).ceil() as i32).min(fb.w as i32) {
                    let (mut tone, mut solid) = (0.0f32, 0.0f32);
                    for j in 0..n * n {
                        let u = (x as f64 - x0 + ((j % n) as f64 + 0.5) / n as f64) * step;
                        let t = (y as f64 - y0 + ((j / n) as f64 + 0.5) / n as f64) * step;
                        if u < 0.0 || t < 0.0 || u >= FRAME as f64 || t >= FRAME as f64 { continue; }
                        let p = cell[t as usize * FRAME + u as usize];
                        tone += p.0 * p.1; solid += p.1;
                    }
                    if solid <= 0.0 { continue; }
                    let ch = |i: usize| (rgb[i] * (tone / solid) as f64 * 255.0).min(255.0) as u32;
                    fb.blend(x, y, ((solid / (n * n) as f32 * 255.0) as u32) << 24 | ch(0) << 16 | ch(1) << 8 | ch(2));
                }
            }
        }
    }
}
impl Game {
    pub fn update_flyers(&mut self) { let mut f = std::mem::take(&mut self.flyers); f.update(self); self.flyers = f; }
}
