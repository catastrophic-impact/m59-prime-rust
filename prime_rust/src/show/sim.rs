// An arena's fights (web client arena/arenaSim.ts): a lot of the season's roster comes onto the floor and fights until one is left standing, the beaten watch from the stands, and the
// next lot comes in. Nothing here touches the game: these people are not Kod objects. Stepped every 50 ms by mod.rs, which sends what happens to the players watching.
use super::data::{self as D, Curse as C, Field as F, Kind as K};
use super::look::{self as L, Line, Look, Rand};
use super::nav::{Grid, P};

const SQ: f64 = 1024.0;
const PACE: (f64, f64) = (1.0, 1.6); const CHASE_PACE: f64 = 1.2; const STUMBLE_PACE: f64 = 0.45; const TURN_RATE: f64 = 6.0; const FADE_MS: f64 = 600.0;
const ARM: f64 = 1.1 * SQ; const BOLT_REACH: f64 = 1.2 * SQ; const FIELD_REACH: f64 = 0.55 * SQ; const BRAMBLE_REACH: f64 = 0.9 * SQ; const BRAMBLE_BLOCK: f64 = 0.55 * SQ;
const MAX_FIELDS: usize = 60; const POISON_RATE: f64 = 0.5; const MAX_SPEAKING: usize = 2; const SAY_MS: f64 = 3200.0;
const RETARGET_MS: f64 = 4000.0; const CHASE_STEP_MS: f64 = 350.0; const FOREVER: f64 = 1e9; const BOW_KEEP: f64 = 3.0; const EFFECT_INTERVAL_MS: f64 = 1500.0;

// the order is the wire's
#[derive(Clone, Copy, PartialEq)] pub enum Pose { Stand, Walk, Wave, Point, Dance, Cast, Attack, Cheer, Shoot }
#[derive(Clone, Copy, PartialEq)] pub enum Phase { Fight, Won, Rest, Closed }

pub struct Person {
    pub id: u32, rid: Option<usize>, pub name: String, arch: usize, role: u8, pub look: Look,
    pub x: f64, pub y: f64, pub angle: i32, pub pose: Pose, pub ps: u8, pub cf: u8, hp: f64, mhp: f64, mana: f64, mmana: f64,
    web: f64, blind: f64, dazzle: f64, hold: f64, poison: Option<u32>, winner: bool, beaten: bool, pub fade: f64, fade_dir: f64,
    path: Vec<P>, walking: bool, pace: f64, idle: f64, face: Option<i32>, leaving: bool, stay: f64, emote: f64, next_emote: f64,
    target: Option<u32>, swing: f64, cast: f64, cooldown: f64, step: f64, retarget: f64, square: i64, moved: bool, hit_by: Option<u32>, hacking: Option<u32>,
    say: f64, fav: Option<u32>, fav_round: i32,
}
impl Person {
    fn at(&self) -> P { (self.x, self.y) }
    fn contestant(&self) -> bool { self.role != 0 && self.fade_dir >= 0.0 && !self.leaving && self.hp > 0.0 && !self.beaten }
    pub fn status(&self) -> u8 {
        (self.web > 0.0) as u8 | ((self.blind > 0.0) as u8) << 1 | ((self.dazzle > 0.0) as u8) << 2 | (self.poison.is_some() as u8) << 3
            | (self.winner as u8) << 4 | (self.beaten as u8) << 5 | ((self.hold > 0.0) as u8) << 6
    }
    fn set_pose(&mut self, pose: Pose) { self.pose = pose; }
    fn play(&mut self, pose: Pose) { self.pose = pose; self.ps = self.ps.wrapping_add(1); }
    fn stand(&mut self, ms: f64) { self.walking = false; self.path.clear(); self.idle = if ms == FOREVER { 0.0 } else { ms }; self.pose = Pose::Stand; }
    fn walk(&mut self, path: Vec<P>) { self.emote = 0.0; self.path = path; self.walking = true; self.face = None; self.pose = Pose::Walk; }
    fn turn(&mut self, to: i32, dt: f64) {
        let diff = ((to - self.angle + 6144) % 4096) - 2048; let max = (TURN_RATE * dt) as i32;
        self.angle = (self.angle + diff.clamp(-max, max) + 4096) & 4095;
    }
}
pub struct Element { pub id: u32, pub kind: F, pub x: f64, pub y: f64, pub angle: i32, pub ends: f64, caster: u32, power: i32, affected: Vec<u32>, cycle: f64, hp: f64, mhp: f64, pub look: u8, pub lit: bool }
pub struct Shot { pub spell: usize, pub from: P, pub to: P, born: f64, flight: f64, by: u32, at: u32 }
/// something that made a sound: kind 0 swing (a: 0 miss, 1 flesh, 2 leather, 3 metal), 1 cast and 2 impact (a: the spell), 3 stuck, 4 scratch, 5 burn, 6 poisoned, 7 chop, 8 cheer, 9 death, 10 victory
pub struct Event { pub kind: u8, pub at: P, pub a: u8, pub ouch: u8, pub female: bool }
pub struct Fighter { name: String, arch: usize, weapon: Option<usize>, spell: Option<usize>, look: Look }
#[derive(Default, Clone, Copy)] pub struct Record { pub wins: u32, pub losses: u32, pub kills: u32 }

pub fn roster(def: &D::Room, season: u32) -> Vec<Fighter> {
    let mut r = Rand(season as u64 * 7919 + def.file.bytes().fold(0u64, |h, b| h.wrapping_mul(131).wrapping_add(b as u64)));
    let mut out: Vec<Fighter> = vec![];
    for _ in 0..def.roster {
        let arch = r.weighted(def.mix); let a = &D::ARCHS[arch];
        let female = r.f() < if a.mage { 0.45 } else { 0.4 };
        let weapon = (!a.weapons.is_empty()).then(|| r.pick(a.weapons));
        let spell = (!a.spells.is_empty()).then(|| r.weighted(a.spells));
        let armour = (!a.armour.is_empty()).then(|| r.weighted(a.armour));
        let look = L::dressed(&mut r, a.dress, female, armour, weapon, a.shield, a.helm);
        let mut name = L::name(&mut r, if a.mage { 2 } else { 1 }, female);
        for _ in 0..20 { if !out.iter().any(|f| f.name == name) { break; } name = L::name(&mut r, if a.mage { 2 } else { 1 }, female); }
        out.push(Fighter { name, arch, weapon, spell, look });
    }
    out
}
fn dist(a: P, b: P) -> f64 { (a.0 - b.0).hypot(a.1 - b.1) }
fn angle_to(from: P, to: P) -> i32 { ((to.1 - from.1).atan2(to.0 - from.0) * 4096.0 / std::f64::consts::TAU).round() as i32 & 4095 }
fn square(p: P) -> i64 { (p.1 / SQ).floor() as i64 * 4096 + (p.0 / SQ).floor() as i64 }

