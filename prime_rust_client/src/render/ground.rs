// Ground Detail: tufts of grass, little flowers and rocks about the player (web client groundCover.ts). What grows comes from the floor's texture, where
// it stands from a hash of the room and the spot; the rocks are the game's own rock ornaments, mostly much smaller.
use super::{moods, objects::{self, Camera}};
use crate::{formats::{bgf, palette, roo}, game::Game};
use miniquad::*;
use std::{collections::HashMap, time::Instant};
const VERT: &str = r#"#version 120
attribute vec3 pos; attribute vec2 offset; attribute vec3 color; attribute vec2 uv; attribute vec2 extra;
uniform vec3 eye; uniform vec2 dir; uniform vec4 proj; uniform vec2 pitch;
varying vec3 vColor; varying vec2 vUv; varying vec2 vExtra; varying float vDepth;
void main() {
  vColor = color; vUv = uv; vExtra = extra;
  vec3 d = pos + vec3(-dir.y * offset.x, dir.x * offset.x, offset.y) - eye;
  float ahead = d.x * dir.x + d.y * dir.y;
  float depth = ahead * pitch.x + d.z * pitch.y;
  float up = d.z * pitch.x - ahead * pitch.y;
  vDepth = depth;
  gl_Position = vec4((d.y * dir.x - d.x * dir.y) * proj.x, up * proj.y, depth * proj.z + proj.w, depth);
}"#;
// extra: 1 for a rock, and where its distance fog is total
const FRAG: &str = r#"#version 120
uniform sampler2D tufts; uniform sampler2D rocks; uniform vec4 fogColor; uniform vec3 hazeColor; uniform vec2 haze;
varying vec3 vColor; varying vec2 vUv; varying vec2 vExtra; varying float vDepth;
void main() {
  vec3 c;
  if (vExtra.x > 0.5) {
    vec4 t = texture2D(rocks, vUv);
    if (t.a < 0.5) discard;
    c = t.rgb * vColor;
  } else {
    vec4 t = texture2D(tufts, vUv);
    if (t.a < 0.5) discard;
    float g = t.r * (255.0 / 128.0);
    c = g <= 1.0 ? vColor * g : mix(vColor, vec3(1.0, 0.95, 0.85) * max(vColor.r, max(vColor.g, vColor.b)) * 1.6, g - 1.0);
  }
  float fog = clamp((vExtra.y - vDepth) / vExtra.y, 0.0, 1.0);
  if (fogColor.a > 0.5) {
    c = mix(fogColor.rgb, c, fog);
    c = mix(c, hazeColor, min(0.85, 1.0 - exp(-haze.x * max(0.0, vDepth - haze.y))));
  } else c *= fog;
  gl_FragColor = vec4(c, 1.0);
}"#;
#[repr(C)] struct Uniforms { eye: [f32; 3], dir: [f32; 2], proj: [f32; 4], pitch: [f32; 2], fog_color: [f32; 4], haze_color: [f32; 3], haze: [f32; 2] }
type Vertex = [f32; 12];
const FRAME: usize = 64; const ROCK: usize = 128;
const CELL: f64 = 512.0; const RADIUS: f64 = 20.0 * 1024.0; const FADE_FROM: f64 = 15.0 * 1024.0; const MAX: usize = 6000;
fn hash(cx: i32, cy: i32, salt: i32, seed: i32) -> f64 {
    let mut h = cx.wrapping_mul(374761393).wrapping_add(cy.wrapping_mul(668265263)).wrapping_add(salt.wrapping_mul(-2048144777)).wrapping_add(seed.wrapping_mul(-1028477379)) as u32;
    h = (h ^ h >> 13).wrapping_mul(1274126177);
    h ^= h >> 16;
    h as f64 / 4294967296.0
}
/// blades of grass fanning up from the ground
fn tuft(seed: i32, dry: bool) -> impl Fn(f64, f64) -> f64 {
    let rand = move |k: i32| hash(seed, k, 7, 11);
    let blades: Vec<[f64; 5]> = (0..if dry { 7 } else { 9 + (rand(0) * 4.0) as i32 }).map(|k| {
        let base = 32.0 + (rand(k + 1) - 0.5) * 22.0;
        [base, (rand(k + 20) - 0.5) * 30.0 + (base - 32.0) * 0.6, if dry { 34.0 + rand(k + 40) * 16.0 } else { 40.0 + rand(k + 40) * 22.0 }, 1.6 + rand(k + 60) * 1.4, 0.65 + rand(k + 80) * 0.45]
    }).collect();
    move |x, y| {
        let up = 63.0 - y;
        if up < 0.0 { return 0.0; }
        for b in &blades {
            if up > b[2] { continue; }
            let t = up / b[2];
            if (x - b[0] - b[1] * t * t).abs() <= b[3] * (1.0 - t * 0.85) { return (b[4] * (0.7 + 0.3 * t)).min(1.0); }
        }
        0.0
    }
}
/// a tuft with a few small flowers on stalks
fn flowers(seed: i32) -> impl Fn(f64, f64) -> f64 {
    let grass = tuft(seed + 100, false);
    let heads: Vec<(f64, f64)> = (0..3).map(|k| (20.0 + hash(seed, k, 9, 13) * 24.0, 63.0 - (30.0 + hash(seed, k + 5, 9, 13) * 20.0))).collect();
    move |x, y| {
        for h in &heads {
            let d = (x - h.0).hypot(y - h.1);
            if d < 1.4 { return 0.35; }
            if d < 4.0 { return 2.0; }
        }
        grass(x, y)
    }
}
fn draw_cell(px: &mut [u8], row: usize, col: usize, shape: impl Fn(f64, f64) -> f64) {
    for y in 0..FRAME { for x in 0..FRAME {
        let (mut n, mut tone) = (0, 0.0);
        for sy in 0..3 { for sx in 0..3 { let t = shape(x as f64 + (sx as f64 + 0.5) / 3.0, y as f64 + (sy as f64 + 0.5) / 3.0); if t > 0.0 { n += 1; tone += t; } } }
        if n == 0 { continue; }
        let i = ((row * FRAME + y) * FRAME * 4 + col * FRAME + x) * 4;
        let v = ((tone / n as f64).min(2.0) / 2.0 * 255.0).round() as u8;
        px[i..i + 4].copy_from_slice(&[v, v, v, (n * 255 / 9) as u8]);
    } }
}
/// the season's greens on a colour, as the room's shader tints the grass under it
fn season_tint(c: [f64; 3], season: u8) -> [f64; 3] {
    let l = c.map(|v| v.powf(2.2));
    let g = l[1].max(1e-4);
    let plant = ((l[1] - l[2]) / g * 2.0 - 0.3).clamp(0.0, 1.0) * (1.0 - (l[0] - l[1]) / g * 3.0).clamp(0.0, 1.0);
    let lum = l[0] * 0.3 + l[1] * 0.59 + l[2] * 0.11;
    let to = match season {
        0 => [l[0] * 0.94, l[1] * 1.1, l[2] * 0.88],
        2 => { let gold = [0.95, 0.78, 0.4].map(|v| v * lum * 1.9); [0, 1, 2].map(|i| l[i] + (gold[i] - l[i]) * 0.6) }
        3 => [1.12, 0.98, 0.74].map(|v| (lum + (v * lum - lum) * 0.7) * 0.85),
        _ => l,
    };
    [0, 1, 2].map(|i| (l[i] + (to[i] - l[i]) * plant).max(0.0).powf(1.0 / 2.2))
}
struct Rock { kinds: &'static [&'static str], fw: f64, fh: f64, width: f64 }
struct Piece { x: f64, y: f64, floor: f64, rock: Option<usize>, cell: (usize, usize), size: f64, color: [f64; 3], lit: [f32; 3], fog: f32 }
pub struct Ground {
    pipe: Pipeline, bind: Bindings, rocks: Vec<Rock>, count: i32,
    room: String, season: Option<u8>, cells: HashMap<(i32, i32), Option<Piece>>, at: Option<(f64, f64)>, relit: Instant,
}
impl Ground {
    pub fn new(ctx: &mut dyn RenderingBackend, assets: &str, pal: &palette::Palette) -> Result<Ground, String> {
        let u = |n: &str, t| UniformDesc::new(n, t);
        let shader = ctx.new_shader(ShaderSource::Glsl { vertex: VERT, fragment: FRAG }, ShaderMeta { images: vec!["tufts".into(), "rocks".into()], uniforms: UniformBlockLayout { uniforms: vec![
            u("eye", UniformType::Float3), u("dir", UniformType::Float2), u("proj", UniformType::Float4), u("pitch", UniformType::Float2), u("fogColor", UniformType::Float4), u("hazeColor", UniformType::Float3), u("haze", UniformType::Float2)] } }).map_err(|e| e.to_string())?;
        let pipe = ctx.new_pipeline(&[BufferLayout::default()], &[VertexAttribute::new("pos", VertexFormat::Float3), VertexAttribute::new("offset", VertexFormat::Float2), VertexAttribute::new("color", VertexFormat::Float3), VertexAttribute::new("uv", VertexFormat::Float2), VertexAttribute::new("extra", VertexFormat::Float2)], shader,
            PipelineParams { depth_test: Comparison::LessOrEqual, depth_write: true, ..Default::default() });
        let mut px = vec![0u8; FRAME * 4 * FRAME * 2 * 4];
        for k in 0..4 { draw_cell(&mut px, 0, k, tuft(k as i32, false)); }
        for k in 0..2 { draw_cell(&mut px, 1, k, flowers(k as i32)); draw_cell(&mut px, 1, k + 2, tuft(k as i32 + 50, true)); }
        let p = |w: usize, h: usize| TextureParams { width: w as u32, height: h as u32, min_filter: FilterMode::Linear, mag_filter: FilterMode::Linear, ..Default::default() };
        let tufts = ctx.new_texture_from_data_and_format(&px, p(FRAME * 4, FRAME * 2));
        let art: [(&str, &[&str]); 8] = [("rocksm.bgf", &["grass", "earth"]), ("rockla.bgf", &["grass", "rocky"]), ("boulder.bgf", &["grass"]), ("rockb.bgf", &["earth", "rocky"]), ("molrock.bgf", &["earth"]), ("rockc.bgf", &["earth", "rocky"]), ("rock.bgf", &["rocky"]), ("rock2.bgf", &["rocky"])];
        let mut rpx = vec![0u8; ROCK * 4 * ROCK * 2 * 4];
        let mut rocks = vec![];
        for (name, kinds) in art {
            let Some(b) = std::fs::read(format!("{assets}/{name}")).ok().and_then(|d| bgf::parse(&d).ok()) else { continue };
            let Some(m) = b.bitmaps.get(b.groups.first().and_then(|g| g.first()).map_or(0, |&i| i as usize)) else { continue };
            let (w, h) = (m.width as usize, m.height as usize);
            let k = rocks.len();
            let scale = ROCK as f64 / w.max(h) as f64;
            let (dw, dh) = (((w as f64 * scale).round() as usize).min(ROCK), ((h as f64 * scale).round() as usize).min(ROCK));
            let (ox, oy) = (k % 4 * ROCK + (ROCK - dw) / 2, k / 4 * ROCK + ROCK - dh);
            for y in 0..dh { for x in 0..dw {
                let i = m.pixels[((y as f64 / scale) as usize).min(h - 1) * w + ((x as f64 / scale) as usize).min(w - 1)];
                if i == bgf::TRANSPARENT_INDEX { continue; }
                let o = ((oy + y) * ROCK * 4 + ox + x) * 4;
                rpx[o..o + 4].copy_from_slice(&[pal.rgb[i as usize * 3], pal.rgb[i as usize * 3 + 1], pal.rgb[i as usize * 3 + 2], 255]);
            } }
            let big = w.max(h) as f64;
            rocks.push(Rock { kinds, fw: w as f64 / big, fh: h as f64 / big, width: w as f64 * 16.0 / b.shrink as f64 });
        }
        let rock_tex = ctx.new_texture_from_data_and_format(&rpx, p(ROCK * 4, ROCK * 2));
        let idx: Vec<u32> = (0..(MAX * 6) as u32).collect();
        let bind = Bindings { vertex_buffers: vec![ctx.new_buffer(BufferType::VertexBuffer, BufferUsage::Stream, BufferSource::empty::<Vertex>(MAX * 6))], index_buffer: ctx.new_buffer(BufferType::IndexBuffer, BufferUsage::Immutable, BufferSource::slice(&idx)), images: vec![tufts, rock_tex] };
        Ok(Ground { pipe, bind, rocks, count: 0, room: String::new(), season: None, cells: HashMap::new(), at: None, relit: Instant::now() })
    }
    fn piece(&self, g: &Game, room: &roo::Room, cx: i32, cy: i32, seed: i32, cave: bool, town: bool, beach: bool) -> Option<Piece> {
        let h = |salt: i32| hash(cx, cy, salt, seed);
        let (x, y) = ((cx as f64 + h(1)) * CELL, (cy as f64 + h(2)) * CELL);
        let s = room.sector_at(x, y).filter(|&s| s != 0).map(|s| &room.sectors[s as usize - 1])?;
        if s.flags & roo::sf::DEPTH_MASK != 0 || g.land.water.contains(&s.floor_type) || s.ceiling_type != 0 && !cave { return None; }
        let (kind, color) = g.land.floors.get(&s.floor_type)?;
        if g.land.cobbled.contains(&s.floor_type) && !cave { return None; }
        let (roll, rocks) = (h(3), if beach { 0.5 } else { 1.0 });
        let rocky = |limit: f64| !town && roll < limit;
        // 0 tuft, 1 flower, 2 dry, 3 rock
        let art = match kind.as_str() {
            "grass" => if roll < 0.34 { 0 } else if roll < 0.39 { 1 } else if rocky(0.39 + 0.005 * rocks) { 3 } else { return None },
            "earth" => if roll < 0.05 { 2 } else if rocky(0.05 + 0.0275 * rocks) { 3 } else { return None },
            _ => if rocky(0.0375 * rocks) { 3 } else { return None },
        };
        let floor = s.floor_at(x, y);
        if art == 3 {
            let fit: Vec<usize> = (0..self.rocks.len()).filter(|&i| self.rocks[i].kinds.contains(&kind.as_str())).collect();
            if fit.is_empty() { return None; }
            let i = fit[(h(4) * fit.len() as f64) as usize % fit.len()];
            let width = 0.75 * self.rocks[i].width.min(70.0 + 380.0 * h(6).powf(2.2));
            return Some(Piece { x, y, floor, rock: Some(i), cell: (i / 4, i % 4), size: width / self.rocks[i].fw, color: [1.0; 3], lit: [1.0; 3], fog: 1.0 });
        }
        let (mut lo, mut hi) = [(128.0, 225.0), (120.0, 180.0), (112.0, 195.0)][art];
        let base = color.map(|v| v as f64 / 255.0);
        let c = self.season.map_or(base, |season| season_tint(base, season));
        if self.season == Some(3) { (lo, hi) = (lo * 0.7, hi * 0.7); }
        let (vary, lift) = (0.85 + h(5) * 0.3, if art == 2 { 1.25 } else { 1.35 });
        let cell = match art { 0 => (0, (h(4) * 4.0) as usize % 4), 1 => (1, (h(4) * 2.0) as usize % 2), _ => (1, 2 + (h(4) * 2.0) as usize % 2) };
        Some(Piece { x, y, floor, rock: None, cell, size: lo + h(6) * (hi - lo), color: [c[0] * lift * vary, c[1] * lift * vary, c[2] * lift * vary * if art == 2 { 0.8 } else { 1.0 }].map(|v| v.min(1.0)), lit: [1.0; 3], fog: 1.0 })
    }
    pub fn draw(&mut self, ctx: &mut dyn RenderingBackend, g: &Game, room: &roo::Room, cam: &Camera, mood: &moods::Frame, season: Option<u8>, snow: f32) {
        if !crate::settings::on("groundDetail") || g.land.floors.is_empty() { self.at = None; self.count = 0; return; }
        if g.room_file != self.room || season != self.season { self.room = g.room_file.clone(); self.season = season; self.cells.clear(); self.at = None; }
        let moved = self.at.map_or(true, |p| (p.0 - g.x).hypot(p.1 - g.y) >= 512.0);
        let relight = self.at.is_none() || self.relit.elapsed().as_secs_f32() > 2.0;
        if moved || relight {
            self.at = Some((g.x, g.y));
            let t = g.land.terrain(&g.room_file);
            let has = |names: &[&str]| t.iter().any(|x| names.contains(&x.as_str()));
            let (cave, beach) = (has(&["CAVES", "MINES", "LAIR"]), has(&["BEACH"]));
            let town = has(&["CITY", "CASTLE", "GUILDHALL", "RESIDENCE", "TEMPLE", "SHOP"]) || crate::ambient_sounds::populated(g);
            let seed = self.room.to_lowercase().bytes().fold(0i32, |s, b| s.wrapping_mul(31).wrapping_add(b as i32));
            let light = |p: &mut Piece| {
                let s = room.sector_at(p.x, p.y).filter(|&s| s != 0).map(|s| &room.sectors[s as usize - 1]);
                let sector = s.map_or(0.0, |s| s.light as f64);
                let (viewer, ambient) = (g.player_light as f64, g.ambient as f64);
                let l = mood.light(objects::brightness((p.x, p.y, p.floor), sector, viewer, ambient, &[], 0.0), s.map_or(false, |s| s.ceiling_type == 0), mood.sun_dir[2].max(0.0), 1.0);
                let sn = if p.rock.is_some() { 0.0 } else { snow as f64 * 0.8 };
                p.lit = [0, 1, 2].map(|i| (p.color[i] + ([0.88, 0.9, 0.94][i] - p.color[i]) * sn) as f32 * l[i]);
                p.fog = if sector <= 127.0 { 16384.0 + sector * 1024.0 + viewer * 64.0 } else { 32768.0 + (sector - 192.0).max(0.0) * 1024.0 + viewer * 64.0 + ambient * 1024.0 } as f32;
            };
            if relight { self.relit = Instant::now(); for p in self.cells.values_mut().flatten() { light(p); } }
            let mut verts: Vec<Vertex> = vec![];
            let cell = |v: f64| (v / CELL).floor() as i32;
            for cy in cell(g.y - RADIUS).max(0)..=cell(g.y + RADIUS) {
                for cx in cell(g.x - RADIUS).max(0)..=cell(g.x + RADIUS) {
                    if !self.cells.contains_key(&(cx, cy)) {
                        let mut p = self.piece(g, room, cx, cy, seed, cave, town, beach);
                        if let Some(p) = p.as_mut() { light(p); }
                        self.cells.insert((cx, cy), p);
                    }
                    let Some(p) = &self.cells[&(cx, cy)] else { continue };
                    let d = (p.x - g.x).hypot(p.y - g.y);
                    if d > RADIUS || verts.len() >= MAX * 6 { continue; }
                    let size = p.size * if d < FADE_FROM { 1.0 } else { 1.0 - (d - FADE_FROM) / (RADIUS - FADE_FROM) };
                    for (u, v) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
                        verts.push([p.x as f32, p.y as f32, p.floor as f32, ((u - 0.5) * size) as f32, ((0.97 - v) * size) as f32, p.lit[0], p.lit[1], p.lit[2], (p.cell.1 as f32 + u as f32) / 4.0, (p.cell.0 as f32 + v as f32) / 2.0, p.rock.is_some() as i32 as f32, p.fog]);
                    }
                }
            }
            self.count = verts.len() as i32;
            if self.count > 0 { ctx.buffer_update(self.bind.vertex_buffers[0], BufferSource::slice(&verts)); }
        }
        if self.count == 0 { return; }
        ctx.apply_pipeline(&self.pipe);
        ctx.apply_bindings(&self.bind);
        let c = mood.mood.fog_color;
        ctx.apply_uniforms(UniformsSource::table(&Uniforms { eye: cam.eye, dir: cam.dir, proj: cam.proj, pitch: cam.pitch, fog_color: [c[0], c[1], c[2], mood.on as i32 as f32], haze_color: mood.mood.haze_color, haze: [mood.mood.haze_density, mood.mood.haze_start] }));
        ctx.draw(0, self.count, 1);
    }
}
