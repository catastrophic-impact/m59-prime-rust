// Butterflies by day, fireflies at night, falling leaves in forests and fish leaping from open water (web client packages/render/src/nature.ts).
// There is no art for them: the pictures are shapes worked out here, drawn over the view and hidden behind walls. Seen by this client only.
use crate::{game::Game, gfx::Fb};
use std::time::Instant;

const SQ: f64 = 1024.0;
const BUTTERFLIES: f64 = 8.0; const FIREFLIES: f64 = 25.0; const LEAVES: f64 = 12.0;
const FIREFLY_LIT_MS: f64 = 1300.0;
#[derive(Clone, Copy, PartialEq)] enum Kind { Butterfly, Leaf, Fish, Dot }
#[derive(Clone)] struct Sprite { kind: Kind, frame: usize, x: f64, y: f64, z: f64, size: f64, rgb: [f64; 3], alpha: f64, flip: bool }
enum Life {
    Butterfly { vx: f64, vy: f64, turn: f64, base: f64, phase: f64, rate: f64, bob: f64 },
    Firefly { vx: f64, vy: f64, vz: f64, turn: f64, t: f64, period: f64 },
    Leaf { vz: f64, sway: f64, sway_rate: f64, spin: f64, spin_rate: f64, lying: f64, ground: f64, dx: f64, dy: f64 },
    Fish { x0: f64, y0: f64, dx: f64, dy: f64, surface: f64, t: f64, duration: f64, height: f64 },
    Drop { vx: f64, vy: f64, vz: f64, life: f64, surface: f64 },
}
#[derive(Default)] pub struct Nature {
    all: Vec<(Sprite, Life)>, water: Vec<(f64, f64, f64)>, row: usize, sampled: bool, next_jump: f64,
    epoch: u32, last: Option<Instant>, seed: u64, peopled: bool,
}
const BUTTERFLY_COLORS: [[f64; 3]; 6] = [[1.0, 0.85, 0.2], [1.0, 0.5, 0.12], [0.95, 0.95, 0.88], [0.35, 0.55, 1.0], [0.9, 0.25, 0.2], [0.75, 0.45, 0.9]];
const LEAF_COLORS: [[f64; 3]; 5] = [[0.35, 0.6, 0.18], [0.5, 0.65, 0.2], [0.85, 0.7, 0.2], [0.85, 0.42, 0.12], [0.55, 0.35, 0.18]];

