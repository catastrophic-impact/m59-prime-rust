// The game's file formats, ported from the web client's packages/formats.
#![allow(dead_code)]   // fields the renderer will read
pub mod bgf; pub mod inflate; pub mod palette; pub mod roo;
pub struct Fnv(pub u32);
impl Fnv {
    pub fn new() -> Fnv { Fnv(0x811c9dc5) }
    pub fn bytes(&mut self, b: &[u8]) { for &x in b { self.0 = (self.0 ^ x as u32).wrapping_mul(0x01000193); } }
    pub fn num(&mut self, v: f64) { self.bytes(&(v + 0.0).to_le_bytes()); }   // + 0.0: -0 and 0 hash the same
}
/// One line per file: name and a hash of everything parsed out of it.
pub fn check(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    let res = std::fs::read(path).map_err(|e| e.to_string()).and_then(|d| if name.ends_with(".roo") { roo::parse(&d).map(|r| roo::digest(&r) ^ crate::render::geometry::digest(&r).rotate_left(1)) } else {
        bgf::parse(&d).map(|b| { let mut h = Fnv::new(); h.bytes(b.name.as_bytes()); h.num(b.version as f64); h.num(b.shrink as f64);
            for m in &b.bitmaps { for v in [m.width, m.height, m.x_offset, m.y_offset] { h.num(v as f64); } for s in &m.hotspots { for v in [s.number as i32, s.x, s.y] { h.num(v as f64); } } h.bytes(&m.pixels); }
            for g in &b.groups { h.num(g.len() as f64); for &i in g { h.num(i as f64); } } h.0 })
    });
    match res { Ok(h) => format!("{name} {h:08x}"), Err(e) => format!("{name} ERROR {e}") }
}
