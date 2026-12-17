// Small critters about the player (web client packages/world/src/ambient/critters.ts): rats, spiders and the like, by the room's terrain (roomterrain.json).
// Each is a Thing in g.things under an id of our own, seen by this client only; a click or an attack kills one and the server never hears of them.
use crate::{formats::roo, game::{Game, Thing}, room, wire};
use std::{collections::{HashMap, HashSet}, time::Instant};

const ID: u32 = 0xf200_0000;
const RES: u32 = 0x7e70_0000;
struct Species { icon: &'static str, dead: &'static str, walk: (f64, i32, i32), scale: f64, pace: f64, dash: (f64, f64), rest: (f64, f64), sound: &'static str, night: f64, shy: bool }
const fn species(icon: &'static str, dead: &'static str, walk: (f64, i32, i32), scale: f64, pace: f64, dash: (f64, f64), rest: (f64, f64), sound: &'static str, night: f64, shy: bool) -> Species { Species { icon, dead, walk, scale, pace, dash, rest, sound, night, shy } }
const SPECIES: [Species; 8] = [
    species("rat.bgf", "ratx.bgf", (75.0, 2, 6), 0.4, 3.4, (1.0, 4.0), (500.0, 4000.0), "rat_dth.ogg", 1.5, true),
    species("centip.bgf", "centipx.bgf", (120.0, 2, 6), 0.18, 1.1, (0.5, 2.5), (800.0, 5000.0), "cnt_dth.ogg", 1.0, false),
    species("spdrby.bgf", "spdrbyx.bgf", (150.0, 1, 3), 0.21, 2.4, (0.5, 2.5), (500.0, 3500.0), "bsp_dth.ogg", 1.0, false),
    species("spdrby.bgf", "spdrbyx.bgf", (150.0, 1, 3), 0.26, 2.6, (0.5, 3.0), (500.0, 4000.0), "bsp_dth.ogg", 1.0, false),
    species("antr.bgf", "antrx.bgf", (125.0, 1, 3), 0.08, 2.2, (0.5, 3.0), (400.0, 3000.0), "ant_dth.ogg", 1.0, false),
    species("scorp.bgf", "scorpx.bgf", (200.0, 2, 3), 0.11, 1.5, (0.5, 2.0), (1000.0, 6000.0), "scp_dth.ogg", 1.0, false),
    species("bunny2.bgf", "bunny2x.bgf", (180.0, 2, 3), 0.68, 3.0, (1.0, 4.0), (1500.0, 8000.0), "bunny_dth.ogg", 0.3, true),
    species("bunnygrey.bgf", "bunnygreyx.bgf", (180.0, 2, 3), 0.56, 3.0, (1.0, 4.0), (1500.0, 8000.0), "bunny_dth.ogg", 0.3, true),
];
const RAT: usize = 0; const CENTIPEDE: usize = 1; const BABY_SPIDER: usize = 2; const SPIDER: usize = 3; const ANT: usize = 4; const SCORPION: usize = 5; const BUNNY: usize = 6; const GREY_BUNNY: usize = 7;

struct Habitat { count: f64, mix: &'static [(usize, f64)], wades: bool }
const fn lives(count: f64, mix: &'static [(usize, f64)], wades: bool) -> Habitat { Habitat { count, mix, wades } }
fn habitat(file: &str, t: &[String]) -> Option<Habitat> {
    let has = |names: &[&str]| names.iter().any(|n| t.iter().any(|x| x == n));
    let among = |list: &str| list.split(' ').any(|f| file.strip_suffix(".roo") == Some(f));
    let rats = &[(RAT, 1.0)];
    if among("barvault bergvault jasvault razavault kocbank") { return Some(lives(4.0, rats, false)); }
    if among("castle1 castle1b castle1d throne1 throne2 greeny") { return Some(lives(5.0, &[(RAT, 3.0), (SPIDER, 2.0)], false)); }
    if among("tosarena tosaren2 tosarena_death") { return None; }
    if t.is_empty() {
        if among("tos toseast barln barls barlport marion greenplantation jaseast jaswest cornoth raza settle1 settle2 bergcity jixa") { return Some(lives(4.0, rats, false)); }
        if ["tos", "bar", "mar", "jas", "cor", "raza", "koc", "berg", "jixa", "duke", "castle2"].iter().any(|p| file.starts_with(p)) || among("ojas omar obarln obarls ocornoth ocoruniv") { return Some(lives(0.6, rats, false)); }
        return None;
    }
    if has(&["SEWERS"]) { return Some(lives(9.0, &[(RAT, 8.0), (CENTIPEDE, 2.0)], true)); }
    if has(&["CAVES", "MINES", "LAIR"]) { return Some(lives(6.0, &[(SPIDER, 6.0), (CENTIPEDE, 1.0)], false)); }
    if has(&["CITY"]) && !has(&["SHOP", "RESIDENCE", "GUILDHALL", "TEMPLE", "CASTLE"]) { return Some(lives(4.0, rats, false)); }
    if has(&["SHOP", "RESIDENCE", "GUILDHALL"]) { return Some(lives(0.6, rats, false)); }
    if has(&["DESERT", "BADLANDS"]) { return Some(lives(6.0, &[(SCORPION, 4.0), (ANT, 2.0)], false)); }
    if has(&["MOUNTAIN"]) { return Some(lives(6.0, &[(ANT, 4.0), (SCORPION, 2.0)], false)); }
    if has(&["SWAMP"]) { return Some(lives(6.0, &[(CENTIPEDE, 3.0), (BABY_SPIDER, 3.0)], true)); }
    if has(&["FOREST", "FIELDS", "HILLS"]) { return Some(lives(8.0, &[(BABY_SPIDER, 3.0), (CENTIPEDE, 3.0), (BUNNY, 1.5), (GREY_BUNNY, 0.7)], false)); }
    if has(&["JUNGLE", "ROAD", "RIVER", "LAKE", "BEACH"]) { return Some(lives(6.0, &[(BABY_SPIDER, 3.0), (CENTIPEDE, 3.0)], false)); }
    if has(&["NECROPOLIS"]) { return Some(lives(4.0, &[(SPIDER, 3.0), (RAT, 1.0)], false)); }
    None
}

/// whether bats live in a room: under the roof in caves and dungeons; in crypts, Brax and prisons under the roof, or at night where there is sky
#[derive(PartialEq)] pub enum Bats { Covered, Necropolis }
pub fn bats_of(file: &str, t: &[String]) -> Option<Bats> {
    let has = |names: &[&str]| names.iter().any(|n| t.iter().any(|x| x == n));
    let among = |list: &str| list.split(' ').any(|f| file.strip_suffix(".roo") == Some(f));
    if among("castle1 castle1b castle1d throne1 throne2 greeny") { return Some(Bats::Covered); }
    let other = among("barvault bergvault jasvault razavault kocbank tosarena tosaren2 tosarena_death");
    if !other && !has(&["SEWERS"]) && has(&["CAVES", "MINES", "LAIR"]) { return Some(Bats::Covered); }
    if has(&["NECROPOLIS"]) || among("barjail berg_jail") { return Some(Bats::Necropolis); }
    None
}

/// what the asset build says about rooms and floors, for critters and nature
#[derive(Default)] pub struct Land { terrain: HashMap<String, Vec<String>>, pub water: HashSet<u16>,
    /// floor textures: their kind (grass, earth, rocky, ...) and colour; and wall textures with foliage
    pub floors: HashMap<u16, (String, [u8; 3])>, pub cobbled: HashSet<u16>, pub foliage: HashSet<u16> }
impl Land {
    pub fn load(assets: &str) -> Land {
        let read = |f: &str| std::fs::read_to_string(format!("{assets}/{f}")).map_err(|e| eprintln!("{assets}/{f}: {e}")).unwrap_or_default();
        let mut terrain = HashMap::new();
        for entry in read("roomterrain.json").split(']') {
            let Some((key, list)) = entry.split_once(":[") else { continue };
            let file = key.trim_matches(['{', ',', '"', ' ', '\n']).to_lowercase();
            terrain.insert(file, list.split(',').map(|s| s.trim_matches(['"', ' ', '\n']).to_string()).filter(|s| !s.is_empty()).collect());
        }
        let (mut floors, mut cobbled) = (HashMap::new(), HashSet::new());
        for entry in read("floortextures.json").split(']') {
            let Some((head, list)) = entry.split_once('[') else { continue };
            let (Ok(id), f) = (head.trim_matches(|c: char| !c.is_ascii_digit()).parse::<u16>(), list.split(',').map(|s| s.trim_matches(['"', ' ', '\n'])).collect::<Vec<_>>()) else { continue };
            if f.len() < 4 { continue; }
            let n = |i: usize| f[i].parse().unwrap_or(0);
            if f.get(4) == Some(&"1") { cobbled.insert(id); }
            floors.insert(id, (f[0].to_string(), [n(1), n(2), n(3)]));
        }
        let foliage = read("foliage.json").lines().filter_map(|l| l.trim().strip_prefix('"')?.split_once('"')?.0.parse().ok()).collect();
        Land { terrain, floors, cobbled, foliage, water: read("watertextures.json").split(',').filter_map(|n| n.trim_matches(['[', ']', ' ', '\n']).parse().ok()).collect() }
    }
    pub fn terrain(&self, file: &str) -> &[String] { self.terrain.get(&file.to_lowercase()).map_or(&[], |v| &v[..]) }
}
/// the game's hour, from where the server has put the sun
pub fn hour(g: &Game) -> Option<i32> {
    let sun = g.bg_overlays.values().find(|b| g.name(b.icon).eq_ignore_ascii_case("sun.bgf"))?;
    Some(((sun.angle as f64 / 130.0).round() as i32 + 5) % 24)
}

const SQ: f64 = 1024.0;
const DENSITY: f64 = 0.5; const SPAWN_NEAR: f64 = 4.0 * SQ; const SPAWN_FAR: f64 = 12.0 * SQ; const GONE: f64 = 18.0 * SQ; const CORPSE_MS: f64 = 6000.0;
const SHY: f64 = 2.0 * SQ; const SAME_LEVEL: f64 = 600.0; const MAX_STEP: f64 = 384.0; const FADE_MS: f64 = 500.0;
const CLICK_RANGE: f64 = 10.0 * SQ; const REACH: f64 = 1.6 * SQ;
#[derive(PartialEq)] enum Mode { Rest, Dash, Dead }
struct Critter { id: u32, species: usize, mode: Mode, timer: f64, to: (f64, f64), pace: f64, fade: f64, fade_dir: f64 }
#[derive(Default)] pub struct Critters {
    live: Vec<Critter>, habitat: Option<Habitat>, spots: Vec<(f64, f64, f64)>, row: usize, sampled: bool, started: bool,
    epoch: u32, next: u32, spawn_ms: f64, extra: f64, last: Option<Instant>, seed: u64,
}
pub fn is(id: u32) -> bool { id >> 24 == ID >> 24 }
fn dist(a: (f64, f64), b: (f64, f64)) -> f64 { (a.0 - b.0).hypot(a.1 - b.1) }
fn look(cycle: Option<(f64, i32, i32)>) -> wire::Look { wire::Look { anim: cycle.map_or(Default::default(), |(p, lo, hi)| wire::Anim::cycle(lo - 1, hi - 1, p)), ..Default::default() } }
/// the two views of the room: its sectors, and what can be walked
struct Ground<'a> { roo: &'a roo::Room, walk: room::Walker<'a>, water: &'a HashSet<u16>, wades: bool }
impl Ground<'_> {
    fn floor(&self, x: f64, y: f64) -> Option<f64> { let s = self.roo.sector_at(x, y).filter(|&s| s != 0)?; Some(self.roo.sectors[s as usize - 1].floor_at(x, y)) }
    /// a floor a critter can be on: dry (or shallow for those that swim), with room over it
    fn standable(&self, x: f64, y: f64) -> Option<f64> {
        let s = &self.roo.sectors[self.roo.sector_at(x, y).filter(|&s| s != 0)? as usize - 1];
        let depth = match s.flags & roo::sf::DEPTH_MASK { 0 => self.water.contains(&s.floor_type) as i32, d => d };
        if depth > self.wades as i32 { return None; }
        let floor = s.floor_at(x, y);
        if s.ceiling_at(x, y) - floor < SQ / 4.0 { return None; }
        Some(floor)
    }
    fn clear(&mut self, from: (f64, f64), to: (f64, f64)) -> bool {
        if !self.walk.walk_ok(from.0, from.1, to.0, to.1) { return false; }
        let Some(mut last) = self.floor(from.0, from.1) else { return false };
        let steps = (dist(from, to) / 128.0).ceil().max(1.0);
        for k in 1..=steps as i32 {
            let t = k as f64 / steps;
            match self.standable(from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t) { Some(f) if (f - last).abs() <= MAX_STEP => last = f, _ => return false }
        }
        true
    }
}
impl Critters {
    fn rand(&mut self) -> f64 {
        if self.seed == 0 { self.seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64 | 1); }
        self.seed ^= self.seed << 13; self.seed ^= self.seed >> 7; self.seed ^= self.seed << 17;
        (self.seed >> 11) as f64 / (1u64 << 53) as f64
    }
    fn dash(&mut self, i: usize, t: &mut Thing, ground: &mut Ground, away: Option<(f64, f64)>) -> bool {
        let sp = &SPECIES[self.live[i].species];
        for _ in 0..8 {
            let a = match away { Some(p) => (t.y - p.1).atan2(t.x - p.0) + (self.rand() - 0.5) * std::f64::consts::FRAC_PI_2, None => self.rand() * std::f64::consts::TAU };
            let len = (sp.dash.0 + self.rand() * (sp.dash.1 - sp.dash.0)) * SQ;
            let to = (t.x + a.cos() * len, t.y + a.sin() * len);
            if !ground.clear((t.x, t.y), to) { continue; }
            (self.live[i].to, self.live[i].mode) = (to, Mode::Dash);
            t.angle = (a * 4096.0 / std::f64::consts::TAU).round() as i32 & 4095;
            t.info.look = look(Some(sp.walk));
            return true;
        }
        false
    }
    fn spawn(&mut self, g: &mut Game, night: bool, fade_in: bool) {
        let level = g.z;
        let (mut near, mut behind, mut farther) = (vec![], vec![], vec![]);
        for &(x, y, floor) in &self.spots {
            let d = dist((x, y), (g.x, g.y));
            if d < SPAWN_NEAR || d > GONE - 2.0 * SQ || (floor - level).abs() > SAME_LEVEL { continue; }
            if d > SPAWN_FAR { farther.push((x, y)); continue; }
            near.push((x, y));
            let off = ((((y - g.y).atan2(x - g.x) * 4096.0 / std::f64::consts::TAU).round() as i32 - g.angle + 6144).rem_euclid(4096) - 2048).abs();
            if fade_in && off > 680 { behind.push((x, y)); }
        }
        let from = if !behind.is_empty() { behind } else if !near.is_empty() { near } else { farther };
        if from.is_empty() { return; }
        let at = from[(self.rand() * from.len() as f64) as usize];
        let h = self.habitat.as_ref().unwrap();
        let mix: Vec<(usize, f64)> = h.mix.iter().map(|&(s, w)| (s, w * if night { SPECIES[s].night } else { 1.0 })).collect();
        let mut r = self.rand() * mix.iter().map(|m| m.1).sum::<f64>();
        let species = mix.iter().find(|m| { r -= m.1; r < 0.0 }).unwrap_or(mix.last().unwrap()).0;
        let id = ID + self.next; self.next = (self.next + 1) & 0xffffff;
        let info = wire::Object { id, amount: None, icon: RES + species as u32 * 2, name: 0, flags: 0, drawing: if fade_in { 1 } else { 0 }, minimap: 0, name_color: 0, move_on: 0, light: Default::default(), look: look(None) };
        let angle = (self.rand() * 4096.0) as i32;
        g.things.insert(id, Thing::local(info, look(None), at, angle, SPECIES[species].scale, 0.0));
        let timer = self.rand() * 3000.0;
        self.live.push(Critter { id, species, mode: Mode::Rest, timer, to: at, pace: SPECIES[species].pace * SQ / 1000.0, fade: if fade_in { 0.0 } else { 1.0 }, fade_dir: if fade_in { 1.0 } else { 0.0 } });
    }
    fn update(&mut self, g: &mut Game) {
        let dt = self.last.map_or(0.0, |t| t.elapsed().as_secs_f64() * 1000.0).min(100.0);
        self.last = Some(Instant::now());
        let on = crate::settings::on("critters");
        if !g.in_room || self.epoch != g.room_epoch || !on {
            for c in self.live.drain(..) { g.things.remove(&c.id); }
            (self.epoch, self.row, self.sampled, self.started, self.spawn_ms) = (if on { g.room_epoch } else { 0 }, 0, false, false, 0.0);
            self.spots.clear();
            self.habitat = if on { habitat(&g.room_file.to_lowercase(), g.land.terrain(&g.room_file)) } else { None };
            self.extra = self.rand();
            return;
        }
        let Some(wades) = self.habitat.as_ref().map(|h| h.wades) else { return };
        for (i, s) in SPECIES.iter().enumerate() {
            g.rsc.entry((RES + i as u32 * 2) as i32).or_insert_with(|| s.icon.to_string());
            g.rsc.entry((RES + i as u32 * 2 + 1) as i32).or_insert_with(|| s.dead.to_string());
        }
        let (Some(rm), Some(live)) = (g.room.take(), g.live.take()) else { return };
        let water = std::mem::take(&mut g.land.water);
        let mut ground = Ground { roo: &live.room, walk: room::Walker::new(&rm, vec![]), water: &water, wades };
        // where critters can be, half a square apart, found a few rows a frame
        let began = Instant::now();
        while !self.sampled && began.elapsed().as_millis() < 2 {
            let y = SQ / 4.0 + self.row as f64 * SQ / 2.0;
            if y >= rm.max_y { self.sampled = true; break; }
            let mut x = SQ / 4.0;
            while x < rm.max_x {
                if let Some(f) = ground.standable(x, y) { if ground.walk.walk_ok(x - 96.0, y, x + 96.0, y) && ground.walk.walk_ok(x, y - 96.0, x, y + 96.0) { self.spots.push((x, y, f)); } }
                x += SQ / 2.0;
            }
            self.row += 1;
        }
        let night = hour(g).map_or(false, |h| h >= 20 || h < 6);
        let raw = self.habitat.as_ref().unwrap().count * DENSITY;
        let target = raw as usize + (self.extra < raw.fract()) as usize;
        if !self.started {
            if self.sampled { self.started = true; for _ in 0..target { self.spawn(g, night, false); } }
        } else if self.live.iter().filter(|c| c.mode != Mode::Dead && c.fade_dir >= 0.0).count() < target {
            self.spawn_ms -= dt;
            if self.spawn_ms <= 0.0 { self.spawn_ms = 500.0 + self.rand() * 2500.0; self.spawn(g, night, true); }
        }
        let me = (g.x, g.y);
        for i in 0..self.live.len() {
            let Some(mut t) = g.things.remove(&self.live[i].id) else { self.live[i].id = 0; continue };
            let sp = &SPECIES[self.live[i].species];
            let c = &mut self.live[i];
            if c.fade_dir != 0.0 {
                c.fade = (c.fade + c.fade_dir * dt / FADE_MS).clamp(0.0, 1.0);
                if c.fade >= 1.0 && c.fade_dir > 0.0 { c.fade_dir = 0.0; }
                t.info.drawing = [1, 2, 3, 0][((c.fade * 4.0) as usize).min(3)];
                if c.fade_dir < 0.0 && c.fade <= 0.0 { c.id = 0; continue; }
            }
            let (leaving, d) = (c.fade_dir < 0.0, dist((t.x, t.y), me));
            if c.mode == Mode::Dead {
                c.timer -= dt;
                if c.timer <= 0.0 && c.fade_dir == 0.0 { c.fade_dir = -1.0; }
            } else if d > GONE { c.id = 0; continue; }
            else if leaving {
            } else if c.mode == Mode::Rest {
                c.timer -= dt;
                let (tired, flee) = (c.timer <= 0.0, sp.shy && d < SHY);
                if flee && self.dash(i, &mut t, &mut ground, Some(me)) { self.live[i].pace = sp.pace * 1.4 * SQ / 1000.0; }
                else if tired && !self.dash(i, &mut t, &mut ground, None) { self.live[i].timer = 500.0 + self.rand() * 1500.0; }
            } else {
                let (to, step) = (c.to, c.pace * dt);
                let left = dist((t.x, t.y), to);
                if left <= step {
                    (t.x, t.y) = to; t.info.look = look(None);
                    let rest = sp.rest.0 + self.rand() * (sp.rest.1 - sp.rest.0);
                    let c = &mut self.live[i];
                    (c.mode, c.pace, c.timer) = (Mode::Rest, sp.pace * SQ / 1000.0, rest);
                } else { (t.x, t.y) = (t.x + (to.0 - t.x) / left * step, t.y + (to.1 - t.y) / left * step); }
            }
            // swimming: at the water's surface, not sunk to the bottom
            if wades { if let (Some(f), Some(base)) = (ground.floor(t.x, t.y), rm.floor_base(t.x, t.y)) { t.fly = f - base; } }
            g.things.insert(self.live[i].id, t);
        }
        self.live.retain(|c| c.id != 0);
        g.land.water = water;
        (g.room, g.live) = (Some(rm), Some(live));
    }
    /// those within `range` that can make a noise (rats are quiet but when they die): where, and the sound
    pub fn voices(&self, g: &Game, range: f64) -> Vec<(f64, f64, String)> {
        self.live.iter().filter(|c| c.mode != Mode::Dead && c.fade_dir == 0.0 && c.species != RAT)
            .filter_map(|c| { let t = g.things.get(&c.id).filter(|t| dist((t.x, t.y), (g.x, g.y)) < range)?; Some((t.x, t.y, SPECIES[c.species].sound.replace("_dth", "_awr"))) }).collect()
    }
    fn squish(&mut self, g: &mut Game, id: u32) {
        let Some(c) = self.live.iter_mut().find(|c| c.id == id && c.mode != Mode::Dead) else { return };
        let Some(t) = g.things.get_mut(&id) else { return };
        if dist((t.x, t.y), (g.x, g.y)) > CLICK_RANGE { return; }
        (c.mode, c.timer, c.fade, c.fade_dir) = (Mode::Dead, CORPSE_MS, 1.0, 0.0);
        t.info.icon = RES + c.species as u32 * 2 + 1; t.info.drawing = 0;
        (t.info.look, t.moving) = (look(None), look(None));
        crate::audio::play(SPECIES[c.species].sound, 0, Some((t.x, t.y)));
    }
}
impl Game {
    pub fn update_critters(&mut self) { let mut c = std::mem::take(&mut self.critters); c.update(self); self.critters = c; }
    pub fn squish(&mut self, id: u32) { let mut c = std::mem::take(&mut self.critters); c.squish(self, id); self.critters = c; }
    /// attacking with nothing real to hit: the nearest critter in reach, ahead of us
    pub fn squish_ahead(&mut self) -> bool {
        let near = self.critters.live.iter().filter(|c| c.mode != Mode::Dead && c.fade_dir >= 0.0)
            .filter_map(|c| { let t = self.things.get(&c.id)?; Some((c.id, t.x, t.y, dist((t.x, t.y), (self.x, self.y)))) })
            .filter(|c| c.3 <= REACH).min_by(|a, b| a.3.total_cmp(&b.3));
        let Some((id, x, y, _)) = near else { return false };
        let toward = ((y - self.y).atan2(x - self.x) * 4096.0 / std::f64::consts::TAU).round() as i32;
        if ((toward - self.angle + 6144).rem_euclid(4096) - 2048).abs() >= 700 { return false; }
        self.squish(id); true
    }
}