pub struct Sim {
    def: &'static D::Room, grid: Grid, r: Rand, now: f64, next_id: u32,
    pub people: Vec<Person>, pub fields: Vec<Element>, shots: Vec<Shot>,
    roster: Vec<Fighter>, pub records: Vec<Record>, pub season: u32, pub champions: Vec<(u32, String)>,
    phase: Phase, phase_ms: f64, round_ms: f64, beaten_round: u32, round: i32, winner: Option<u32>, pit: P, floor: u16, galleries: Vec<(u16, f64)>,
    pub busy: bool,
    // for the next message to the watchers, taken by mod.rs
    pub new_shots: Vec<(usize, P, P)>, pub events: Vec<Event>, pub said: Vec<(u32, String)>,
    pub round_over: bool,
}
impl Sim {
    pub fn new(def: &'static D::Room, grid: Grid, season: u32, seed: u64) -> Sim {
        let floor = grid.cell(((def.floor_at.1 - 0.5) * SQ, (def.floor_at.0 - 0.5) * SQ)).map_or(0, |i| grid.area[i]);
        let mut sizes: Vec<(u16, f64)> = vec![]; let (mut sx, mut sy, mut n) = (0.0, 0.0, 0.0);
        for (i, &a) in grid.area.iter().enumerate() {
            if a == 0 { continue; }
            match sizes.iter_mut().find(|s| s.0 == a) { Some(s) => s.1 += 1.0, None => sizes.push((a, 1.0)) }
            if a == floor { let c = grid.centre(i); sx += c.0; sy += c.1; n += 1.0; }
        }
        let galleries = sizes.into_iter().filter(|s| s.0 != floor && s.1 >= 100.0).collect();
        let roster = roster(def, season);
        Sim { def, grid, r: Rand(seed), now: 0.0, next_id: 1, people: vec![], fields: vec![], shots: vec![], records: vec![Record::default(); roster.len()], roster, season, champions: vec![],
            phase: Phase::Rest, phase_ms: 1500.0, round_ms: 0.0, beaten_round: 0, round: 0, winner: None, pit: (sx / f64::max(n, 1.0), sy / f64::max(n, 1.0)), floor, galleries,
            busy: false, new_shots: vec![], events: vec![], said: vec![], round_over: false }
    }
    pub fn set_season(&mut self, season: u32) {
        if let Some(c) = self.champion() { self.champions.push((self.season, c)); }
        self.season = season; self.close(); self.phase = Phase::Rest;
        self.roster = roster(self.def, season); self.records = vec![Record::default(); self.roster.len()];
    }
    /// the most wins, then the fewest losses, then the most kills
    fn champion(&self) -> Option<String> {
        let best = (0..self.roster.len()).filter(|&i| self.records[i].wins > 0).max_by_key(|&i| { let k = self.records[i]; (k.wins, u32::MAX - k.losses, k.kills) })?;
        Some(self.roster[best].name.clone())
    }
    /// what looking at someone says of them
    pub fn describe(&self, p: &Person) -> String {
        match p.rid {
            None => "Here to watch the bouts.".into(),
            Some(i) => {
                let (f, k) = (&self.roster[i], self.records[i]);
                let with = match (f.weapon, f.spell) { (Some(w), Some(s)) => format!(", {}, fond of {}", D::WEAPONS[w].label, D::SPELLS[s].label), (Some(w), None) => format!(", {}", D::WEAPONS[w].label), (None, Some(s)) => format!(", fond of {}", D::SPELLS[s].label), _ => String::new() };
                let won: Vec<String> = self.champions.iter().filter(|c| c.1 == f.name).map(|c| c.0.to_string()).collect();
                format!("{}{with}. This season: {} won, {} lost, {} felled.{}", D::ARCHS[f.arch].label, k.wins, k.losses, k.kills, if won.is_empty() { String::new() } else { format!(" Champion of season {}.", won.join(", ")) })
            }
        }
    }
    fn idx(&self, id: u32) -> Option<usize> { self.people.iter().position(|p| p.id == id) }
    fn id(&mut self) -> u32 { self.next_id = (self.next_id + 1) & 0xffffff; self.next_id }

    pub fn update(&mut self, dt: f64, hour: i32) {
        self.now += dt;
        let open = D::open_at(self.def.open, hour);
        if !open && self.phase != Phase::Closed { self.close(); }
        if open && self.phase == Phase::Closed { (self.phase, self.phase_ms) = (Phase::Rest, 1000.0); }
        if open { self.keep_spectators(); self.run_round(dt); }
        self.burn_fields(dt);
        self.fly_shots();
        for i in 0..self.people.len() { self.think(i, dt); }
        for i in 0..self.people.len() { self.step(i, dt); }
        for p in &mut self.people { if p.say > 0.0 { p.say -= dt; } }
        self.people.retain(|p| !(p.fade_dir < 0.0 && p.fade <= 0.0));
    }

