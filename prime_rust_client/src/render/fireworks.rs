// Fireworks while the server says so (web client particles.ts = d3dparticle.c): a row of 12 launch points that follow the eye, each bursting into a ball of
// coloured sparks that flies until it is spent, then the next.
use crate::audio;
#[derive(Clone, Default)] struct Spark { energy: i32, shown: bool, pos: [f64; 3], velocity: [f64; 3], color: [u8; 3] }
struct Emitter { timer: i32, timer_base: i32, alive: i32, pos: [f64; 3], sparks: Vec<Spark> }
const ENERGY: i32 = 120; const SPARKS: usize = 512;
pub struct Fireworks { emitters: Vec<Emitter>, seed: u64 }
impl Fireworks {
    pub fn new() -> Fireworks {
        let mut f = Fireworks { emitters: vec![], seed: 0x2545f4914f6cdd1d };
        for i in 0..12 { let t = f.rand() % 120; f.emitters.push(Emitter { timer: t, timer_base: t, alive: 0, pos: [12000.0, -3000.0 + 500.0 * i as f64, 3600.0], sparks: vec![Spark::default(); SPARKS] }); }
        f
    }
    fn rand(&mut self) -> i32 { self.seed ^= self.seed << 13; self.seed ^= self.seed >> 7; self.seed ^= self.seed << 17; (self.seed >> 33) as i32 & 0x7fff }
    pub fn follow(&mut self, by: [f64; 3]) { for e in &mut self.emitters { for k in 0..3 { e.pos[k] += by[k]; } } }
    /// D3DParticleSystemUpdateBurst
    pub fn step(&mut self) {
        let mut heard = false;
        for n in 0..self.emitters.len() {
            if self.emitters[n].alive > 0 {
                for i in 0..SPARKS {
                    let e = &mut self.emitters[n];
                    let p = &mut e.sparks[i];
                    p.shown = false;
                    if p.energy == 0 { continue; }
                    p.energy -= 1;
                    if p.energy == 0 { e.alive -= 1; continue; }
                    p.shown = true;
                    let (first, at) = (i == 0 && p.energy == ENERGY - 1, (p.pos[0], p.pos[1]));
                    for k in 0..3 { p.pos[k] += p.velocity[k]; }
                    if first && !heard && self.rand() % 2 != 0 { audio::play("firework.ogg", 0, Some(at)); heard = true; }
                    // one in ten dims (unsigned bytes: 0 wraps to 255)
                    if self.rand() % 10 == 1 { for c in &mut self.emitters[n].sparks[i].color { *c = c.wrapping_sub(1); } }
                }
                for k in 0..2 { if self.emitters[n].pos[k] > 0.0 { let (up, by) = (self.rand() & 1 != 0, (self.rand() % 48) as f64); self.emitters[n].pos[k] += if up { by } else { -by }; } }
            }
            let e = &mut self.emitters[n];
            e.timer -= 1;
            if e.timer > 0 { continue; }
            e.timer = e.timer_base;
            if e.alive > 0 { continue; }
            e.alive = SPARKS as i32;
            let (color, pos) = ([0; 3].map(|_: u8| (self.rand() % 256) as u8), self.emitters[n].pos);
            for i in 0..SPARKS {
                // D3DParticleInitPosSpeedSphere, with its quadrant quirks (the angle is in degrees but used as radians)
                let (angle, speed) = (self.rand() % 360, (self.rand() % 9) as f64);
                let (s, c) = (angle as f64).sin_cos();
                let (x, y) = match angle { 0..=89 => (c, s), 90..=179 => (-c, s), 180..=269 => (c, -s), _ => (-c, s) };
                let z = (self.rand() % 11 - 5) as f64;
                self.emitters[n].sparks[i] = Spark { energy: ENERGY, shown: false, pos, velocity: [x * speed, y * speed, z], color };
            }
        }
    }
    /// position, velocity and colour of every spark to draw
    pub fn shown(&self) -> impl Iterator<Item = ([f64; 3], [f64; 3], [f32; 4])> + '_ {
        self.emitters.iter().flat_map(|e| &e.sparks).filter(|p| p.shown && p.energy > 0).map(|p| (p.pos, p.velocity, [p.color[0] as f32 / 255.0, p.color[1] as f32 / 255.0, p.color[2] as f32 / 255.0, 220.0 / 255.0]))
    }
}
