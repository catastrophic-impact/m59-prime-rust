// Enhanced Lighting's moods: the light by the hour and the kind of room. Port of the web client's moods.ts, sunPath.ts, mood.ts and moodZone.ts.
use crate::{formats::roo, game::Game};
use std::time::Instant;
type Rgb = [f32; 3];
#[derive(Clone, Copy)] pub struct Mood {
    pub sun_color: Rgb, pub sun_strength: f32, pub ambient_color: Rgb, pub ambient_scale: f32,
    pub haze_color: Rgb, pub haze_density: f32, pub haze_start: f32, pub fog_color: Rgb,
    pub sky_tint: Rgb, pub sky_brightness: f32, pub flame_scale: f32,
    pub exposure: f32, pub saturation: f32, pub contrast: f32, pub shadow_gain: Rgb, pub highlight_gain: Rgb,
    pub bloom: f32, pub vignette: f32, pub window_glow: f32, pub window_daylight: f32,
}
pub const NEUTRAL: Mood = Mood { sun_color: [1.0; 3], sun_strength: 0.0, ambient_color: [1.0; 3], ambient_scale: 1.0, haze_color: [0.0; 3], haze_density: 0.0, haze_start: 0.0, fog_color: [0.0; 3], sky_tint: [1.0; 3], sky_brightness: 1.0, flame_scale: 1.0,
    exposure: 1.0, saturation: 1.0, contrast: 1.0, shadow_gain: [1.0; 3], highlight_gain: [1.0; 3], bloom: 1.4, vignette: 0.28, window_glow: 0.0, window_daylight: 0.0 };
