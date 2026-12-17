// The camera views on V (web client gameScene.ts ViewMode): first person; chase, which orbits with the mouse and walks the way the keys point; behind; front.
// Outside our eyes we are drawn like anyone else, and there are no first-person hands.
use crate::{formats::roo, game::{Game, Thing}};
use std::{f64::consts::TAU, time::{Duration, Instant}};

const SQ: f64 = 1024.0;
const ARM_MIN: f64 = 0.8 * SQ; const ARM_MAX: f64 = 5.0 * SQ; const ARM_STEP: f64 = SQ / 4.0;
const TILT: f32 = 0.349; const START_PITCH: f32 = -0.105;
/// the camera rises this much of its distance, so we stand low in the view
const HEAD_DROP: f64 = 0.0612;
const WALL_GAP: f64 = 0.15 * SQ; const NEAREST: f64 = 0.1 * SQ;
const WALK_LINGER: Duration = Duration::from_millis(250);
pub const SELF_ID: u32 = 0xf700_0000;
#[derive(Clone, Copy, PartialEq, Default)] enum Mode { #[default] First, Chase, Behind, Front }
pub struct Outside {
    mode: Mode, arm: f64, chase: f64, epoch: u32,
    me: Option<Thing>, dressed: (u32, bool), at: (f64, f64), stepped: Option<Instant>,
}
impl Default for Outside { fn default() -> Outside { Outside { mode: Mode::First, arm: 3.0 * SQ, chase: 0.0, epoch: 0, me: None, dressed: (0, false), at: (0.0, 0.0), stepped: None } } }
impl Outside {
    pub fn on(&self) -> bool { self.mode != Mode::First }
    fn set(&mut self, m: Mode, angle: i32, pitch: &mut f32) -> &'static str {
        if m == Mode::Chase { self.chase = angle as f64; }
        self.mode = m; *pitch = self.straight();
        match m { Mode::First => "First person", Mode::Chase => "Chase camera", Mode::Behind => "Behind", Mode::Front => "Front" }
    }
    pub fn cycle(&mut self, angle: i32, pitch: &mut f32) -> &'static str {
        self.set(match self.mode { Mode::First => Mode::Chase, Mode::Chase => Mode::Behind, Mode::Behind => Mode::Front, Mode::Front => Mode::First }, angle, pitch)
    }
    /// the wheel: out of our eyes into the chase view, nearer and farther, and all the way in is back again
    pub fn wheel(&mut self, out: bool, angle: i32, pitch: &mut f32) -> Option<&'static str> {
        match self.mode {
            Mode::First => return out.then(|| self.set(Mode::Chase, angle, pitch)),
            Mode::Chase if !out && self.arm <= ARM_MIN => return Some(self.set(Mode::First, angle, pitch)),
            _ => self.arm = (self.arm + if out { ARM_STEP } else { -ARM_STEP }).clamp(ARM_MIN, ARM_MAX),
        }
        None
    }
    pub fn straight(&self) -> f32 { if self.on() { START_PITCH } else { 0.0 } }
    pub fn tilt(&self, pitch: f32, up: f32) -> f32 {
        let limit = if self.on() { TILT } else { 1.2 };
        (pitch + if self.mode == Mode::Front { -up } else { up }).clamp(-limit, limit)
    }
    /// the mouse: in the chase view it turns the camera and not us. False = it is ours to turn
    pub fn orbit(&mut self, by: f64) -> bool {
        if self.mode != Mode::Chase { return false; }
        self.chase = (self.chase + by).rem_euclid(4096.0); true
    }
    /// in the chase view the keys point the way to go as the camera sees it: how far to turn before walking forward
    pub fn steer(&self, forward: i32, strafe: i32, angle: i32) -> Option<f64> {
        if self.mode != Mode::Chase || (forward == 0 && strafe == 0) { return None; }
        let facing = self.chase + (strafe as f64).atan2(forward as f64) * 4096.0 / TAU;
        Some((facing.round() - angle as f64 + 6144.0).rem_euclid(4096.0) - 2048.0)
    }
    /// the heading (radians) and place of the camera, from our head
    pub fn camera(&mut self, g: &Game, pitch: f32, eye: [f32; 3]) -> (f32, [f32; 3]) {
        if self.epoch != g.room_epoch { (self.epoch, self.chase) = (g.room_epoch, g.angle as f64); }
        let heading = match self.mode { Mode::Chase => self.chase, Mode::Front => (g.angle + 2048) as f64, _ => g.angle as f64 } * TAU / 4096.0;
        if !self.on() { return (heading as f32, eye); }
        let p = pitch as f64;
        let out = [-heading.cos() * p.cos(), -heading.sin() * p.cos(), -p.sin() + HEAD_DROP];
        let reach = (out[0] * out[0] + out[1] * out[1] + out[2] * out[2]).sqrt();
        let out = out.map(|c| c / reach);
        let head = (g.x, g.y, g.z + 768.0);
        let at = |d: f64| (head.0 + out[0] * d, head.1 + out[1] * d, head.2 + out[2] * d);
        let free = |r: &roo::Room, (x, y, z): (f64, f64, f64)| r.sector_at(x, y).filter(|&s| s != 0).map_or(false, |s| {
            let s = &r.sectors[s as usize - 1]; z > s.floor_at(x, y) + 32.0 && (s.ceiling_type == 0 || z < s.ceiling_at(x, y) - 32.0)
        });
        let want = self.arm * reach;
        let mut dist = want;
        if let (Some(rm), Some(live)) = (g.room.as_ref(), g.live.as_ref()) {
            let mut d = 0.0;
            while d < want + WALL_GAP {
                d += 48.0;
                let q = at(d);
                if !free(&live.room, q) || !rm.sight_line(head, q) { dist = want.min((d - WALL_GAP).max(NEAREST)); break; }
            }
        }
        let c = at(dist);
        (heading as f32, [c.0 as f32, c.1 as f32, c.2 as f32])
    }
    /// puts our own figure among the room's things for this frame; `leave` takes it out again
    pub fn enter(&mut self, g: &mut Game, eye: [f32; 3]) {
        let moved = (g.x, g.y) != self.at; self.at = (g.x, g.y);
        if moved { self.stepped = Some(Instant::now()); }
        if !self.on() { return; }
        let Some(me) = &g.me_info else { return };
        let walking = self.stepped.map_or(false, |t| t.elapsed() < WALK_LINGER);
        if self.me.is_none() || self.dressed != (g.me_version, walking) {
            let mut info = me.clone();
            info.id = SELF_ID; info.flags = 0; info.minimap = 0;
            if walking { if let Some(m) = &g.me_moving { info.look = m.clone(); } }
            let moving = info.look.clone();
            self.me = Some(Thing::local(info, moving, (g.x, g.y), g.angle, 1.0, 0.0));
            self.dressed = (g.me_version, walking);
        }
        let mut t = self.me.take().unwrap();
        // a little toward the camera, or standing against a wall we flicker into it
        let (dx, dy) = (eye[0] as f64 - g.x, eye[1] as f64 - g.y);
        let nudge = 48.0 / dx.hypot(dy).max(96.0);
        (t.x, t.y, t.angle) = (g.x + dx * nudge, g.y + dy * nudge, g.angle);
        t.fly = g.room.as_ref().and_then(|r| r.floor_base(g.x, g.y)).map_or(0.0, |f| (g.z - f).max(0.0));
        g.things.insert(SELF_ID, t);
    }
    pub fn leave(&mut self, g: &mut Game) {
        if let Some(t) = g.things.remove(&SELF_ID) { self.me = Some(t); }
    }
}
