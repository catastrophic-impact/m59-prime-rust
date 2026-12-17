// The arena show (web client arena/arenaView.ts + ambient/townsfolk.ts lookFor): fighters duelling for a crowd. The server runs it (prime_rust show/) and tells us who is where ten times a
// second; here they are dressed, placed between those messages and heard. Everyone and every wall is a Thing in g.things under an id of our own; nothing about them is sent.
use crate::{game::{Game, Thing}, wire::{self, Anim, Look, Overlay}};
use std::{collections::HashMap, time::Instant};

const ID: u32 = 0xf400_0000;
const RES: u32 = 0x7e60_0000;
#[derive(Default)] struct Outfit { name: String, desc: String, hides_hair: bool, bow: bool, art: Vec<String>, x: [u32; 7] }
// Outfit.art and .x, in the order the server writes them
const BODY: usize = 0; const ARM_L: usize = 1; const ARM_R: usize = 2; const LEGS: usize = 3; const HEAD: usize = 4; const EYES: usize = 5; const NOSE: usize = 6; const MOUTH: usize = 7;
const HAIR: usize = 8; const BEARD: usize = 9; const HAT: usize = 10; const WEAPON: usize = 11; const SHIELD: usize = 12; const SHIELD_EMBLEM: usize = 13; const EMBLEM: usize = 14;
const BODY_X: usize = 0; const ARMS_X: usize = 1; const LEGS_X: usize = 2; const HAIR_X: usize = 3; const SKIN_X: usize = 4; const SHIELD_X: usize = 5; const EMBLEM_X: usize = 6;
// poses (show/sim.rs Pose)
const WALK: u8 = 1; const WAVE: u8 = 2; const POINT: u8 = 3; const DANCE: u8 = 4; const CAST: u8 = 5; const ATTACK: u8 = 6; const CHEER: u8 = 7; const SHOOT: u8 = 8;
const WEBBED: u8 = 1; const BLIND: u8 = 2; const DAZZLED: u8 = 4; const WINNER: u8 = 16;
/// by the spell's number: its sound, and its projectile's art, frames and squares a second
const SPELLS: [(&str, &str, (i32, i32, f64), f64); 10] = [
    ("ffirebal.ogg", "fireball.bgf", (1, 2, 40.0), 10.0), ("fbolt.ogg", "lightnin.bgf", (2, 3, 40.0), 12.0), ("farenwala822m.ogg", "", (1, 1, 0.0), 0.0), ("faren.ogg", "", (1, 1, 0.0), 0.0), ("qor.ogg", "", (1, 1, 0.0), 0.0),
    ("farenwala822m.ogg", "", (1, 1, 0.0), 0.0), ("qblind.ogg", "blindring.bgf", (1, 6, 80.0), 10.0), ("sdazzle.ogg", "dazzlestar.bgf", (1, 6, 80.0), 10.0), ("qor.ogg", "", (1, 1, 0.0), 0.0), ("arrowswish1.ogg", "arrowner.bgf", (1, 1, 0.0), 8.0),
];
struct Figure { id: u32, from: (f64, f64), to: (f64, f64), at: Instant, built: Option<(u8, u8, u8, u8)>, say: Option<(String, f64)> }
struct Shot { id: u32, from: (f64, f64), to: (f64, f64), progress: f64, per_ms: f64 }
#[derive(Default)] pub struct Show {
    outfits: HashMap<u32, Outfit>, figures: HashMap<u32, Figure>, fields: HashMap<u32, (u32, u8)>, shots: Vec<Shot>, next: u32,
    res: HashMap<String, u32>, last: Option<Instant>, cheer_after: Option<Instant>,
    /// what has come from the server and not been shown yet (it needs the room's things)
    inbox: Vec<Vec<u8>>,
}
fn still(group: i32) -> Anim { let mut a = Anim::default(); a.group = group - 1; a }
fn once(period: f64, low: i32, high: i32, last: i32) -> Anim { Anim::once(low - 1, high - 1, last - 1, period) }
fn cycle(period: f64, low: i32, high: i32) -> Anim { Anim::cycle(low - 1, high - 1, period) }
impl Show {
    /// UC_ARENA_SHOW, positioned after the user command's number
    pub fn read(&mut self, r: &mut wire::R) { if self.inbox.len() < 512 { self.inbox.push(r.b[r.p..].to_vec()); } r.p = r.b.len(); }
    fn res(&mut self, rsc: &mut HashMap<i32, String>, file: &str) -> u32 {
        if let Some(&id) = self.res.get(file) { return id; }
        let id = RES + self.res.len() as u32; rsc.insert(id as i32, file.to_string()); self.res.insert(file.to_string(), id); id
    }
    /// how many fighters and onlookers are within `range` of us
    pub fn people_within(&self, g: &Game, range: f64) -> usize {
        self.figures.values().filter(|f| g.things.get(&f.id).map_or(false, |t| (t.x - g.x).hypot(t.y - g.y) < range)).count()
    }
    fn id(&mut self) -> u32 { self.next = (self.next + 1) & 0xffffff; ID + self.next }
    /// townsfolk.ts lookFor
    fn dress(&mut self, rsc: &mut HashMap<i32, String>, who: u32, pose: u8, frame: i32, st: u8) -> Look {
        let o = self.outfits.remove(&who).unwrap_or_default();
        let art = |i: usize| o.art.get(i).map_or("", String::as_str);
        let weapon = if st & WINNER != 0 { "" } else { art(WEAPON) };
        let (armed, shield) = (!weapon.is_empty(), if o.bow { "" } else { art(SHIELD) });
        let left_held = !shield.is_empty() || o.bow;
        let (attack, shoot, walk) = (pose == ATTACK && armed, pose == SHOOT && o.bow, pose == WALK);
        let (rg, lg) = (if armed { 17 } else { 1 }, if left_held { 7 } else { 1 });
        let (right, left) = match pose {
            ATTACK if armed => (once(300.0, 4, 6, 17), once(300.0, 4, 6, lg)),
            ATTACK => (still(rg), still(lg)),
            WAVE => (if armed { still(17) } else { once(100.0, 7, 10, 1) }, still(lg)),
            POINT => (once(700.0, 12, 12, rg), still(lg)),
            CAST => (once(300.0, 11, 11, rg), once(300.0, 8, 8, lg)),
            DANCE => (cycle(150.0, 18, 34), cycle(150.0, 10, 26)),
            CHEER => (still(18 + frame), still(10 + frame)),
            SHOOT if o.bow => (once(600.0, 15, 16, rg), once(1200.0, 9, 9, lg)),
            SHOOT => (still(rg), still(lg)),
            _ => (if armed { still(17) } else if walk { cycle(200.0, 2, 3) } else { still(1) }, if left_held { still(7) } else if walk { cycle(200.0, 2, 3) } else { still(1) }),
        };
        let legs = if attack { once(900.0, 6, 6, 1) } else if shoot { once(1200.0, 7, 7, 1) } else if pose == DANCE { cycle(150.0, 8, 24) } else if pose == CHEER { still(8 + frame) } else if walk { cycle(100.0, 2, 5) } else { still(1) };
        let mut overlays: Vec<Overlay> = vec![];
        let mut add = |s: &mut Self, rsc: &mut HashMap<i32, String>, file: &str, hotspot: u32, x: u32, anim: Anim| {
            if !file.is_empty() { overlays.push(Overlay { icon: s.res(rsc, file), hotspot, translation: x, anim }); }
        };
        add(self, rsc, art(ARM_L), 31, o.x[ARMS_X], left); add(self, rsc, art(ARM_R), 21, o.x[ARMS_X], right); add(self, rsc, art(LEGS), 41, o.x[LEGS_X], legs);
        for (part, hotspot) in [(HEAD, 1), (MOUTH, 12), (EYES, 11), (NOSE, 14)] { add(self, rsc, art(part), hotspot, o.x[SKIN_X], still(1)); }
        add(self, rsc, art(BEARD), 12, o.x[HAIR_X], still(1));
        if !o.hides_hair { add(self, rsc, art(HAIR), 13, o.x[HAIR_X], still(1)); }
        add(self, rsc, art(HAT), 13, 0, still(1));
        add(self, rsc, weapon, 22, 0, if attack { once(300.0, 1, 3, 4) } else { still(4) });
        if !shield.is_empty() { add(self, rsc, shield, 32, o.x[SHIELD_X], still(2)); add(self, rsc, art(SHIELD_EMBLEM), 32, 0, still(1)); }
        if o.bow {
            if shoot { add(self, rsc, "bowaov.bgf", 32, 0, once(1200.0, 1, 1, 2)); }
            add(self, rsc, "bowbov.bgf", 33, 0, if shoot { once(1200.0, 1, 1, 2) } else { still(2) });
        }
        let bend = |dance: i32, cheer: i32| if attack { once(300.0, 2, 4, 1) } else if shoot { once(1200.0, 5, 5, 1) } else if pose == DANCE { cycle(150.0, 6, dance) } else if pose == CHEER { still(6 + cheer) } else { still(1) };
        add(self, rsc, art(EMBLEM), 51, o.x[EMBLEM_X], bend(21, frame.min(15)));
        if st & WEBBED != 0 { add(self, rsc, "webov.bgf", 41, 0, still(1)); }
        if st & BLIND != 0 { add(self, rsc, "blindring.bgf", 1, 0, cycle(80.0, 1, 6)); } else if st & DAZZLED != 0 { add(self, rsc, "dazzlestar.bgf", 1, 0, cycle(80.0, 1, 6)); }
        let look = Look { translation: o.x[BODY_X], anim: bend(22, frame), overlays };
        self.outfits.insert(who, o); look
    }
    fn message(&mut self, g: &mut Game, b: &[u8]) -> Result<(), String> {
        let mut r = wire::R { b, p: 0 };
        match r.u8()? {
            1 => {
                let id = r.u32()?;
                let (name, desc, f) = (r.string()?, r.string()?, r.u8()?);
                let art = (0..15).map(|_| r.string()).collect::<Result<Vec<_>, _>>()?;
                let mut x = [0; 7]; for v in x.iter_mut() { *v = r.u8()?; }
                self.outfits.insert(id, Outfit { name, desc, hides_hair: f & 2 != 0, bow: f & 4 != 0, art, x });
            }
            2 => {
                r.u8()?;
                if !crate::arena::in_arena(&g.room_file) { return Ok(()); }
                let mut here: HashMap<u32, ()> = HashMap::new();
                for _ in 0..r.u16()? {
                    let who = r.u32()?; let to = (r.u16()? as f64, r.u16()? as f64);
                    let (angle, pose, ps, cf, st, fade) = (r.u16()? as i32, r.u8()? as u8, r.u8()? as u8, r.u8()? as u8, r.u8()? as u8, r.u8()?);
                    here.insert(who, ());
                    if !self.outfits.contains_key(&who) { continue; }
                    let id = match self.figures.get(&who) { Some(f) => f.id, None => { let id = self.id(); self.figures.insert(who, Figure { id, from: to, to, at: Instant::now(), built: None, say: None }); id } };
                    let key = (pose, ps, cf, st);
                    let look = (self.figures[&who].built != Some(key) || !g.things.contains_key(&id)).then(|| self.dress(&mut g.rsc, who, pose, cf as i32, st));
                    if !g.things.contains_key(&id) {
                        let icon = self.res(&mut g.rsc, &self.outfits[&who].art[BODY].clone());
                        let l = look.clone().unwrap_or_default();
                        let info = wire::Object { id, amount: None, icon, name: 0, flags: 0, drawing: 0, minimap: 0, name_color: 0, move_on: 0, light: Default::default(), look: l.clone() };
                        g.things.insert(id, Thing::local(info, l, to, angle, 1.0, 0.0));
                    }
                    let (t, f) = (g.things.get_mut(&id).unwrap(), self.figures.get_mut(&who).unwrap());
                    if let Some(l) = look { t.info.look = l; f.built = Some(key); }
                    (f.from, f.to, f.at) = ((t.x, t.y), to, Instant::now());
                    t.angle = angle; t.info.drawing = [1, 2, 3, 0][(fade as usize * 4 / 100).min(3)];
                }
                self.figures.retain(|who, f| { let stay = here.contains_key(who); if !stay { g.things.remove(&f.id); } stay });
                self.outfits.retain(|who, _| here.contains_key(who));
                let mut up: HashMap<u32, ()> = HashMap::new();
                for _ in 0..r.u8()? {
                    let fid = r.u32()?; let kind = r.u8()? as usize; let at = (r.u16()? as f64, r.u16()? as f64);
                    let (angle, look, lit) = (r.u16()? as i32, r.u8()? as u8, r.u8()? != 0);
                    up.insert(fid, ());
                    let (file, anim, drawing) = [("woflame.bgf", cycle(100.0, 1, 5), 2), ("poisoncl.bgf", cycle(240.0, 1, 5), 2), ("webspell.bgf", still(1), 0), ("wothorns.bgf", once(250.0, 1, 5, 5), 0)][kind.min(3)].clone();
                    let known = self.fields.get(&fid).copied().filter(|x| g.things.contains_key(&x.0));
                    match known {
                        Some((id, was)) => if was != look { g.things.get_mut(&id).unwrap().info.look.anim = still(look as i32); self.fields.insert(fid, (id, look)); },
                        None => {
                            let id = self.id(); let icon = self.res(&mut g.rsc, file);
                            let l = Look { anim: if kind == 3 && look < 5 { still(look as i32) } else { anim }, ..Default::default() };
                            let light = if kind == 0 && lit { wire::Light { flags: 3, intensity: 30, color: 0x5000 } } else { Default::default() };
                            let info = wire::Object { id, amount: None, icon, name: 0, flags: 0, drawing, minimap: 0, name_color: 0, move_on: 0, light, look: l.clone() };
                            g.things.insert(id, Thing::local(info, l, at, angle, 1.0, 0.0));
                            self.fields.insert(fid, (id, look));
                        }
                    }
                }
                self.fields.retain(|fid, x| { let stay = up.contains_key(fid); if !stay { g.things.remove(&x.0); } stay });
                for _ in 0..r.u8()? {
                    let spell = r.u8()? as usize; let from = (r.u16()? as f64, r.u16()? as f64); let to = (r.u16()? as f64, r.u16()? as f64);
                    let Some(&(_, file, (lo, hi, period), speed)) = SPELLS.get(spell).filter(|s| !s.1.is_empty()) else { continue };
                    let id = self.id(); let icon = self.res(&mut g.rsc, file);
                    let l = Look { anim: if period > 0.0 { cycle(period, lo, hi) } else { still(1) }, ..Default::default() };
                    let info = wire::Object { id, amount: None, icon, name: 0, flags: 0, drawing: 0, minimap: 0, name_color: 0, move_on: 0, light: Default::default(), look: l.clone() };
                    let angle = ((to.1 - from.1).atan2(to.0 - from.0) * 4096.0 / std::f64::consts::TAU).round() as i32 & 4095;
                    let mut t = Thing::local(info, l, from, angle, 1.0, 0.0); t.bright = true;
                    g.things.insert(id, t);
                    let squares = ((to.0 - from.0).hypot(to.1 - from.1) / 1024.0).max(0.01);
                    self.shots.push(Shot { id, from, to, progress: 0.0, per_ms: speed / 1000.0 / squares });
                }
                for _ in 0..r.u8()? {
                    let kind = r.u8()?; let at = Some((r.u16()? as f64, r.u16()? as f64)); let (a, ouch, female) = (r.u8()? as usize, r.u8()? as usize, r.u8()? != 0);
                    let n = self.next as usize; self.next = self.next.wrapping_add(1) & 0xffffff;
                    let cue = |f: &str, volume: f32, range: f64, delay_ms: f32| crate::audio::ambient(f, crate::audio::Cue { volume, range: range * 1024.0, delay_ms, at, ..Default::default() });
                    match kind {
                        0 => {
                            cue(["swswish1.ogg", "swswish2.ogg", "swswish3.ogg"][n % 3], 0.45, 16.0, 0.0);
                            if a == 0 { cue("swordmis.ogg", 0.3, 14.0, 150.0); } else { cue(&format!("{}hit{}b.ogg", ["f", "l", "m"][(a - 1).min(2)], n % 3 + 1), 0.55, 16.0, 180.0); }
                        }
                        1 => if let Some(s) = SPELLS.get(a) { cue(s.0, 0.5, 22.0, 0.0) },
                        2 => if a < 2 { cue(&format!("zaphit{}.ogg", n % 3 + 1), 0.35, 18.0, 0.0) },
                        3 | 4 | 5 => cue("frying.ogg", 0.4, 14.0, 0.0),
                        6 => cue("psncough.ogg", 0.4, 14.0, 0.0),
                        7 => cue("lhit1b.ogg", 0.4, 14.0, 0.0),
                        8 => if self.cheer_after.map_or(true, |t| t < Instant::now()) {
                            self.cheer_after = Some(Instant::now() + std::time::Duration::from_millis(2400 + (n as u64 * 977) % 3600));
                            let (f, v) = [("huzzah.ogg", 0.5), ("arena.ogg", 0.45), ("amb_cheer1.ogg", 0.32), ("amb_cheer2.ogg", 0.32)][n % 4];
                            cue(f, v, 40.0, 0.0);
                        },
                        10 => {
                            crate::audio::ambient("amb_applause.ogg", crate::audio::Cue { volume: 0.32, range: 40.0 * 1024.0, at, for_ms: 4000.0, fade_in_ms: 300.0, ..Default::default() });
                            cue("huzzah.ogg", 0.45, 40.0, 200.0);
                        }
                        _ => {}
                    }
                    if kind == 9 { cue(if female { "pdeathf.ogg" } else { "pdeath.ogg" }, 0.5, 24.0, 0.0); }
                    else if ouch > 0 { cue(&format!("ouch{}{}.ogg", if female { "f" } else { "m" }, ouch.min(4)), 0.35, 16.0, 220.0); }
                }
                for _ in 0..r.u8()? {
                    let who = r.u32()?; let text = r.string()?;
                    if let Some(f) = self.figures.get_mut(&who) { let ms = 3200.0 + text.len() as f64 * 40.0; f.say = Some((text, ms)); }
                }
            }
            _ => {
                for f in self.figures.values() { g.things.remove(&f.id); }
                for f in self.fields.values() { g.things.remove(&f.0); }
                for s in &self.shots { g.things.remove(&s.id); }
                (self.outfits, self.figures, self.fields, self.shots) = Default::default();
            }
        }
        Ok(())
    }
    fn update(&mut self, g: &mut Game) {
        let dt = self.last.map_or(0.0, |t| t.elapsed().as_secs_f64() * 1000.0).min(250.0);
        self.last = Some(Instant::now());
        if !g.in_room { return; }
        for m in std::mem::take(&mut self.inbox) { if let Err(e) = self.message(g, &m) { eprintln!("arena show: {e}"); } }
        for f in self.figures.values_mut() {
            let Some(t) = g.things.get_mut(&f.id) else { continue };
            let k = (f.at.elapsed().as_secs_f64() * 10.0).min(1.0);
            (t.x, t.y) = (f.from.0 + (f.to.0 - f.from.0) * k, f.from.1 + (f.to.1 - f.from.1) * k);
            if let Some(s) = f.say.as_mut() { s.1 -= dt; }
            if f.say.as_ref().map_or(false, |s| s.1 <= 0.0) { f.say = None; }
            // the label over a head is what they are saying
            let text = f.say.as_ref().map_or("", |s| s.0.as_str());
            if t.name != text { t.name = text.to_string(); }
        }
        self.shots.retain_mut(|s| {
            s.progress += s.per_ms * dt;
            let Some(t) = g.things.get_mut(&s.id) else { return false };
            if s.progress >= 1.0 { g.things.remove(&s.id); return false; }
            (t.x, t.y) = (s.from.0 + s.progress * (s.to.0 - s.from.0), s.from.1 + s.progress * (s.to.1 - s.from.1));
            true
        });
    }
    /// what looking at one of the show's people says; None = not one of them
    pub fn describe(&self, id: u32) -> Option<String> {
        if id >> 24 != ID >> 24 { return None; }
        let (who, _) = self.figures.iter().find(|x| x.1.id == id)?;
        let o = self.outfits.get(who)?;
        Some(format!("{}. {}", o.name, o.desc))
    }
}
impl Game {
    pub fn update_show(&mut self) { let mut s = std::mem::take(&mut self.show); s.update(self); self.show = s; }
}