    fn run_round(&mut self, dt: f64) {
        if self.busy { if matches!(self.phase, Phase::Fight | Phase::Won) { self.yield_floor(); } return; }
        if self.phase == Phase::Fight {
            self.round_ms += dt;
            let mut left: Vec<usize> = (0..self.people.len()).filter(|&i| self.people[i].contestant() && !self.people[i].winner).collect();
            if left.len() > 1 && self.round_ms < self.def.round_max_ms { return; }
            if left.len() > 1 {
                // too long: the healthiest left wins, and the rest yield
                left.sort_by(|&a, &b| (self.people[b].hp / self.people[b].mhp).total_cmp(&(self.people[a].hp / self.people[a].mhp)));
                for &i in &left[1..] { self.beat(i, true); }
                left.truncate(1);
            }
            if left.len() == 1 && self.beaten_round > 0 {
                self.victory(left[0]); (self.phase, self.phase_ms) = (Phase::Won, self.r.between(D::VICTORY_MS));
            } else { self.round_over = true; (self.phase, self.phase_ms) = (Phase::Rest, 1500.0); }
            return;
        }
        self.phase_ms -= dt;
        if self.phase_ms > 0.0 { return; }
        if self.phase == Phase::Won {
            if let Some(i) = self.winner.take().and_then(|w| self.idx(w)) { self.people[i].emote = 0.0; self.people[i].set_pose(Pose::Stand); self.walk_off(i); }
            (self.phase, self.phase_ms) = (Phase::Rest, self.r.between(D::REST_MS));
            for p in &mut self.people { p.fav = None; }
            return;
        }
        if self.phase == Phase::Rest { self.start_round(); }
    }
    fn start_round(&mut self) {
        let n = self.r.int(self.def.floor.0 as i32, self.def.floor.1 as i32) as usize;
        let mut free: Vec<usize> = (0..self.roster.len()).filter(|r| !self.people.iter().any(|p| p.fade_dir >= 0.0 && p.rid == Some(*r))).collect();
        let on: Vec<usize> = self.people.iter().filter(|p| p.contestant()).map(|p| p.arch).collect();
        let mut chosen: Vec<usize> = vec![];
        for _ in on.len()..n {
            if free.is_empty() { break; }
            // at least so many casters when the roster has them, so there's magic to see
            let mage = |i: &usize| D::ARCHS[self.roster[*i].arch].mage;
            let have = chosen.iter().filter(|i| mage(i)).count() + on.iter().filter(|a| D::ARCHS[**a].mage).count();
            let mages: Vec<usize> = free.iter().filter(|i| mage(i)).cloned().collect();
            let k = if have < self.def.min_casters && !mages.is_empty() { self.r.pick(&mages) } else { self.r.pick(&free) };
            chosen.push(k); free.retain(|&i| i != k);
        }
        for rid in chosen {
            let Some(cell) = self.open_cell(self.floor) else { break };
            let at = self.grid.centre(cell);
            let (arch, name, look) = { let f = &self.roster[rid]; (f.arch, f.name.clone(), f.look.clone()) };
            let a = &D::ARCHS[arch];
            let i = self.spawn(if a.mage { 2 } else { 1 }, look, at, true);
            let (hp, cast, idle) = (self.r.between(a.hp).round(), self.r.between(a.cast_every) * 0.5, 1000.0 + self.r.f() * 2000.0);
            let p = &mut self.people[i];
            (p.rid, p.name, p.arch, p.hp, p.mhp, p.mana, p.mmana, p.cast, p.idle, p.angle) = (Some(rid), name, arch, hp, hp, a.mana, a.mana, cast, idle, angle_to(at, self.pit));
        }
        self.beaten_round = 0; self.round_ms = 0.0; self.round += 1; self.phase = Phase::Fight;
    }
    fn victory(&mut self, i: usize) {
        let (id, name, rid, at) = { let p = &mut self.people[i]; p.winner = true; p.target = None; p.stand(FOREVER); (p.id, p.name.clone(), p.rid, p.at()) };
        self.winner = Some(id);
        self.emote(i, Pose::Cheer, FOREVER);
        self.speak(i, Line::Won);
        self.event(10, at, 0, 0, false);
        if let Some(r) = rid { self.records[r].wins += 1; }
        let mut said = 0;
        for k in 0..self.people.len() {
            let f = &self.people[k];
            if f.role != 0 || f.fade_dir < 0.0 || f.walking { continue; }
            if f.fav == Some(id) {
                let ms = 3500.0 + self.r.f() * 2500.0; self.emote(k, Pose::Cheer, ms);
                if said < 2 && self.people[k].say <= 0.0 { said += 1; self.speak(k, Line::FanWon(&name)); }
            } else if self.r.f() < 0.6 { let (pose, ms) = (if self.r.f() < 0.75 { Pose::Cheer } else { Pose::Wave }, 2000.0 + self.r.f() * 2500.0); self.emote(k, pose, ms); }
        }
        self.round_over = true;
    }
    fn walk_off(&mut self, i: usize) {
        for _ in 0..10 {
            let a = self.r.f() * std::f64::consts::TAU;
            let from = self.people[i].at(); let to = (from.0 + a.cos() * 4.0 * SQ, from.1 + a.sin() * 4.0 * SQ);
            if !self.spot_open(to) { continue; }
            if let Some(path) = self.grid.path(from, to).filter(|p| !p.is_empty()) { let p = &mut self.people[i]; p.walk(path); p.leaving = true; return; }
        }
        let p = &mut self.people[i]; p.leaving = true; p.fade_dir = -1.0;
    }
    /// a player's bout takes the floor: the round stops and those on it walk off; the stands stay
    fn yield_floor(&mut self) {
        self.winner = None;
        for i in 0..self.people.len() {
            let p = &mut self.people[i];
            if p.role == 0 || p.fade_dir < 0.0 || p.leaving { continue; }
            p.target = None; p.winner = false; p.emote = 0.0; p.set_pose(Pose::Stand);
            self.walk_off(i);
        }
        self.fields.clear(); self.shots.clear(); self.reblock();
        for p in &mut self.people { p.fav = None; }
        (self.phase, self.phase_ms) = (Phase::Rest, self.r.between(D::REST_MS)); self.round_over = true;
    }
    /// shut for the night: everyone goes, the walls with them
    fn close(&mut self) {
        self.phase = Phase::Closed; self.winner = None;
        for p in &mut self.people { p.leaving = true; p.fade_dir = -1.0; p.target = None; }
        self.fields.clear(); self.shots.clear(); self.reblock();
    }

