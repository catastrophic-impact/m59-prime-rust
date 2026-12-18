//! Frame timing probe: set PRIME_PROFILE=1 and the client prints, once a second, the milliseconds
//! each part of a frame took (average and worst); it waits for the graphics chip at every mark (glFinish), so GPU work lands in the stage that caused it.
use std::{sync::Mutex, time::Instant};
pub const NAMES: [&str; 11] = ["setup", "lights+occl", "room", "ground", "things", "weather", "glow+post", "labels", "ui", "upload", "swap"];
struct P { on: bool, t: Instant, sum: [f64; 11], max: [f64; 11], frames: u32, since: Instant, gaps: Vec<f64>, last_end: Option<Instant>, gap_max: f64, slow: u32 }
static P: Mutex<Option<P>> = Mutex::new(None);
fn with(f: impl FnOnce(&mut P)) {
    let mut g = P.lock().unwrap();
    let p = g.get_or_insert_with(|| P { on: std::env::var_os("PRIME_PROFILE").is_some(), t: Instant::now(), sum: [0.0; 11], max: [0.0; 11], frames: 0, since: Instant::now(), gaps: vec![], last_end: None, gap_max: 0.0, slow: 0 });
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
        // the real time between two frames (what the player sees); `slow` = frames that took over 1.5x the average
        let now = Instant::now(); if let Some(l) = p.last_end { let gap = (now - l).as_secs_f64() * 1000.0; p.gap_max = p.gap_max.max(gap); p.gaps.push(gap); } p.last_end = Some(now);
        if p.since.elapsed().as_secs_f64() < 1.0 { return; }
        let n = p.frames as f64;
        let line: Vec<String> = (0..11).map(|i| format!("{} {:.1}/{:.1}", NAMES[i], p.sum[i] / n, p.max[i])).collect();
        let avg = p.gaps.iter().sum::<f64>() / p.gaps.len().max(1) as f64;
        p.slow = p.gaps.iter().filter(|g| **g > avg * 1.5).count() as u32;
        println!("PROFILE {w}x{h} {} frames, ms avg/max: {} | total {:.1} | frame gap avg {:.1} max {:.1} slow {}", p.frames, line.join(", "), p.sum.iter().sum::<f64>() / n, avg, p.gap_max, p.slow);
        p.gaps.clear(); p.gap_max = 0.0;
        p.sum = [0.0; 11]; p.max = [0.0; 11]; p.frames = 0; p.since = Instant::now();
    });
}
