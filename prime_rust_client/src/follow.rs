// Following a friend (web client packages/world/src/social/follow.ts). In their room: a spot a square behind them, over the server's path finder (path.rs); across rooms: the exits the server
// says they took, through the door or off the edge. The answer is ordinary walking input, so the server sees plain moves.
use crate::{game::{Game, Input}, path, wire};
use std::{collections::VecDeque, rc::Rc, time::Instant};

const SQ: f64 = 1024.0;
const BEHIND: f64 = 1.2 * SQ; const CLOSE_ENOUGH: f64 = 1.6 * SQ; const RUN_SPEED: f64 = 40.0; const RUN_DISTANCE: f64 = 4.0 * SQ; const NEAR_DOOR: f64 = 1.5 * SQ; const FALLBACK_DOOR: f64 = 3.0 * SQ;
const REPLAN_MS: f64 = 500.0; const GO_EVERY_MS: f64 = 1200.0; const DOOR_GIVE_UP_MS: f64 = 6000.0; const EDGE_GIVE_UP_MS: f64 = 8000.0; const LATE_EXIT_MS: f64 = 2500.0; const NO_PATH_MS: f64 = 3000.0;
const MAX_ROOMS_BEHIND: usize = 3;

#[derive(Default)] struct Exits { doors: Vec<(i32, i32, String)>, edges: Vec<(char, String)> }
/// one room's doors and edges out of roomexits.json: {"a1.roo": {"doors": [[row, col, "to.roo"]], "edges": [{"side": "E", "to": "c1.roo"}], "arrivals": [...]}}
fn exits_of(json: &str, file: &str) -> Exits {
    let squash: String = json.split_whitespace().collect();
    let Some(body) = squash.split(&format!("\"{file}\":{{")).nth(1).and_then(|b| b.split("\"arrivals\"").next()) else { return Exits::default() };
    let (doors, edges) = body.split_once("\"edges\":").unwrap_or((body, ""));
    Exits {
        doors: doors.split('[').filter_map(|d| { let mut f = d.split(']').next()?.split(','); Some((f.next()?.parse().ok()?, f.next()?.parse().ok()?, f.next()?.trim_matches('"').to_lowercase())) }).collect(),
        edges: edges.split("\"side\":\"").skip(1).filter_map(|e| Some((e.chars().next()?, e.split("\"to\":\"").nth(1)?.split('"').next()?.to_lowercase()))).collect(),
    }
}
struct Exit { from: String, to: String, at: (i32, i32), door: Option<(i32, i32)>, edge: Option<char> }
fn centre(sq: (i32, i32)) -> (f64, f64) { ((sq.1 as f64 - 0.5) * SQ, (sq.0 as f64 - 0.5) * SQ) }
fn dist(a: (f64, f64), b: (f64, f64)) -> f64 { (a.0 - b.0).hypot(a.1 - b.1) }
enum Step { Idle, Walk((f64, f64), bool), Go, Stop(String) }

/// one friend being followed
struct Plan {
    name: String, t0: Instant, room: String, epoch: u32, hp: Option<i32>, trail: VecDeque<Exit>,
    way: Option<(f64, f64)>, planned: f64, no_path: Option<f64>, seen: Option<(f64, f64)>, vanished: Option<f64>, exit_at: Option<f64>, last_go: f64,
    exits: Exits, model: Option<(u32, Rc<crate::room::Room>)>, paths: path::Pathing,
}
#[derive(Default)] pub struct Follow { plan: Option<Plan>, assets: String, json: String }

fn hp(g: &Game) -> Option<i32> { g.stats.get(&1)?.iter().find_map(|s| match s.value { wire::StatValue::Bar { value, .. } if s.num == 1 => Some(value), _ => None }) }

