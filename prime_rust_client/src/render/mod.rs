// The 3D view, on OpenGL through miniquad: room geometry + the original client's lighting (a port of roomView.ts and the non-enhanced part of lighting.ts).
pub mod geometry; pub mod objects; pub mod sprites; pub mod sky; pub mod xlat; mod hands; mod post; mod outside; mod moods; mod sunmap; mod glow; mod enhance; mod weather; mod fireworks; mod ground; mod windows;
use crate::{formats::{bgf, palette, roo}, game::Game};
use geometry::{Anim, TexInfo};
use miniquad::*;
use std::collections::HashMap;

const VERT: &str = r#"#version 120
attribute vec3 pos; attribute vec2 uv; attribute float light; attribute vec3 shade; attribute vec3 surface; attribute vec4 sky; attribute vec2 mask; attribute vec4 fx;
varying vec2 vMask; varying vec4 vFx;
uniform vec3 eye; uniform vec2 dir; uniform vec4 proj; uniform vec2 sun; uniform float shadeAmount; uniform vec2 scroll; uniform vec2 pitch; uniform float moodOn;
varying vec3 vSurface; varying vec4 vSky;
varying vec2 vUv; varying float vLight; varying float vScale; varying float vDepth; varying vec3 vPos; varying vec2 vNormal;
void main() {
  vPos = pos; vNormal = shade.xy; vSurface = surface; vSky = sky; vMask = mask; vFx = fx;
  vUv = uv + scroll; vLight = light;
  float scale = 1024.0;
  if (shade.z > 0.5 && shadeAmount > 0.0 && moodOn < 0.5) {
    float ls = floor(dot(shade.xy * 1024.0, sun * 1024.0) / 1024.0);
    ls = floor((ls + 1024.0) / 2.0);
    scale = clamp((1024.0 - shadeAmount) + floor(ls * shadeAmount / 1024.0), 0.0, 1024.0);
  }
  vScale = scale;
  vec3 d = pos - eye;
  float ahead = d.x * dir.x + d.y * dir.y;
  float depth = ahead * pitch.x + d.z * pitch.y;
  float up = d.z * pitch.x - ahead * pitch.y;
  vDepth = depth;
  gl_Position = vec4((d.y * dir.x - d.x * dir.y) * proj.x, up * proj.y, depth * proj.z + proj.w, depth);
}"#;
const FRAG: &str = r#"#version 120
uniform sampler2D tex; uniform sampler2D sunMap; uniform float viewerLight; uniform float ambient;
uniform sampler2D aoMap; uniform vec4 aoRect; uniform float glowPass;
uniform sampler2D windowMap; uniform float windowGain; uniform float windowGlow; uniform float windowDaylight;
uniform vec3 eye; uniform float time; uniform vec4 season; uniform float waterOn; uniform vec3 waterSky; uniform vec3 waterGlint; uniform vec3 waterSunDir;
varying vec2 vMask; varying vec4 vFx;
float fxHash(vec2 i) { return fract(sin(dot(i, vec2(127.1, 311.7))) * 43758.5453); }
float fxNoise(vec2 p) {
  vec2 i = floor(p), f = fract(p);
  vec2 u = f * f * (3.0 - 2.0 * f);
  return mix(mix(fxHash(i), fxHash(i + vec2(1.0, 0.0)), u.x), mix(fxHash(i + vec2(0.0, 1.0)), fxHash(i + vec2(1.0, 1.0)), u.x), u.y);
}
// only greens and yellow-greens change with the season (season: on, 0 spring .. 3 winter, unused, snow lying)
vec3 seasonTint(vec3 c, vec2 wp, float grass) {
  vec3 l = pow(c, vec3(2.2));
  float g = max(l.g, 1e-4);
  float plant = clamp((l.g - l.b) / g * 2.0 - 0.3, 0.0, 1.0) * clamp(1.0 - (l.r - l.g) / g * 3.0, 0.0, 1.0);
  float lum = dot(l, vec3(0.3, 0.59, 0.11));
  float t = clamp(fxNoise(wp / 4096.0) * 1.3 - 0.15 + (lum - 0.1) * 2.0, 0.0, 1.0);
  vec3 o = l;
  if (season.y < 0.5) o = mix(l, l * vec3(0.94, 1.1, 0.88), plant);
  else if (season.y > 1.5 && season.y < 2.5) {
    vec3 fall = mix(vec3(0.62, 0.17, 0.04), mix(vec3(1.0, 0.42, 0.07), vec3(1.0, 0.75, 0.16), clamp(t * 2.0 - 1.0, 0.0, 1.0)), clamp(t * 2.0, 0.0, 1.0));
    o = mix(l, mix(fall * lum * 2.3, mix(l, vec3(0.95, 0.78, 0.4) * lum * 1.9, 0.6), grass), plant);
  } else if (season.y > 2.5) o = mix(l, mix(vec3(lum), vec3(1.12, 0.98, 0.74) * lum, 0.7) * 0.85, plant);
  return pow(max(o, vec3(0.0)), vec3(1.0 / 2.2));
}
vec2 wave(vec2 p, vec2 d, float k, float speed, float i) { d = normalize(d); return d * cos(dot(d, p) * k + time * speed + i * 1.7) / k; }
vec2 waterSlope(vec2 wp) {
  vec2 p = wp / 1024.0;
  return (wave(p, vec2(1.0, 0.4), 3.1, 1.3, 0.0) + wave(p, vec2(-0.6, 1.0), 4.7, 1.7, 1.0) + wave(p, vec2(0.2, -1.0), 6.3, 2.1, 2.0)
    + wave(p, vec2(-1.0, -0.3), 9.1, 2.6, 3.0) + wave(p, vec2(0.8, 0.9), 12.7, 3.3, 4.0) + wave(p, vec2(-0.3, 0.7), 17.3, 4.1, 5.0)) * 0.9;
}
uniform float moodOn; uniform vec3 sunDir; uniform vec3 sunColor; uniform vec4 moodAmbient; uniform vec3 fogColor; uniform vec3 hazeColor; uniform vec4 haze; uniform vec4 sunRect; uniform vec2 sunMix;
varying vec3 vSurface; varying vec4 vSky;
uniform vec4 lightPos[32]; uniform vec3 lightColor[32]; uniform float lightCount;
varying vec2 vUv; varying float vLight; varying float vScale; varying float vDepth; varying vec3 vPos; varying vec2 vNormal;
// shaded corners: how much of the sector light reaches here
float cornerLight() {
  if (vSurface.x > 0.5) {
    vec2 m = texture2D(aoMap, (vPos.xy - aoRect.xy) * aoRect.zw).rg;
    return 1.0 - 0.5 * (vSurface.x > 1.5 ? m.g : m.r);
  }
  float nearFloor = 1.0 - smoothstep(0.0, 320.0, vPos.z - vSurface.y);
  float nearCeiling = 1.0 - smoothstep(0.0, 320.0, vSurface.z - vPos.z);
  return 1.0 - 0.4 * max(nearFloor * nearFloor, nearCeiling * nearCeiling);
}
// soft highlights: a colour that would clip rolls off towards white, keeping its hue
vec3 softHighlight(vec3 base, vec3 c) {
  float m = max(c.r, max(c.g, c.b));
  float knee = max(0.8, max(base.r, max(base.g, base.b)));
  if (m <= knee) return c;
  float room = max(1.0 - knee, 1e-3);
  return c * ((knee + room * (1.0 - exp(-(m - knee) / room))) / m);
}
void main() {
  bool water = waterOn > 0.5 && vFx.y > 0.5;
  vec2 slope = water ? waterSlope(vPos.xy) : vec2(0.0);
  vec4 c = texture2D(tex, vUv + slope * 0.002);
  if (c.a < 0.5) discard;
  if (season.x > 0.5 && vFx.x > 0.5) c.rgb = seasonTint(c.rgb, vPos.xy, vFx.w);
  // snow lies on open floors, broken up a little
  if (season.w > 0.0 && vSky.w > 0.5 && vSurface.x > 0.5 && vSurface.x < 1.5 && !water)
    c.rgb = mix(c.rgb, vec3(0.88, 0.9, 0.94), clamp((vSky.z - 0.55) * 4.0, 0.0, 1.0) * clamp(season.w * 1.5, 0.0, 1.0) * mix(0.55, 1.0, fxNoise(vPos.xy / 900.0)) * 0.95);
  if (glowPass > 0.5) { gl_FragColor = vec4(0.0, 0.0, 0.0, 1.0); return; }
  float light = floor(vLight + 0.5);
  float idx;
  if (light > 127.0) {
    float raw = (min(255.0, floor(8.0 * viewerLight) + ambient) + light - 192.0) * 64.0 / 256.0;
    idx = sign(raw) * floor(abs(raw));
    if (vScale < 1023.5) idx = floor(vScale * idx / 1024.0);
  } else {
    idx = floor(min(255.0, 16.0 * viewerLight) * 64.0 / 256.0) + floor(light / 2.0);
  }
  float grey = floor(clamp(idx, 0.0, 63.0) * 239.0 / 64.0) / 255.0;
  float fogEnd = light <= 127.0 ? 16384.0 + light * 1024.0 + viewerLight * 64.0
    : 32768.0 + max(0.0, light - 192.0) * 1024.0 + viewerLight * 64.0 + ambient * 1024.0;
  // light maps: each light adds radial(distance in the surface's plane) * falloff(distance off it) * colour * texel; w < 0 = a highlight light
  vec3 added = vec3(0.0);
  bool wall = length(vNormal) > 0.5;
  bool xMajor = abs(vNormal.x) > abs(vNormal.y);
  // vMask holds one bit per light (16 per float): shift the bits out as the loop goes, and stop when none are left
  float maskLo = floor(vMask.x + 0.5); float maskHi = floor(vMask.y + 0.5);
  for (int i = 0; i < 32; i++) {
    if (float(i) >= lightCount || (maskLo < 0.5 && maskHi < 0.5)) break;
    float bit;
    if (i < 16) { bit = mod(maskLo, 2.0); maskLo = floor(maskLo * 0.5); } else { bit = mod(maskHi, 2.0); maskHi = floor(maskHi * 0.5); }
    if (bit < 0.5) continue;
    vec3 d = vPos - lightPos[i].xyz;
    float reach = abs(lightPos[i].w);
    float off; float radial;
    if (!wall) { off = abs(d.z); radial = length(d.xy); }
    else if (xMajor) { off = abs(d.x); radial = length(d.yz); }
    else { off = abs(d.y); radial = length(d.xz); }
    float falloff = lightPos[i].w < 0.0 && !wall && d.z < 64.0 ? 1.0 : max(0.0, 1.0 - off / reach);
    added += max(0.0, 1.0 - radial / reach) * falloff * lightColor[i];
  }
  float fog = clamp((fogEnd - vDepth) / fogEnd, 0.0, 1.0);
  vec3 amb = vec3(grey); vec3 sunlight = vec3(0.0);
  if (moodOn > 0.5) {
    amb *= cornerLight();
    amb *= moodAmbient.rgb * mix(1.0, moodAmbient.a, vSky.w);
    float facing = vSky.w > 0.5 && vSurface.x < 1.5 ? dot(normalize(vSky.xyz), sunDir) : 0.0;
    if (facing > 0.0) {
      float inSun = 1.0;
      if (sunMix.y > 0.0) {
        // floors: the sun map. Walls: the map on the floor in front, fading out up the wall
        bool onFloor = vSurface.x > 0.5;
        vec2 at = onFloor ? vPos.xy : vPos.xy + normalize(vSky.xy) * 96.0;
        vec2 sm = texture2D(sunMap, (at - sunRect.xy) * sunRect.zw).rg;
        inSun = mix(sm.r, sm.g, sunMix.x);
        if (!onFloor) inSun = mix(inSun, 1.0, smoothstep(0.0, 1536.0, vPos.z - vSurface.y));
        inSun = 1.0 - sunMix.y * (1.0 - inSun);
      }
      sunlight = sunColor * facing * inSun;
    }
    added *= haze.w;
  }
  vec3 lit = c.rgb * (amb + sunlight + added);
  if (water) {
    // deep water darker, the waves in light and shade, the sky at a grazing look, the sun's glint
    lit *= mix(vec3(1.0), vec3(0.72, 0.84, 0.86), vFx.z) * (1.0 + dot(slope, vec2(0.7, 0.7)) * 0.4);
    vec3 n = normalize(vec3(-slope * 0.35, 1.0));
    vec3 v = normalize(eye - vPos);
    vec3 r = reflect(-v, n);
    float f = 0.02 + 0.98 * pow(1.0 - max(dot(n, v), 0.0), 5.0);
    lit = mix(lit, waterSky * mix(1.5, 0.6, clamp(r.z, 0.0, 1.0)), min(f, 0.6) * 0.32 * (0.4 + 0.6 * vSky.w));
    if (vSky.w > 0.5) lit += waterGlint * pow(max(dot(r, waterSunDir), 0.0), 120.0);
  }
  // the glass of windows glows warm at night, outside; indoors by day it lets daylight in
  if (windowGain > 0.0) {
    float wm = texture2D(windowMap, vUv).r;
    lit += wm * (c.rgb * vec3(1.0, 0.62, 0.3) * windowGlow * windowGain + c.rgb * vec3(0.85, 0.92, 1.0) * windowDaylight);
  }
  lit = moodOn > 0.5 ? softHighlight(c.rgb * amb, lit) : min(vec3(1.0), lit);
  if (moodOn > 0.5) {
    lit = mix(fogColor, lit, fog);
    lit = mix(lit, hazeColor, min(haze.z, 1.0 - exp(-haze.x * max(0.0, vDepth - haze.y))));
  } else lit *= fog;
  gl_FragColor = vec4(lit, 1.0);
}"#;
pub const UI_VERT: &str = r#"#version 120
attribute vec2 pos; varying vec2 vUv;
void main() { vUv = vec2(pos.x, 1.0 - pos.y); gl_Position = vec4(pos * 2.0 - 1.0, 0.0, 1.0); }"#;
pub const UI_FRAG: &str = r#"#version 120
uniform sampler2D tex; varying vec2 vUv;
void main() { gl_FragColor = texture2D(tex, vUv); }"#;
/// the game's interface picture is uploaded as the framebuffer holds it (B, G, R, A)
pub const UI_FRAG_BGRA: &str = r#"#version 120
uniform sampler2D tex; varying vec2 vUv;
void main() { gl_FragColor = texture2D(tex, vUv).bgra; }"#;

