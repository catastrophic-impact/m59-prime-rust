// Monsters, people and items as camera-facing sprites. Port of the core of packages/render/src/objectsView.ts + objectLighting.ts.
use super::{sprites::{self, Part}, xlat::Xlats};
use crate::{formats::{bgf, palette, roo}, game::{Game, Thing}};
use miniquad::*;
use std::collections::HashMap;
const VERT: &str = r#"#version 120
attribute vec2 pos;
uniform vec3 eye; uniform vec2 dir; uniform vec4 proj; uniform vec2 pitch; uniform vec3 at; uniform vec4 box;
varying vec2 vUv; varying float vDepth;
void main() {
  vUv = pos;
  float side = box.x + pos.x * box.z;
  vec3 d = at + vec3(-dir.y * side, dir.x * side, box.y - pos.y * box.w) - eye;
  float ahead = d.x * dir.x + d.y * dir.y;
  float depth = ahead * pitch.x + d.z * pitch.y;
  float up = d.z * pitch.x - ahead * pitch.y;
  vDepth = depth;
  gl_Position = vec4((d.y * dir.x - d.x * dir.y) * proj.x, up * proj.y, depth * proj.z + proj.w, depth);
}"#;
const FRAG: &str = r#"#version 120
uniform sampler2D tex; uniform vec4 bright; uniform float fogEnd; uniform vec4 fogColor; uniform vec3 hazeColor; uniform vec3 haze;
varying vec2 vUv; varying float vDepth;
void main() {
  vec4 c = texture2D(tex, vUv);
  if (c.a < 0.5) discard;
  float fog = clamp((fogEnd - vDepth) / fogEnd, 0.0, 1.0);
  if (haze.z > 0.5) {   // the glow pass: only what shines, by brightness
    float glow = bright.a < 0.0 || haze.z < 1.5 ? 0.0 : smoothstep(0.55, 0.95, max(c.r, max(c.g, c.b)));
    gl_FragColor = vec4(c.rgb * glow * fog, 1.0); return;
  }
  if (bright.a < 0.0) { gl_FragColor = vec4(bright.rgb, 1.0); return; }   // the target halo: the shape in one colour
  vec3 lit = c.rgb * bright.rgb;
  if (fogColor.a > 0.5) {
    lit = mix(fogColor.rgb, lit, fog);
    if (fogEnd < 1e11) lit = mix(lit, hazeColor, min(0.85, 1.0 - exp(-haze.x * max(0.0, vDepth - haze.y))));
  } else lit *= fog;
  gl_FragColor = vec4(lit, bright.a);
}"#;
/// objectsView.ts "shadows under figures": a soft dark disc on the floor, darkest in the middle
const SHADOW_VERT: &str = r#"#version 120
attribute vec2 pos;
uniform vec3 eye; uniform vec2 dir; uniform vec4 proj; uniform vec2 pitch; uniform vec4 at; uniform vec4 axis;
varying vec2 vUv;
void main() {
  vUv = pos * 2.0 - 1.0;
  vec3 d = at.xyz + vec3((axis.xy * vUv.x * axis.z + vec2(-axis.y, axis.x) * vUv.y * axis.w) * at.w, 0.0) - eye;
  float ahead = d.x * dir.x + d.y * dir.y;
  float depth = ahead * pitch.x + d.z * pitch.y;
  float up = d.z * pitch.x - ahead * pitch.y;
  gl_Position = vec4((d.y * dir.x - d.x * dir.y) * proj.x, up * proj.y, depth * proj.z + proj.w, depth);
}"#;
const SHADOW_FRAG: &str = r#"#version 120
varying vec2 vUv;
void main() {
  float a = 0.65 * (1.0 - smoothstep(0.2, 1.0, length(vUv)));
  if (a < 0.004) discard;
  gl_FragColor = vec4(0.0, 0.0, 0.0, a);
}"#;
/// at: the disc's middle and its radius, in client fine units
#[repr(C)] struct ShadowUniforms { eye: [f32; 3], dir: [f32; 2], proj: [f32; 4], pitch: [f32; 2], at: [f32; 4], axis: [f32; 4] }
/// Who stands on the floor and casts one: players, what can be attacked or picked up, NPCs
const CASTS_SHADOW: u32 = 0x4 | 0x8 | 0x10 | 0x2000;
#[repr(C)] struct Uniforms { eye: [f32; 3], dir: [f32; 2], proj: [f32; 4], pitch: [f32; 2], at: [f32; 3], quad: [f32; 4], bright: [f32; 4], fog_end: f32, fog_color: [f32; 4], haze_color: [f32; 3], haze: [f32; 3] }
struct Picture { tex: TextureId, c: sprites::Composite }
/// primeGroup.ts primeFriendly: someone in our group, or an innocent player while our safety is on, is outlined green
fn halo_rgb(g: &crate::game::Game, o: &crate::wire::Object) -> [f32; 3] {
    let safe = g.prefs.map_or(true, |p| p & 1 == 0);
    if g.group.has(o.id) || safe && o.flags & 0x4 != 0 && o.name_color & 0xffffff == 0xffffff { return [0.0, 1.0, 0.0]; }
    [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]][crate::settings::num("haloColor") as usize]
}
/// objectsView.ts HALO_GROW: how far the target's outline reaches past the sprite, in fine units times the bitmap's shrink
const HALO_GROW: f64 = 64.0;
/// A light from an object, in client fine units. It reaches scale / 2; a highlight light (signs) is small and has no falloff on floors.
pub struct Light { pub x: f64, pub y: f64, pub z: f64, pub scale: f64, pub rgb: [f64; 3], pub highlight: bool, pub still: bool }
/// objectLighting.ts flicker: how bright a flame is right now, 0.85..1, shifted by the object's id so torches don't flicker together
fn flicker(id: u32, ms: f64) -> f64 {
    let (t, p) = (ms / 1000.0, id.wrapping_mul(2654435761) as f64 / 4294967296.0 * std::f64::consts::TAU);
    0.925 + 0.075 * ((t * 31.4 + p).sin() * 0.5 + (t * 47.1 + p * 3.1).sin() * 0.3 + (t * 69.7 + p * 5.3).sin() * 0.2)
}
/// Floor height under the object minus water depth, hanging from the ceiling, or hovering
fn ground(room: &roo::Room, clock: f64, t: &Thing, height: f64) -> f64 {
    let Some(s) = room.sector_at(t.x, t.y).filter(|&s| s != 0).map(|s| &room.sectors[s as usize - 1]) else { return 0.0 };
    let f = t.info.flags;
    if f & 0x100 != 0 { return s.ceiling_at(t.x, t.y) - height; }
    if f & 0x10000 != 0 && f & 0x4 == 0 { return s.floor_at(t.x, t.y) + 64.0 + 64.0 * (clock * std::f64::consts::TAU / 2000.0).sin(); }
    s.floor_at(t.x, t.y) - DEPTHS[(s.flags & roo::sf::DEPTH_MASK) as usize]
}
pub struct Label { pub id: u32, pub text: String, pub color: u32, pub x: f64, pub y: f64, pub z: f64 }
pub struct Objects {
    assets: String, xl: Xlats, solid: Pipeline, clear: Pipeline, shadow: Pipeline, quad: Bindings,
    bgfs: HashMap<u32, Option<bgf::Bgf>>, pictures: HashMap<String, Option<Picture>>,
    last: std::time::Instant, clock: f64, pub labels: Vec<Label>, pub tops: HashMap<u32, (f64, f64, f64)>, pub target: Option<u32>,
    /// where each thing was drawn: id, screen box (left, top, right, bottom), depth; for clicking on them
    pub picks: Vec<(u32, [f32; 4], f32)>,
    /// what this frame drew, for the glow pass
    drawn: Vec<(f64, String, Uniforms)>,
}
pub struct Camera { pub eye: [f32; 3], pub dir: [f32; 2], pub proj: [f32; 4], pub pitch: [f32; 2] }
const DEPTHS: [f64; 4] = [0.0, 1024.0 / 5.0, 2048.0 / 5.0, 3072.0 / 5.0];
fn light_index(sector: f64, viewer: f64, ambient: f64, offset: f64) -> f64 {
    let idx = if sector > 127.0 { (((8.0 * viewer + ambient).min(255.0) + sector - 192.0) * 64.0 / 256.0).trunc() } else { ((16.0 * viewer).min(255.0) * 64.0 / 256.0).floor() + (sector / 2.0).floor() };
    (idx + offset).clamp(0.0, 63.0)
}
pub(super) fn brightness(p: (f64, f64, f64), sector: f64, viewer: f64, ambient: f64, lights: &[Light], offset: f64) -> [f32; 3] {
    let (mut best, mut near) = (255.0 * 14000.0 / 255.0 + 4000.0, None);
    for l in lights {
        let d = ((p.0 - l.x).powi(2) + (p.1 - l.y).powi(2) + (p.2 - l.z).powi(2)).sqrt() / (l.scale / 2.0);
        if d < best { best = d; near = Some(l); }
    }
    let add = 239.0 * (1.0 - best).max(0.0);
    let grey = (light_index(sector, viewer, ambient, offset) * 239.0 / 64.0).floor();
    match near {
        None => [((grey + add).min(239.0) / 255.0) as f32; 3],
        Some(l) => l.rgb.map(|c| ((grey.min(239.0) + add * c / 239.0).min(239.0) / 255.0) as f32),
    }
}
impl Objects {
    pub fn new(ctx: &mut dyn RenderingBackend, assets: &str, pal: &palette::Palette) -> Result<Objects, String> {
        let u = |n: &str, t| UniformDesc::new(n, t);
        let shader = ctx.new_shader(ShaderSource::Glsl { vertex: VERT, fragment: FRAG }, ShaderMeta { images: vec!["tex".into()], uniforms: UniformBlockLayout { uniforms: vec![
            u("eye", UniformType::Float3), u("dir", UniformType::Float2), u("proj", UniformType::Float4), u("pitch", UniformType::Float2), u("at", UniformType::Float3), u("box", UniformType::Float4), u("bright", UniformType::Float4), u("fogEnd", UniformType::Float1), u("fogColor", UniformType::Float4), u("hazeColor", UniformType::Float3), u("haze", UniformType::Float3)] } }).map_err(|e| e.to_string())?;
        let attrs = [VertexAttribute::new("pos", VertexFormat::Float2)];
        let solid = ctx.new_pipeline(&[BufferLayout::default()], &attrs, shader, PipelineParams { depth_test: Comparison::LessOrEqual, depth_write: true, ..Default::default() });
        // miniquad switches the depth test off with depth_write: the see-through ones and the shadows write too, or they would show through walls
        let clear = ctx.new_pipeline(&[BufferLayout::default()], &attrs, shader, PipelineParams { depth_test: Comparison::LessOrEqual, depth_write: true,
            color_blend: Some(BlendState::new(Equation::Add, BlendFactor::Value(BlendValue::SourceAlpha), BlendFactor::OneMinusValue(BlendValue::SourceAlpha))), ..Default::default() });
        let shader = ctx.new_shader(ShaderSource::Glsl { vertex: SHADOW_VERT, fragment: SHADOW_FRAG }, ShaderMeta { images: vec![], uniforms: UniformBlockLayout { uniforms: vec![
            u("eye", UniformType::Float3), u("dir", UniformType::Float2), u("proj", UniformType::Float4), u("pitch", UniformType::Float2), u("at", UniformType::Float4), u("axis", UniformType::Float4)] } }).map_err(|e| e.to_string())?;
        let shadow = ctx.new_pipeline(&[BufferLayout::default()], &attrs, shader, PipelineParams { depth_test: Comparison::LessOrEqual, depth_write: true,
            color_blend: Some(BlendState::new(Equation::Add, BlendFactor::Value(BlendValue::SourceAlpha), BlendFactor::OneMinusValue(BlendValue::SourceAlpha))), ..Default::default() });
        let v: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let quad = Bindings { vertex_buffers: vec![ctx.new_buffer(BufferType::VertexBuffer, BufferUsage::Immutable, BufferSource::slice(&v))], index_buffer: ctx.new_buffer(BufferType::IndexBuffer, BufferUsage::Immutable, BufferSource::slice(&[0u32, 1, 2, 0, 2, 3])), images: vec![] };
        Ok(Objects { assets: assets.into(), xl: Xlats::new(&pal.rgb, std::fs::read(format!("{assets}/lightpal.bin")).ok()), solid, clear, shadow, quad,
            bgfs: HashMap::new(), pictures: HashMap::new(), last: std::time::Instant::now(), clock: 0.0, labels: vec![], tops: HashMap::new(), target: None, picks: vec![], drawn: vec![] })
    }
    fn load(&mut self, g: &Game, res: u32) {
        let assets = &self.assets;
        self.bgfs.entry(res).or_insert_with(|| {
            let p = format!("{assets}/{}", g.name(res).to_lowercase());
            match std::fs::read(&p).map_err(|e| e.to_string()).and_then(|d| bgf::parse(&d)) { Ok(b) => Some(b), Err(e) => { eprintln!("picture {p}: {e}"); None } }
        });
    }
    /// The lights of the objects in the room, at most 32: the ones nearest the viewer (objectsView.ts lights)
    pub fn lights(&mut self, g: &Game, room: &roo::Room) -> Vec<Light> {
        let mut out = vec![];
        for (&id, t) in &g.things {
            let l = &t.info.light; if l.color == 0 || l.intensity == 0 { continue; }
            self.load(g, t.info.icon);
            let top = self.bgfs.get(&t.info.icon).and_then(|b| b.as_ref()).and_then(|b| sprites::frame_for(b, 0, 0).map(|(_, m)| 16.0 * m.height as f64 / b.shrink as f64 - m.y_offset as f64 * 4.0)).unwrap_or(0.0);
            let highlight = l.flags & 0xa == 0xa;
            let mut scale = (l.intensity as f64 * 14000.0 / 255.0 + 4000.0) * if highlight { 0.1 } else { 1.0 };
            let mut rgb = [10, 5, 0].map(|sh: u32| (((l.color >> sh) & 31) * 255 / 31) as f64);
            let [r, gr, b] = rgb;
            if crate::settings::on("enhanced") && r >= gr && gr >= b && r > 0.0 && r >= 1.5 * b + 40.0 { let f = flicker(id, self.clock); rgb = rgb.map(|c| c * f); scale *= 0.97 + 0.03 * f; }
            out.push(Light { x: t.x, y: t.y, z: ground(room, self.clock, t, 0.0) + t.fly + top, scale, rgb, highlight, still: t.motion.is_none() && id < crate::pets::PET_ID && t.info.flags & 0x10000 == 0 });
        }
        if out.len() > 32 { let d = |l: &Light| (l.x - g.x).hypot(l.y - g.y); out.sort_by(|a, b| d(a).total_cmp(&d(b))); out.truncate(32); }
        // the targeting light: red, on the floor under the target, ahead of the others
        if let Some((_, t)) = self.target.filter(|t| *t != g.me && crate::settings::on("targetLight")).and_then(|id| g.things.get_key_value(&id)).filter(|t| t.1.info.drawing != 5) {
            out.insert(0, Light { x: t.x, y: t.y, z: ground(room, self.clock, t, 0.0), scale: 1800.0, rgb: halo_rgb(g, &t.info).map(|c| c as f64 * 255.0), highlight: true, still: false });
            out.truncate(32);
        }
        out
    }
    /// Draws every object in the room into the current pass and notes where the name labels go.
    pub fn draw(&mut self, ctx: &mut dyn RenderingBackend, g: &mut Game, room: &roo::Room, lights: &[Light], pal: &palette::Palette, cam: &Camera, mood: &super::moods::Frame, sun: &super::sunmap::Sun) {
        let (fog_color, haze_color, haze) = ({ let c = mood.mood.fog_color; [c[0], c[1], c[2], mood.on as i32 as f32] }, mood.mood.haze_color, [mood.mood.haze_density, mood.mood.haze_start, 0.0]);
        let dt = self.last.elapsed().as_secs_f64() * 1000.0; self.last = std::time::Instant::now(); self.clock += dt;
        if self.pictures.len() > 2048 { for p in self.pictures.drain().filter_map(|p| p.1) { ctx.delete_texture(p.tex); } }
        let ids: Vec<u32> = g.things.keys().copied().collect();
        for id in &ids {
            let t = &g.things[id];
            let res: Vec<u32> = std::iter::once(t.info.icon).chain(t.look().overlays.iter().map(|o| o.icon)).collect();
            for r in res { self.load(g, r); }
            let groups = |r: u32| self.bgfs.get(&r).and_then(|b| b.as_ref()).map_or(0, |b| b.groups.len() as i32);
            let t = g.things.get_mut(id).unwrap(); let icon = t.info.icon;
            let look = t.look_mut(); look.anim.step(groups(icon), dt);
            for o in &mut look.overlays { let n = groups(o.icon); o.anim.step(n, dt); }
        }
        self.labels.clear(); self.picks.clear(); self.tops.clear();
        let (sw, sh) = window::screen_size();
        let mut draws: Vec<(f64, String, Uniforms)> = vec![];
        let mut halo = None;
        let mut shadows: Vec<ShadowUniforms> = vec![];
        let enhanced = crate::settings::on("enhanced");
        for (&id, t) in &g.things {
            let kind = t.info.drawing; if id == g.me || kind == 5 { continue; }
            let Some(Some(base)) = self.bgfs.get(&t.info.icon) else { continue };
            let to_viewer = ((cam.eye[1] as f64 - t.y).atan2(cam.eye[0] as f64 - t.x) * 4096.0 / std::f64::consts::TAU).round() as i32;
            let angle = (t.angle - to_viewer) & 4095;
            let look = t.look();
            let frame = |b: &bgf::Bgf, grp: i32| sprites::frame_for(b, angle, grp).map_or(-1, |f| f.0 as i64);
            let mut parts = vec![];
            let mut key = format!("{}:{}:{}:{}:{}", t.info.icon, look.anim.group, frame(base, look.anim.group), look.translation, kind);
            for o in &look.overlays {
                let Some(Some(b)) = self.bgfs.get(&o.icon) else { continue };
                key += &format!("|{}:{}:{}:{}:{}", o.icon, o.anim.group, frame(b, o.anim.group), o.translation, o.hotspot);
                parts.push(Part { bgf: b, group: o.anim.group, translation: o.translation, hotspot: o.hotspot as i32 });
            }
            let pic = self.pictures.entry(key.clone()).or_insert_with(|| {
                let c = sprites::composite(&Part { bgf: base, group: look.anim.group, translation: look.translation, hotspot: 0 }, &parts, angle, if kind == 9 || kind == 10 { 0x31 } else { 0 }, kind == 10, &self.xl)?;
                if c.width <= 0 || c.height <= 0 { return None; }
                let mut rgba = Vec::with_capacity(c.pixels.len() * 4);
                for &i in &c.pixels { let k = i as usize * 3; rgba.extend_from_slice(&[pal.rgb[k], pal.rgb[k + 1], pal.rgb[k + 2], if i == bgf::TRANSPARENT_INDEX { 0 } else { 255 }]); }
                let tex = ctx.new_texture_from_data_and_format(&rgba, TextureParams { width: c.width as u32, height: c.height as u32, min_filter: FilterMode::Nearest, mag_filter: FilterMode::Nearest, ..Default::default() });
                Some(Picture { tex, c })
            });
            let Some(Picture { c, .. }) = pic else { continue };
            let z = ground(room, self.clock, t, c.height_fine) + t.fly;
            self.tops.insert(id, (t.x, t.y, z + c.base_top.max(c.top)));
            let k = t.scale; let (left, top, wide, high) = (c.left * k, c.top * k, c.width_fine * k, c.height_fine * k);
            let sector = room.sector_at(t.x, t.y).filter(|&s| s != 0).map_or(0.0, |s| room.sectors[s as usize - 1].light as f64);
            let (viewer, ambient) = (g.player_light as f64, g.ambient as f64);
            let flash = if t.info.flags & 0x40000 != 0 { (32.0 * (self.clock * std::f64::consts::TAU / 1000.0).sin()).floor() } else { 0.0 };
            let mut in_sun = 0.0;
            let rgb = if t.bright { [1.0; 3] } else if kind == 4 { [0.0; 3] } else {
                // a mood's tint, and under open sky the sun on the figure: more from in front, less backlit
                let sky = room.sector_at(t.x, t.y).filter(|&s| s != 0).map_or(false, |s| room.sectors[s as usize - 1].ceiling_type == 0);
                let lit = 1.0 - mood.shadow * (1.0 - sun.at(t.x, t.y));
                if mood.on && sky && mood.sun_dir[2] > 0.0 { in_sun = lit; }
                let (vx, vy) = (cam.eye[0] - t.x as f32, cam.eye[1] - t.y as f32);
                let front = (vx * mood.sun_dir[0] + vy * mood.sun_dir[1]) / vx.hypot(vy).max(1.0);
                mood.light(brightness((t.x, t.y, z), sector, viewer, ambient, lights, flash), sky, 0.6 + 0.3 * front, lit)
            };
            let alpha = match kind { 1 => 0.25, 3 => 0.75, 2 | 7 | 8 | 11 => 0.5, _ => 1.0 };
            let fog_end = if t.bright { 1e12 } else if sector <= 127.0 { 16384.0 + sector * 1024.0 + viewer * 64.0 } else { 32768.0 + (sector - 192.0).max(0.0) * 1024.0 + viewer * 64.0 + ambient * 1024.0 };
            let f = t.info.flags;
            if enhanced && f & CASTS_SHADOW != 0 && f & 0x100 == 0 && t.fly == 0.0 && !t.bright && kind != 4 && alpha > 0.6 {
                let r = (c.width_fine * 0.42).clamp(64.0, 480.0) * k;
                // standing in the sun, it falls away from it, longer as the sun sinks
                let (mut at, mut axis) = ([t.x as f32, t.y as f32, z as f32 + 2.0, r as f32], [1.0, 0.0, 1.0, 1.0]);
                let horiz = mood.sun_dir[0].hypot(mood.sun_dir[1]);
                if in_sun > 0.05 && mood.sun_dir[2] > 0.05 && horiz > 1e-3 {
                    let long = 1.0 + in_sun * ((horiz / mood.sun_dir[2]).min(3.0) - 1.0) * 0.6;
                    let (ax, ay) = (-mood.sun_dir[0] / horiz, -mood.sun_dir[1] / horiz);
                    at[0] += ax * r as f32 * (long - 1.0); at[1] += ay * r as f32 * (long - 1.0);
                    axis = [ax, ay, long, 0.85];
                }
                shadows.push(ShadowUniforms { eye: cam.eye, dir: cam.dir, proj: cam.proj, pitch: cam.pitch, at, axis });
            }
            let dist = (t.x - cam.eye[0] as f64).hypot(t.y - cam.eye[1] as f64);
            let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN]; let mut near = f32::MAX;
            for (side, up) in [(left, top), (left + wide, top), (left, top - high), (left + wide, top - high)] {
                let d = [t.x as f32 - cam.dir[1] * side as f32 - cam.eye[0], t.y as f32 + cam.dir[0] * side as f32 - cam.eye[1], (z + up) as f32 - cam.eye[2]];
                let ahead = d[0] * cam.dir[0] + d[1] * cam.dir[1];
                let (depth, u) = (ahead * cam.pitch[0] + d[2] * cam.pitch[1], d[2] * cam.pitch[0] - ahead * cam.pitch[1]);
                if depth < 16.0 { near = f32::MAX; break; }
                let (px, py) = (((d[1] * cam.dir[0] - d[0] * cam.dir[1]) * cam.proj[0] / depth + 1.0) / 2.0 * sw, (1.0 - u * cam.proj[1] / depth) / 2.0 * sh);
                b = [b[0].min(px), b[1].min(py), b[2].max(px), b[3].max(py)]; near = near.min(depth);
            }
            if near < f32::MAX && (id < crate::pets::PET_ID || crate::critters::is(id)) && g.room.as_ref().map_or(true, |rm| [0.5, 0.9].iter().any(|k| rm.line_of_sight((g.x, g.y, g.z + 768.0), (t.x, t.y, z + c.top - c.height_fine * (1.0 - k))))) { self.picks.push((id, b, near)); }
            let mob = f & 0x8 != 0 && f & 0x4 == 0;
            if (f & 0x1 != 0 || mob) && (f & 0x2 != 0 || dist < 15.0 * 1024.0) {
                self.labels.push(Label { id, text: g.name(t.info.name), color: if mob { 0xffffff } else { t.info.name_color & 0xffffff }, x: t.x, y: t.y, z: z + c.base_top.max(c.top) });
            }
            if !t.name.is_empty() && dist < 10.0 * 1024.0 { self.labels.push(Label { id, text: t.name.clone(), color: 0xb8c8a0, x: t.x, y: t.y, z: z + top }); }
            if self.target == Some(id) {
                // behind the sprite, so only what reaches past it shows
                let grow = HALO_GROW / base.shrink as f64;
                let k = (rgb[0].max(rgb[1]).max(rgb[2]) * 2.0).min(1.0);
                halo = Some((-1.0, key.clone(), Uniforms { eye: cam.eye, dir: cam.dir, proj: cam.proj, pitch: cam.pitch, at: [t.x as f32 + cam.dir[0] * 8.0, t.y as f32 + cam.dir[1] * 8.0, z as f32],
                    quad: [(c.left - grow) as f32, (c.top + grow) as f32, (c.width_fine + 2.0 * grow) as f32, (c.height_fine + 2.0 * grow) as f32], bright: { let c = halo_rgb(g, &t.info); [k * c[0], k * c[1], k * c[2], -1.0] }, fog_end: fog_end as f32, fog_color, haze_color, haze }));
            }
            draws.push((if alpha < 1.0 { dist } else { -1.0 }, key, Uniforms { eye: cam.eye, dir: cam.dir, proj: cam.proj, pitch: cam.pitch, at: [t.x as f32, t.y as f32, z as f32],
                quad: [left as f32, top as f32, wide as f32, high as f32], bright: [rgb[0], rgb[1], rgb[2], alpha], fog_end: fog_end as f32, fog_color, haze_color, haze: [haze[0], haze[1], if t.info.light.color != 0 && t.info.light.intensity != 0 || crate::effects::is_shot(id) { 0.25 } else { 0.0 }] }));
        }
        // solid ones first, then the see-through ones from far to near
        draws.sort_by(|a, b| (a.0 >= 0.0).cmp(&(b.0 >= 0.0)).then(b.0.total_cmp(&a.0)));
        // after the solid sprites, before the see-through ones
        if let Some(h) = halo { let i = draws.iter().position(|d| d.0 >= 0.0).unwrap_or(draws.len()); draws.insert(i, h); }
        // the shadows lie on what is solid and under what is see-through
        let split = draws.iter().position(|d| d.0 >= 0.0).unwrap_or(draws.len());
        for (i, (d, key, u)) in draws.iter().enumerate() {
            if i == split { self.draw_shadows(ctx, &shadows); }
            let Some(Some(p)) = self.pictures.get(key) else { continue };
            ctx.apply_pipeline(if *d < 0.0 { &self.solid } else { &self.clear });
            self.quad.images = vec![p.tex];
            ctx.apply_bindings(&self.quad);
            ctx.apply_uniforms(UniformsSource::table(u));
            ctx.draw(0, 6, 1);
        }
        if split == draws.len() { self.draw_shadows(ctx, &shadows); }
        self.drawn = draws;
    }
    pub fn draw_glow(&mut self, ctx: &mut dyn RenderingBackend) {
        for (d, key, u) in &mut self.drawn {
            let Some(Some(p)) = self.pictures.get(key) else { continue };
            u.haze[2] = if u.haze[2] > 0.0 { 2.0 } else { 1.0 };
            ctx.apply_pipeline(if *d < 0.0 { &self.solid } else { &self.clear });
            self.quad.images = vec![p.tex];
            ctx.apply_bindings(&self.quad);
            ctx.apply_uniforms(UniformsSource::table(u));
            ctx.draw(0, 6, 1);
        }
    }
    fn draw_shadows(&mut self, ctx: &mut dyn RenderingBackend, shadows: &[ShadowUniforms]) {
        if shadows.is_empty() { return; }
        ctx.apply_pipeline(&self.shadow);
        self.quad.images.clear();
        ctx.apply_bindings(&self.quad);
        for u in shadows {
            ctx.apply_uniforms(UniformsSource::table(u));
            ctx.draw(0, 6, 1);
        }
    }
}