    fn spawn(&mut self, role: u8, look: Look, at: P, fade_in: bool) -> usize {
        let id = self.id();
        let (angle, pace, next_emote) = (self.r.int(0, 4095), self.r.between(PACE), 1500.0 + self.r.f() * 4500.0);
        self.people.push(Person { id, rid: None, name: String::new(), arch: 0, role, look, x: at.0, y: at.1, angle, pose: Pose::Stand, ps: 0, cf: 0, hp: 1.0, mhp: 1.0, mana: 0.0, mmana: 0.0,
            web: 0.0, blind: 0.0, dazzle: 0.0, hold: 0.0, poison: None, winner: false, beaten: false, fade: if fade_in { 0.0 } else { 1.0 }, fade_dir: if fade_in { 1.0 } else { 0.0 },
            path: vec![], walking: false, pace, idle: 0.0, face: None, leaving: false, stay: FOREVER, emote: 0.0, next_emote,
            target: None, swing: 0.0, cast: 0.0, cooldown: 0.0, step: 0.0, retarget: 0.0, square: square(at), moved: false, hit_by: None, hacking: None, say: 0.0, fav: None, fav_round: -1 });
        self.people.len() - 1
    }
    fn keep_spectators(&mut self) {
        if self.galleries.is_empty() { return; }
        for p in &mut self.people { if p.beaten && p.stay < 0.0 && p.fade_dir >= 0.0 { p.fade_dir = -1.0; } }
        let fans = self.people.iter().filter(|p| p.role == 0 && p.fade_dir >= 0.0 && !p.beaten).count();
        if fans >= self.def.spectators { return; }
        let area = self.r.weighted(&self.galleries);
        let Some(cell) = self.open_cell(area) else { return };
        let look = L::random(&mut self.r);
        let name = L::name(&mut self.r, 0, look.female);
        let at = self.grid.centre(cell);
        let fade = self.now > 1000.0;
        let i = self.spawn(0, look, at, fade);
        let idle = 5000.0 + self.r.f() * 20000.0;
        let p = &mut self.people[i]; p.name = name; p.idle = idle; p.angle = angle_to(at, self.pit); p.face = Some(p.angle);
    }
    fn hurt(&mut self, i: usize, amount: f64, by: Option<u32>) {
        let p = &mut self.people[i];
        if p.hp <= 0.0 || !p.contestant() { return; }
        if by.is_some() && by != Some(p.id) { p.hit_by = by; }
        p.hp -= amount;
        if p.hp <= 0.0 { self.beat(i, false); }
    }
    /// the cry a hurt player gives (player.kod GetOuchSound): 1 when hale to 4 when nearly done
    fn ouch(&self, i: usize) -> u8 {
        let p = &self.people[i]; if p.hp <= 0.0 { return 0; }
        let f = p.hp / p.mhp * 100.0; if f > 75.0 { 1 } else if f > 50.0 { 2 } else if f > 25.0 { 3 } else { 4 }
    }
    fn beat(&mut self, i: usize, yielded: bool) {
        let p = &mut self.people[i];
        p.hp = 0.0; p.fade_dir = -1.0; p.leaving = true; p.say = 0.0; p.target = None;
        let (id, at, rid, name, arch, look, killer) = (p.id, p.at(), p.rid, p.name.clone(), p.arch, p.look.clone(), p.hit_by.or(p.poison));
        self.beaten_round += 1;
        if !yielded {
            self.event(9, at, 0, 0, look.female);
            if let Some(k) = killer.filter(|k| *k != id).and_then(|k| self.idx(k)).and_then(|k| self.people[k].rid) { self.records[k].kills += 1; }
        }
        if let Some(r) = rid { self.records[r].losses += 1; }
        for o in &mut self.people { if o.target == Some(id) { o.target = None; } }
        // their fans boo, a couple of them aloud
        let mut said = 0;
        for k in 0..self.people.len() {
            if self.people[k].fav != Some(id) { continue; }
            self.people[k].fav = None;
            if self.people[k].fade_dir < 0.0 || self.people[k].walking { continue; }
            self.emote(k, Pose::Point, 0.0);
            if said < 2 && self.people[k].say <= 0.0 { said += 1; self.speak(k, Line::FanLost(&name)); }
        }
        self.cheer(at);
        if self.galleries.is_empty() { return; }
        let area = self.r.weighted(&self.galleries);
        let Some(cell) = self.open_cell(area) else { return };
        let seat = self.grid.centre(cell);
        let f = self.spawn(0, look, seat, true);
        let stay = self.r.between(D::BEATEN_WATCH_MS);
        let fan = &mut self.people[f];
        (fan.rid, fan.name, fan.arch, fan.beaten, fan.stay, fan.idle) = (rid, name, arch, true, stay, FOREVER);
        fan.angle = angle_to(seat, self.pit); fan.face = Some(fan.angle);
        if self.r.f() < 0.5 { self.speak(f, Line::Lost); }
    }
    fn cheer(&mut self, at: P) {
        let fans: Vec<usize> = (0..self.people.len()).filter(|&k| { let p = &self.people[k]; p.role == 0 && !p.walking && p.fade_dir >= 0.0 && p.say <= 0.0 && dist(p.at(), at) < 14.0 * SQ }).collect();
        if fans.is_empty() { return; }
        let k = self.r.pick(&fans);
        let (pose, ms) = (if self.r.f() < 0.6 { Pose::Cheer } else { Pose::Wave }, 1500.0 + self.r.f() * 1500.0);
        self.emote(k, pose, ms);
        if self.speakers() < MAX_SPEAKING { self.speak(k, Line::Plain); }
    }

