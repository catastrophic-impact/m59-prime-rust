// The sky: the D3D client's skybox from a six-face .bsf (port of skybox.ts + bsf.ts) and the sun and moon on it (port of skyOverlays.ts). Drawn first, without depth, light or fog.
use super::objects::Camera;
use crate::{formats::{bgf, inflate, palette}, game::Game};
use miniquad::*;
use std::collections::HashMap;

const VERT: &str = r#"#version 120
attribute vec2 corner;
uniform vec3 origin; uniform vec3 across; uniform vec3 down; uniform vec2 dir; uniform vec4 proj; uniform vec2 pitch; uniform float inset;
varying vec2 vUv;
void main() {
  vUv = mix(vec2(inset), vec2(1.0 - inset), corner);
  vec3 d = origin + across * corner.x + down * corner.y;
  float ahead = d.x * dir.x + d.y * dir.y;
  float depth = ahead * pitch.x + d.z * pitch.y;
  float up = d.z * pitch.x - ahead * pitch.y;
  gl_Position = vec4((d.y * dir.x - d.x * dir.y) * proj.x, up * proj.y, depth * proj.z + proj.w, depth);
}"#;
const FRAG: &str = r#"#version 120
uniform sampler2D tex; uniform vec3 tint; varying vec2 vUv;
void main() {
  vec4 c = texture2D(tex, vUv);
  if (c.a < 0.5) discard;
  gl_FragColor = vec4(c.rgb * tint, c.a);
}"#;
#[repr(C)] struct Uniforms { origin: [f32; 3], across: [f32; 3], down: [f32; 3], dir: [f32; 2], proj: [f32; 4], pitch: [f32; 2], inset: f32, tint: [f32; 3] }

/// per face of the box: corner 0, 1 (below it) and 3 (beside it), in client axes (x east, y south, z up). Order as in the .bsf: north, bottom, south, west, east, top.
const D: f32 = 75000.0; const H: f32 = 37000.0;
const FACES: [[[f32; 3]; 3]; 6] = [
    [[D, -D, H], [D, -D, -H], [-D, -D, H]],
    [[-D, D, -H], [-D, -D, -H], [D, D, -H]],
    [[-D, D, H], [-D, D, -H], [D, D, H]],
    [[-D, -D, H], [-D, -D, -H], [-D, D, H]],
    [[D, D, H], [D, D, -H], [D, -D, H]],
    [[-D, -D, H], [-D, D, H], [D, -D, H]],
];
fn box_for(background: &str) -> Option<&'static str> {
    let n = background.to_lowercase();
    [("skya.bgf", "skya.bsf"), ("skyb.bgf", "skyb.bsf"), ("skyc.bgf", "skyc.bsf"), ("skyd.bgf", "skyd.bsf"), ("redsky", "redsky.bsf")].into_iter().find(|(k, _)| n.contains(k)).map(|k| k.1)
}