/// how light the picture is at a point of its 64 x 64 cell, and how solid; None outside it
fn shape(kind: Kind, frame: usize, x: f64, y: f64) -> Option<(f64, f64)> {
    let c = 32.0;
    let tone = match kind {
        Kind::Dot => { let d = (x - c).hypot(y - c) / c; return if d < 1.0 { Some((1.0, (1.0 - d).powf(1.5))) } else { None }; }
        Kind::Butterfly => {
            let w = [1.0, 0.55, 0.12, 0.55][frame];
            let (dx, dy) = ((x - c).abs(), y - 32.0);
            if dx < 1.3 && dy > -9.0 && dy < 9.0 { 0.25 }
            else if dy < -9.0 && dy > -14.0 && (dx - (14.0 + dy) * 0.5).abs() < 0.6 { 0.25 }
            else {
                let ux = dx / f64::max(w, 0.08);
                let fore = ((ux - 11.0) / 11.0).powi(2) + ((dy + 5.0) / 8.5).powi(2);
                let hind = ((ux - 8.0) / 8.0).powi(2) + ((dy - 6.0) / 6.5).powi(2);
                if dx < 1.3 || (fore > 1.0 && hind > 1.0) { return None; }
                if fore.min(hind) > 0.62 || (ux - 14.0).hypot(dy + 6.0) < 2.6 { 0.45 } else { 1.0 }
            }
        }
        Kind::Leaf => {
            let (turn, tilt): (f64, f64) = [(1.0, 0.3), (0.55, 1.2), (0.15, 2.0), (0.55, 2.8)][frame];
            let (lx, ly) = ((x - c) * tilt.cos() + (y - c) * tilt.sin(), -(x - c) * tilt.sin() + (y - c) * tilt.cos());
            if ly.abs() > 15.0 { if lx.abs() < 0.7 && ly > 15.0 && ly < 19.0 { 0.5 } else { return None; } }
            else {
                if lx.abs() > 7.0 * f64::max(turn, 0.12) * (ly / 15.0 * std::f64::consts::FRAC_PI_2).cos().max(0.0).powf(0.8) { return None; }
                if lx.abs() < 0.6 { 0.55 } else { 1.0 }
            }
        }
        Kind::Fish => {
            let p: f64 = [0.6, 0.0, -0.6, 0.0][frame];
            let (lx, ly) = ((x - c) * p.cos() - (y - c) * p.sin(), (x - c) * p.sin() + (y - c) * p.cos());
            if (lx / 14.0).powi(2) + (ly / 5.0).powi(2) <= 1.0 { if (lx - 9.0).hypot(ly + 1.0) < 1.3 { 0.15 } else if ly > 1.5 { 0.85 } else { 0.6 } }
            else if lx < -11.0 && lx > -20.0 && ly.abs() < (-11.0 - lx) * 0.75 { 0.55 }
            else if ly < -4.0 && ly > -8.0 && lx > -4.0 && lx < 4.0 && -ly - 4.0 < (4.0 - lx.abs()) * 0.9 { 0.5 }
            else { return None; }
        }
    };
    Some((tone, 1.0))
}
impl Nature {
    fn rand(&mut self) -> f64 {
        if self.seed == 0 { self.seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64 | 1); }
        self.seed ^= self.seed << 13; self.seed ^= self.seed >> 7; self.seed ^= self.seed << 17;
        (self.seed >> 11) as f64 / (1u64 << 53) as f64
    }
    fn rnd(&mut self, lo: f64, hi: f64) -> f64 { lo + self.rand() * (hi - lo) }
    fn sprite(&mut self, kind: Kind, x: f64, y: f64, z: f64, size: f64, rgb: [f64; 3]) -> Sprite { Sprite { kind, frame: 0, x, y, z, size, rgb, alpha: 1.0, flip: self.rand() < 0.5 } }
    fn splash(&mut self, x: f64, y: f64, surface: f64, n: i32) {
        if self.peopled { let big = n > 6; crate::audio::ambient("splash.ogg", crate::audio::Cue { volume: if big { 0.45 } else { 0.25 }, rate: if big { 1.0 } else { 1.3 }, at: Some((x, y)), range: 22.0 * SQ, ..Default::default() }); }
        for _ in 0..n {
            let (a, out) = (self.rand() * std::f64::consts::TAU, self.rnd(0.2, 0.6) * SQ);
            let size = self.rnd(40.0, 65.0);
            let s = self.sprite(Kind::Dot, x, y, surface + 10.0, size, [0.85, 0.92, 1.0]);
            let life = Life::Drop { vx: a.cos() * out, vy: a.sin() * out, vz: self.rnd(0.8, 1.6) * SQ, life: self.rnd(450.0, 750.0), surface };
            self.all.push((s, life));
        }
    }
    fn update(&mut self, g: &mut Game) {
        let dt = self.last.map_or(0.0, |t| t.elapsed().as_secs_f64() * 1000.0).min(100.0);
        self.last = Some(Instant::now());
        let on = crate::settings::on("nature");
        if !g.in_room || self.epoch != g.room_epoch || !on {
            (self.epoch, self.row, self.sampled, self.next_jump) = (if on { g.room_epoch } else { 0 }, 0, false, 2000.0);
            self.all.clear(); self.water.clear();
            self.peopled = g.in_room && crate::ambient_sounds::populated(g);
            return;
        }
        let Some(live) = g.live.take() else { return };
        let room = &live.room;
        let water_tex = &g.land.water;
        let sector = |x: f64, y: f64| room.sector_at(x, y).filter(|&s| s != 0).map(|s| &room.sectors[s as usize - 1]);
        let floor = |x: f64, y: f64| sector(x, y).map(|s| s.floor_at(x, y));
        let roofed = |x: f64, y: f64| sector(x, y).map_or(false, |s| s.ceiling_type != 0);
        let water = |x: f64, y: f64| sector(x, y).filter(|s| water_tex.contains(&s.floor_type) && s.ceiling_type == 0).map(|s| s.floor_at(x, y));
        let began = Instant::now();
        let (max_x, max_y) = (room.width as f64, room.height as f64);
        while !self.sampled && began.elapsed().as_millis() < 2 {
            let y = SQ / 4.0 + self.row as f64 * SQ / 2.0;
            if y >= max_y {
                self.sampled = true;
                // a puddle or two is no place for fish
                if self.water.len() < 24 { self.water.clear(); }
                break;
            }
            let mut x = SQ / 4.0;
            while x < max_x { if let Some(z) = water(x, y) { self.water.push((x, y, z)); } x += SQ / 2.0; }
            self.row += 1;
        }
        let t = g.land.terrain(&g.room_file);
        let has = |names: &[&str]| names.iter().any(|n| t.iter().any(|x| x == n));
        let green = has(&["FOREST", "FIELDS", "HILLS", "JUNGLE"]);
        let hour = crate::critters::hour(g);
        let day = hour.map_or(true, |h| h >= 7 && h < 19);
        let night = hour.map_or(false, |h| h >= 20 || h < 5);
        let wanted = [if green && day { BUTTERFLIES } else { 0.0 }, if night && (green || has(&["SWAMP", "LAKE", "RIVER"])) { FIREFLIES } else { 0.0 }, if has(&["FOREST", "JUNGLE"]) { LEAVES } else { 0.0 }].map(|n| n as usize);
        let fish = !has(&["SEWERS", "CAVES", "MINES"]);
        let s = dt / 1000.0;
        let v = (g.x, g.y);
        let mut all = std::mem::take(&mut self.all);
        let mut splashes = vec![];
        let mut count = [0usize; 3];
        all.retain_mut(|(p, life)| {
            let off = (p.x - v.0).hypot(p.y - v.1);
            match life {
                Life::Butterfly { vx, vy, turn, base, phase, rate, bob } => {
                    *turn -= dt;
                    if *turn <= 0.0 {
                        *turn = self.rnd(300.0, 1200.0);
                        let a = if off > 8.0 * SQ { (v.1 - p.y).atan2(v.0 - p.x) + self.rnd(-1.0, 1.0) } else { self.rand() * std::f64::consts::TAU };
                        let speed = self.rnd(0.5, 1.2) * SQ;
                        (*vx, *vy) = (a.cos() * speed, a.sin() * speed);
                    }
                    let (nx, ny) = (p.x + *vx * s, p.y + *vy * s);
                    match floor(nx, ny) {
                        Some(f) if !roofed(nx, ny) && water(nx, ny).is_none() => { (p.x, p.y) = (nx, ny); *base += (f - *base) * (s * 3.0).min(1.0); }
                        _ => (*vx, *vy) = (-*vx, -*vy),
                    }
                    *bob += s;
                    p.z = *base + SQ * (0.4 + 0.18 * (*bob * 1.7).sin() + 0.07 * (*bob * 5.3).sin());
                    *phase = (*phase + *rate * s) % 1.0;
                    p.frame = (*phase * 4.0) as usize % 4;
                    count[0] += 1; off < 14.0 * SQ && count[0] <= wanted[0]
                }
                Life::Firefly { vx, vy, vz, turn, t, period } => {
                    *turn -= dt;
                    if *turn <= 0.0 {
                        *turn = self.rnd(800.0, 2500.0);
                        let a = if off > 9.0 * SQ { (v.1 - p.y).atan2(v.0 - p.x) + self.rnd(-1.0, 1.0) } else { self.rand() * std::f64::consts::TAU };
                        let speed = self.rnd(0.15, 0.45) * SQ;
                        (*vx, *vy, *vz) = (a.cos() * speed, a.sin() * speed, self.rnd(-0.15, 0.15) * SQ);
                    }
                    let (nx, ny) = (p.x + *vx * s, p.y + *vy * s);
                    match floor(nx, ny) {
                        Some(f) if !roofed(nx, ny) => { (p.x, p.y) = (nx, ny); p.z = (p.z + *vz * s).clamp(f + SQ * 0.3, f + SQ * 2.5); }
                        _ => (*vx, *vy) = (-*vx, -*vy),
                    }
                    *t = (*t + dt) % *period;
                    p.alpha = if *t < FIREFLY_LIT_MS { (*t / FIREFLY_LIT_MS * std::f64::consts::PI).sin().max(0.0) } else { 0.0 };
                    count[1] += 1; off < 14.0 * SQ && count[1] <= wanted[1]
                }
                Life::Leaf { vz, sway, sway_rate, spin, spin_rate, lying, ground, dx, dy } => {
                    if *lying > 0.0 { *lying -= dt; p.alpha = (*lying / 1000.0).min(1.0); }
                    else {
                        *sway += *sway_rate * s; *spin = (*spin + *spin_rate * s) % 1.0;
                        p.x += (*dx + sway.cos() * 0.5 * SQ) * s; p.y += (*dy + (*sway * 0.7).sin() * 0.3 * SQ) * s;
                        p.z -= *vz * s * (0.8 + 0.4 * sway.sin().abs());
                        p.frame = (*spin * 4.0) as usize % 4;
                        if let Some(f) = floor(p.x, p.y) { *ground = f; }
                        if p.z <= *ground + 20.0 {
                            (p.z, p.frame) = (*ground + 20.0, 2);
                            *lying = if water(p.x, p.y).is_some() { 1500.0 } else { self.rnd(3000.0, 6000.0) };
                        }
                        count[2] += 1;
                    }
                    p.alpha > 0.0 && off < 14.0 * SQ
                }
                Life::Fish { x0, y0, dx, dy, surface, t, duration, height } => {
                    *t += dt;
                    let k = (*t / *duration).min(1.0);
                    (p.x, p.y, p.z) = (*x0 + *dx * k, *y0 + *dy * k, *surface + *height * 4.0 * k * (1.0 - k) - 60.0);
                    p.frame = if k < 0.35 { 0 } else if k < 0.65 { 1 } else { 2 };
                    if k >= 1.0 { splashes.push((p.x, p.y, *surface)); }
                    k < 1.0
                }
                Life::Drop { vx, vy, vz, life, surface } => {
                    *life -= dt; *vz -= 5.0 * SQ * s;
                    p.x += *vx * s; p.y += *vy * s; p.z = (p.z + *vz * s).max(*surface);
                    p.alpha = (*life / 300.0).clamp(0.0, 1.0);
                    *life > 0.0
                }
            }
        });
        self.all = all;
        for (x, y, z) in splashes { self.splash(x, y, z, 10); }
        // a place on dry, open ground between `near` and `far` squares from us
        let spot = |me: &mut Nature, near: f64, far: f64| {
            for _ in 0..10 {
                let (a, r) = (me.rand() * std::f64::consts::TAU, me.rnd(near, far) * SQ);
                let (x, y) = (v.0 + a.cos() * r, v.1 + a.sin() * r);
                if let Some(f) = floor(x, y).filter(|_| !roofed(x, y) && water(x, y).is_none()) { return Some((x, y, f)); }
            }
            None
        };
        if count[0] < wanted[0] && self.rand() < s * 3.0 {
            if let Some((x, y, f)) = spot(self, 3.0, 10.0) {
                let (size, rgb) = (self.rnd(150.0, 210.0), BUTTERFLY_COLORS[(self.rand() * 6.0) as usize]);
                let p = self.sprite(Kind::Butterfly, x, y, f + SQ * 0.4, size, rgb);
                let life = Life::Butterfly { vx: 0.0, vy: 0.0, turn: 0.0, base: f, phase: self.rand(), rate: self.rnd(6.0, 9.0), bob: self.rand() * 10.0 };
                self.all.push((p, life));
            }
        }
        if count[1] < wanted[1] && self.rand() < s * 8.0 {
            if let Some((x, y, f)) = spot(self, 2.0, 10.0) {
                let (z, size) = (f + SQ * self.rnd(0.3, 2.0), self.rnd(50.0, 75.0));
                let mut p = self.sprite(Kind::Dot, x, y, z, size, [0.75, 1.0, 0.35]); p.alpha = 0.0;
                let period = self.rnd(2000.0, 5000.0);
                let life = Life::Firefly { vx: 0.0, vy: 0.0, vz: 0.0, turn: 0.0, t: self.rand() * period, period };
                self.all.push((p, life));
            }
        }
        if count[2] < wanted[2] && self.rand() < s * 4.0 {
            if let Some((x, y, f)) = spot(self, 1.0, 6.0) {
                let wind = self.rand() * std::f64::consts::TAU;
                let (z, size, rgb) = (f + SQ * self.rnd(2.0, 4.5), self.rnd(120.0, 170.0), LEAF_COLORS[(self.rand() * 5.0) as usize]);
                let p = self.sprite(Kind::Leaf, x, y, z, size, rgb);
                let life = Life::Leaf { vz: self.rnd(0.35, 0.6) * SQ, sway: self.rand() * 6.0, sway_rate: self.rnd(1.5, 3.0), spin: self.rand(), spin_rate: self.rnd(0.6, 1.5), lying: 0.0, ground: f, dx: wind.cos() * 0.2 * SQ, dy: wind.sin() * 0.2 * SQ };
                self.all.push((p, life));
            }
        }
        self.next_jump -= dt;
        if fish && self.sampled && !self.water.is_empty() && self.next_jump <= 0.0 {
            self.next_jump = self.rnd(3000.0, 12000.0);
            for _ in 0..30 {
                let i = (self.rand() * self.water.len() as f64) as usize; let (x, y, z) = self.water[i];
                let d = (x - v.0).hypot(y - v.1);
                if d < 3.0 * SQ || d > 14.0 * SQ { continue; }
                let (a, len) = (self.rand() * std::f64::consts::TAU, self.rnd(0.4, 0.9) * SQ);
                let (dx, dy) = (a.cos() * len, a.sin() * len);
                let size = self.rnd(260.0, 360.0);
                let mut p = self.sprite(Kind::Fish, x, y, z, size, [0.72, 0.78, 0.82]);
                let look = g.angle as f64 * std::f64::consts::TAU / 4096.0;
                p.flip = -dx * look.sin() + dy * look.cos() < 0.0;
                let life = Life::Fish { x0: x, y0: y, dx, dy, surface: z, t: 0.0, duration: self.rnd(650.0, 950.0), height: self.rnd(0.35, 0.6) * SQ };
                self.all.push((p, life));
                self.splash(x, y, z, 6);
                break;
            }
        }
        g.live = Some(live);
    }
    /// over the view. `project` gives a point's place on the screen and its depth, or None behind a wall; `zoom` times size over depth is a size in pixels
    pub fn draw(&self, fb: &mut Fb, light: f64, zoom: f64, project: impl Fn(f64, f64, f64) -> Option<(f32, f32, f32)>) {
        for (p, life) in &self.all {
            if p.alpha <= 0.02 { continue; }
            let Some((sx, sy, depth)) = project(p.x, p.y, p.z) else { continue };
            let size = (p.size * zoom / depth as f64).min(240.0);
            let glow = matches!(life, Life::Firefly { .. });
            // a firefly far off is still a speck of light
            let size = if glow { size.max(3.0) } else { size };
            if size < 1.0 { continue; }
            let lit = if glow { 1.0 } else { 0.35 + 0.65 * light.clamp(0.0, 1.0) };
            let (x0, y0) = (sx as f64 - size / 2.0, sy as f64 - size / 2.0);
            for y in (y0.floor() as i32).max(0)..((y0 + size).ceil() as i32).min(fb.h as i32) {
                for x in (x0.floor() as i32).max(0)..((x0 + size).ceil() as i32).min(fb.w as i32) {
                    let mut u = (x as f64 + 0.5 - x0) / size; let v = (y as f64 + 0.5 - y0) / size;
                    if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) { continue; }
                    if p.flip { u = 1.0 - u; }
                    let Some((tone, solid)) = shape(p.kind, p.frame, u * 64.0, v * 64.0) else { continue };
                    let ch = |i: usize| (p.rgb[i] * tone * lit * 255.0).min(255.0) as u32;
                    fb.blend(x, y, ((solid * p.alpha * 255.0) as u32) << 24 | ch(0) << 16 | ch(1) << 8 | ch(2));
                }
            }
        }
    }
}
impl Game {
    pub fn update_nature(&mut self) { let mut n = std::mem::take(&mut self.nature); n.update(self); self.nature = n; }
}