    fn think(&mut self, i: usize, dt: f64) {
        let p = &mut self.people[i];
        if p.fade_dir < 0.0 { return; }
        p.cooldown -= dt; p.cast -= dt; p.swing -= dt; p.step -= dt; p.retarget -= dt; p.stay -= dt;
        p.web = (p.web - dt).max(0.0); p.blind = (p.blind - dt).max(0.0); p.dazzle = (p.dazzle - dt).max(0.0); p.hold = (p.hold - dt).max(0.0);
        if p.mmana > 0.0 { p.mana = p.mmana.min(p.mana + D::ARCHS[p.arch].regen * dt / 1000.0); }
        if p.role == 0 || p.winner || !p.contestant() || self.phase != Phase::Fight { return self.idle(i, dt); }
        if let Some(by) = p.poison { self.hurt(i, POISON_RATE * dt / 1000.0, Some(by)); }
        let p = &mut self.people[i];
        if !p.contestant() || p.hold > 0.0 { return; }
        if p.blind > 0.0 || p.dazzle > 0.0 { return self.stumble(i); }
        if p.idle > 0.0 { p.idle -= dt; return; }
        let mut foe = p.target.and_then(|t| self.idx(t)).filter(|&o| self.people[o].contestant());
        if foe.is_none() || self.people[i].retarget <= 0.0 {
            self.people[i].retarget = RETARGET_MS;
            foe = self.pick_target(i).or(foe);
            self.people[i].target = foe.map(|o| self.people[o].id);
        }
        let Some(o) = foe else { return };
        if D::ARCHS[self.people[i].arch].mage { self.fight_magic(i, o); } else { self.fight_melee(i, o); }
    }
    /// the nearest foe, those nobody's fighting yet first
    fn pick_target(&self, i: usize) -> Option<usize> {
        let p = &self.people[i];
        let score = |o: &Person| dist(p.at(), o.at()) + if self.people.iter().any(|q| q.id != p.id && q.target == Some(o.id)) { 3.0 * SQ } else { 0.0 } + if p.target == Some(o.id) { -1.5 * SQ } else { 0.0 };
        (0..self.people.len()).filter(|&k| { let o = &self.people[k]; o.id != p.id && o.contestant() && !o.winner }).min_by(|&a, &b| score(&self.people[a]).total_cmp(&score(&self.people[b])))
    }
    fn weapon_of(&self, i: usize) -> Option<&'static D::Weapon> { let p = &self.people[i]; if p.role == 0 { return None; } self.roster[p.rid?].weapon.map(|w| &D::WEAPONS[w]) }
    fn fight_melee(&mut self, i: usize, o: usize) {
        if self.weapon_of(i).map_or(false, |w| w.bow) { return self.fight_bow(i, o); }
        let (at, foe) = (self.people[i].at(), self.people[o].at());
        let d = dist(at, foe);
        let p = &self.people[i];
        // a war-mage casts now and then, mostly while closing in
        if !D::ARCHS[p.arch].spells.is_empty() && p.cast <= 0.0 && p.cooldown <= 0.0 && d > ARM && !p.walking && self.cast_at(i, o) { return; }
        if d > ARM {
            let p = &mut self.people[i];
            if p.web > 0.0 { p.face = Some(angle_to(at, foe)); return; }
            if let Some(f) = p.hacking.and_then(|h| self.fields.iter().position(|f| f.id == h)) {
                if dist(at, (self.fields[f].x, self.fields[f].y)) < ARM + 0.8 * SQ { return self.swing_at_bramble(i, f); }
            }
            let p = &mut self.people[i];
            p.hacking = None;
            if p.step > 0.0 { return; }
            p.step = CHASE_STEP_MS;
            let k = 0.9 * SQ / d.max(1.0);
            let path = self.path_to(at, (foe.0 + (at.0 - foe.0) * k, foe.1 + (at.1 - foe.1) * k)).or_else(|| self.path_to(at, foe));
            // no way through, or a long way round: hack at the brambles in the way
            let long = path.as_ref().map_or(true, |p| { if p.is_empty() { return true; } let mut len = 0.0; let mut a = at; for q in p { len += dist(a, *q); a = *q; } len > d * 1.3 + SQ });
            if long { if let Some(f) = self.bramble_near(at, ARM + 0.6 * SQ, foe) { self.people[i].hacking = Some(self.fields[f].id); return self.swing_at_bramble(i, f); } }
            let p = &mut self.people[i];
            match path.filter(|p| !p.is_empty()) { Some(path) => p.walk(path), None => if p.walking { p.stand(0.0) } }
            return;
        }
        let p = &mut self.people[i];
        if p.walking { p.stand(FOREVER); }
        p.face = Some(angle_to(at, foe));
        if p.swing > 0.0 { return; }
        self.swing(i, o);
    }
    fn fight_magic(&mut self, i: usize, o: usize) {
        let (at, foe) = (self.people[i].at(), self.people[o].at());
        let d = dist(at, foe); let a = &D::ARCHS[self.people[i].arch];
        let (keep, range) = (a.keep_away * SQ, a.cast_range * SQ);
        let p = &self.people[i];
        if p.walking { return; }
        if p.web <= 0.0 && p.step <= 0.0 && (d < keep || d > range) {
            let to = if d < keep { self.away_from(at, foe) } else { self.towards(at, foe, (keep + range) / 2.0) };
            self.people[i].step = if to.is_some() { self.r.between(a.step_every) } else { 1000.0 };
            if let Some(to) = to { return self.people[i].walk(vec![to]); }
        }
        let p = &mut self.people[i];
        p.face = Some(angle_to(at, foe));
        // cornered: a caster swings their fists
        if d < ARM && p.swing <= 0.0 && (p.mana < 7.0 || self.r.f() < 0.3) { return self.swing(i, o); }
        let p = &self.people[i];
        if p.cast > 0.0 || p.cooldown > 0.0 { return; }
        if !self.cast_at(i, o) { self.people[i].cast = 800.0; }
    }
    /// with a bow: keep a few squares off and loose an arrow each time the bow's drawn
    fn fight_bow(&mut self, i: usize, o: usize) {
        let (at, foe) = (self.people[i].at(), self.people[o].at());
        let d = dist(at, foe);
        let (keep, range) = (BOW_KEEP * SQ, D::BOW_RANGE * SQ);
        let p = &self.people[i];
        if p.walking { return; }
        if p.web <= 0.0 && p.step <= 0.0 && (d < keep - 0.5 * SQ || d > range) {
            let to = if d < keep { self.away_from(at, foe) } else { self.towards(at, foe, (keep + range) / 2.0) };
            self.people[i].step = if to.is_some() { 2000.0 + self.r.f() * 2000.0 } else { 800.0 };
            if let Some(to) = to { return self.people[i].walk(vec![to]); }
        }
        let ms = self.weapon_of(i).map_or(1800.0, |w| w.swing_ms) * (0.85 + self.r.f() * 0.3);
        let p = &mut self.people[i];
        p.face = Some(angle_to(at, foe));
        if p.swing > 0.0 || d > range { return; }
        p.swing = ms; p.angle = angle_to(at, foe); p.play(Pose::Shoot);
        self.event(1, at, D::ARROW as u8, 0, false);
        self.shoot(i, o, D::ARROW);
        self.chatter_in_fight(i);
    }
    /// blind or dazzled: stumbling about, unable to fight
    fn stumble(&mut self, i: usize) {
        let p = &self.people[i];
        if p.web > 0.0 || p.walking || p.step > 0.0 { return; }
        let at = p.at();
        self.people[i].step = 900.0 + self.r.f() * 1400.0;
        for _ in 0..6 {
            let (a, len) = (self.r.f() * std::f64::consts::TAU, (0.6 + self.r.f()) * SQ);
            let to = (at.0 + a.cos() * len, at.1 + a.sin() * len);
            if self.straight(at, to) { return self.people[i].walk(vec![to]); }
        }
    }
    /// spectators, the winner and those waiting: stand, face the floor, cheer now and then
    fn idle(&mut self, i: usize, dt: f64) {
        let pit = self.pit; let (round, phase) = (self.round, self.phase);
        let p = &mut self.people[i];
        if p.walking { return; }
        if p.emote > 0.0 { p.emote -= dt; if p.emote <= 0.0 { p.set_pose(Pose::Stand); } }
        if p.role != 0 || p.fade_dir < 0.0 { return; }
        p.face = Some(angle_to(p.at(), pit));
        if !p.beaten && p.fav_round != round && phase == Phase::Fight {
            let on: Vec<u32> = self.people.iter().filter(|o| o.contestant()).map(|o| o.id).collect();
            let fav = (!on.is_empty()).then(|| self.r.pick(&on));
            (self.people[i].fav, self.people[i].fav_round) = (fav, round);
        }
        let p = &mut self.people[i];
        if p.emote > 0.0 { return; }
        p.next_emote -= dt;
        if p.next_emote > 0.0 { return; }
        p.next_emote = 1500.0 + self.r.f() * 4500.0;
        let r = self.r.f();
        if r < 0.35 { let ms = 1500.0 + self.r.f() * 2000.0; self.emote(i, Pose::Cheer, ms); }
        else if r < 0.55 { self.emote(i, Pose::Wave, 0.0); }
        else if r < 0.72 { self.emote(i, Pose::Point, 0.0); }
        else if r < 0.82 { let ms = 4000.0 + self.r.f() * 5000.0; self.emote(i, Pose::Dance, ms); }
        let fav = self.people[i].fav.and_then(|f| self.idx(f)).filter(|&f| self.people[f].contestant()).map(|f| self.people[f].name.clone());
        if let Some(n) = fav { if self.people[i].say <= 0.0 && self.speakers() < MAX_SPEAKING && self.r.f() < 0.05 { self.speak(i, Line::Cheer(&n)); } }
    }