pub struct Sky { assets: String, pipe: Pipeline, bind: Bindings, name: String, faces: Vec<TextureId>, bgfs: HashMap<String, Option<bgf::Bgf>>, textures: HashMap<(String, usize), TextureId>, last: std::time::Instant }
impl Sky {
    pub fn new(ctx: &mut dyn RenderingBackend, assets: &str) -> Result<Sky, String> {
        let u = |n: &str, t| UniformDesc::new(n, t);
        let shader = ctx.new_shader(ShaderSource::Glsl { vertex: VERT, fragment: FRAG }, ShaderMeta { images: vec!["tex".into()], uniforms: UniformBlockLayout { uniforms: vec![
            u("origin", UniformType::Float3), u("across", UniformType::Float3), u("down", UniformType::Float3), u("dir", UniformType::Float2), u("proj", UniformType::Float4), u("pitch", UniformType::Float2), u("inset", UniformType::Float1), u("tint", UniformType::Float3)] } }).map_err(|e| e.to_string())?;
        let pipe = ctx.new_pipeline(&[BufferLayout::default()], &[VertexAttribute::new("corner", VertexFormat::Float2)], shader, PipelineParams::default());
        let quad: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let white = ctx.new_texture_from_rgba8(1, 1, &[255; 4]);
        let bind = Bindings { vertex_buffers: vec![ctx.new_buffer(BufferType::VertexBuffer, BufferUsage::Immutable, BufferSource::slice(&quad))], index_buffer: ctx.new_buffer(BufferType::IndexBuffer, BufferUsage::Immutable, BufferSource::slice(&[0u32, 1, 2, 0, 2, 3])), images: vec![white] };
        Ok(Sky { assets: assets.into(), pipe, bind, name: String::new(), faces: vec![], bgfs: HashMap::new(), textures: HashMap::new(), last: std::time::Instant::now() })
    }
    fn load(&mut self, ctx: &mut dyn RenderingBackend, name: &str) {
        self.name = name.into();
        for t in self.faces.drain(..) { ctx.delete_texture(t); }
        if name.is_empty() { return; }
        match std::fs::read(format!("{}/{name}", self.assets)).map_err(|e| e.to_string()).and_then(|d| faces(&d)) {
            Ok(images) => for (w, h, rgba) in images { self.faces.push(ctx.new_texture_from_data_and_format(&rgba, TextureParams { width: w, height: h, min_filter: FilterMode::Linear, mag_filter: FilterMode::Linear, ..Default::default() })); },
            Err(e) => eprintln!("sky {name}: {e}"),
        }
    }
    pub fn draw(&mut self, ctx: &mut dyn RenderingBackend, g: &mut Game, pal: &palette::Palette, cam: &Camera, mood: &super::moods::Frame, gain: f32) {
        let tint = if mood.on { mood.mood.sky_tint.map(|c| c * mood.mood.sky_brightness * gain) } else { [gain; 3] };
        let want = box_for(&g.name(g.background)).unwrap_or("");
        if want != self.name { self.load(ctx, want); }
        let dt = self.last.elapsed().as_secs_f64() * 1000.0; self.last = std::time::Instant::now();
        ctx.apply_pipeline(&self.pipe);
        let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let u = |origin, across, down, inset| Uniforms { origin, across, down, dir: cam.dir, proj: cam.proj, pitch: cam.pitch, inset, tint };
        for (t, f) in self.faces.iter().zip(FACES) {
            self.bind.images[0] = *t;
            ctx.apply_bindings(&self.bind);
            ctx.apply_uniforms(UniformsSource::table(&u(f[0], sub(f[2], f[0]), sub(f[1], f[0]), 0.001)));
            ctx.draw(0, 6, 1);
        }
        // the sun and the moon (boverlay.c): a bitmap pixel spans 1/512 of a radian, height is pixels above the horizon
        for o in g.bg_overlays.values_mut() {
            let file = g.rsc.get(&(o.icon as i32)).cloned().unwrap_or_default().to_lowercase();
            let assets = &self.assets;
            let Some(b) = self.bgfs.entry(file.clone()).or_insert_with(|| std::fs::read(format!("{assets}/{file}")).ok().and_then(|d| bgf::parse(&d).ok())) else { continue };
            o.anim.step(b.groups.len() as i32, dt);
            if o.height >= 0x8000 { continue; }   // a negative height from Kod: below the horizon
            let i = if b.groups.is_empty() { 0 } else { b.groups[o.anim.group.max(0) as usize % b.groups.len()].first().copied().unwrap_or(0) as usize };
            let Some(m) = b.bitmaps.get(i) else { continue };
            let t = *self.textures.entry((file, i)).or_insert_with(|| {
                let mut rgba = Vec::with_capacity(m.pixels.len() * 4);
                for &p in &m.pixels { let k = p as usize * 3; rgba.extend_from_slice(&[pal.rgb[k], pal.rgb[k + 1], pal.rgb[k + 2], if p == bgf::TRANSPARENT_INDEX { 0 } else { 255 }]); }
                ctx.new_texture_from_data_and_format(&rgba, TextureParams { width: m.width as u32, height: m.height as u32, min_filter: FilterMode::Nearest, mag_filter: FilterMode::Nearest, ..Default::default() })
            });
            let az = o.angle as f32 * std::f32::consts::TAU / 4096.0;
            let el = (o.height as f32 / 512.0).atan();
            let far = 100000.0;
            let (w, h) = (m.width as f32 * far / 512.0, m.height as f32 * far / 512.0);
            let (right, up) = ([-cam.dir[1], cam.dir[0], 0.0], [-cam.dir[0] * cam.pitch[1], -cam.dir[1] * cam.pitch[1], cam.pitch[0]]);
            let c = [el.cos() * az.cos() * far, el.cos() * az.sin() * far, el.sin() * far];
            let origin = [0, 1, 2].map(|k| c[k] - right[k] * w / 2.0 + up[k] * h / 2.0);
            self.bind.images[0] = t;
            ctx.apply_bindings(&self.bind);
            ctx.apply_uniforms(UniformsSource::table(&u(origin, right.map(|v| v * w), up.map(|v| -v * h), 0.0)));
            ctx.draw(0, 6, 1);
        }
    }
}
/// The six images of a .bsf as (width, height, RGBA): PNGs back to back, each 8-bit RGB or RGBA, not interlaced.
pub fn faces(d: &[u8]) -> Result<Vec<(u32, u32, Vec<u8>)>, String> { pngs(d, 6) }
pub fn pngs(mut d: &[u8], count: usize) -> Result<Vec<(u32, u32, Vec<u8>)>, String> {
    let mut out = vec![];
    while out.len() < count {
        if !d.starts_with(&[0x89, b'P', b'N', b'G', 13, 10, 26, 10]) { return Err("bad PNG signature".into()); }
        let (mut p, mut head, mut z) = (8, (0usize, 0usize, 0usize), vec![]);
        loop {
            let be = |i: usize| -> Result<usize, String> { Ok(u32::from_be_bytes(d.get(i..i + 4).ok_or("truncated PNG")?.try_into().unwrap()) as usize) };
            let len = be(p)?; let body = d.get(p + 8..p + 8 + len).ok_or("truncated PNG")?;
            match &d[p + 4..p + 8] {
                b"IHDR" => { if body[8] != 8 || (body[9] != 2 && body[9] != 6) || body[12] != 0 { return Err("unsupported PNG kind".into()); } head = (be(p + 8)?, be(p + 12)?, if body[9] == 2 { 3 } else { 4 }); }
                b"IDAT" => z.extend_from_slice(body),
                _ => {}
            }
            let end = &d[p + 4..p + 8] == b"IEND";
            p += 12 + len;
            if end { break; }
        }
        let (w, h, n) = head; let stride = w * n;
        let mut raw = inflate::zlib(&z)?;
        if raw.len() != (stride + 1) * h { return Err("PNG has the wrong size".into()); }
        let mut rgba = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            let row = y * (stride + 1);
            let filter = raw[row];
            for x in 0..stride {
                let i = row + 1 + x;
                let a = if x >= n { raw[i - n] as i32 } else { 0 };
                let b = if y > 0 { raw[i - stride - 1] as i32 } else { 0 };
                let c = if x >= n && y > 0 { raw[i - stride - 1 - n] as i32 } else { 0 };
                let add = match filter {
                    0 => 0, 1 => a, 2 => b, 3 => (a + b) / 2,
                    4 => { let q = a + b - c; let (pa, pb, pc) = ((q - a).abs(), (q - b).abs(), (q - c).abs()); if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c } }
                    _ => return Err("bad PNG filter".into()),
                };
                raw[i] = raw[i].wrapping_add(add as u8);
            }
            for px in raw[row + 1..row + 1 + stride].chunks(n) { rgba.extend_from_slice(&[px[0], px[1], px[2], if n == 4 { px[3] } else { 255 }]); }
        }
        out.push((w as u32, h as u32, rgba));
        d = &d[p..];
    }
    Ok(out)
}
