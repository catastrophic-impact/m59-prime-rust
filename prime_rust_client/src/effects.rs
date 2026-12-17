// Spell and arrow effects (web client world state.ts): projectiles in flight (project.c) and the screen effects (effect.c, BP_EFFECT). No drawing here.
// A projectile is a Thing in g.things under an id of our own (SHOT_ID and up), like a pet; nothing about it is sent.
use crate::{game::{Game, Thing}, proto_gen as P, wire::{self, R}};
const SHOT_ID: u32 = 0xf800_0000;
const FOLLOW_GROUND: u32 = 1;
struct Shot { id: u32, from: (f64, f64), to: (f64, f64), progress: f64, per_ms: f64, ground: bool }
#[derive(Default)] pub struct Effects {
    pub paralyzed: bool, pub blind: bool,
    /// the weather the server says it is
    pub raining: bool, pub snowing: bool, pub sand: bool, pub fireworks: bool,
    /// milliseconds left of each
    pub pain: f64, pub whiteout: f64, pub invert: f64, pub shake: f64, pub blur: f64, pub waver: f64,
    /// a colour flash by xlat id, for `flash_ms`; and one that stays until the server clears it (phase)
    pub flash: i32, flash_ms: f64, pub hold: i32,
    shots: Vec<Shot>, next: u32,
}
impl Effects {
    pub fn read(&mut self, r: &mut R) -> Result<(), String> {
        let capped = |d: i32, most: f64| if !(0..=10000).contains(&d) { most } else { d as f64 };
        let longer = |now: f64, d: i32| (now + if d < 0 { 10000.0 } else { d as f64 }).min(200000.0);
        match r.u16()? {
            1 => self.invert = r.i32()? as f64,
            2 => self.shake = r.i32()? as f64,
            3 => self.paralyzed = true,
            4 => self.paralyzed = false,
            5 => self.blind = true,
            6 => self.blind = false,
            7 => self.pain = capped(r.i32()?, 10000.0),
            8 => self.blur = longer(self.blur, r.i32()?),
            14 => self.waver = longer(self.waver, r.i32()?),
            15 => { self.flash_ms = capped(r.i32()?, 1000.0); let x = r.i32()?; self.flash = if (0..=255).contains(&x) { x } else { 0 }; }
            16 => self.whiteout = capped(r.i32()?, 10000.0),
            17 => self.hold = r.i32()?,
            9 => self.raining = true,
            10 => self.snowing = true,
            11 => (self.raining, self.snowing, self.fireworks) = (false, false, false),
            12 => self.sand = true,
            13 => self.sand = false,
            18 => self.fireworks = true,
            _ => {}
        }
        Ok(())
    }
    /// what is laid over the view, bottom to top, as ARGB (d3drender.c D3DPostOverlayEffects)
    pub fn washes(&self) -> Vec<u32> {
        let mut out: Vec<u32> = [self.flash, self.hold].into_iter().filter(|&x| x > 0).map(flash_colour).collect();
        if self.whiteout > 0.0 { out.push(((self.whiteout.min(500.0) * 255.0 / 500.0).max(200.0) as u32) << 24 | 0xffffff); }
        if self.pain > 0.0 && crate::settings::on("pain") { out.push(((self.pain.min(2000.0) * 204.0 / 2000.0) as u32) << 24 | 0xff0000); }
        out
    }
}
fn flash_colour(x: i32) -> u32 {
    let red = |a: u32| a << 24 | 0xff0000;
    match x {
        0x41 => red(25), 0x42 => red(50), 0x43 | 0x51 => red(75), 0x44 => red(100), 0x45 => red(125), 0x46 => red(150), 0x47 => red(175), 0x48 | 0x57 => red(200), 0x49 => red(225), 0x4a => red(255),
        0x79 | 0x39 => 0xffffffff,
        0x70..=0x78 => ((x as u32 - 0x6f) * 25) << 24 | 0xffffff,
        0x53 => 0x4000ff00, 0x56 => 0x8000ff00, 0x59 => 0xc000ff00,
        0x52 => 0x400000ff, 0x55 => 0x800000ff, 0x58 => 0xc00000ff,
        _ => 0xff000000,
    }
}
impl Game {
    /// BP_SHOOT: from one object to another; BP_RADIUS_SHOOT: a ring of them out from one
    pub fn shoot(&mut self, kind: i32, r: &mut R) -> Result<(), String> {
        let icon = r.u32()?; let look = wire::shot_look(r)?;
        let source = r.u32()? & 0x0fff_ffff;
        let dest = if kind == P::BP_SHOOT { Some(r.u32()? & 0x0fff_ffff) } else { None };
        let (speed, flags) = (r.u8()? as f64, r.u16()?);
        let (range, number) = if dest.is_none() { (r.u8()? as f64, r.u8()?) } else { (0.0, 1) };
        let mut light = wire::Light { flags: r.u16()?, ..Default::default() };
        if light.flags != 0 { light.intensity = r.u8()?; light.color = r.u16()?; }
        let at = |g: &Game, id: u32| if id == g.me { Some((g.x, g.y)) } else { g.things.get(&id).map(|t| (t.x, t.y)) };
        let Some(from) = at(self, source) else { return Ok(()) };
        let ends: Vec<(f64, f64)> = match dest {
            Some(d) if d == source => vec![],
            Some(d) => at(self, d).into_iter().collect(),
            None => (0..number).map(|i| { let a = std::f64::consts::TAU * i as f64 / number as f64; (from.0 + range * 1000.0 * a.cos(), from.1 + range * 1000.0 * a.sin()) }).collect(),
        };
        for to in ends {
            let dist = (to.0 - from.0).hypot(to.1 - from.1) / 1024.0;
            let id = SHOT_ID + self.fx.next; self.fx.next = (self.fx.next + 1) & 0xffffff;
            let info = wire::Object { id, amount: None, icon, name: 0, flags: 0, drawing: 0, minimap: 0, name_color: 0, move_on: 0, light: light.clone(), look: look.clone() };
            let angle = ((to.1 - from.1).atan2(to.0 - from.0) * 4096.0 / std::f64::consts::TAU).round() as i32 & 4095;
            let mut t = Thing::local(info, look.clone(), from, angle, 1.0, 0.0); t.bright = true;
            self.things.insert(id, t);
            self.fx.shots.push(Shot { id, from, to, progress: 0.0, per_ms: if speed == 0.0 || dist == 0.0 { 1.0 } else { speed / 1000.0 / dist }, ground: flags & FOLLOW_GROUND != 0 });
        }
        Ok(())
    }
    /// every frame: the effects run out, the projectiles fly and are gone when they arrive
    pub fn update_effects(&mut self, dt: f64) {
        let fx = &mut self.fx;
        for t in [&mut fx.pain, &mut fx.whiteout, &mut fx.invert, &mut fx.shake, &mut fx.blur, &mut fx.waver, &mut fx.flash_ms] { *t = (*t - dt).max(0.0); }
        if fx.flash_ms == 0.0 { fx.flash = 0; }
        let (things, live) = (&mut self.things, self.live.as_ref());
        let floor = |x: f64, y: f64| live.and_then(|l| l.room.sector_at(x, y).filter(|&s| s != 0).map(|s| l.room.sectors[s as usize - 1].floor_at(x, y))).unwrap_or(0.0);
        fx.shots.retain_mut(|s| {
            s.progress += s.per_ms * dt;
            // gone with the room, or there
            let Some(t) = things.get_mut(&s.id) else { return false };
            if s.progress >= 1.0 { things.remove(&s.id); return false; }
            (t.x, t.y) = (s.from.0 + s.progress * (s.to.0 - s.from.0), s.from.1 + s.progress * (s.to.1 - s.from.1));
            // from the shooter's height to the target's, unless it runs along the ground
            t.fly = if s.ground { 0.0 } else { let a = floor(s.from.0, s.from.1); a + s.progress * (floor(s.to.0, s.to.1) - a) - floor(t.x, t.y) };
            true
        });
    }
}

pub fn is_shot(id: u32) -> bool { id >> 24 == SHOT_ID >> 24 }
