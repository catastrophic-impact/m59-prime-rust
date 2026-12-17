// Rain, snow and sandstorms (web client particles.ts = d3dparticle.c), and ours with them: puddles that spread in the rain with rings on them and on
// open water (puddles.ts), and lightning far off with its thunder (lightning.ts). Fireworks (fireworks.rs).
use super::{fireworks, moods, objects::{self, Camera, Light}};
use crate::{audio, formats::roo, game::Game};
use miniquad::*;
use std::time::Instant;
const VERT: &str = r#"#version 120
attribute vec3 pos; attribute vec4 color; attribute vec2 uv; attribute vec3 extra;
uniform vec3 eye; uniform vec2 dir; uniform vec4 proj; uniform vec2 pitch;
varying vec4 vColor; varying vec2 vUv; varying vec3 vExtra; varying float vGrazing;
void main() {
  vColor = color; vUv = uv; vExtra = extra;
  vec3 d = pos - eye;
  vGrazing = 1.0 - abs(normalize(d).z);
  float ahead = d.x * dir.x + d.y * dir.y;
  float depth = ahead * pitch.x + d.z * pitch.y;
  float up = d.z * pitch.x - ahead * pitch.y;
  gl_Position = vec4((d.y * dir.x - d.x * dir.y) * proj.x, up * proj.y, depth * proj.z + proj.w, depth);
}"#;
// extra: what it is (0 plain, 1 snow, 2 puddle, 3 ring on water, 4 the glow about a bolt), its seed. The output is premultiplied: alpha 0 adds.
const FRAG: &str = r#"#version 120
uniform sampler2D tex; uniform vec3 state;
varying vec4 vColor; varying vec2 vUv; varying vec3 vExtra; varying float vGrazing;
float hash(float n) { return fract(sin(n) * 43758.5453); }
float rings(int n, float spread, float seed) {
  float ripple = 0.0;
  for (int i = 0; i < 6; i++) {
    if (i >= n) break;
    float fi = float(i);
    float t = state.z * (1.1 + 0.5 * hash(seed + fi)) + hash(seed * 7.0 + fi);
    float cycle = mod(floor(t), 97.0);
    float phase = fract(t);
    vec2 c = (vec2(hash(seed + fi * 3.1 + cycle), hash(seed + fi * 5.7 + cycle * 1.3)) - 0.5) * spread;
    ripple += (1.0 - smoothstep(0.0, 0.035, abs(length(vUv - c) - phase * 0.32))) * (1.0 - phase);
  }
  return ripple;
}
void main() {
  int kind = int(vExtra.x + 0.5);
  float seed = floor(vExtra.y * 100.0 + 0.5) / 100.0;
  vec4 c;
  if (kind == 0) c = vec4(vColor.rgb * vColor.a, vColor.a);
  else if (kind == 1) { float a = texture2D(tex, vUv).a * vColor.a; c = vec4(vColor.rgb * a, a); }
  else if (kind == 2) {
    float a = atan(vUv.y, vUv.x), r = length(vUv), wet = state.x;
    float edge = (0.74 + 0.12 * sin(a * 3.0 + seed * 6.0) + 0.07 * sin(a * 5.0 + seed * 13.0) + 0.04 * sin(a * 9.0 + seed * 3.0)) * mix(0.35, 1.0, wet);
    float water = 1.0 - smoothstep(edge - 0.14, edge, r);
    float rim = (1.0 - smoothstep(edge, edge + 0.22, r)) * (1.0 - water);
    float ripple = rings(4, 0.814 * mix(0.35, 1.0, wet), seed) * state.y * water;
    vec3 sheen = vec3(0.55, 0.62, 0.74) * mix(0.2, 1.05, vGrazing * vGrazing);
    vec3 rgb = (vec3(0.07, 0.085, 0.11) + sheen + ripple * 0.5) * vColor.rgb;
    float alpha = (water * 0.78 + rim * 0.35) * wet * vColor.a;
    c = vec4(mix(vec3(0.0), rgb, water / max(water + rim, 0.001)) * alpha, alpha);
  } else if (kind == 3) {
    float a = min(1.0, rings(6, 1.2, seed) * state.y * vColor.a * 0.7);
    c = vec4(vec3(0.7, 0.78, 0.9) * mix(0.6, 1.1, vGrazing * vGrazing) * (0.35 + 0.65 * vColor.rgb) * a, 0.0);
  } else {
    float r = min(1.0, length(vUv));
    c = vec4(vec3(0.67 + 0.19 * (1.0 - r), 0.73 + 0.17 * (1.0 - r), 1.0) * pow(1.0 - r, 2.2) * 0.9, 0.0);
  }
  if (c.a < 0.004 && c.r + c.g + c.b < 0.006) discard;
  gl_FragColor = c;
}"#;
#[repr(C)] struct Uniforms { eye: [f32; 3], dir: [f32; 2], proj: [f32; 4], pitch: [f32; 2], state: [f32; 3] }
type Vertex = [f32; 12];
fn vertex(p: [f64; 3], color: [f32; 4], uv: [f32; 2], kind: f32, seed: f32) -> Vertex { [p[0] as f32, p[1] as f32, p[2] as f32, color[0], color[1], color[2], color[3], uv[0], uv[1], kind, seed, 0.0] }
struct Rng(u64);
impl Rng {
    /// MSVC rand()
    fn int(&mut self) -> i32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 33) as i32 & 0x7fff }
    fn unit(&mut self) -> f64 { self.int() as f64 / 32768.0 }
}
const RANDOM_XY: u32 = 1; const RANDOM_Z: u32 = 2; const GROUND_DESTROY: u32 = 0x80; const WEATHER: u32 = 0x100;
#[derive(Clone, Default)] struct Particle { energy: i32, shown: bool, pos: [f64; 3], velocity: [f64; 3], rotation: [f64; 3] }
struct Emitter { timer: i32, timer_base: i32, energy: i32, random_pos: i32, random_rot: i32, flags: u32, pos: [f64; 3], velocity: [f64; 3], rotation: [f64; 3], particles: Vec<Particle> }
fn emitter(r: &mut Rng, pos: [f64; 3], velocity: [f64; 3], energy: i32, rotation: [f64; 3], random_pos: i32, random_rot: i32, flags: u32) -> Emitter {
    let t = r.int() % 240;
    Emitter { timer: t, timer_base: t, energy, random_pos, random_rot, flags, pos, velocity, rotation, particles: vec![Particle::default(); 256] }
}
fn emitters(kind: usize, r: &mut Rng) -> Vec<Emitter> {
    let mut out = vec![];
    match kind {
        0 => for _ in 0..8 { for (z, radius) in [(2500.0, 16384), (5000.0, 16384), (2500.0, 4096)] { out.push(emitter(r, [0.0, 0.0, z], [0.0, 0.0, -300.0], 400, [0.0; 3], radius, 0, RANDOM_XY | GROUND_DESTROY | WEATHER)); } },
        1 => for _ in 0..3 { for (vx, z, energy) in [(5.0, 2500.0, 4000), (-5.0, 2500.0, 4000), (0.0, 2500.0, 4000), (0.0, 2500.0, 4000), (0.0, 2500.0, 4000), (0.0, 5000.0, 1333)] { out.push(emitter(r, [0.0, 0.0, z], [vx, 0.0, -30.0], energy, [0.0; 3], 16384, 0, RANDOM_XY | GROUND_DESTROY | WEATHER)); } },
        _ => for _ in 0..2 {
            let k = 12.0;
            for (x, y, vx, vy) in [(-724.0, -724.0, 0.0, 500.0), (-724.0, 724.0, 500.0, 0.0), (724.0, 724.0, 0.0, -500.0), (724.0, -724.0, -500.0, 0.0),
                (-724.0, -724.0, 353.55, 353.55), (-724.0, 724.0, 353.55, -353.55), (724.0, 724.0, -353.55, -353.55), (724.0, -724.0, -353.55, 353.55),
                (-1024.0, 0.0, 500.0, 0.0), (1024.0, 0.0, -500.0, 0.0), (0.0, 1024.0, 0.0, -500.0), (0.0, -1024.0, 0.0, 500.0)] {
                out.push(emitter(r, [k * x, k * y, 0.0], [vx, vy, 0.0], 40, [0.0, -std::f64::consts::PI / 500.0, -std::f64::consts::PI / 500.0], 1024, 2, RANDOM_XY | RANDOM_Z));
            }
        },
    }
    out
}
fn sector(room: &roo::Room, x: f64, y: f64) -> Option<&roo::Sector> { room.sector_at(x, y).filter(|&s| s != 0).map(|s| &room.sectors[s as usize - 1]) }
/// one step of an emitter's particles (D3DParticleSystemUpdateFluid)
fn step(e: &mut Emitter, room: &roo::Room, r: &mut Rng) {
    for p in &mut e.particles {
        p.shown = false;
        let mut alive = p.energy > 0;
        if alive {
            p.energy -= 1;
            alive = p.energy > 0;
            if alive && e.flags & (WEATHER | GROUND_DESTROY) != 0 {
                // weather dies under a roof and in the ground
                let s = sector(room, p.pos[0], p.pos[1]);
                if s.map_or(false, |s| s.ceiling_type != 0 || p.pos[2] < s.floor_at(p.pos[0], p.pos[1])) { p.energy = 0; alive = false; }
            }
        }
        if !alive {
            e.timer -= 1;
            if e.timer > 0 { continue; }
            let mut sign = 1.0;
            p.pos = e.pos;
            let mut jitter = |r: &mut Rng, v: &mut f64| { if r.int() & 1 != 0 { sign = -sign; } *v += sign * (r.int() % e.random_pos) as f64; };
            if e.flags & RANDOM_XY != 0 { jitter(r, &mut p.pos[0]); jitter(r, &mut p.pos[1]); }
            if e.flags & RANDOM_Z != 0 { jitter(r, &mut p.pos[2]); }
            p.velocity = e.velocity;
            if e.flags & WEATHER != 0 {
                p.velocity[2] *= (r.int() % 11 + 5) as f64 / 10.0;
                if r.int() & 1 != 0 { p.pos[2] = sector(room, p.pos[0], p.pos[1]).map_or(-1.0, |s| s.ceiling_at(p.pos[0], p.pos[1])); }
            }
            p.rotation = e.rotation;
            if e.random_rot != 0 {
                let mut sign = 1.0;
                for k in 0..3 {
                    let n = (r.int() % e.random_rot).max(2);
                    if r.int() & 1 != 0 { sign = -sign; }
                    p.rotation[k] += e.rotation[k] * n as f64 * sign;
                    p.pos[k] += (r.int() % 1024) as f64;
                }
            }
            p.energy = e.energy; e.timer = e.timer_base;
            continue;
        }
        let [mut x, mut y, mut z] = p.velocity;
        let [rx, ry, rz] = p.rotation;
        if rx != 0.0 { let (s, c) = rx.sin_cos(); (y, z) = (y * c - z * s, y * s + z * c); }
        if ry != 0.0 { let (s, c) = ry.sin_cos(); (x, z) = (x * c + z * s, -x * s + z * c); }
        if rz != 0.0 { let (s, c) = rz.sin_cos(); (x, y) = (x * c - y * s, x * s + y * c); }
        p.velocity = [x, y, z];
        for k in 0..3 { p.pos[k] += p.velocity[k]; }
        p.shown = true;
    }
}
struct Puddle { x: f64, y: f64, z: f64, rx: f64, ry: f64, turn: f64, seed: f32 }
fn hash(room: u32, col: i32, row: i32, k: u32) -> f64 {
    let mut h = room ^ (col as u32).wrapping_mul(0x27d4eb2d) ^ (row as u32).wrapping_mul(0x165667b1) ^ (k + 1).wrapping_mul(0x9e3779b1);
    h = (h ^ h >> 15).wrapping_mul(0x85ebca6b); h = (h ^ h >> 13).wrapping_mul(0xc2b2ae35);
    (h ^ h >> 16) as f64 / 4294967296.0
}
struct Strike { t: f64, steps: Vec<(f64, f64)>, end: f64, bolt: Vec<Vertex> }
const FLICKERS: [&[(f64, f64)]; 3] = [&[(70.0, 60.0), (110.0, 0.0)], &[(60.0, 50.0), (50.0, 80.0), (140.0, 0.0)], &[(120.0, 0.0)]];
const MAX_VERTS: usize = 90_000;
pub struct Weather {
    lines: Pipeline, tris: Pipeline, bind: Bindings, rng: Rng, last: Instant, owed: f64, time: f64, old: [f64; 3], room: String,
    kinds: [Vec<Emitter>; 3], fireworks: fireworks::Fireworks,
    wet: f64, rain: f64, puddles: Vec<Puddle>, water: Vec<(f64, f64, f64, f32)>, placed: Option<(f64, f64)>, step_ms: f64, walked: (f64, f64),
    strike: Option<Strike>, next_ms: f64, overcast: f32,
    /// how bright lightning lights the sky now, 0..1
    pub flash: f32,
}
impl Weather {
    pub fn new(ctx: &mut dyn RenderingBackend, assets: &str) -> Result<Weather, String> {
        let u = |n: &str, t| UniformDesc::new(n, t);
        let shader = ctx.new_shader(ShaderSource::Glsl { vertex: VERT, fragment: FRAG }, ShaderMeta { images: vec!["tex".into()], uniforms: UniformBlockLayout { uniforms: vec![
            u("eye", UniformType::Float3), u("dir", UniformType::Float2), u("proj", UniformType::Float4), u("pitch", UniformType::Float2), u("state", UniformType::Float3)] } }).map_err(|e| e.to_string())?;
        let attrs = [VertexAttribute::new("pos", VertexFormat::Float3), VertexAttribute::new("color", VertexFormat::Float4), VertexAttribute::new("uv", VertexFormat::Float2), VertexAttribute::new("extra", VertexFormat::Float3)];
        let params = |p| PipelineParams { depth_test: Comparison::LessOrEqual, depth_write: true, primitive_type: p, color_blend: Some(BlendState::new(Equation::Add, BlendFactor::One, BlendFactor::OneMinusValue(BlendValue::SourceAlpha))), ..Default::default() };
        let lines = ctx.new_pipeline(&[BufferLayout::default()], &attrs, shader, params(PrimitiveType::Lines));
        let tris = ctx.new_pipeline(&[BufferLayout::default()], &attrs, shader, params(PrimitiveType::Triangles));
        let flake = std::fs::read(format!("{assets}/ui/weather_snow.png")).ok().and_then(|d| super::sky::pngs(&d, 1).ok()).and_then(|v| v.into_iter().next());
        let tex = match flake {
            Some((w, h, rgba)) => ctx.new_texture_from_data_and_format(&rgba, TextureParams { width: w, height: h, min_filter: FilterMode::Linear, mag_filter: FilterMode::Linear, ..Default::default() }),
            None => ctx.new_texture_from_rgba8(1, 1, &[255; 4]),
        };
        let idx: Vec<u32> = (0..MAX_VERTS as u32).collect();
        let bind = Bindings { vertex_buffers: vec![ctx.new_buffer(BufferType::VertexBuffer, BufferUsage::Stream, BufferSource::empty::<Vertex>(MAX_VERTS))], index_buffer: ctx.new_buffer(BufferType::IndexBuffer, BufferUsage::Immutable, BufferSource::slice(&idx)), images: vec![tex] };
        let mut rng = Rng(0x9e3779b97f4a7c15);
        let kinds = [emitters(0, &mut rng), emitters(1, &mut rng), emitters(2, &mut rng)];
        Ok(Weather { lines, tris, bind, rng, last: Instant::now(), owed: 0.0, time: 0.0, old: [0.0; 3], room: String::new(), kinds, fireworks: fireworks::Fireworks::new(), wet: 0.0, rain: 0.0, puddles: vec![], water: vec![], placed: None, step_ms: 0.0, walked: (0.0, 0.0), strike: None, next_ms: 3000.0, overcast: 0.0, flash: 0.0 })
    }
    /// how much brighter or darker the sky is for the weather
    pub fn sky_gain(&self, moods: bool) -> f32 { if moods { 1.0 + 1.6 * self.flash } else { 1.0 - 0.4 * self.overcast + 1.6 * self.flash } }
    fn place(&mut self, g: &Game, room: &roo::Room) {
        let key = self.room.bytes().fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
        self.placed = Some((g.x, g.y));
        self.puddles.clear(); self.water.clear();
        let spot = |x: f64, y: f64| {
            let s = sector(room, x, y).filter(|s| s.ceiling_type == 0 && s.flags & roo::sf::DEPTH_MASK == 0 && !g.land.water.contains(&s.floor_type))?;
            let chance = match g.land.floors.get(&s.floor_type).map(|f| f.0.as_str()) { Some("grass") => 0.035, Some("earth") => 0.126, _ => 0.098 };
            Some((s.floor_at(x, y), chance))
        };
        let water = |x: f64, y: f64| sector(room, x, y).filter(|s| s.ceiling_type == 0 && g.land.water.contains(&s.floor_type)).map(|s| s.floor_at(x, y));
        let (c0, r0) = ((g.x / 1024.0).floor() as i32, (g.y / 1024.0).floor() as i32);
        for r in r0 - 18..=r0 + 18 { for c in c0 - 18..=c0 + 18 {
            let (mx, my) = ((c as f64 + 0.5) * 1024.0, (r as f64 + 0.5) * 1024.0);
            let far = (mx - g.x).hypot(my - g.y);
            if far < 12.0 * 1024.0 && self.water.len() < 700 {
                if let Some(z) = water(mx, my) {
                    if [(-0.45, -0.45), (0.45, -0.45), (-0.45, 0.45), (0.45, 0.45)].iter().all(|(a, b)| water(mx + a * 1024.0, my + b * 1024.0).map_or(false, |w| (w - z).abs() < 4.0)) { self.water.push((mx, my, z, (hash(key, c, r, 7) * 100.0) as f32)); }
                }
            }
            let roll = hash(key, c, r, 0);
            if roll >= 0.126 || self.puddles.len() >= 400 { continue; }
            let (x, y) = ((c as f64 + 0.2 + 0.6 * hash(key, c, r, 1)) * 1024.0, (r as f64 + 0.2 + 0.6 * hash(key, c, r, 2)) * 1024.0);
            if (x - g.x).hypot(y - g.y) > 18.0 * 1024.0 { continue; }
            let Some((floor, chance)) = spot(x, y) else { continue };
            if roll >= chance { continue; }
            let rx = (0.25 + 0.45 * hash(key, c, r, 3)) * 1024.0;
            let (ry, turn) = (rx * (0.55 + 0.4 * hash(key, c, r, 4)), hash(key, c, r, 5) * std::f64::consts::PI);
            let flat = (0..4).all(|k| { let a = turn + k as f64 * std::f64::consts::FRAC_PI_2; let d = if k % 2 == 1 { ry } else { rx } * 1.1; spot(x + a.cos() * d, y + a.sin() * d).map_or(false, |s| (s.0 - floor).abs() < 4.0) });
            if flat { self.puddles.push(Puddle { x, y, z: floor, rx, ry, turn, seed: (hash(key, c, r, 6) * 100.0) as f32 }); }
        } }
    }
    fn wet_at(&self, x: f64, y: f64) -> bool {
        let spread = 0.35 + 0.65 * self.wet;
        self.wet > 0.01 && self.puddles.iter().any(|p| {
            let ((dx, dy), (s, c)) = ((x - p.x, y - p.y), p.turn.sin_cos());
            let (u, w) = ((dx * c + dy * s) / (p.rx * spread), (-dx * s + dy * c) / (p.ry * spread));
            u * u + w * w < 0.55
        })
    }
    fn begin_strike(&mut self, g: &Game, eye: [f32; 3]) {
        let yaw = self.rng.unit() * std::f64::consts::TAU;
        let d = 45.0 + self.rng.unit() * 25.0;
        let (bx, by, px, py) = (yaw.cos() * d, yaw.sin() * d, -yaw.sin(), yaw.cos());
        let mut bolt = vec![];
        let at = |x: f64, y: f64, z: f64| [eye[0] as f64 + x * 1024.0, eye[1] as f64 + y * 1024.0, eye[2] as f64 + z * 1024.0];
        let mut branches = vec![(bx, by, 45.0, -4.0, 3.2, 0)];
        while let Some((mut x, mut y, mut z, bottom, spread, depth)) = branches.pop() {
            let w = 0.18 / (depth + 1) as f64;
            while z > bottom && bolt.len() < 6000 {
                let (nx, ny, nz) = (x + (self.rng.unit() - 0.5) * spread, y + (self.rng.unit() - 0.5) * spread, z - 1.5 - self.rng.unit() * 3.0);
                let q = [at(x - px * w, y - py * w, z), at(x + px * w, y + py * w, z), at(nx + px * w, ny + py * w, nz), at(nx - px * w, ny - py * w, nz)];
                for i in [0, 1, 2, 0, 2, 3] { bolt.push(vertex(q[i], [0.9, 0.93, 1.0, 1.0], [0.0; 2], 0.0, 0.0)); }
                if depth < 2 && self.rng.unit() < 0.12 { branches.push((nx, ny, nz, nz - 6.0 - self.rng.unit() * 10.0, spread * 0.8, depth + 1)); }
                (x, y, z) = (nx, ny, nz);
            }
        }
        for (u, v) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] { bolt.push(vertex(at(bx + px * u * 15.0, by + py * u * 15.0, 41.0 + v * 15.0), [1.0; 4], [u as f32, v as f32], 4.0, 0.0)); }
        let (mut steps, mut t) = (vec![], 0.0);
        for &(on, off) in FLICKERS[self.rng.int() as usize % 3] { steps.push((t, t + on)); t += on + off; }
        self.strike = Some(Strike { t: 0.0, steps, end: t + 150.0, bolt });
        // thunder: later and quieter the further off, from its side
        let far = ((d - 40.0) / 35.0).clamp(0.0, 1.0);
        let name = ["thunderclap.ogg", "amb_thunder1.ogg", "amb_thunder2.ogg", "amb_thunder3.ogg", "amb_thunder4.ogg"][self.rng.int() as usize % 5];
        audio::ambient(name, audio::Cue { volume: (0.85 - 0.3 * far) as f32, rate: 0.85 + 0.2 * self.rng.unit(), at: Some((g.x + yaw.cos() * 4096.0, g.y + yaw.sin() * 4096.0)), range: 40.0 * 1024.0, delay_ms: (400.0 + d * 25.0 + 500.0 * self.rng.unit()) as f32, ..Default::default() });
    }
    /// moves the weather on a frame and draws it into the 3D view's pass
    pub fn draw(&mut self, ctx: &mut dyn RenderingBackend, g: &Game, room: &roo::Room, lights: &[Light], cam: &Camera, mood: &moods::Frame) {
        let dt = (self.last.elapsed().as_secs_f64() * 1000.0).min(100.0); self.last = Instant::now(); self.time += dt;
        let on = crate::settings::on("weather");
        let (raining, snowing, sand) = (on && g.fx.raining, on && g.fx.snowing, on && g.fx.sand);
        if g.room_file != self.room { self.room = g.room_file.clone(); self.placed = None; self.strike = None; }
        // the emitters follow the eye
        let eye = cam.eye.map(|v| v as f64);
        for e in self.kinds.iter_mut().flatten() { for k in 0..3 { e.pos[k] += eye[k] - self.old[k]; } }
        self.fireworks.follow([0, 1, 2].map(|k| eye[k] - self.old[k]));
        self.old = eye;
        self.owed = (self.owed + dt * 0.07).min(8.0);
        let steps = self.owed as usize; self.owed -= steps as f64;
        for (k, active) in [raining, snowing, sand].into_iter().enumerate() {
            if !active { continue; }
            for _ in 0..steps { for e in &mut self.kinds[k] { step(e, room, &mut self.rng); } }
        }
        if g.fx.fireworks { for _ in 0..steps { self.fireworks.step(); } }
        self.wet = if on { (self.wet + if raining { dt / 60_000.0 } else { -dt / 120_000.0 }).clamp(0.0, 1.0) } else { 0.0 };
        self.rain += ((raining as i32 as f64) - self.rain) * (dt / 1500.0).min(1.0);
        self.overcast += ((raining as i32 as f32) - self.overcast) * (dt as f32 / 8000.0).min(1.0);
        // lightning, while it rains under open sky
        match self.strike.as_mut() {
            Some(s) => {
                s.t += dt;
                let lit = s.steps.iter().any(|f| s.t >= f.0 && s.t < f.1);
                self.flash = if lit { 1.0 } else { (self.flash - dt as f32 / 120.0).max(0.0) };
                if s.t >= s.end { self.strike = None; }
            }
            None => {
                self.flash = (self.flash - dt as f32 / 200.0).max(0.0);
                if raining && room.sectors.iter().any(|s| s.ceiling_type == 0) {
                    self.next_ms -= dt;
                    if self.next_ms <= 0.0 { self.next_ms = (5.0 + 13.0 * self.rng.unit()) * 1000.0; self.begin_strike(g, cam.eye); }
                }
            }
        }
        let mut lines: Vec<Vertex> = vec![];
        let mut tris: Vec<Vertex> = vec![];
        for (k, active) in [raining, snowing, sand].into_iter().enumerate() {
            if !active { continue; }
            for e in &self.kinds[k] { for p in e.particles.iter().filter(|p| p.shown && p.energy > 0) {
                if k == 1 {
                    let (rx, ry) = (-cam.dir[1] as f64 * 24.0, cam.dir[0] as f64 * 24.0);
                    for (u, v) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] { tris.push(vertex([p.pos[0] + rx * u, p.pos[1] + ry * u, p.pos[2] + 24.0 * v], [1.0, 1.0, 1.0, 0.86], [(u + 1.0) as f32 / 2.0, (1.0 - v) as f32 / 2.0], 1.0, 0.0)); }
                } else {
                    let c = if k == 0 { [0.69, 0.89, 0.98, 0.39] } else { [0.89, 0.6, 0.02, 1.0] };
                    lines.push(vertex(p.pos, c, [0.0; 2], 0.0, 0.0));
                    lines.push(vertex([p.pos[0] - p.velocity[0], p.pos[1] - p.velocity[1], p.pos[2] - p.velocity[2]], [c[0], c[1], c[2], 0.0], [0.0; 2], 0.0, 0.0));
                }
            } }
        }
        if g.fx.fireworks {
            for (pos, v, c) in self.fireworks.shown() {
                lines.push(vertex(pos, c, [0.0; 2], 0.0, 0.0));
                lines.push(vertex([pos[0] - v[0], pos[1] - v[1], pos[2] - v[2]], [c[0], c[1], c[2], 0.0], [0.0; 2], 0.0, 0.0));
            }
        }
        if self.wet > 0.01 || self.rain > 0.01 {
            if self.placed.map_or(true, |p| (p.0 - g.x).hypot(p.1 - g.y) > 1024.0) { self.place(g, room); }
            let lit = |x: f64, y: f64, z: f64| {
                let s = sector(room, x, y);
                mood.light(objects::brightness((x, y, z), s.map_or(0.0, |s| s.light as f64), g.player_light as f64, g.ambient as f64, lights, 0.0), true, 0.5, 1.0)
            };
            let fade = |x: f64, y: f64, from: f64, to: f64| (1.0 - ((x - g.x).hypot(y - g.y) / 1024.0 - from) / (to - from)).clamp(0.0, 1.0) as f32;
            const Q: [(f64, f64); 6] = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
            if self.wet > 0.01 {
                for p in &self.puddles {
                    let (l, (s, c), f) = (lit(p.x, p.y, p.z), p.turn.sin_cos(), fade(p.x, p.y, 13.0, 18.0));
                    for (u, w) in Q { tris.push(vertex([p.x + u * p.rx * c - w * p.ry * s, p.y + u * p.rx * s + w * p.ry * c, p.z + 6.0], [l[0], l[1], l[2], f], [u as f32, w as f32], 2.0, p.seed)); }
                }
            }
            if self.rain > 0.01 {
                for &(x, y, z, seed) in &self.water {
                    let (l, f) = (lit(x, y, z), fade(x, y, 8.0, 12.0));
                    for (u, w) in Q { tris.push(vertex([x + u * 512.0, y + w * 512.0, z + 6.0], [l[0], l[1], l[2], f], [u as f32, w as f32], 3.0, seed)); }
                }
            }
            // splashing steps
            let moved = (g.x - self.walked.0).hypot(g.y - self.walked.1);
            if moved > 1.0 && self.wet_at(g.x, g.y) {
                self.step_ms -= dt;
                if self.step_ms <= 0.0 { self.step_ms = 380.0; audio::ambient("weatstp1.ogg", audio::Cue { volume: 0.3, rate: 0.9 + 0.25 * self.rng.unit(), ..Default::default() }); }
            } else { self.step_ms = 0.0; }
        }
        self.walked = (g.x, g.y);
        if let Some(s) = self.strike.as_ref().filter(|s| s.steps.iter().any(|f| s.t >= f.0 && s.t < f.1)) { tris.extend_from_slice(&s.bolt); }
        let split = lines.len().min(MAX_VERTS / 3);
        lines.truncate(split);
        tris.truncate((MAX_VERTS - split) / 3 * 3);
        if lines.is_empty() && tris.is_empty() { return; }
        let count = (lines.len(), tris.len());
        // one buffer: the triangles first, the lines after them
        tris.extend(lines);
        ctx.buffer_update(self.bind.vertex_buffers[0], BufferSource::slice(&tris));
        let u = Uniforms { eye: cam.eye, dir: cam.dir, proj: cam.proj, pitch: cam.pitch, state: [self.wet as f32, self.rain as f32, (self.time / 1000.0 % 3600.0) as f32] };
        if count.1 > 0 {
            ctx.apply_pipeline(&self.tris); ctx.apply_bindings(&self.bind); ctx.apply_uniforms(UniformsSource::table(&u));
            ctx.draw(0, count.1 as i32, 1);
        }
        if count.0 > 0 {
            ctx.apply_pipeline(&self.lines); ctx.apply_bindings(&self.bind); ctx.apply_uniforms(UniformsSource::table(&u));
            ctx.draw(count.1 as i32, count.0 as i32, 1);
        }
    }
}
