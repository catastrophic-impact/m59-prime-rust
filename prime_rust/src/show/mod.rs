// The arena show: fighters duelling for a crowd in the two Tos arenas (web client arena/). The server runs one show per arena while a player is in it and sends it to everyone there as
// UC_ARENA_SHOW, so all players see the same fights. Kind 1 = who someone is (once per player), kind 2 = where everyone is now (every 100 ms), kind 3 = it's over for you.
mod data; mod look; mod nav; mod sim;
use crate::{net::Net, proto_gen as P, vm::*};
use std::{collections::{HashMap, HashSet}, time::Instant};

const UC_ARENA_SHOW: u8 = 201;
/// a season is a Meridian year, 240 game days of two hours; season 1 began on 1 October 2026
fn season() -> u32 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    (now.saturating_sub(1_790_812_800) / (240 * 7200)) as u32 + 1
}
struct W(Vec<u8>);
impl W {
    fn new(kind: u8) -> W { W(vec![P::BP_USERCOMMAND as u8, UC_ARENA_SHOW, kind]) }
    fn u8(&mut self, v: u8) { self.0.push(v); }
    fn u16(&mut self, v: i32) { self.0.extend_from_slice(&(v.clamp(0, 65535) as u16).to_le_bytes()); }
    fn u32(&mut self, v: u32) { self.0.extend_from_slice(&v.to_le_bytes()); }
    fn str(&mut self, s: &str) { self.u16(s.len() as i32); self.0.extend_from_slice(s.as_bytes()); }
    fn at(&mut self, p: (f64, f64)) { self.u16(p.0 as i32); self.u16(p.1 as i32); }
}
/// one arena with someone in it
struct Running { sim: sim::Sim, due: f64, ticks: u32, told: HashMap<i32, HashSet<u32>> }
#[derive(Default)] pub struct Show {
    running: HashMap<usize, Running>, last: Option<Instant>, look_due: f64, hour: i32,
    /// by session: the arena (its place in data::ROOMS) they are watching
    watching: HashMap<i32, usize>,
    records: String,
}
impl Show {
    /// `save`: the world's save file; the seasons' records and champions are kept beside it
    pub fn new(save: Option<&str>) -> Show { Show { records: save.map_or(String::new(), |s| format!("{s}.arena")), hour: 12, ..Default::default() } }
    fn read_records(&self, k: usize, sim: &mut sim::Sim) {
        let Ok(text) = std::fs::read_to_string(&self.records) else { return };
        let now = sim.season;
        for l in text.lines() {
            let f: Vec<&str> = l.splitn(6, ' ').collect();
            let n = |i: usize| f.get(i).and_then(|x| x.parse::<u32>().ok());
            if n(1) != Some(k as u32) { continue; }
            match (f[0], n(2), n(3), n(4)) {
                ("season", Some(s), ..) => sim.season = s,
                ("record", Some(i), Some(wins), Some(losses)) => if let Some(r) = sim.records.get_mut(i as usize) { *r = sim::Record { wins, losses, kills: n(5).unwrap_or(0) }; },
                ("champion", Some(s), ..) => sim.champions.push((s, l.splitn(4, ' ').nth(3).unwrap_or("").to_string())),
                _ => {}
            }
        }
        if sim.season != now { sim.set_season(now); }
    }
    fn write_records(&self, k: usize, sim: &sim::Sim, log: &mut Vec<String>) {
        if self.records.is_empty() { return; }
        let other = std::fs::read_to_string(&self.records).unwrap_or_default();
        let mut out: String = other.lines().filter(|l| l.split(' ').nth(1) != Some(&k.to_string())).map(|l| format!("{l}\n")).collect();
        out += &format!("season {k} {}\n", sim.season);
        for (i, r) in sim.records.iter().enumerate() { out += &format!("record {k} {i} {} {} {}\n", r.wins, r.losses, r.kills); }
        for (s, name) in &sim.champions { out += &format!("champion {k} {s} {name}\n"); }
        if let Err(e) = std::fs::write(&self.records, out) { log.push(format!("arena show: records not saved: {e}")); }
    }
    /// which arena each player is in, the hour, and whether a player's bout holds a floor
    fn look_round(&mut self, vm: &mut Vm, net: &mut Net) {
        let system = vm.built_in[0];
        let owner = vm.msg_id_by_name("GetOwner");
        if let Some(m) = vm.msg_id_by_name("GetHour") { let h = vm.top_level(system, m, &vec![]); if tag(h) == T_INT { self.hour = data(h); } }
        let mut here: HashMap<i32, usize> = HashMap::new(); let mut rooms: HashMap<usize, (i32, usize)> = HashMap::new();
        for (sid, obj) in net.playing() {
            let Some(o) = owner.map(|m| vm.top_level(obj, m, &vec![])).filter(|v| tag(*v) == T_OBJECT) else { continue };
            let Some(room) = vm.obj(data(o)) else { continue };
            let Some(v) = vm.prop_index(room.class, "prmRoom").and_then(|i| room.p.get(i)).filter(|v| tag(**v) == T_ROOM_DATA) else { continue };
            let Some(rd) = vm.rooms.get(data(*v) as usize) else { continue };
            let file = rd.file.rsplit('/').next().unwrap_or("").to_lowercase();
            if let Some(k) = data::ROOMS.iter().position(|d| d.file == file) { here.insert(sid, k); rooms.insert(k, (data(o), data(*v) as usize)); }
        }
        for sid in self.watching.keys().filter(|s| !here.contains_key(s)) { vm.outbox.push((*sid, W::new(3).0)); }
        self.watching = here;
        let gone: Vec<usize> = self.running.keys().filter(|k| !rooms.contains_key(k)).cloned().collect();
        for k in gone { if let Some(r) = self.running.remove(&k) { self.write_records(k, &r.sim, &mut net.log); } }
        if rooms.is_empty() { return; }
        let fighter = vm.game.classes.iter().find(|(_, c)| c.name.eq_ignore_ascii_case("ArenaFighter")).map(|(id, _)| *id);
        for (k, (room, rd)) in rooms {
            if !self.running.contains_key(&k) {
                let grid = nav::Grid::new(vm.rooms[rd].room.clone());
                let mut sim = sim::Sim::new(&data::ROOMS[k], grid, season(), vm.now_ms as u64 ^ 0x5bd1e995);
                self.read_records(k, &mut sim);
                self.running.insert(k, Running { sim, due: 0.0, ticks: 0, told: HashMap::new() });
            }
            let r = self.running.get_mut(&k).unwrap();
            if r.sim.season != season() { r.sim.set_season(season()); }
            r.sim.busy = fighter.map_or(false, |f| vm.objects.iter().any(|o| !o.deleted && vm.is_a(mk(T_OBJECT, o.id), f)
                && vm.prop_index(o.class, "poOwner").and_then(|i| o.p.get(i)).map_or(false, |v| *v == mk(T_OBJECT, room))));
        }
    }
    /// call from the main loop, as often as it turns
    pub fn poll(&mut self, vm: &mut Vm, net: &mut Net) {
        let dt = self.last.map_or(0.0, |t| t.elapsed().as_secs_f64() * 1000.0).min(250.0);
        self.last = Some(Instant::now());
        self.look_due -= dt;
        if self.look_due <= 0.0 { self.look_due = 500.0; self.look_round(vm, net); }
        let mut save = vec![];
        for (k, r) in self.running.iter_mut() {
            r.due += dt;
            while r.due >= 50.0 {
                r.due -= 50.0; r.sim.update(50.0, self.hour); r.ticks += 1;
                if std::mem::take(&mut r.sim.round_over) { save.push(*k); }
                if r.ticks % 2 != 0 { continue; }
                let sim = &mut r.sim;
                let mut w = W::new(2);
                w.u8(*k as u8); w.u16(sim.people.len() as i32);
                for p in &sim.people { w.u32(p.id); w.at((p.x, p.y)); w.u16(p.angle); w.u8(p.pose as u8); w.u8(p.ps); w.u8(p.cf); w.u8(p.status()); w.u8((p.fade * 100.0) as u8); }
                w.u8(sim.fields.len() as u8);
                for f in &sim.fields { w.u32(f.id); w.u8(f.kind as u8); w.at((f.x, f.y)); w.u16(f.angle); w.u8(f.look); w.u8(f.lit as u8); }
                let shots = std::mem::take(&mut sim.new_shots); w.u8(shots.len() as u8);
                for (spell, from, to) in shots { w.u8(spell as u8); w.at(from); w.at(to); }
                let events = std::mem::take(&mut sim.events); w.u8(events.len() as u8);
                for e in events { w.u8(e.kind); w.at(e.at); w.u8(e.a); w.u8(e.ouch); w.u8(e.female as u8); }
                let said = std::mem::take(&mut sim.said); w.u8(said.len() as u8);
                for (id, text) in said { w.u32(id); w.str(&text); }
                let watchers: Vec<i32> = self.watching.iter().filter(|x| *x.1 == *k).map(|x| *x.0).collect();
                r.told.retain(|sid, _| watchers.contains(sid));
                for sid in watchers {
                    let told = r.told.entry(sid).or_default();
                    told.retain(|id| sim.people.iter().any(|p| p.id == *id));
                    for p in &sim.people {
                        if !told.insert(p.id) { continue; }
                        let (l, mut m) = (&p.look, W::new(1));
                        m.u32(p.id); m.str(&p.name); m.str(&sim.describe(p)); m.u8(l.female as u8 | (l.hides_hair as u8) << 1 | (l.bow as u8) << 2);
                        for s in [l.body, l.arms[0], l.arms[1], l.legs, l.head, l.eyes, l.nose, l.mouth, l.hair, l.beard, l.hat, l.weapon, l.shield, l.shield_emblem, &l.emblem] { m.str(s); }
                        for x in [l.body_x, l.arms_x, l.legs_x, l.hair_x, l.skin_x, l.shield_x, l.emblem_x] { m.u8(x as u8); }
                        vm.outbox.push((sid, m.0));
                    }
                    vm.outbox.push((sid, w.0.clone()));
                }
            }
        }
        for k in save { if let Some(r) = self.running.get(&k) { self.write_records(k, &r.sim, &mut net.log); } }
        net.flush(vm);
    }
}
