// Enhanced Lighting's finishing pass (web client postFx.ts): the 3D view goes through a render target, what shines is drawn again small and blurred
// (a dual-filter blur down a chain of targets and back up) and added back, then the mood's colour grading and a vignette.
use super::moods::Mood;
use miniquad::*;
const LEVELS: usize = 5;
const VERT: &str = r#"#version 120
attribute vec2 pos; varying vec2 vUv;
void main() { vUv = pos; gl_Position = vec4(pos * 2.0 - 1.0, 0.0, 1.0); }"#;
const DOWN: &str = r#"#version 120
uniform sampler2D src; uniform sampler2D same; uniform vec2 texel; varying vec2 vUv;
void main() {
  vec2 h = texel * 0.5;
  vec3 c = texture2D(src, vUv).rgb * 4.0;
  c += texture2D(src, vUv - h).rgb + texture2D(src, vUv + h).rgb;
  c += texture2D(src, vUv + vec2(h.x, -h.y)).rgb + texture2D(src, vUv - vec2(h.x, -h.y)).rgb;
  gl_FragColor = vec4(c / 8.0, 1.0);
}"#;
const UP: &str = r#"#version 120
uniform sampler2D src; uniform sampler2D same; uniform vec2 texel; varying vec2 vUv;
void main() {
  vec2 h = texel * 0.5;
  vec3 c = texture2D(src, vUv + vec2(-h.x * 2.0, 0.0)).rgb + texture2D(src, vUv + vec2(h.x * 2.0, 0.0)).rgb;
  c += texture2D(src, vUv + vec2(0.0, h.y * 2.0)).rgb + texture2D(src, vUv + vec2(0.0, -h.y * 2.0)).rgb;
  c += (texture2D(src, vUv + vec2(-h.x, h.y)).rgb + texture2D(src, vUv + vec2(h.x, h.y)).rgb) * 2.0;
  c += (texture2D(src, vUv + vec2(h.x, -h.y)).rgb + texture2D(src, vUv + vec2(-h.x, -h.y)).rgb) * 2.0;
  gl_FragColor = vec4(c / 12.0 + texture2D(same, vUv).rgb, 1.0);
}"#;
const COMPOSITE: &str = r#"#version 120
uniform sampler2D scene; uniform sampler2D bloom; uniform vec4 grading; uniform vec3 shadowGain; uniform vec3 highlightGain; uniform vec2 screen;
varying vec2 vUv;
void main() {
  vec3 c = texture2D(scene, vUv).rgb + texture2D(bloom, vUv).rgb * grading.w;
  c *= grading.x;
  float l = dot(c, vec3(0.2126, 0.7152, 0.0722));
  c = mix(vec3(l), c, grading.y);
  c = max(vec3(0.0), (c - 0.3) * grading.z + 0.3);
  c *= mix(shadowGain, highlightGain, smoothstep(0.05, 0.85, l));
  vec2 p = (vUv - 0.5) * vec2(screen.x, 1.0);
  c *= 1.0 - screen.y * smoothstep(0.45, 1.05, length(p) * 1.15);
  gl_FragColor = vec4(min(c, vec3(1.0)), 1.0);
}"#;
#[repr(C)] struct Blur { texel: [f32; 2] }
#[repr(C)] struct Grade { grading: [f32; 4], shadow: [f32; 3], highlight: [f32; 3], screen: [f32; 2] }
struct Target { tex: TextureId, depth: Option<TextureId>, pass: RenderPass, size: (u32, u32) }
struct Targets { scene: Target, glow: Target, down: Vec<Target>, up: Vec<Target> }
pub struct Glow { down: Pipeline, up: Pipeline, composite: Pipeline, quad: Bindings, t: Option<Targets> }
fn target(ctx: &mut dyn RenderingBackend, w: u32, h: u32, depth: bool) -> Target {
    let (w, h) = (w.max(1), h.max(1));
    let p = |format, filter| TextureParams { width: w, height: h, format, min_filter: filter, mag_filter: filter, ..Default::default() };
    let tex = ctx.new_render_texture(p(TextureFormat::RGBA8, FilterMode::Linear));
    let depth = depth.then(|| ctx.new_render_texture(p(TextureFormat::Depth, FilterMode::Nearest)));
    Target { tex, depth, pass: ctx.new_render_pass(tex, depth), size: (w, h) }
}
impl Glow {
    pub fn new(ctx: &mut dyn RenderingBackend) -> Result<Glow, String> {
        let u = |n: &str, t| UniformDesc::new(n, t);
        let mut pipe = |frag, images: &[&str], uniforms: Vec<UniformDesc>| -> Result<Pipeline, String> {
            let shader = ctx.new_shader(ShaderSource::Glsl { vertex: VERT, fragment: frag }, ShaderMeta { images: images.iter().map(|s| s.to_string()).collect(), uniforms: UniformBlockLayout { uniforms } }).map_err(|e| e.to_string())?;
            Ok(ctx.new_pipeline(&[BufferLayout::default()], &[VertexAttribute::new("pos", VertexFormat::Float2)], shader, PipelineParams::default()))
        };
        let down = pipe(DOWN, &["src", "same"], vec![u("texel", UniformType::Float2)])?;
        let up = pipe(UP, &["src", "same"], vec![u("texel", UniformType::Float2)])?;
        let composite = pipe(COMPOSITE, &["scene", "bloom"], vec![u("grading", UniformType::Float4), u("shadowGain", UniformType::Float3), u("highlightGain", UniformType::Float3), u("screen", UniformType::Float2)])?;
        let v: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let quad = Bindings { vertex_buffers: vec![ctx.new_buffer(BufferType::VertexBuffer, BufferUsage::Immutable, BufferSource::slice(&v))], index_buffer: ctx.new_buffer(BufferType::IndexBuffer, BufferUsage::Immutable, BufferSource::slice(&[0u32, 1, 2, 0, 2, 3])), images: vec![] };
        Ok(Glow { down, up, composite, quad, t: None })
    }
    /// opens the pass the 3D view is drawn into
    pub fn begin(&mut self, ctx: &mut dyn RenderingBackend) {
        let (w, h) = window::screen_size(); let (w, h) = (w as u32, h as u32);
        if self.t.as_ref().map_or(true, |t| t.scene.size != (w.max(1), h.max(1))) {
            if let Some(t) = self.t.take() {
                for x in [t.scene, t.glow].into_iter().chain(t.down).chain(t.up) { ctx.delete_render_pass(x.pass); ctx.delete_texture(x.tex); if let Some(d) = x.depth { ctx.delete_texture(d); } }
            }
            let (gw, gh) = ((w + 1) / 2, (h + 1) / 2);
            let size = |i: usize| (gw >> (i + 1), gh >> (i + 1));
            self.t = Some(Targets { scene: target(ctx, w, h, true), glow: target(ctx, gw, gh, true),
                down: (0..LEVELS).map(|i| target(ctx, size(i).0, size(i).1, false)).collect(), up: (0..LEVELS - 1).map(|i| target(ctx, size(i).0, size(i).1, false)).collect() });
        }
        ctx.begin_pass(Some(self.t.as_ref().unwrap().scene.pass), PassAction::clear_color(0.0, 0.0, 0.0, 1.0));
    }
    /// ends the view's pass and opens the small one for what shines
    pub fn shine(&mut self, ctx: &mut dyn RenderingBackend) {
        ctx.end_render_pass();
        ctx.begin_pass(Some(self.t.as_ref().unwrap().glow.pass), PassAction::clear_color(0.0, 0.0, 0.0, 1.0));
    }
    /// blurs what shines and draws everything to the screen, whose pass it leaves open
    pub fn finish(&mut self, ctx: &mut dyn RenderingBackend, m: &Mood) {
        ctx.end_render_pass();
        let t = self.t.as_ref().unwrap();
        let mut run = |ctx: &mut dyn RenderingBackend, pipe: &Pipeline, src: &Target, same: TextureId, to: &Target| {
            ctx.begin_pass(Some(to.pass), PassAction::Nothing);
            ctx.apply_pipeline(pipe);
            self.quad.images = vec![src.tex, same];
            ctx.apply_bindings(&self.quad);
            ctx.apply_uniforms(UniformsSource::table(&Blur { texel: [1.0 / src.size.0 as f32, 1.0 / src.size.1 as f32] }));
            ctx.draw(0, 6, 1);
            ctx.end_render_pass();
        };
        let mut src = &t.glow;
        for d in &t.down { run(ctx, &self.down, src, src.tex, d); src = d; }
        for i in (0..LEVELS - 1).rev() { run(ctx, &self.up, src, t.down[i].tex, &t.up[i]); src = &t.up[i]; }
        ctx.begin_default_pass(PassAction::clear_color(0.0, 0.0, 0.0, 1.0));
        ctx.apply_pipeline(&self.composite);
        self.quad.images = vec![t.scene.tex, src.tex];
        ctx.apply_bindings(&self.quad);
        let (w, h) = window::screen_size();
        ctx.apply_uniforms(UniformsSource::table(&Grade { grading: [m.exposure, m.saturation, m.contrast, m.bloom / LEVELS as f32], shadow: m.shadow_gain, highlight: m.highlight_gain, screen: [w / h.max(1.0), m.vignette] }));
        ctx.draw(0, 6, 1);
    }
}
