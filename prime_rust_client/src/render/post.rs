// Effects on the finished 3D picture: inverted colours, and blurred / wavering vision as the D3D client draws both (web client trailBlur.ts): the last eight
// frames, 256 x 256 each, laid back over the view at a quarter opacity and grown by an offset that swings between 0 and 31 pixels.
use miniquad::*;
const VERT: &str = r#"#version 120
attribute vec2 pos; uniform vec4 grow; varying vec2 vUv;
void main() { vUv = pos; gl_Position = vec4((pos * 2.0 - 1.0) * grow.xy, 0.0, 1.0); }"#;
const FRAG: &str = r#"#version 120
uniform sampler2D tex; uniform vec4 grow; varying vec2 vUv;
void main() { gl_FragColor = grow.z > 0.5 ? vec4(1.0) : vec4(texture2D(tex, vUv).rgb, 0.25); }"#;
#[repr(C)] struct Uniforms { grow: [f32; 4] }
pub struct Post { trail: Pipeline, invert: Pipeline, quad: Bindings, history: Vec<TextureId>, frame: usize, offset: i32, dir: i32 }
impl Post {
    pub fn new(ctx: &mut dyn RenderingBackend) -> Result<Post, String> {
        let mut pipe = |src, dst| -> Result<Pipeline, String> {
            let shader = ctx.new_shader(ShaderSource::Glsl { vertex: VERT, fragment: FRAG }, ShaderMeta { images: vec!["tex".into()], uniforms: UniformBlockLayout { uniforms: vec![UniformDesc::new("grow", UniformType::Float4)] } }).map_err(|e| e.to_string())?;
            Ok(ctx.new_pipeline(&[BufferLayout::default()], &[VertexAttribute::new("pos", VertexFormat::Float2)], shader, PipelineParams { color_blend: Some(BlendState::new(Equation::Add, src, dst)), ..Default::default() }))
        };
        let trail = pipe(BlendFactor::Value(BlendValue::SourceAlpha), BlendFactor::OneMinusValue(BlendValue::SourceAlpha))?;
        let invert = pipe(BlendFactor::OneMinusValue(BlendValue::DestinationColor), BlendFactor::Zero)?;
        let history: Vec<TextureId> = (0..8).map(|_| ctx.new_texture_from_data_and_format(&[0u8; 256 * 256 * 4], TextureParams { width: 256, height: 256, ..Default::default() })).collect();
        let v: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let quad = Bindings { vertex_buffers: vec![ctx.new_buffer(BufferType::VertexBuffer, BufferUsage::Immutable, BufferSource::slice(&v))], index_buffer: ctx.new_buffer(BufferType::IndexBuffer, BufferUsage::Immutable, BufferSource::slice(&[0u32, 1, 2, 0, 2, 3])), images: vec![history[0]] };
        Ok(Post { trail, invert, quad, history, frame: 0, offset: 0, dir: 1 })
    }
    /// call with the 3D view drawn and its pass still open
    pub fn draw(&mut self, ctx: &mut dyn RenderingBackend, blur: bool, invert: bool) {
        let (w, h) = window::screen_size(); let (w, h) = (w as usize, h as usize);
        if w == 0 || h == 0 { return; }
        if blur {
            let mut full = vec![0u8; w * h * 4];
            unsafe { gl::glReadPixels(0, 0, w as i32, h as i32, gl::GL_RGBA, gl::GL_UNSIGNED_BYTE, full.as_mut_ptr() as *mut _); }
            let mut small = vec![255u8; 256 * 256 * 4];
            for y in 0..256 { for x in 0..256 { let (s, d) = ((y * h / 256 * w + x * w / 256) * 4, (y * 256 + x) * 4); small[d..d + 3].copy_from_slice(&full[s..s + 3]); } }
            ctx.texture_update(self.history[self.frame & 7], &small);
            if self.frame & 63 != 0 {
                self.offset += self.dir;
                if !(0..=31).contains(&self.offset) { self.dir = -self.dir; self.offset += self.dir; }
            }
            ctx.apply_pipeline(&self.trail);
            for t in &self.history {
                self.quad.images[0] = *t;
                ctx.apply_bindings(&self.quad);
                ctx.apply_uniforms(UniformsSource::table(&Uniforms { grow: [(w as i32 + 2 * self.offset) as f32 / w as f32, (h as i32 + 2 * self.offset) as f32 / h as f32, 0.0, 0.0] }));
                ctx.draw(0, 6, 1);
            }
            self.frame += 1;
        }
        if invert {
            ctx.apply_pipeline(&self.invert);
            ctx.apply_bindings(&self.quad);
            ctx.apply_uniforms(UniformsSource::table(&Uniforms { grow: [1.0, 1.0, 1.0, 0.0] }));
            ctx.draw(0, 6, 1);
        }
    }
}