fn kelvin(k: f32) -> Rgb {
    let t = k / 100.0;
    let r = if t <= 66.0 { 255.0 } else { 329.69873 * (t - 60.0).powf(-0.13320476) };
    let g = if t <= 66.0 { 99.4708 * t.ln() - 161.11957 } else { 288.12216 * (t - 60.0).powf(-0.075514846) };
    let b = if t >= 66.0 { 255.0 } else if t <= 19.0 { 0.0 } else { 138.51773 * (t - 10.0).ln() - 305.0448 };
    [r, g, b].map(|v| (v / 255.0).clamp(0.0, 1.0))
}
fn mul3(a: Rgb, b: Rgb) -> Rgb { [a[0] * b[0], a[1] * b[1], a[2] * b[2]] }
fn named(name: &str) -> Mood {
    let sun = |k: f32| mul3(kelvin(k), [1.0, 0.93, 0.84]);
    match name {
        "outdoor_day" => Mood { sun_color: sun(4900.0), sun_strength: 0.75, ambient_color: [0.9, 0.96, 1.08], ambient_scale: 0.6, haze_color: [0.66, 0.71, 0.79], haze_density: 6e-6, haze_start: 8192.0, fog_color: [0.66, 0.71, 0.79], flame_scale: 0.8, exposure: 1.05, saturation: 1.08, contrast: 1.08, shadow_gain: [0.95, 0.98, 1.05], highlight_gain: [1.04, 1.01, 0.96], ..NEUTRAL },
        "outdoor_morning" => Mood { sun_color: sun(5600.0), sun_strength: 0.62, ambient_scale: 0.66, haze_color: [0.74, 0.77, 0.82], haze_density: 2.2e-5, haze_start: 3072.0, fog_color: [0.74, 0.77, 0.82], saturation: 1.0, highlight_gain: [1.0; 3], sky_brightness: 0.95, ..named("outdoor_day") },
        "outdoor_dusk" => Mood { sun_color: sun(2900.0), sun_strength: 0.66, ambient_color: [0.9, 0.84, 0.96], ambient_scale: 0.7, haze_color: [0.52, 0.42, 0.44], haze_density: 1.3e-5, haze_start: 4096.0, fog_color: [0.3, 0.24, 0.28], flame_scale: 1.0, exposure: 0.96, saturation: 1.1, highlight_gain: [1.08, 0.98, 0.88], sky_tint: [1.05, 0.92, 0.86], bloom: 1.6, window_glow: 0.5, ..named("outdoor_day") },
        "outdoor_night" => Mood { sun_color: mul3(kelvin(8000.0), [0.75, 0.85, 1.0]), sun_strength: 0.14, ambient_color: [0.72, 0.82, 1.08], ambient_scale: 1.0, haze_color: [0.04, 0.05, 0.09], haze_density: 1.5e-5, haze_start: 4096.0, fog_color: [0.01, 0.015, 0.035], flame_scale: 1.15, exposure: 1.05, saturation: 0.85, contrast: 1.06, shadow_gain: [0.9, 0.95, 1.12], highlight_gain: [1.06, 1.0, 0.9], sky_tint: [0.85, 0.9, 1.05], bloom: 1.8, vignette: 0.35, window_glow: 1.0, ..named("outdoor_day") },
        "interior_day" => Mood { ambient_color: [1.0, 0.98, 0.95], window_daylight: 0.6, contrast: 1.02, vignette: 0.32, ..NEUTRAL },
        "interior_night" => Mood { window_daylight: 0.0, ambient_color: [0.95, 0.9, 0.85], exposure: 0.95, flame_scale: 1.1, saturation: 0.95, ..named("interior_day") },
        "inn" => Mood { ambient_color: [1.0, 0.9, 0.76], saturation: 1.05, highlight_gain: [1.05, 1.0, 0.92], flame_scale: 1.15, bloom: 1.6, ..named("interior_day") },
        "inn_night" => Mood { window_daylight: 0.0, ambient_color: [0.97, 0.85, 0.7], exposure: 0.95, flame_scale: 1.25, ..named("inn") },
        "underground" => Mood { ambient_color: [0.86, 0.91, 1.02], window_daylight: 0.0, flame_scale: 1.1, saturation: 0.82, contrast: 1.12, shadow_gain: [0.88, 0.95, 1.12], highlight_gain: [1.06, 1.0, 0.92], bloom: 1.6, vignette: 0.4, ..NEUTRAL },
        "underworld" => Mood { ambient_color: [1.0, 0.92, 0.85], saturation: 0.9, ..named("underground") },
        _ => NEUTRAL,
    }
}
type Cycle = &'static [(f32, &'static str)];
const OUTDOOR: Cycle = &[(0.0, "outdoor_night"), (4.5, "outdoor_night"), (6.5, "outdoor_morning"), (9.5, "outdoor_day"), (16.5, "outdoor_day"), (18.5, "outdoor_dusk"), (21.0, "outdoor_night")];
const INTERIOR: Cycle = &[(0.0, "interior_night"), (5.5, "interior_night"), (8.0, "interior_day"), (18.0, "interior_day"), (20.5, "interior_night")];
const INN: Cycle = &[(0.0, "inn_night"), (5.5, "inn_night"), (8.0, "inn"), (18.0, "inn"), (20.5, "inn_night")];
const UNDERGROUND: Cycle = &[(0.0, "underground")];
const UNDERWORLD: Cycle = &[(0.0, "underworld")];
fn blend(a: &Mood, b: &Mood, t: f32) -> Mood {
    let t = t.clamp(0.0, 1.0);
    let f = |x: f32, y: f32| x + (y - x) * t;
    let c = |x: Rgb, y: Rgb| [f(x[0], y[0]), f(x[1], y[1]), f(x[2], y[2])];
    Mood { sun_color: c(a.sun_color, b.sun_color), sun_strength: f(a.sun_strength, b.sun_strength), ambient_color: c(a.ambient_color, b.ambient_color), ambient_scale: f(a.ambient_scale, b.ambient_scale),
        haze_color: c(a.haze_color, b.haze_color), haze_density: f(a.haze_density, b.haze_density), haze_start: f(a.haze_start, b.haze_start), fog_color: c(a.fog_color, b.fog_color),
        sky_tint: c(a.sky_tint, b.sky_tint), sky_brightness: f(a.sky_brightness, b.sky_brightness), flame_scale: f(a.flame_scale, b.flame_scale),
        exposure: f(a.exposure, b.exposure), saturation: f(a.saturation, b.saturation), contrast: f(a.contrast, b.contrast), shadow_gain: c(a.shadow_gain, b.shadow_gain), highlight_gain: c(a.highlight_gain, b.highlight_gain),
        bloom: f(a.bloom, b.bloom), vignette: f(a.vignette, b.vignette), window_glow: f(a.window_glow, b.window_glow), window_daylight: f(a.window_daylight, b.window_daylight) }
}
fn smooth(e0: f32, e1: f32, x: f32) -> f32 { let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
fn at(cycle: Cycle, hour: f32) -> Mood {
    if cycle.len() == 1 { return named(cycle[0].1); }
    let i = cycle.iter().rposition(|k| k.0 <= hour).unwrap_or(cycle.len() - 1);
    let ((h0, m0), (mut h1, m1)) = (cycle[i], cycle[(i + 1) % cycle.len()]);
    if h1 <= h0 { h1 += 24.0; }
    let h = if hour < h0 { hour + 24.0 } else { hour };
    blend(&named(m0), &named(m1), smooth(0.0, 1.0, (h - h0) / (h1 - h0)))
}
fn storm(m: &Mood, snow: bool, amount: f32) -> Mood {
    if amount <= 0.0 { return *m; }
    let mut s = *m;
    let tint = if snow { [1.08, 1.1, 1.14] } else { [0.75, 0.8, 0.9] };
    (s.haze_color, s.fog_color) = (mul3(m.haze_color, tint), mul3(m.fog_color, tint));
    if snow {
        s.sun_strength *= 0.25; s.haze_density *= 2.5; s.haze_start *= 0.3; s.sky_brightness *= 0.75; s.exposure *= 0.96; s.saturation *= 0.82; s.contrast *= 0.94;
    } else {
        s.sun_strength *= 0.15; s.ambient_scale *= 0.9; s.haze_density *= 3.0; s.haze_start = 0.0; s.sky_brightness *= 0.6; s.exposure *= 0.9; s.saturation *= 0.8; s.contrast *= 0.95; s.window_daylight *= 0.35;
    }
    blend(m, &s, amount)
}
/// a sky overlay's direction in client axes (x east, y south, z up)
pub fn sky_direction(angle: f32, height: f32) -> [f32; 3] {
    let (az, el) = (angle * std::f32::consts::TAU / 4096.0, (height / 512.0).atan());
    [el.cos() * az.cos(), el.cos() * az.sin(), el.sin()]
}
/// sun.kod NewGameHour's formulas, at a fractional hour
pub fn sun_at(hour: f32) -> [f32; 3] {
    let h = hour.rem_euclid(24.0);
    sky_direction((h + 19.0).rem_euclid(24.0) * 130.0, (420.0 - 7.0 * (h - 13.0) * (h - 13.0)).max(-200.0))
}
#[derive(Clone, Copy, PartialEq)] pub enum Kind { Outdoor, Interior, Inn, Underground, Underworld }
fn zone(room: &roo::Room, file: &str, terrain: &[String]) -> Kind {
    let stem = file.strip_suffix(".roo").unwrap_or(file);
    if stem == "uworld" { return Kind::Underworld; }
    if "tosinn tostavern barinn barlbar1 marinn jasinn jastavrn corinn razainn razabar kocinn koctav berginn jixa_inn".split(' ').any(|f| f == stem) { return Kind::Inn; }
    let (mut sky, mut all) = (0.0, 0.0);
    for n in &room.nodes {
        let roo::Node::Leaf { sector, points, .. } = n else { continue };
        if *sector == 0 || points.len() < 3 { continue; }
        let a: f64 = (0..points.len()).map(|i| { let (p, q) = (points[i], points[(i + 1) % points.len()]); p.0 * q.1 - q.0 * p.1 }).sum::<f64>().abs() / 2.0;
        all += a;
        if room.sectors[*sector as usize - 1].ceiling_type == 0 { sky += a; }
    }
    if all > 0.0 && sky / all >= 0.5 { return Kind::Outdoor; }
    if terrain.iter().any(|t| ["SEWERS", "CAVES", "MINES", "LAIR", "DUNGEON", "NECROPOLIS"].contains(&t.as_str())) || stem.contains("crypt") || stem.contains("sew") { return Kind::Underground; }
    Kind::Interior
}
/// the game's hours, timed from the server's changes of the sun, so the light moves between them
struct Clock { hour: Option<i32>, since: Instant, back: f32, hour_ms: f32 }
impl Clock {
    fn now(&mut self, server: i32) -> f32 {
        match self.hour {
            None => { (self.hour, self.since, self.back) = (Some(server), Instant::now(), self.hour_ms / 2.0); }
            Some(h) if h != server => {
                let took = self.since.elapsed().as_millis() as f32 + self.back;
                if server == (h + 1) % 24 && took > 20_000.0 && took < 1_800_000.0 { self.hour_ms = took; }
                (self.hour, self.since, self.back) = (Some(server), Instant::now(), 0.0);
            }
            _ => {}
        }
        server as f32 + ((self.since.elapsed().as_millis() as f32 + self.back) / self.hour_ms).clamp(0.0, 0.999)
    }
}
#[derive(Clone, Copy)] pub struct Frame {
    /// false: Enhanced Lighting is off, the original's light
    pub on: bool, pub mood: Mood, pub hour: f32,
    /// toward the sun or moon, and its colour times its strength
    pub sun_dir: [f32; 3], pub sun_color: Rgb,
    /// how dark the sun's shadows are
    pub shadow: f32,
}
pub const OFF: Frame = Frame { on: false, mood: NEUTRAL, hour: 12.0, sun_dir: [0.0, 0.0, 1.0], sun_color: [0.0; 3], shadow: 0.0 };
impl Frame {
    /// a figure's or the hands' light: tinted, and under open sky the sun on it (`lit` = how sunlit the floor is there)
    pub fn light(&self, rgb: [f32; 3], sky: bool, facing: f32, lit: f32) -> [f32; 3] {
        if !self.on { return rgb; }
        let s = if sky { self.mood.ambient_scale } else { 1.0 };
        let mut out = mul3(rgb, self.mood.ambient_color.map(|c| c * s));
        if sky && self.sun_dir[2] > 0.0 { let k = facing * lit; for i in 0..3 { out[i] += self.sun_color[i] * k; } }
        out
    }
}
pub struct Director { clock: Clock, file: String, kind: Kind, sky: bool, from: Option<Mood>, fade_at: Instant, last: Mood, storm: f32, snow: bool, shadow_fade: f32, tick: Instant }
impl Director {
    pub fn new() -> Director { Director { clock: Clock { hour: None, since: Instant::now(), back: 0.0, hour_ms: 300_000.0 }, file: String::new(), kind: Kind::Interior, sky: false, from: None, fade_at: Instant::now(), last: NEUTRAL, storm: 0.0, snow: false, shadow_fade: 0.0, tick: Instant::now() } }
    pub fn frame(&mut self, g: &Game, raining: bool, snowing: bool, map_ready: bool) -> Frame {
        let dt = self.tick.elapsed().as_secs_f32() * 1000.0; self.tick = Instant::now();
        let Some(l) = g.live.as_ref() else { return OFF };
        if !crate::settings::on("enhanced") { self.file.clear(); return OFF; }
        if g.room_file != self.file {
            self.from = if self.file.is_empty() { None } else { Some(self.last) };
            self.file = g.room_file.clone();
            self.kind = zone(&l.room, &self.file.to_lowercase(), g.land.terrain(&g.room_file));
            self.sky = l.room.sectors.iter().any(|s| s.ceiling_type == 0);
            (self.fade_at, self.shadow_fade) = (Instant::now(), 0.0);
        }
        let hour = crate::critters::hour(g).map_or(12.0, |h| self.clock.now(h));
        let cycle = match self.kind { Kind::Outdoor => OUTDOOR, Kind::Interior => INTERIOR, Kind::Inn => INN, Kind::Underground => UNDERGROUND, Kind::Underworld => UNDERWORLD };
        let mut mood = at(cycle, hour);
        // a roofed room's open courtyards get the day's sun
        if self.kind != Kind::Outdoor && self.sky { let out = at(OUTDOOR, hour); (mood.sun_color, mood.sun_strength, mood.ambient_scale) = (out.sun_color, out.sun_strength, out.ambient_scale); }
        if raining { self.snow = false; } else if snowing { self.snow = true; }
        let stormy = self.kind == Kind::Outdoor && (raining || snowing);
        self.storm += ((stormy as i32 as f32) - self.storm) * (dt / 8000.0).min(1.0);
        mood = storm(&mood, self.snow, self.storm);
        let fade = self.fade_at.elapsed().as_secs_f32() / 0.6;
        match self.from { Some(f) if fade < 1.0 => mood = blend(&f, &mood, smooth(0.0, 1.0, fade)), _ => self.from = None }
        self.last = mood;
        let sun = sun_at(hour);
        let (mut dir, mut strength) = (sun, smooth(0.0, 0.1, sun[2]));
        if sun[2] <= 0.0 {
            let moon = g.bg_overlays.values().find(|b| g.name(b.icon).eq_ignore_ascii_case("moon.bgf")).filter(|b| b.height > 0 && b.height < 0x8000);
            dir = moon.map_or(sky_direction(1024.0, 700.0), |m| sky_direction(m.angle as f32, m.height as f32));
            strength = smooth(0.0, -0.1, sun[2]) * if moon.is_some() { smooth(0.0, 0.1, dir[2]) } else { 1.0 };
        }
        let k = mood.sun_strength * strength;
        self.shadow_fade = if map_ready { (self.shadow_fade + dt / 1000.0).min(1.0) } else { 0.0 };
        Frame { on: true, mood, hour, sun_dir: dir, sun_color: mood.sun_color.map(|c| c * k), shadow: if sun[2] > 0.0 { 0.75 * self.shadow_fade * strength } else { 0.0 } }
    }
}
