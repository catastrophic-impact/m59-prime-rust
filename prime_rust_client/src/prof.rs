//! Frame timing probe: set PRIME_PROFILE=1 and the client prints, once a second, the milliseconds
//! each part of a frame took (average and worst); it waits for the graphics chip at every mark (glFinish), so GPU work lands in the stage that caused it.
use std::{sync::Mutex, time::Instant};
pub const NAMES: [&str; 11] = ["setup", "lights+occl", "room", "ground", "things", "weather", "glow+post", "labels", "ui", "upload", "swap"];
struct P { on: bool, t: Instant, sum: [f64; 11], max: [f64; 11], frames: u32, since: Instant }
static P: Mutex<Option<P>> = Mutex::new(None);
fn with(f: impl FnOnce(&mut P)) {
    let mut g = P.lock().unwrap();
    let p = g.get_or_insert_with(|| P { on: std::env::var_os("PRIME_PROFILE").is_some(), t: Instant::now(), sum: [0.0; 11], max: [0.0; 11], frames: 0, since: Instant::now() });
    if p.on { f(p); }
}
/// start of a frame
pub fn begin() { with(|p| p.t = Instant::now()); }
/// the time since the last mark belongs to stage `i`
pub fn mark(i: usize) { with(|p| { unsafe { miniquad::gl::glFinish(); } let ms = p.t.elapsed().as_secs_f64() * 1000.0; p.t = Instant::now(); p.sum[i] += ms; p.max[i] = p.max[i].max(ms); }); }
/// end of a frame: print once a second
pub fn end(w: usize, h: usize) {
    with(|p| {
        p.frames += 1;
        if p.since.elapsed().as_secs_f64() < 1.0 { return; }
        let n = p.frames as f64;
        let line: Vec<String> = (0..11).map(|i| format!("{} {:.1}/{:.1}", NAMES[i], p.sum[i] / n, p.max[i])).collect();
        println!("PROFILE {w}x{h} {} frames, ms avg/max: {} | total {:.1}", p.frames, line.join(", "), p.sum.iter().sum::<f64>() / n);
        p.sum = [0.0; 11]; p.max = [0.0; 11]; p.frames = 0; p.since = Instant::now();
    });
}
