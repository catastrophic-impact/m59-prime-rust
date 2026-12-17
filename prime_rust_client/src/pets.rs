// Pets (web client packages/world/src/pets.ts): one cosmetic pet per character. The server keeps which (UC_PETS, "pet set/clear/list"); every client draws and walks every pet itself, after its owner.
// A pet is a Thing in g.things under an id of our own (PET_ID and up), with a scale and a height over the floor; nothing about it is sent.
use crate::{game::{Game, Thing}, path, room, wire};
use std::{collections::HashMap, rc::Rc, time::Instant};

pub const PET_ID: u32 = 0xf000_0000;
const RES: u32 = 0x7e50_0000;
type Cycle = Option<(f64, i32, i32)>;
pub struct Kind { pub key: &'static str, pub label: &'static str, pub health: i32, icon: &'static str, stand: Cycle, walk: Cycle, scale: f64, pace: f64, fly: f64, bounce: bool, wings: bool }
const fn kind(key: &'static str, label: &'static str, health: i32, icon: &'static str, walk: (f64, i32, i32), scale: f64, pace: f64) -> Kind {
    Kind { key, label, health, icon, stand: None, walk: Some(walk), scale, pace, fly: 0.0, bounce: false, wings: false }
}
const FEY: Kind = Kind { key: "goodFey", label: "Fey", health: 50, icon: "faerie-g.bgf", stand: Some((100.0, 1, 2)), walk: Some((100.0, 3, 4)), scale: 0.5, pace: 3.0, fly: 380.0, bounce: true, wings: false };
/// the dark fey (by karma, which our server no longer keeps) is drawn but not offered
pub const KINDS: [Kind; 15] = [
    kind("babySpider", "Baby spider", 20, "spdrby.bgf", (150.0, 1, 3), 0.21, 2.4),
    kind("rat", "Rat", 30, "rat.bgf", (75.0, 2, 6), 0.4, 3.4),
    kind("centipede", "Centipede", 40, "centip.bgf", (120.0, 2, 6), 0.18, 1.1),
    FEY,
    kind("mutantAnt", "Mutant ant", 60, "antr.bgf", (125.0, 1, 3), 0.12, 2.2),
    kind("spider", "Spider", 70, "spider.bgf", (150.0, 1, 3), 0.25, 2.6),
    kind("scorpion", "Scorpion", 80, "scorp.bgf", (200.0, 2, 3), 0.16, 1.5),
    kind("blackSpider", "Black spider", 90, "spidmagc.bgf", (150.0, 2, 7), 0.3, 2.6),
    kind("troll", "Troll", 100, "troll.bgf", (200.0, 2, 3), 0.47, 2.0),
    Kind { key: "dragonfly", label: "Dragonfly", health: 110, icon: "dfly.bgf", stand: Some((100.0, 2, 3)), walk: Some((100.0, 4, 5)), scale: 0.6, pace: 3.5, fly: 260.0, bounce: false, wings: true },
    kind("mollusk", "Mollusk", 120, "mollusk.bgf", (80.0, 2, 6), 0.53, 1.6),
    Kind { stand: Some((150.0, 1, 4)), ..kind("narthylWorm", "Narthyl worm", 130, "darkbeas.bgf", (150.0, 1, 4), 0.53, 1.4) },
    kind("lupogg", "Lupogg", 140, "lupogg.bgf", (200.0, 2, 5), 0.69, 3.0),
    kind("shadowbeast", "Shadowbeast", 150, "shadow.bgf", (125.0, 2, 6), 0.78, 2.5),
    Kind { key: "evilFey", label: "Dark fey", icon: "faerie-e.bgf", ..FEY },
];
const WINGS: (&str, Cycle, Cycle) = ("dflywing.bgf", Some((100.0, 1, 2)), Some((100.0, 3, 4)));

#[derive(Clone)] pub struct Choice { pub kind: usize, pub colour: u8, pub name: String }
/// a pet's picture resource, for the Pets tab
pub fn icon(kind: usize) -> u32 { RES + kind as u32 }

const SQ: f64 = 1024.0;
const THERE: f64 = 0.35 * SQ; const TOO_FAR: f64 = 5.0 * SQ; const STUCK_MS: f64 = 3000.0; const IDLE_AFTER_MS: f64 = 1500.0; const WANDER: f64 = 0.6 * SQ; const FADE_MS: f64 = 400.0;
const MAX_PETS: usize = 12;
#[derive(PartialEq)] enum Mode { Follow, Wander, Rest }
struct Pet { id: u32, owner: u32, kind: usize, mode: Mode, to: (f64, f64), way: Option<((f64, f64), f64)>, timer: f64, still: f64, owner_at: (f64, f64), stuck: f64, fade: f64, fade_dir: f64, regroup: bool, moving: bool }
struct Owner { id: u32, x: f64, y: f64, angle: i32, speed: f64, pet: Choice, d: f64 }
#[derive(Default)] pub struct Pets {
    /// by the owner's object id, as the server says (ours among them)
    pub of: HashMap<u32, Choice>,
    live: Vec<Pet>, next: u32, clock: f64, last: Option<Instant>, me_at: (f64, f64), epoch: u32, seed: u64,
    model: Option<(u32, Rc<room::Room>)>, paths: Option<path::Pathing>,
}
fn look(cycle: Cycle) -> wire::Look { wire::Look { anim: cycle.map_or(Default::default(), |(p, lo, hi)| wire::Anim::cycle(lo - 1, hi - 1, p)), ..Default::default() } }
fn kind_look(k: &Kind, moving: bool) -> wire::Look {
    let mut l = look(if moving { k.walk } else { k.stand });
    if k.wings { l.overlays.push(wire::Overlay { icon: RES + 100, hotspot: 1, translation: 0, anim: look(if moving { WINGS.2 } else { WINGS.1 }).anim }); }
    l
}
fn dist(a: (f64, f64), b: (f64, f64)) -> f64 { (a.0 - b.0).hypot(a.1 - b.1) }
/// a spot behind the owner and to their right that the room allows
fn beside(room: &room::Room, o: &Owner) -> (f64, f64) {
    let a = o.angle as f64 * std::f64::consts::TAU / 4096.0 + std::f64::consts::PI * 0.75;
    let mut w = room::Walker::new(room, vec![]);
    for r in [SQ, 0.7 * SQ, 0.4 * SQ] {
        let p = ((o.x + a.cos() * r).round(), (o.y + a.sin() * r).round());
        if w.walk_ok(o.x, o.y, p.0, p.1) { return p; }
    }
    (o.x, o.y)
}
impl Pets {
    /// UC_PETS, positioned after the user command's number
    pub fn read(&mut self, r: &mut wire::R) -> Result<(), String> {
        for _ in 0..r.u16()? {
            let id = r.u32()? & 0x0fff_ffff;
            if r.u8()? == 0 { self.of.remove(&id); continue; }
            let (kind, colour, name) = (r.string()?, r.u8()? as u8, r.string()?);
            // kinds taken out became rats
            let kind = match kind.as_str() { "bunny" | "greyBunny" => "rat", k => k };
            match KINDS.iter().position(|k| k.key == kind) { Some(kind) => { self.of.insert(id, Choice { kind, colour, name }); } None => { self.of.remove(&id); } }
        }
        Ok(())
    }
    /// the pets within `range`: where, and the noise each makes (its monster's "aware" sound)
    pub fn voices(&self, g: &Game, range: f64) -> Vec<(f64, f64, String)> {
        const SOUNDS: [&str; 15] = ["bsp", "rat", "cnt", "god", "ant", "spd", "scp", "spd", "trl", "df", "mol", "wrm", "lup", "sha", "evl"];
        self.live.iter().filter(|p| p.fade_dir == 0.0)
            .filter_map(|p| { let t = g.things.get(&p.id).filter(|t| dist((t.x, t.y), (g.x, g.y)) < range)?; Some((t.x, t.y, format!("{}_awr.ogg", SOUNDS[p.kind]))) }).collect()
    }
    fn rand(&mut self) -> f64 { self.seed = self.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (self.seed >> 11) as f64 / (1u64 << 53) as f64 }
    fn move_to(&mut self, p: &mut Pet, t: &mut Thing, room: &room::Room, file: &str, to: (f64, f64), pace: f64, dt: f64) {
        let here = (t.x, t.y);
        let mut next = to;
        if !room::Walker::new(room, vec![]).walk_ok(here.0, here.1, to.0, to.1) {
            if p.way.map_or(true, |(w, at)| self.clock - at > 500.0 || dist(here, w) < THERE / 2.0) {
                if self.model.as_ref().map_or(true, |m| m.0 != room.version) { self.model = Some((room.version, Rc::new(room.clone()))); }
                let m = self.model.as_ref().unwrap().1.clone();
                let place = path::Place { rd: 0, room: &m, rows: (room.max_y / SQ).ceil() as i32, cols: (room.max_x / SQ).ceil() as i32, file, blockers: &[] };
                p.way = self.paths.get_or_insert_with(|| path::Pathing::new(None)).find_step(&place, here.0, here.1, to.0, to.1, 0, path::DEFAULT_GOAL_RADIUS).map(|w| (w, self.clock));
            }
            match p.way { Some((w, _)) => next = w, None => { p.stuck += dt; p.moving = false; return; } }
        } else { p.way = None; }
        p.stuck = 0.0; p.moving = true;
        let d = dist(here, next); if d <= 1.0 { return; }
        let step = d.min(pace * dt);
        t.angle = ((next.1 - here.1).atan2(next.0 - here.0) * 4096.0 / std::f64::consts::TAU).round() as i32 & 4095;
        (t.x, t.y) = (here.0 + (next.0 - here.0) / d * step, here.1 + (next.1 - here.1) / d * step);
    }
    fn step(&mut self, p: &mut Pet, t: &mut Thing, o: &Owner, room: &room::Room, file: &str, dt: f64) {
        if p.fade_dir < 0.0 {
            if p.fade > 0.0 { return; }
            (t.x, t.y) = beside(room, o); t.angle = o.angle;
            (p.mode, p.way, p.stuck, p.regroup, p.fade_dir, p.moving) = (Mode::Rest, None, 0.0, false, 1.0, false);
            return;
        }
        let owner = (o.x, o.y);
        if dist(owner, p.owner_at) > 16.0 || o.speed > 0.0 { p.still = self.clock; }
        p.owner_at = owner;
        if dist((t.x, t.y), owner) > TOO_FAR || p.stuck > STUCK_MS { (p.fade_dir, p.regroup) = (-1.0, true); return; }
        let idle = self.clock - p.still > IDLE_AFTER_MS;
        let spot = beside(room, o);
        let pace = KINDS[p.kind].pace * SQ / 1000.0;
        if !idle || p.mode == Mode::Follow {
            let far = dist((t.x, t.y), spot);
            if far <= THERE {
                if p.mode == Mode::Follow { (p.mode, p.timer, p.moving) = (Mode::Rest, 1500.0, false); t.angle = o.angle; }
                if !idle { return; }
            } else {
                p.mode = Mode::Follow;
                let keep_up = o.speed * 0.1 * 1.15 * SQ / 1000.0;
                self.move_to(p, t, room, file, spot, pace.max(keep_up) * if far > 2.0 * SQ { 1.5 } else { 1.0 }, dt);
                return;
            }
        }
        match p.mode {
            Mode::Rest => {
                p.timer -= dt; if p.timer > 0.0 { return; }
                for _ in 0..6 {
                    let (a, r) = (self.rand() * std::f64::consts::TAU, (0.3 + self.rand() * 0.7) * WANDER);
                    let to = (spot.0 + a.cos() * r, spot.1 + a.sin() * r);
                    if room::Walker::new(room, vec![]).walk_ok(t.x, t.y, to.0, to.1) { (p.mode, p.to, p.way) = (Mode::Wander, to, None); break; }
                }
                if p.mode == Mode::Rest { p.timer = 1000.0; }
            }
            Mode::Wander => {
                if dist((t.x, t.y), p.to) <= THERE / 2.0 { (p.mode, p.timer, p.moving) = (Mode::Rest, 2000.0 + self.rand() * 4000.0, false); return; }
                self.move_to(p, t, room, file, p.to, pace / 2.0, dt);
            }
            Mode::Follow => {}
        }
    }
    fn update(&mut self, g: &mut Game) {
        let dt = self.last.map_or(0.0, |t| t.elapsed().as_secs_f64() * 1000.0).min(250.0);
        self.last = Some(Instant::now()); self.clock += dt;
        if !g.in_room { return; }
        if self.epoch != g.room_epoch { (self.epoch, self.model, self.paths, self.me_at) = (g.room_epoch, None, None, (g.x, g.y)); }
        for (i, k) in KINDS.iter().enumerate() { g.rsc.entry((RES + i as u32) as i32).or_insert_with(|| k.icon.to_string()); }
        g.rsc.entry((RES + 100) as i32).or_insert_with(|| WINGS.0.to_string());
        let Some(room) = g.room.take() else { return };
        // a room change clears the things, and our pets with them
        self.live.retain(|p| g.things.contains_key(&p.id));
        let ours = dist((g.x, g.y), self.me_at) / dt.max(1.0) * 10000.0 / SQ; self.me_at = (g.x, g.y);
        let mut owners: Vec<Owner> = self.of.iter().filter_map(|(&id, pet)| {
            if id == g.me { return Some(Owner { id, x: g.x, y: g.y, angle: g.angle, speed: if ours < 1.0 { 0.0 } else { ours.min(80.0) }, pet: pet.clone(), d: 0.0 }); }
            let t = g.things.get(&id).filter(|t| t.info.drawing != 5)?;
            Some(Owner { id, x: t.x, y: t.y, angle: t.angle, speed: t.speed(), pet: pet.clone(), d: dist((t.x, t.y), (g.x, g.y)) })
        }).collect();
        owners.sort_by(|a, b| a.d.total_cmp(&b.d)); owners.truncate(MAX_PETS);
        let mut live = std::mem::take(&mut self.live);
        for o in &owners {
            for p in live.iter_mut().filter(|p| p.owner == o.id && p.kind != o.pet.kind) { (p.fade_dir, p.regroup) = (-1.0, false); }
            if live.iter().any(|p| p.owner == o.id && (p.fade_dir >= 0.0 || p.regroup)) { continue; }
            let (k, at) = (&KINDS[o.pet.kind], beside(&room, o));
            let id = PET_ID + self.next; self.next = (self.next + 1) & 0xffffff;
            let info = wire::Object { id, amount: None, icon: icon(o.pet.kind), name: 0, flags: if k.bounce { 0x10000 } else { 0 }, drawing: 1, minimap: 0, name_color: 0, move_on: 0, light: Default::default(), look: kind_look(k, false) };
            g.things.insert(id, Thing::local(info, kind_look(k, true), at, o.angle, k.scale, k.fly));
            live.push(Pet { id, owner: o.id, kind: o.pet.kind, mode: Mode::Rest, to: at, way: None, timer: 0.0, still: self.clock, owner_at: (o.x, o.y), stuck: 0.0, fade: 0.0, fade_dir: 1.0, regroup: false, moving: false });
        }
        let file = g.room_file.to_lowercase();
        for p in live.iter_mut() {
            let Some(mut t) = g.things.remove(&p.id) else { continue };
            let was = p.moving;
            match owners.iter().find(|o| o.id == p.owner) {
                Some(o) if p.fade_dir >= 0.0 || p.regroup => { self.step(p, &mut t, o, &room, &file, dt); if p.fade_dir >= 0.0 { t.name = o.pet.name.clone(); } }
                _ => (p.fade_dir, p.regroup) = (-1.0, false),
            }
            if was != p.moving { let l = kind_look(&KINDS[p.kind], p.moving); t.info.look = l; }
            p.fade = (p.fade + p.fade_dir * dt / FADE_MS).clamp(0.0, 1.0);
            if p.fade_dir > 0.0 && p.fade >= 1.0 { p.fade_dir = 0.0; }
            t.info.drawing = [1, 2, 3, 0][((p.fade * 4.0) as usize).min(3)];
            if p.fade_dir < 0.0 && p.fade <= 0.0 && !p.regroup { p.id = 0; } else { g.things.insert(p.id, t); }
        }
        live.retain(|p| p.id != 0);
        self.live = live;
        g.room = Some(room);
    }
}
impl Game {
    pub fn update_pets(&mut self) { let mut p = std::mem::take(&mut self.pets); p.update(self); self.pets = p; }
}