#[repr(C)] struct Uniforms { eye: [f32; 3], dir: [f32; 2], proj: [f32; 4], sun: [f32; 2], shade: f32, scroll: [f32; 2], pitch: [f32; 2], viewer_light: f32, ambient: f32, light_pos: [[f32; 4]; 32], light_color: [[f32; 3]; 32], light_count: f32, mood_on: f32, sun_dir: [f32; 3], sun_color: [f32; 3], mood_ambient: [f32; 4], fog_color: [f32; 3], haze_color: [f32; 3], haze: [f32; 4], sun_rect: [f32; 4], sun_mix: [f32; 2], ao_rect: [f32; 4], glow_pass: f32, time: f32, season: [f32; 4], water_on: f32, water_sky: [f32; 3], water_glint: [f32; 3], water_sun: [f32; 3], window_gain: f32, window_glow: f32, window_daylight: f32 }
/// How much snow lies: it builds while it snows under the sky and melts after
struct Surface { snow: f32, last: std::time::Instant }
impl Surface {
    /// the season this room shows, if any, and the snow lying
    fn season(&mut self, g: &Game) -> (Option<u8>, f32) {
        let dt = self.last.elapsed().as_secs_f32(); self.last = std::time::Instant::now();
        let on = crate::settings::on("seasons");
        let sky = g.live.as_ref().map_or(false, |l| l.room.sectors.iter().any(|s| s.ceiling_type == 0));
        let snowing = on && sky && g.fx.snowing && crate::settings::on("weather");
        self.snow = (self.snow + if snowing { dt / 300.0 } else { -dt / 900.0 }).clamp(0.0, 1.0);
        let file = g.room_file.to_lowercase();
        // the mainland has seasons; the island, the desert, lava and ice do not
        let here = on && !["koc", "desert", "waylay"].iter().any(|p| file.starts_with(p)) && !g.land.terrain(&g.room_file).iter().any(|t| ["JUNGLE", "BADLANDS", "LAVA", "TUNDRA"].contains(&t.as_str()));
        (g.season.filter(|_| here), if on { self.snow } else { 0.0 })
    }
}
struct Mesh { glass: Option<(TextureId, f32)>, verts: Vec<[f32; 20]>, bind: Bindings, count: i32, anim: Option<Anim>, frames: Vec<TextureId>, shrink: f64, size: (f64, f64) }
pub struct Renderer {
    assets: String, pal: palette::Palette, pipe: Pipeline, ui_pipe: Pipeline, ui: Option<(Bindings, usize, usize)>,
    windows: HashMap<u16, windows::Spec>, glass: HashMap<u16, Option<(TextureId, f32)>>,
    bgfs: HashMap<u16, Option<bgf::Bgf>>, textures: HashMap<(u16, usize), TextureId>,
    meshes: Vec<Mesh>, built: (u32, u32), start: std::time::Instant, pub pitch: f32, pub outside: outside::Outside, objects: objects::Objects, sky: sky::Sky, hands: hands::Hands, post: post::Post, moods: moods::Director, sun: sunmap::Sun, solid_textures: HashMap<u16, bool>, surface: Surface, weather: weather::Weather, ground: ground::Ground, glow: glow::Glow, corners: enhance::Corners, occlusion: enhance::Occlusion,
}
impl Renderer {
    pub fn new(ctx: &mut dyn RenderingBackend, assets: &str) -> Result<Renderer, String> {
        let pal = palette::parse(&std::fs::read(format!("{assets}/palette.bin")).map_err(|e| format!("{assets}/palette.bin: {e}"))?)?;
        let u = |n: &str, t| UniformDesc::new(n, t);
        let shader = ctx.new_shader(ShaderSource::Glsl { vertex: VERT, fragment: FRAG }, ShaderMeta { images: vec!["tex".into(), "sunMap".into(), "aoMap".into(), "windowMap".into()], uniforms: UniformBlockLayout { uniforms: vec![
            u("eye", UniformType::Float3), u("dir", UniformType::Float2), u("proj", UniformType::Float4), u("sun", UniformType::Float2), u("shadeAmount", UniformType::Float1), u("scroll", UniformType::Float2), u("pitch", UniformType::Float2), u("viewerLight", UniformType::Float1), u("ambient", UniformType::Float1), UniformDesc::new("lightPos", UniformType::Float4).array(32), UniformDesc::new("lightColor", UniformType::Float3).array(32), u("lightCount", UniformType::Float1), u("moodOn", UniformType::Float1), u("sunDir", UniformType::Float3), u("sunColor", UniformType::Float3), u("moodAmbient", UniformType::Float4), u("fogColor", UniformType::Float3), u("hazeColor", UniformType::Float3), u("haze", UniformType::Float4), u("sunRect", UniformType::Float4), u("sunMix", UniformType::Float2), u("aoRect", UniformType::Float4), u("glowPass", UniformType::Float1), u("time", UniformType::Float1), u("season", UniformType::Float4), u("waterOn", UniformType::Float1), u("waterSky", UniformType::Float3), u("waterGlint", UniformType::Float3), u("waterSunDir", UniformType::Float3), u("windowGain", UniformType::Float1), u("windowGlow", UniformType::Float1), u("windowDaylight", UniformType::Float1)] } }).map_err(|e| e.to_string())?;
        let pipe = ctx.new_pipeline(&[BufferLayout::default(), BufferLayout::default()], &[VertexAttribute::new("pos", VertexFormat::Float3), VertexAttribute::new("uv", VertexFormat::Float2), VertexAttribute::new("light", VertexFormat::Float1), VertexAttribute::new("shade", VertexFormat::Float3), VertexAttribute::new("surface", VertexFormat::Float3), VertexAttribute::new("sky", VertexFormat::Float4), VertexAttribute::new("fx", VertexFormat::Float4), VertexAttribute::with_buffer("mask", VertexFormat::Float2, 1)], shader,
            // client coordinates are left-handed (y south, z up), so a front face is clockwise on screen
            PipelineParams { cull_face: CullFace::Back, front_face_order: FrontFaceOrder::Clockwise, depth_test: Comparison::LessOrEqual, depth_write: true, ..Default::default() });
        let ui_shader = ctx.new_shader(ShaderSource::Glsl { vertex: UI_VERT, fragment: UI_FRAG_BGRA }, ShaderMeta { images: vec!["tex".into()], uniforms: UniformBlockLayout { uniforms: vec![] } }).map_err(|e| e.to_string())?;
        let ui_pipe = ctx.new_pipeline(&[BufferLayout::default()], &[VertexAttribute::new("pos", VertexFormat::Float2)], ui_shader,
            PipelineParams { color_blend: Some(BlendState::new(Equation::Add, BlendFactor::Value(BlendValue::SourceAlpha), BlendFactor::OneMinusValue(BlendValue::SourceAlpha))), ..Default::default() });
        let objects = objects::Objects::new(ctx, assets, &pal)?;
        let ground = ground::Ground::new(ctx, assets, &pal)?;
        Ok(Renderer { windows: windows::load(assets), glass: HashMap::new(), ground, weather: weather::Weather::new(ctx, assets)?, surface: Surface { snow: 0.0, last: std::time::Instant::now() }, glow: glow::Glow::new(ctx)?, corners: enhance::Corners::new(ctx), occlusion: Default::default(), moods: moods::Director::new(), sun: sunmap::Sun::new(ctx), solid_textures: HashMap::new(), post: post::Post::new(ctx)?, sky: sky::Sky::new(ctx, assets)?, hands: hands::Hands::new(assets, &pal), objects, assets: assets.into(), pal, pipe, ui_pipe, ui: None, bgfs: HashMap::new(), textures: HashMap::new(), meshes: vec![], built: (0, 0), start: std::time::Instant::now(), pitch: 0.0, outside: Default::default() })
    }
    pub fn set_target(&mut self, id: Option<u32>) { self.objects.target = id; }
    pub fn picks(&self) -> &[(u32, [f32; 4], f32)] { &self.objects.picks }
    /// a wall texture's window mask and how brightly its glass glows, made on first use; None without windows
    fn glass_of(&mut self, ctx: &mut dyn RenderingBackend, id: u16) -> Option<(TextureId, f32)> {
        if let Some(g) = self.glass.get(&id) { return *g; }
        let made = (|| {
            let spec = self.windows.get(&id).filter(|s| s.gain > 0.0)?;
            let b = &self.bgfs.get(&id)?.as_ref()?.bitmaps[0];
            let m = windows::mask(&spec.openings, b.width as usize, b.height as usize);
            let g = windows::gain(&m, &b.pixels, &self.pal.rgb, spec.gain); if g <= 0.0 { return None; }
            let rgba: Vec<u8> = m.iter().flat_map(|&v| [v, v, v, 255]).collect();
            let t = ctx.new_texture_from_data_and_format(&rgba, TextureParams { width: b.width as u32, height: b.height as u32, wrap: TextureWrap::Repeat, min_filter: FilterMode::Linear, mag_filter: FilterMode::Linear, ..Default::default() });
            Some((t, g as f32))
        })();
        self.glass.insert(id, made); made
    }
    fn texture(&mut self, ctx: &mut dyn RenderingBackend, id: u16, bitmap: usize) -> TextureId {
        if let Some(t) = self.textures.get(&(id, bitmap)) { return *t; }
        let b = &self.bgfs[&id].as_ref().unwrap().bitmaps[bitmap];
        let mut rgba = Vec::with_capacity(b.pixels.len() * 4);
        for &i in &b.pixels { let k = i as usize * 3; rgba.extend_from_slice(&[self.pal.rgb[k], self.pal.rgb[k + 1], self.pal.rgb[k + 2], if i == bgf::TRANSPARENT_INDEX { 0 } else { 255 }]); }
        let t = ctx.new_texture_from_data_and_format(&rgba, TextureParams { width: b.width as u32, height: b.height as u32, wrap: TextureWrap::Repeat, min_filter: FilterMode::Nearest, mag_filter: FilterMode::Nearest, ..Default::default() });
        self.textures.insert((id, bitmap), t); t
    }
    fn build_room(&mut self, ctx: &mut dyn RenderingBackend, room: &roo::Room, land: &crate::critters::Land) {
        for m in self.meshes.drain(..) { for b in m.bind.vertex_buffers { ctx.delete_buffer(b); } ctx.delete_buffer(m.bind.index_buffer); }
        self.occlusion.reset();
        self.corners.room(ctx, self.built.0, room);
        let mut ids: Vec<u16> = room.sidedefs.iter().flat_map(|s| [s.normal_type, s.above_type, s.below_type]).chain(room.sectors.iter().flat_map(|s| [s.floor_type, s.ceiling_type])).filter(|&t| t != 0).collect();
        ids.sort(); ids.dedup();
        for id in ids {
            let assets = &self.assets;
            self.bgfs.entry(id).or_insert_with(|| { let p = format!("{assets}/{}", bgf::grid_texture_name(id));
                match std::fs::read(&p).map_err(|e| e.to_string()).and_then(|d| bgf::parse(&d)) { Ok(b) if !b.bitmaps.is_empty() => Some(b), Ok(_) => None, Err(e) => { eprintln!("texture {p}: {e}"); None } } });
        }
        let batches = geometry::build(room, &|id| self.bgfs.get(&id)?.as_ref().map(|b| TexInfo { width: b.bitmaps[0].width, height: b.bitmaps[0].height, shrink: b.shrink }));
        let mut casters = vec![];
        for b in &batches {
            let bgfs = &self.bgfs;
            // railings, grates and windows would cast a solid block of shadow
            let solid = *self.solid_textures.entry(b.texture).or_insert_with(|| bgfs[&b.texture].as_ref().map_or(false, |t| { let p = &t.bitmaps[0].pixels; p.iter().filter(|&&i| i == bgf::TRANSPARENT_INDEX).count() * 100 <= p.len() * 45 }));
            if !solid { continue; }
            for t in b.verts.chunks_exact(3) {
                if geometry::face_normal(t)[2].abs() < 0.5 { casters.push([t[0][0], t[0][1], t[0][2], t[1][0], t[1][1], t[1][2], t[2][0], t[2][1], t[2][2]]); }
            }
        }
        self.sun.room(self.built, room, casters);
        for b in batches {
            if b.verts.is_empty() { continue; }
            let bg = self.bgfs[&b.texture].as_ref().unwrap();
            let of_group = |g: usize| if bg.groups.is_empty() { 0 } else { bg.groups[g % bg.groups.len()].first().copied().unwrap_or(0) as usize };
            let bitmaps: Vec<usize> = match (b.group, &b.anim) { (Some(g), _) => vec![of_group(g as usize)], (None, Some(Anim::Cycle { .. })) if bg.groups.len() > 1 => (0..bg.groups.len()).map(of_group).collect(), _ => vec![0] };
            let (shrink, size) = (bg.shrink as f64, (bg.bitmaps[0].width as f64, bg.bitmaps[0].height as f64));
            let frames: Vec<TextureId> = bitmaps.into_iter().map(|i| self.texture(ctx, b.texture, i)).collect();
            let glass = self.glass_of(ctx, b.texture);
            let data: Vec<[f32; 20]> = b.verts.chunks_exact(3).flat_map(|t| geometry::enrich(room, t, b.texture, land)).collect();
            let idx: Vec<u32> = (0..data.len() as u32).collect();
            let bind = Bindings { vertex_buffers: vec![ctx.new_buffer(BufferType::VertexBuffer, BufferUsage::Immutable, BufferSource::slice(&data)), ctx.new_buffer(BufferType::VertexBuffer, BufferUsage::Stream, BufferSource::slice(&vec![[65535.0f32; 2]; data.len()]))], index_buffer: ctx.new_buffer(BufferType::IndexBuffer, BufferUsage::Immutable, BufferSource::slice(&idx)), images: vec![frames[0]] };
            self.meshes.push(Mesh { glass, verts: data, bind, count: idx.len() as i32, anim: b.anim, frames, shrink, size });
        }
    }
    /// Draws the room from the player's eyes, then `overlay` (RGBA, window-sized) on top.
    pub fn draw(&mut self, ctx: &mut dyn RenderingBackend, g: &mut Game, fb: &mut crate::gfx::Fb, top: impl FnOnce(&mut crate::gfx::Fb, &mut Game)) {
        match g.live.as_ref() {
            Some(l) if (g.room_epoch, l.version) != self.built => { self.built = (g.room_epoch, l.version); self.build_room(ctx, &l.room, &g.land); }
            Some(_) => {}
            None => for m in self.meshes.drain(..) { for b in m.bind.vertex_buffers { ctx.delete_buffer(b); } ctx.delete_buffer(m.bind.index_buffer); },
        }
        let (w, h) = window::screen_size();
        // the original's 50 x 32 degree view; a wider window sees more to the sides
        let (th, tv) = ((25.0f32).to_radians().tan(), (90.0f32 / 5.6).to_radians().tan());
        let aspect = w / h.max(1.0);
        let (px, py) = if aspect >= th / tv { (1.0 / (tv * aspect), 1.0 / tv) } else { (1.0 / th, aspect / th) };
        let (near, far) = (16.0f32, 400.0 * 1024.0);
        let sa = g.sun_angle as f32 * std::f32::consts::TAU / 4096.0;
        // effect.c: while the view shakes, the eye jumps about
        let mut eye = [g.x as f32, g.y as f32, (g.z + 768.0 + g.bounce) as f32];
        if g.fx.shake > 0.0 {
            let amp = (g.fx.shake as f32 / 3.0).min(256.0) + 1.0;
            let mut n = self.start.elapsed().as_nanos() as u64 | 1;
            for c in &mut eye { n ^= n << 13; n ^= n >> 7; n ^= n << 17; *c += (n % amp as u64) as f32 - amp / 2.0; }
        }
        let (a, eye) = self.outside.camera(g, self.pitch, eye);
        let cam = objects::Camera { eye, dir: [a.cos(), a.sin()], proj: [px, py, (far + near) / (far - near), -2.0 * far * near / (far - near)], pitch: [self.pitch.cos(), self.pitch.sin()] };
        // blind: no sky, room or things
        let blind = g.fx.blind;
        let weather = crate::settings::on("weather");
        let mood = self.moods.frame(g, weather && g.fx.raining, weather && g.fx.snowing, self.sun.ready);
        if mood.on { self.sun.update(ctx, mood.hour); self.corners.update(ctx); }
        if mood.on { self.glow.begin(ctx); } else { ctx.begin_default_pass(PassAction::clear_color(0.0, 0.0, 0.0, 1.0)); }
        if !blind { self.sky.draw(ctx, g, &self.pal, &cam, &mood, self.weather.sky_gain(mood.on)); }
        crate::prof::mark(0);
        let lights = g.live.as_ref().filter(|_| crate::settings::on("dynamicLighting")).map_or(vec![], |l| self.objects.lights(g, &l.room));
        if let Some(l) = g.live.as_ref() {
            let verts: Vec<&Vec<[f32; 20]>> = self.meshes.iter().map(|m| &m.verts).collect();
            if let Some(masks) = self.occlusion.masks(&l.room, &verts, &lights, mood.on) {
                for (m, v) in self.meshes.iter().zip(masks) { ctx.buffer_update(m.bind.vertex_buffers[1], BufferSource::slice(&v)); }
            }
        }
        crate::prof::mark(1);
        let (mut light_pos, mut light_color) = ([[0.0f32; 4]; 32], [[0.0f32; 3]; 32]);
        for (i, l) in lights.iter().enumerate() {
            light_pos[i] = [l.x as f32, l.y as f32, l.z as f32, (if l.highlight { -l.scale } else { l.scale } / 2.0) as f32];
            light_color[i] = l.rgb.map(|c| (c / 255.0) as f32);
        }
        let ms = self.start.elapsed().as_millis() as i64;
        let time = (ms % 3_600_000) as f32 / 1000.0;
        let (season, snow) = self.surface.season(g);
        let water_on = crate::settings::on("enhancedWater") as i32 as f32;
        let (water_sky, water_glint) = if mood.on { let h = mood.mood.haze_color; ([h[0] * 0.7, h[1] * 0.78, h[2] * 0.9], mood.sun_color.map(|c| c * 1.6)) } else { let k = g.ambient as f32 / 255.0; ([0.5 * k, 0.56 * k, 0.62 * k], [0.0; 3]) };
        let season = [season.is_some() as i32 as f32, season.unwrap_or(1) as f32, 0.0, snow];
        let room_uniforms = |scroll: [f32; 2], sun_rect: [f32; 4], ao_rect: [f32; 4], sun_ready: bool, glow_pass: f32| Uniforms { eye, dir: [a.cos(), a.sin()], proj: [px, py, (far + near) / (far - near), -2.0 * far * near / (far - near)],
            sun: [sa.cos(), sa.sin()], shade: (g.shade as f32 * 1024.0 / 64.0).floor(), scroll, pitch: [self.pitch.cos(), self.pitch.sin()], viewer_light: g.player_light as f32, ambient: g.ambient as f32, light_pos, light_color, light_count: lights.len() as f32,
            mood_on: mood.on as i32 as f32, sun_dir: mood.sun_dir, sun_color: mood.sun_color, mood_ambient: { let c = mood.mood.ambient_color; [c[0], c[1], c[2], mood.mood.ambient_scale] },
            fog_color: mood.mood.fog_color, haze_color: mood.mood.haze_color, haze: [mood.mood.haze_density, mood.mood.haze_start, 0.85, mood.mood.flame_scale],
            sun_rect, sun_mix: [mood.hour.fract(), if sun_ready { mood.shadow } else { 0.0 }], ao_rect, glow_pass, time, season, water_on, water_sky, water_glint, water_sun: mood.sun_dir, window_gain: 0.0, window_glow: mood.mood.window_glow, window_daylight: mood.mood.window_daylight };
        ctx.apply_pipeline(&self.pipe);
        for m in self.meshes.iter_mut().filter(|_| !blind) {
            let mut scroll = [0.0f32; 2];
            match &m.anim {
                Some(Anim::Cycle { period }) => m.bind.images[0] = m.frames[(ms / (*period).max(1) as i64) as usize % m.frames.len()],
                Some(Anim::Scroll { period, dx, dy, surface, backwards }) => {
                    let steps = (ms / *period as i64) as f64; let (dx, dy) = (*dx as f64, *dy as f64);
                    let (s, t) = if *surface == 0 { let k = if *backwards { -1.0 } else { 1.0 } * steps * m.shrink; (-k * dy / m.size.0, k * dx / m.size.1) } else { (steps * dx / 1024.0, -steps * dy / 1024.0) };
                    scroll = [(s - s.floor()) as f32, (t - t.floor()) as f32];
                }
                None => {}
            }
            m.bind.images.truncate(1); m.bind.images.extend([self.sun.texture, self.corners.texture, m.glass.map_or(self.sun.texture, |g| g.0)]);
            ctx.apply_bindings(&m.bind);
            let mut u = room_uniforms(scroll, self.sun.rect, self.corners.rect, self.sun.ready, 0.0); u.window_gain = m.glass.map_or(0.0, |g| g.1);
            ctx.apply_uniforms(UniformsSource::table(&u));
            ctx.draw(0, m.count, 1);
        }
        crate::prof::mark(2);
        if let Some(l) = g.live.as_ref().filter(|_| !blind) { self.ground.draw(ctx, g, &l.room, &cam, &mood, if season[0] > 0.5 { Some(season[1] as u8) } else { None }, season[3]); }
        crate::prof::mark(3);
        let glow_uniforms = room_uniforms([0.0; 2], self.sun.rect, self.corners.rect, false, 1.0);
        if blind { self.objects.labels.clear(); self.objects.picks.clear(); self.objects.tops.clear(); }
        else if let Some(l) = g.live.take() {
            self.outside.enter(g, cam.eye);
            self.objects.draw(ctx, g, &l.room, &lights, &self.pal, &cam, &mood, &self.sun);
            self.outside.leave(g);
            crate::prof::mark(4);
            self.weather.draw(ctx, g, &l.room, &lights, &cam, &mood);
            crate::prof::mark(5);
            self.objects.picks.retain(|p| p.0 != outside::SELF_ID);
            g.live = Some(l);
        }
        if mood.on {
            // the finishing pass: the room in black hides what shines behind its walls
            self.glow.shine(ctx);
            if !blind {
                ctx.apply_pipeline(&self.pipe);
                for m in &self.meshes { ctx.apply_bindings(&m.bind); ctx.apply_uniforms(UniformsSource::table(&glow_uniforms)); ctx.draw(0, m.count, 1); }
                self.objects.draw_glow(ctx);
            }
            self.glow.finish(ctx, &mood.mood);
        }
        self.post.draw(ctx, !blind && (g.fx.blur > 0.0 || g.fx.waver > 0.0), g.fx.invert > 0.0);
        crate::prof::mark(6);
        // name labels: projected like the shader does, and hidden behind walls
        let project = |g: &Game, x: f64, y: f64, z: f64| {
            let d = [x as f32 - cam.eye[0], y as f32 - cam.eye[1], z as f32 - cam.eye[2]];
            let ahead = d[0] * cam.dir[0] + d[1] * cam.dir[1];
            let (depth, up) = (ahead * cam.pitch[0] + d[2] * cam.pitch[1], d[2] * cam.pitch[0] - ahead * cam.pitch[1]);
            if depth < near { return None; }
            if let Some(rm) = g.room.as_ref() { if !rm.line_of_sight((cam.eye[0] as f64, cam.eye[1] as f64, cam.eye[2] as f64), (x, y, z - 64.0)) { return None; } }
            Some((((d[1] * cam.dir[0] - d[0] * cam.dir[1]) * px / depth + 1.0) / 2.0 * w, (1.0 - up * py / depth) / 2.0 * h))
        };
        if !blind {
            let sector = g.live.as_ref().and_then(|l| l.room.sector_at(g.x, g.y).filter(|&s| s != 0).map(|s| l.room.sectors[s as usize - 1].light as f64)).unwrap_or(0.0);
            let light = if sector > 127.0 { (g.ambient as f64 + sector - 192.0) / 128.0 } else { sector / 127.0 };
            let at = |x: f64, y: f64, z: f64| {
                let (sx, sy) = project(g, x, y, z + 64.0)?;
                let d = [x as f32 - cam.eye[0], y as f32 - cam.eye[1], z as f32 - cam.eye[2]];
                Some((sx, sy, (d[0] * cam.dir[0] + d[1] * cam.dir[1]) * cam.pitch[0] + d[2] * cam.pitch[1]))
            };
            g.nature.draw(fb, light, (h / 2.0 * py) as f64, at);
            g.flyers.draw(fb, light, (h / 2.0 * py) as f64, at);
        }
        for l in &self.objects.labels {
            let Some((sx, sy)) = project(g, l.x, l.y, l.z) else { continue };
            let (tx, ty) = (sx as i32 - crate::gfx::width(&l.text) / 2, sy as i32 - 10);
            fb.text(tx + 1, ty + 1, &l.text, 0xff000000); fb.text(tx, ty, &l.text, 0xff000000 | l.color);
            // a friend's health under their name
            if g.friends.is(&l.text) && g.friends.bars() {
                let (x, y) = (sx as i32 - 26, ty + 13);
                fb.rect(x, y, 52, 7, 0xff000000);
                match g.friends.health(&l.text) { Some(pct) => { fb.rect(x + 1, y + 1, 50, 5, 0xff4a1010); fb.rect(x + 1, y + 1, pct as i32 / 2, 5, 0xff2fbf3f); } None => fb.rect(x + 1, y + 1, 50, 5, 0xff55504a) }
            } else if let Some(pct) = g.arena.bar(l.id, &g.room_file).or_else(|| g.group.bar(l.id, self.objects.target)) {
                // a monster's, bot's, companion's or bout fighter's health under its name
                let (x, y) = (sx as i32 - 26, ty + 13);
                fb.rect(x, y, 52, 7, 0xff000000); fb.rect(x + 1, y + 1, 50, 5, 0xff4a1010); fb.rect(x + 1, y + 1, pct as i32 / 2, 5, if g.group.has(l.id) { 0xff2fbf3f } else { 0xffd03028 });
            }
        }
        // "!" and "?" over those with a quest for us, or waiting on one
        for (id, at) in &self.objects.tops {
            let Some(crate::quests::Marker::Glyph(s, c)) = g.things.get(id).and_then(|t| crate::quests::marker(t.info.minimap)) else { continue };
            let Some((sx, sy)) = project(g, at.0, at.1, at.2) else { continue };
            // like the web: bigger within 8 squares (1.4x at 2), bobbing, above the head
            let dist = ((at.0 - cam.eye[0] as f64).hypot(at.1 - cam.eye[1] as f64) / 1024.0) as f32;
            let scale = 1.0 + 0.4 * ((8.0 - dist) / 6.0).clamp(0.0, 1.0);
            let bob = if c == 0xffa0a0a0 { 0.0 } else { -3.0 - 3.0 * ((std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f32() % 1.6)) * std::f32::consts::TAU / 1.6).sin() };
            let glow = match c { 0xffdee4ee => 0xc8d7ff, 0xffd68a42 => 0xe68228, 0xffa0a0a0 => 0x141414, _ => 0xffa000 };
            fb.marker(sx as i32, (sy + bob * scale) as i32 - 10, s, c, glow, scale);
        }
        // damage and healing floating up (gameScene.ts primeNumber); what dies keeps the place it had
        g.group.numbers.retain(|n| n.born.elapsed().as_millis() < 1100);
        if !crate::settings::on("damageNumbers") { g.group.numbers.clear(); }
        for i in 0..g.group.numbers.len() {
            let n = &g.group.numbers[i];
            let at = self.objects.tops.get(&n.id).copied().or(n.at);
            let (id, heal, t) = (n.id, n.heal, n.born.elapsed().as_secs_f32() / 1.1);
            let text = format!("{}{}", if heal { "+" } else { "" }, n.amount);
            g.group.numbers[i].at = at;
            let ours = id == g.me || g.things.get(&id).map_or(false, |o| o.info.flags & 0x4 != 0) || g.group.has(id);
            let spot = if id == g.me { Some((w * 0.5, h * 0.72)) } else { at.and_then(|a| project(g, a.0, a.1, a.2)) };
            let Some((sx, sy)) = spot else { continue };
            let color = if heal { 0x60e070 } else if ours { 0xff5040 } else { 0xffd050 };
            let alpha = ((1.0 - t) * 3.0).min(1.0) * 255.0;
            let (tx, ty) = (sx as i32 - crate::gfx::width(&text) / 2 + (i as i32 % 3 - 1) * 12, (sy - 24.0 - t * 46.0) as i32);
            fb.text(tx + 1, ty + 1, &text, (alpha as u32) << 24); fb.text(tx, ty, &text, (alpha as u32) << 24 | color);
        }
        if let Some(l) = if self.outside.on() { None } else { g.live.take() } { self.hands.draw(fb, g, &l.room, &lights, &self.pal, &mood, &self.sun); g.live = Some(l); }
        if g.fx.invert > 0.0 { for p in fb.px.iter_mut().filter(|p| **p >> 24 != 0) { *p ^= 0xffffff; } }
        for c in g.fx.washes() { fb.wash(c); }
        if self.weather.flash > 0.01 && !blind { fb.wash(((self.weather.flash * 0.16 * 255.0) as u32) << 24 | 0xffffff); }
        crate::prof::mark(7);
        top(fb, g);
        crate::prof::mark(8);
        // the picture goes up as it is (bytes B, G, R, A in memory); the ui shader swaps the channels
        let bytes: &[u8] = unsafe { std::slice::from_raw_parts(fb.px.as_ptr() as *const u8, fb.px.len() * 4) };
        let (ow, oh, px) = (fb.w, fb.h, bytes);
        if !matches!(&self.ui, Some((_, a, b)) if (*a, *b) == (ow, oh)) {
            if let Some((b, _, _)) = self.ui.take() { ctx.delete_texture(b.images[0]); ctx.delete_buffer(b.vertex_buffers[0]); ctx.delete_buffer(b.index_buffer); }
            let quad: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
            let tex = ctx.new_texture_from_data_and_format(px, TextureParams { width: ow as u32, height: oh as u32, min_filter: FilterMode::Nearest, mag_filter: FilterMode::Nearest, ..Default::default() });
            self.ui = Some((Bindings { vertex_buffers: vec![ctx.new_buffer(BufferType::VertexBuffer, BufferUsage::Immutable, BufferSource::slice(&quad))], index_buffer: ctx.new_buffer(BufferType::IndexBuffer, BufferUsage::Immutable, BufferSource::slice(&[0u32, 1, 2, 0, 2, 3])), images: vec![tex] }, ow, oh));
        }
        let ui = &self.ui.as_ref().unwrap().0;
        ctx.texture_update(ui.images[0], px);
        ctx.apply_pipeline(&self.ui_pipe);
        ctx.apply_bindings(ui);
        ctx.draw(0, 6, 1);
        ctx.end_render_pass();
        crate::prof::mark(9);
    }
}