impl Follow {
    pub fn set_assets(&mut self, dir: &str) { self.assets = dir.to_string(); }
    fn exits(&mut self, file: &str) -> Exits {
        if self.json.is_empty() { self.json = std::fs::read_to_string(format!("{}/roomexits.json", self.assets)).unwrap_or_default(); }
        exits_of(&self.json, file)
    }
}
impl Plan {
    fn entered(&mut self, room: &str) -> Option<String> {
        (self.way, self.planned, self.exit_at, self.seen, self.vanished, self.no_path, self.model) = (None, -1e9, None, None, None, None, None);
        if self.trail.front().map_or(false, |e| e.to == room) { self.trail.pop_front(); }
        else if room != self.room { return Some("you went another way".into()); }
        self.room = room.to_string(); None
    }
    fn walk_to(&mut self, g: &Game, to: (f64, f64), run: bool, now: f64) -> Step {
        let Some(room) = g.room.as_ref() else { return Step::Walk(to, run) };
        let here = (g.x, g.y);
        if now - self.planned >= REPLAN_MS || self.way.map_or(true, |w| dist(here, w) < 160.0) {
            self.planned = now;
            if self.model.as_ref().map_or(true, |m| m.0 != room.version) { self.model = Some((room.version, Rc::new(room.clone()))); }
            let m = &self.model.as_ref().unwrap().1;
            let place = path::Place { rd: 0, room: m, rows: (room.max_y / SQ).ceil() as i32, cols: (room.max_x / SQ).ceil() as i32, file: &self.room, blockers: &[] };
            self.way = self.paths.find_step(&place, here.0, here.1, to.0, to.1, 0, path::DEFAULT_GOAL_RADIUS);
            if self.way.is_some() { self.no_path = None; }
            else if now - *self.no_path.get_or_insert(now) > NO_PATH_MS { return Step::Stop(format!("you can't find a way to {}", self.name)); }
        }
        self.way.map_or(Step::Idle, |w| Step::Walk(w, run))
    }
    fn step(&mut self, g: &Game, now: f64) -> Step {
        let here = (g.x, g.y);
        if let Some(e) = self.trail.iter().find(|e| e.from == self.room) {
            let (at, door, edge) = (centre(e.at), e.door, e.edge);
            if let Some(sq) = door {
                let c = centre(sq);
                if self.exit_at.is_none() && dist(here, c) > NEAR_DOOR { return self.walk_to(g, c, true, now); }
                if now - *self.exit_at.get_or_insert(now) > DOOR_GIVE_UP_MS { return Step::Stop("the door wouldn't let you through".into()); }
                if ((g.y / SQ).floor() as i32 + 1, (g.x / SQ).floor() as i32 + 1) != sq { return Step::Walk(c, false); }
                if now - self.last_go >= GO_EVERY_MS { self.last_go = now; return Step::Go; }
                return Step::Idle;
            }
            if self.exit_at.is_none() && dist(here, at) > SQ { return self.walk_to(g, at, true, now); }
            if now - *self.exit_at.get_or_insert(now) > EDGE_GIVE_UP_MS { return Step::Stop("you couldn't find the way out".into()); }
            let (w, h) = g.room.as_ref().map_or((0.0, 0.0), |r| (r.max_x, r.max_y));
            return Step::Walk(match edge { Some('N') => (at.0, -SQ), Some('S') => (at.0, h + SQ), Some('W') => (-SQ, at.1), _ => (w + SQ, at.1) }, true);
        }
        if let Some(t) = g.things.values().find(|t| g.name(t.info.name).eq_ignore_ascii_case(&self.name)) {
            let (at, speed) = ((t.x, t.y), t.speed());
            (self.seen, self.vanished) = (Some(at), None);
            let d = dist(here, at);
            if d <= CLOSE_ENOUGH { (self.way, self.no_path) = (None, None); return Step::Idle; }
            return self.walk_to(g, (at.0 + (here.0 - at.0) / d * BEHIND, at.1 + (here.1 - at.1) / d * BEHIND), speed >= RUN_SPEED || d > RUN_DISTANCE, now);
        }
        // they've gone and haven't said where: wait for a late message, then the nearest door to where they were
        if now - *self.vanished.get_or_insert(now) < LATE_EXIT_MS { return Step::Idle; }
        let door = self.seen.and_then(|s| self.exits.doors.iter().filter(|d| !d.2.is_empty() && dist(centre((d.0, d.1)), s) <= FALLBACK_DOOR).min_by(|a, b| dist(centre((a.0, a.1)), s).total_cmp(&dist(centre((b.0, b.1)), s))).cloned());
        let Some((row, col, to)) = door else { return Step::Stop(format!("{} left by a way you can't follow", self.name)) };
        self.trail.push_back(Exit { from: self.room.clone(), to, at: (row, col), door: Some((row, col)), edge: None });
        Step::Idle
    }
}
impl Game {
    /// stop following a friend, saying why; the server tells them
    pub fn unfollow(&mut self, why: &str) -> Result<(), String> {
        if self.friends.following.take().is_none() { return Ok(()); }
        self.follow.plan = None;
        self.say_line(format!("You stop following: {why}."));
        crate::friends::command(&mut self.conn, "friend unfollow")
    }
    /// this frame's walking while we follow someone; our own input, which stops it, otherwise
    pub fn follow_input(&mut self, i: Input) -> Result<Input, String> {
        let exits = std::mem::take(&mut self.friends.exits);
        let Some(name) = self.friends.following.clone() else { self.follow.plan = None; return Ok(i) };
        if !self.in_room { return Ok(i); }
        let room = self.room_file.to_lowercase();
        if i.forward != 0 || i.strafe != 0 || i.turn != 0 { self.unfollow("you moved")?; return Ok(i); }
        if self.resting { self.unfollow("you're resting")?; return Ok(i); }
        if self.follow.plan.as_ref().map_or(true, |p| p.name != name) {
            let e = self.follow.exits(&room);
            self.follow.plan = Some(Plan { name, t0: Instant::now(), room: room.clone(), epoch: self.room_epoch, hp: hp(self), trail: VecDeque::new(), way: None, planned: -1e9, no_path: None, seen: None, vanished: None, exit_at: None, last_go: -1e9, exits: e, model: None, paths: path::Pathing::new(None) });
        }
        let (health, epoch) = (hp(self), self.room_epoch);
        let mut p = self.follow.plan.take().unwrap();
        let mut stop = None;
        if let (Some(now), Some(before)) = (health, p.hp) { if now < before { stop = Some("you were hit".to_string()); } }
        p.hp = health.or(p.hp);
        for (who, from, to, row, col) in exits {
            if !who.eq_ignore_ascii_case(&p.name) { continue; }
            let (from, to, at) = (self.name(from).to_lowercase(), self.name(to).to_lowercase(), (row as i32, col as i32));
            // which way they left: a door near them that leads there, else the nearest edge that does
            let ex = self.follow.exits(&from);
            let off = |r: i32, c: i32| ((r - at.0) as f64).hypot((c - at.1) as f64);
            let door = ex.doors.iter().filter(|d| d.2 == to && off(d.0, d.1) <= 2.5).min_by(|a, b| off(a.0, a.1).total_cmp(&off(b.0, b.1))).map(|d| (d.0, d.1));
            let c = centre(at);
            let (w, h) = self.room.as_ref().map_or((0.0, 0.0), |r| (r.max_x, r.max_y));
            let away = |s: char| match s { 'N' => c.1, 'S' => h - c.1, 'W' => c.0, _ => w - c.0 };
            let edge = ex.edges.iter().filter(|e| e.1 == to).min_by(|a, b| away(a.0).total_cmp(&away(b.0))).map(|e| e.0);
            if door.is_none() && edge.is_none() { stop = Some(format!("{} left by a way you can't follow", p.name)); break; }
            p.trail.push_back(Exit { from, to, at, door, edge });
            if p.trail.len() >= MAX_ROOMS_BEHIND { stop = Some(format!("{} is too far ahead", p.name)); }
        }
        if stop.is_none() && epoch != p.epoch { p.epoch = epoch; stop = p.entered(&room); p.exits = self.follow.exits(&room); }
        let now = p.t0.elapsed().as_secs_f64() * 1000.0;
        let step = match stop { Some(why) => Step::Stop(why), None => p.step(self, now) };
        self.follow.plan = Some(p);
        let mut out = Input::default();
        match step {
            Step::Idle => {}
            Step::Stop(why) => self.unfollow(&why)?,
            Step::Go => { self.flush()?; self.conn.send(&[crate::proto_gen::BP_REQ_GO as u8])?; }
            Step::Walk(to, run) => {
                let (dx, dy) = (to.0 - self.x, to.1 - self.y);
                if dx.hypot(dy) >= 96.0 {
                    let facing = (dy.atan2(dx) * 4096.0 / std::f64::consts::TAU).round();
                    self.turn_by((facing - self.angle as f64 + 6144.0).rem_euclid(4096.0) - 2048.0);
                    out = Input { forward: 1, run, ..out };
                }
            }
        }
        Ok(out)
    }
}