    fn swing(&mut self, i: usize, o: usize) {
        let w = self.weapon_of(i);
        let a = &D::ARCHS[self.people[i].arch];
        let ms = w.map_or(1300.0, |w| w.swing_ms) * (0.85 + self.r.f() * 0.3);
        self.people[i].swing = ms; self.people[i].play(Pose::Attack);
        let t = &self.people[o];
        let armour = D::ARMOUR.iter().find(|x| x.0.contains(&t.look.body));
        let helpless = if t.web > 0.0 || t.blind > 0.0 || t.dazzle > 0.0 || t.hold > 0.0 { 0.15 } else { 0.0 };
        let (at, female) = (self.people[i].at(), t.look.female);
        if self.r.f() >= a.hit - armour.map_or(0.0, |x| x.2) + helpless { self.event(0, at, 0, 0, female); return self.chatter_in_fight(i); }
        let base = w.map_or((1, 3), |w| w.damage);
        let raw = self.r.int(base.0, base.1) + w.map_or(0, |w| w.quality) + self.r.between(a.might).round() as i32;
        let damage = (raw - armour.map_or(0, |x| x.1)).max(1);
        let by = self.people[i].id;
        self.hurt(o, damage as f64, Some(by));
        let ouch = self.ouch(o);
        self.event(0, at, if damage <= 3 { 1 } else if damage <= 6 { 2 } else { 3 }, ouch, female);
        self.chatter_in_fight(i);
    }
    fn swing_at_bramble(&mut self, i: usize, f: usize) {
        let to = (self.fields[f].x, self.fields[f].y);
        let w = self.weapon_of(i);
        let p = &mut self.people[i];
        if p.walking { p.stand(FOREVER); }
        let at = p.at();
        p.face = Some(angle_to(at, to));
        if p.swing > 0.0 { return; }
        p.swing = w.map_or(1300.0, |w| w.swing_ms) * (0.85 + self.r.f() * 0.3); p.play(Pose::Attack);
        let base = w.map_or((1, 3), |w| w.damage);
        let e = &mut self.fields[f];
        e.hp -= (self.r.int(base.0, base.1) + w.map_or(0, |w| w.quality)) as f64;
        let fallen = e.hp <= 0.0;
        e.look = (e.hp / e.mhp * 5.0).floor().clamp(0.0, 4.0) as u8 + 1;
        self.event(0, at, 2, 0, false);
        if fallen { self.event(7, to, 0, 0, false); self.fields.remove(f); self.reblock(); }
    }
    fn bramble_near(&self, at: P, within: f64, toward: P) -> Option<usize> {
        (0..self.fields.len()).filter(|&k| { let f = &self.fields[k]; f.kind == F::Bramble && dist((f.x, f.y), at) <= within && dist((f.x, f.y), toward) <= dist(at, toward) })
            .min_by(|&a, &b| { let s = |k: usize| { let f = (self.fields[k].x, self.fields[k].y); dist(f, at) + dist(f, toward) * 0.5 }; s(a).total_cmp(&s(b)) })
    }

    /// a spell at `o`, picked by what's going on; false if none suits or there's no mana
    fn cast_at(&mut self, i: usize, o: usize) -> bool {
        let Some(key) = self.choose_spell(i, o) else { return false };
        let s = &D::SPELLS[key];
        let foe = self.people[o].at();
        let every = self.r.between(D::ARCHS[self.people[i].arch].cast_every);
        let p = &mut self.people[i];
        p.mana -= s.mana; p.cooldown = s.post_cast * 1000.0; p.cast = every;
        if p.walking { p.stand(0.0); }
        let at = p.at();
        p.angle = angle_to(at, foe); p.face = Some(p.angle); p.play(Pose::Cast);
        self.event(1, at, key as u8, 0, false);
        if let K::Wall(..) = s.kind { self.lay_wall(i, o, key); } else { self.shoot(i, o, key); }
        self.chatter_in_fight(i);
        true
    }
    fn choose_spell(&mut self, i: usize, o: usize) -> Option<usize> {
        let (p, t) = (&self.people[i], &self.people[o]);
        let d = dist(p.at(), t.at());
        let fav = p.rid.and_then(|r| self.roster[r].spell);
        let melee = !D::ARCHS[t.arch].mage;
        let closing = melee && d < 5.5 * SQ && t.web <= 0.0;
        let cursed = t.blind > 0.0 || t.dazzle > 0.0 || t.hold > 0.0;
        let mut choices: Vec<(usize, f64)> = vec![];
        for &(key, weight) in D::ARCHS[p.arch].spells {
            let s = &D::SPELLS[key];
            if p.mana < s.mana || d > s.range * SQ { continue; }
            let m = match s.kind {
                K::Bolt(..) => (if d > 3.0 * SQ { 1.5 } else { 1.0 }) * if cursed || t.web > 0.0 { 2.0 } else { 1.0 },
                K::Curse(..) => { if cursed { continue; } if !melee { 0.8 } else if closing { 3.0 } else { 1.5 } }
                K::Wall(field, _, _, ahead, _) => { let a = ahead * SQ; match field {
                    F::Web => { if t.web > 0.0 { continue; } if closing && d > a { 3.0 } else { 0.3 } }
                    F::Bramble => if closing && d > a + 0.5 * SQ { 2.5 } else { 0.2 },
                    F::Fire => if d > a + 0.5 * SQ { 1.2 } else { 0.3 },
                    F::Fog => if d > a - SQ && d < a + 1.8 * SQ { 2.0 } else { 0.2 },
                } }
            };
            choices.push((key, weight * m * if Some(key) == fav { 1.6 } else { 1.0 }));
        }
        (!choices.is_empty()).then(|| self.r.weighted(&choices))
    }
    fn shoot(&mut self, i: usize, o: usize, key: usize) {
        let (from, to) = (self.people[i].at(), self.people[o].at());
        let speed = D::SPELLS[key].speed;
        let flight = if speed > 0.0 { dist(from, to) / SQ / speed * 1000.0 } else { 0.0 };
        self.shots.push(Shot { spell: key, from, to, born: self.now, flight, by: self.people[i].id, at: self.people[o].id });
        if speed > 0.0 { self.new_shots.push((key, from, to)); }
    }
    fn fly_shots(&mut self) {
        let now = self.now;
        let (landed, flying): (Vec<Shot>, Vec<Shot>) = std::mem::take(&mut self.shots).into_iter().partition(|s| now - s.born >= s.flight);
        self.shots = flying;
        for s in landed {
            let t = self.idx(s.at);
            let hit = t.map_or(false, |t| self.people[t].contestant() && dist(self.people[t].at(), s.to) < BOLT_REACH);
            let (mut ouch, female) = (0, t.map_or(false, |t| self.people[t].look.female));
            if let (true, Some(t)) = (hit, t) {
                match D::SPELLS[s.spell].kind {
                    K::Bolt(lo, hi) => { let dmg = self.r.int(lo, hi) as f64; self.hurt(t, dmg, Some(s.by)); ouch = self.ouch(t); }
                    K::Curse(..) => { let power = self.idx(s.by).map_or(70, |b| D::ARCHS[self.people[b].arch].power); self.curse(t, s.spell, power); }
                    K::Wall(..) => {}
                }
            }
            self.event(2, s.to, s.spell as u8, ouch, female);
        }
    }
    fn curse(&mut self, t: usize, key: usize, power: i32) {
        let K::Curse(kind, base, per, extra, deviation, min, max) = D::SPELLS[key].kind else { return };
        let mut ms = base + power as f64 * per;
        if extra.1 > 0 { ms = (ms + self.r.int(extra.0, extra.1) as f64).clamp(min, max); }
        ms = (self.r.int((ms * (100 - deviation) as f64 / 100.0) as i32, ms as i32) as f64).clamp(min, max);
        let p = &mut self.people[t];
        if p.walking { p.stand(0.0); }
        match kind { C::Hold => { p.hold = ms; return; } C::Blind => p.blind = ms, C::Dazzle => p.dazzle = ms }
        p.target = None;
        if self.speakers() < MAX_SPEAKING && self.r.f() < 0.6 { self.speak(t, Line::Blinded); }
    }
    /// a line across the way in front of the caster (fire, brambles), or a square of elements ahead (webs, fog)
    fn lay_wall(&mut self, i: usize, o: usize, key: usize) {
        let K::Wall(field, count, line, ahead, spacing) = D::SPELLS[key].kind else { return };
        let (at, foe) = (self.people[i].at(), self.people[o].at());
        let d = dist(at, foe).max(1.0);
        let (ux, uy) = ((foe.0 - at.0) / d, (foe.1 - at.1) / d);
        let c = (at.0 + ux * ahead * SQ, at.1 + uy * ahead * SQ);
        let mut spots: Vec<P> = vec![];
        if line {
            for k in 0..count { let off = (k as f64 - (count - 1) as f64 / 2.0) * spacing * SQ; spots.push((c.0 - uy * off, c.1 + ux * off)); }
        } else {
            let side = (count as f64).sqrt().round() as usize;
            for x in 0..side { for y in 0..side {
                let (a, b) = ((x as f64 - (side - 1) as f64 / 2.0) * spacing * SQ, (y as f64 - (side - 1) as f64 / 2.0) * spacing * SQ);
                spots.push((c.0 + ux * a - uy * b, c.1 + uy * a + ux * b));
            } }
        }
        let power = D::ARCHS[self.people[i].arch].power;
        // the Kod durations from spell power, give or take 20 s
        let secs = match field { F::Fire => (power * 2 + 30).clamp(30, 180), F::Bramble => (power * 3 + 45).clamp(45, 270), _ => (power * 4 / 3 + 20).clamp(20, 130) };
        let life = self.r.int(secs - 20, secs + 20).clamp(20, 200) as f64 * 1000.0 * D::FIELD_LIFE;
        let caster = self.people[i].id;
        for (k, p) in spots.into_iter().enumerate() {
            if !self.spot_open(p) || self.fields.len() >= MAX_FIELDS { continue; }
            if field == F::Bramble && self.people.iter().any(|q| q.contestant() && dist(q.at(), p) < BRAMBLE_BLOCK) { continue; }
            let mhp = if field == F::Bramble { (power / 2).clamp(10, 50) as f64 } else { 0.0 };
            let id = self.id(); let (angle, cycle) = (self.r.int(0, 4095), self.cycle());
            self.fields.push(Element { id, kind: field, x: p.0, y: p.1, angle, ends: self.now + life, caster, power, affected: vec![], cycle, hp: mhp, mhp, look: if field == F::Bramble { 5 } else { 0 }, lit: k % 2 == 0 });
        }
        if field == F::Bramble { self.reblock(); }
    }
    fn cycle(&mut self) -> f64 { EFFECT_INTERVAL_MS * (90.0 + self.r.f() * 20.0) / 100.0 }
    /// the cells brambles stand on are closed to everyone's paths; those walking find their way again
    fn reblock(&mut self) {
        self.grid.closed.fill(0);
        let brambles: Vec<P> = self.fields.iter().filter(|f| f.kind == F::Bramble).map(|f| (f.x, f.y)).collect();
        for i in 0..self.grid.closed.len() { if brambles.iter().any(|&b| dist(self.grid.centre(i), b) < BRAMBLE_BLOCK) { self.grid.closed[i] = 1; } }
        for k in 0..self.people.len() {
            let p = &self.people[k];
            let Some(end) = p.path.last().cloned().filter(|_| p.walking) else { continue };
            match self.path_to(p.at(), end) { Some(path) => self.people[k].path = path, None => self.people[k].stand(0.0) }
        }
    }
    /// the walls at work, each touching a person at most once a cycle (wallelem.kod and friends); then they age, and go
    fn burn_fields(&mut self, dt: f64) {
        for f in 0..self.fields.len() {
            self.fields[f].cycle -= dt;
            if self.fields[f].cycle <= 0.0 { let c = self.cycle(); self.fields[f].cycle = c; self.fields[f].affected.clear(); }
            let (kind, at, power, caster) = { let e = &self.fields[f]; (e.kind, (e.x, e.y), e.power, e.caster) };
            for k in 0..self.people.len() {
                let p = &self.people[k];
                if !p.contestant() || self.fields[f].affected.contains(&p.id) { continue; }
                let (d, id, where_, female) = (dist(p.at(), at), p.id, p.at(), p.look.female);
                match kind {
                    F::Fire if d <= FIELD_REACH => {
                        self.fields[f].affected.push(id);
                        let dmg = self.r.int(0, (power / 6).clamp(1, 16));
                        if dmg > 0 { self.hurt(k, dmg as f64, Some(caster)); let o = self.ouch(k); self.event(5, where_, 0, o, female); }
                    }
                    F::Fog if d <= FIELD_REACH => {
                        self.fields[f].affected.push(id);
                        if p.poison.is_none() && self.r.int(1, 100) < (50 + power / 2).clamp(50, 90) { self.people[k].poison = Some(caster); let o = self.ouch(k); self.event(6, where_, 0, o, female); }
                    }
                    F::Web if d <= FIELD_REACH && p.moved && p.web <= 0.0 => {
                        self.fields[f].affected.push(id);
                        let max = (3 + power / 33).min(5);
                        let ms = self.r.int(max - 2, max).max(1) as f64 * 1000.0;
                        let p = &mut self.people[k]; p.web = ms; if p.walking { p.stand(0.0); }
                        self.event(3, where_, 0, 0, female);
                        if self.speakers() < MAX_SPEAKING && self.r.f() < 0.4 { self.speak(k, Line::Webbed); }
                    }
                    F::Bramble if d <= BRAMBLE_REACH && p.moved => {
                        self.fields[f].affected.push(id);
                        let dmg = self.r.int(0, (power / 15).min(5));
                        if dmg > 0 { self.hurt(k, dmg as f64, Some(caster)); let o = self.ouch(k); self.event(4, where_, 0, o, female); }
                    }
                    _ => {}
                }
            }
        }
        let (n, now) = (self.fields.len(), self.now);
        self.fields.retain(|f| now < f.ends);
        if self.fields.len() != n { self.reblock(); }
    }

    /// a path that keeps out of fire and fog if it can
    fn path_to(&mut self, from: P, to: P) -> Option<Vec<P>> {
        let mut hazards = vec![];
        for f in &self.fields {
            if !matches!(f.kind, F::Fire | F::Fog) || dist((f.x, f.y), to) <= SQ { continue; }
            if let Some(i) = self.grid.cell((f.x, f.y)).filter(|&i| self.grid.closed[i] == 0) { hazards.push(i); }
        }
        for &i in &hazards { self.grid.closed[i] = 2; }
        let mut path = self.grid.path(from, to);
        for &i in &hazards { self.grid.closed[i] = 0; }
        if path.is_none() && !hazards.is_empty() { path = self.grid.path(from, to); }
        path
    }
    fn away_from(&mut self, at: P, foe: P) -> Option<P> {
        let base = (at.1 - foe.1).atan2(at.0 - foe.0);
        for turn in [0.0, 0.5, -0.5, 1.0, -1.0, 1.5, -1.5] {
            let (a, len) = (base + turn + (self.r.f() - 0.5) * 0.3, (1.5 + self.r.f()) * SQ);
            let to = (at.0 + a.cos() * len, at.1 + a.sin() * len);
            if self.straight(at, to) { return Some(to); }
        }
        None
    }
    fn towards(&self, at: P, foe: P, keep: f64) -> Option<P> {
        let k = keep / dist(at, foe).max(1.0);
        let to = (foe.0 + (at.0 - foe.0) * k, foe.1 + (at.1 - foe.1) * k);
        self.straight(at, to).then_some(to)
    }
    fn straight(&self, from: P, to: P) -> bool { self.spot_open(to) && self.grid.clear(from, to) }
    fn spot_open(&self, at: P) -> bool { self.grid.cell(at).map_or(false, |i| self.grid.open(i) && self.grid.area[i] == self.floor) }
    fn open_cell(&mut self, area: u16) -> Option<usize> {
        for _ in 0..40 {
            let cell = self.grid.random(&mut self.r, area)?;
            let at = self.grid.centre(cell);
            if self.people.iter().all(|p| p.fade_dir < 0.0 || dist(p.at(), at) > 0.8 * SQ) { return Some(cell); }
        }
        self.grid.random(&mut self.r, area)
    }

    fn step(&mut self, i: usize, dt: f64) {
        let p = &mut self.people[i];
        if p.fade_dir != 0.0 {
            p.fade = (p.fade + p.fade_dir * dt / FADE_MS).clamp(0.0, 1.0);
            if p.fade >= 1.0 && p.fade_dir > 0.0 { p.fade_dir = 0.0; }
        }
        p.moved = false;
        if p.fade_dir < 0.0 && !p.leaving { return; }
        if p.walking && p.web <= 0.0 && p.hold <= 0.0 {
            let slow = if p.blind > 0.0 || p.dazzle > 0.0 { STUMBLE_PACE } else if p.target.is_some() && p.role == 1 { CHASE_PACE } else { 1.0 };
            let mut left = p.pace * dt * slow;
            p.pose = Pose::Walk;
            while left > 0.0 && !p.path.is_empty() {
                let q = p.path[0]; let d = dist(p.at(), q);
                if d <= left { (p.x, p.y) = q; left -= d; p.path.remove(0); }
                else { p.x += (q.0 - p.x) / d * left; p.y += (q.1 - p.y) / d * left; left = 0.0; }
            }
            match p.path.first().cloned() {
                Some(head) => { let a = angle_to(p.at(), head); p.turn(a, dt); }
                None => { p.walking = false; p.pose = Pose::Stand; if p.leaving { p.fade_dir = -1.0; } }
            }
        } else if let Some(a) = p.face { p.turn(a, dt); }
        let sq = square(p.at());
        if sq != p.square { p.moved = true; p.square = sq; }
        else if p.walking { let at = p.at(); let m = self.fields.iter().any(|f| f.kind == F::Bramble && dist((f.x, f.y), at) < BRAMBLE_REACH); self.people[i].moved = m; }
    }

    fn emote(&mut self, i: usize, pose: Pose, ms: f64) {
        if pose == Pose::Cheer { let cf = self.r.int(0, 16) as u8; self.people[i].cf = cf; }
        let p = &mut self.people[i];
        p.play(pose); p.emote = if ms > 0.0 { ms } else { 1200.0 };
        let (at, female) = (p.at(), p.look.female);
        if pose == Pose::Cheer { self.event(8, at, 0, 0, female); }
    }
    fn speakers(&self) -> usize { self.people.iter().filter(|p| p.say > 0.0).count() }
    fn speak(&mut self, i: usize, l: Line) {
        let text = L::line(&mut self.r, self.people[i].role, l);
        self.people[i].say = SAY_MS + text.len() as f64 * 40.0;
        self.said.push((self.people[i].id, text));
    }
    fn chatter_in_fight(&mut self, i: usize) {
        let n = self.speakers();
        if n < MAX_SPEAKING && self.people[i].say <= 0.0 && self.r.f() < 0.08 { self.speak(i, Line::Plain); }
        else if n < MAX_SPEAKING && self.r.f() < 0.12 { let at = self.people[i].at(); self.cheer(at); }
    }
    fn event(&mut self, kind: u8, at: P, a: u8, ouch: u8, female: bool) {
        if self.events.len() < 60 { self.events.push(Event { kind, at, a, ouch, female }); }
    }
}
