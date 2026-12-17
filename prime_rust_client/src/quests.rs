// Our quests (web client packages/world/src/quests.ts + questWay.ts, apps/client game/quests.ts + questWays.ts + markers.ts): the server sends ids and numbers, the
// names and stories are in assets/quests.json. Which quests are tracked is ours alone (quests.txt next to the binary).
use crate::wire::R;
use std::{collections::{HashMap, HashSet}, time::Instant};

/// blakston.khd MM_* bits of ours
pub const OFFER_BIT: u32 = 0x4000; pub const TURNIN_BIT: u32 = 0x8000; pub const SOON_BIT: u32 = 0x10000; pub const TARGET_BIT: u32 = 0x20000;
const TRAVEL: u32 = 0x40000; const UNATTUNED: u32 = 0x80000; pub const PENDING_BIT: u32 = 0x100000; const SILVER: u32 = 0x200000; const BRONZE: u32 = 0x400000;
pub const NPC_BITS: u32 = OFFER_BIT | TURNIN_BIT | SOON_BIT | PENDING_BIT;
/// what is drawn for an object's bits: "!" or "?" in a colour, a portal's ring, or a gold ring round its dot
#[derive(Clone, Copy, PartialEq)] pub enum Marker { Glyph(&'static str, u32), Portal, Ring }
pub const GOLD: u32 = 0xffffc828; const GREY: u32 = 0xffa0a0a0;
pub fn marker(mm: u32) -> Option<Marker> {
    let quests = crate::settings::on("questMarkers");
    let tier = if mm & BRONZE != 0 { 0xffd68a42 } else if mm & SILVER != 0 { 0xffdee4ee } else { GOLD };
    if quests {
        if mm & TURNIN_BIT != 0 { return Some(Marker::Glyph("?", tier)); }
        if mm & OFFER_BIT != 0 { return Some(Marker::Glyph("!", tier)); }
    }
    if mm & UNATTUNED != 0 { return Some(Marker::Glyph("!", GOLD)); }
    if mm & TRAVEL != 0 { return Some(Marker::Portal); }
    if quests {
        if mm & PENDING_BIT != 0 { return Some(Marker::Glyph("?", GREY)); }
        if mm & SOON_BIT != 0 { return Some(Marker::Glyph("!", GREY)); }
        if mm & TARGET_BIT != 0 { return Some(Marker::Ring); }
    }
    None
}

/// just enough JSON for quests.json, rooms.json and roomexits.json
enum J { Null, Bool(bool), Num(f64), Str(String), List(Vec<J>), Map(HashMap<String, J>) }
static NULL: J = J::Null;
impl J {
    fn parse(s: &str) -> Option<J> { let c: Vec<char> = s.chars().collect(); Self::value(&c, &mut 0) }
    fn value(c: &[char], i: &mut usize) -> Option<J> {
        let skip = |i: &mut usize| while c.get(*i).map_or(false, |x| x.is_whitespace() || *x == ',' || *x == ':') { *i += 1; };
        skip(i);
        match *c.get(*i)? {
            '{' => { *i += 1; let mut m = HashMap::new(); loop { skip(i); if *c.get(*i)? == '}' { *i += 1; return Some(J::Map(m)); } let J::Str(k) = Self::value(c, i)? else { return None }; m.insert(k, Self::value(c, i)?); } }
            '[' => { *i += 1; let mut l = vec![]; loop { skip(i); if *c.get(*i)? == ']' { *i += 1; return Some(J::List(l)); } l.push(Self::value(c, i)?); } }
            '"' => { *i += 1; let mut units: Vec<u16> = vec![]; loop {
                let ch = *c.get(*i)?; *i += 1;
                match ch {
                    '"' => return Some(J::Str(String::from_utf16_lossy(&units))),
                    '\\' => { let e = *c.get(*i)?; *i += 1; match e {
                        'n' => units.push(10), 't' => units.push(9), 'r' => units.push(13), 'b' => units.push(8), 'f' => units.push(12),
                        'u' => { let h: String = c.get(*i..*i + 4)?.iter().collect(); *i += 4; units.push(u16::from_str_radix(&h, 16).ok()?); }
                        o => units.extend_from_slice(o.encode_utf16(&mut [0; 2])) } }
                    o => units.extend_from_slice(o.encode_utf16(&mut [0; 2])),
                } } }
            't' => { *i += 4; Some(J::Bool(true)) }
            'f' => { *i += 5; Some(J::Bool(false)) }
            'n' => { *i += 4; Some(J::Null) }
            _ => { let a = *i; while c.get(*i).map_or(false, |x| x.is_ascii_digit() || "+-.eE".contains(*x)) { *i += 1; } c[a..*i].iter().collect::<String>().parse().ok().map(J::Num) }
        }
    }
    fn at(&self, k: &str) -> &J { match self { J::Map(m) => m.get(k).unwrap_or(&NULL), _ => &NULL } }
    fn list(&self) -> &[J] { match self { J::List(l) => l, _ => &[] } }
    fn str(&self) -> &str { match self { J::Str(s) => s, _ => "" } }
    fn num(&self) -> f64 { match self { J::Num(n) => *n, _ => 0.0 } }
    fn int(&self) -> u32 { self.num() as u32 }
    fn yes(&self) -> bool { matches!(self, J::Bool(true)) }
}

pub struct Npc { pub name: String, pub rooms: Vec<(u32, String)> }
#[derive(Default)] pub struct Rewards { xp: u32, shillings: u32, training: u32, items: Vec<(String, u32)>, one_of: Vec<(String, u32)>, special: Vec<String> }
impl Rewards {
    pub fn line(&self) -> String {
        let item = |i: &(String, u32)| if i.1 > 1 { format!("{} {}", i.1, i.0) } else { i.0.clone() };
        let mut p = vec![];
        if self.xp > 0 { p.push(format!("{} experience", self.xp)); }
        if self.training > 0 { p.push(format!("{} training points", self.training)); }
        if self.shillings > 0 { p.push(format!("{} shillings", self.shillings)); }
        p.extend(self.items.iter().map(item));
        let mut pick: Vec<String> = vec![];
        for i in &self.one_of { let s = item(i); if !pick.contains(&s) { pick.push(s); } }
        match pick.len() { 0 => {}, 1 => p.push(pick.remove(0)), _ => p.push(format!("one of: {}", pick.join(", "))) }
        p.extend(self.special.iter().cloned());
        p.join(", ")
    }
}
pub struct Step { pub kind: String, pub objective: String, pub brief: String, pub count: u32, pub rooms: Vec<(u32, String)>, pub turnin: Npc, pub auto: bool, pub rewards: Rewards }
impl Step {
    /// talk and deliver are done at the hand-in
    pub fn spoken(&self) -> bool { self.kind == "talk" || self.kind == "deliver" }
    pub fn counted(&self, count: u32) -> bool { !self.spoken() && count >= self.count }
    pub fn line(&self, count: u32) -> String {
        if self.kind == "kill" || self.kind == "collect" { format!("{} {}/{}", self.objective, count.min(self.count), self.count) }
        else if !self.spoken() && count > 0 { format!("{} (done)", self.objective) } else { self.objective.clone() }
    }
}
pub struct Quest { pub id: u32, pub name: String, tier: u32, pub giver: Npc, pub min: u32, pub max: u32, prereqs: Vec<u32>, pub repeats: bool, pub limit_minutes: u32, offered: bool,
    pub offer: String, pub progress: String, pub complete: String, pub steps: Vec<Step>, rewards: Rewards }
impl Quest {
    pub fn band(&self) -> String { format!("{}-{} health", self.min, self.max) }
    pub fn reward(&self) -> String {
        let (end, along) = (self.rewards.line(), self.steps.iter().any(|s| !s.rewards.line().is_empty()));
        match (end.is_empty(), along) { (false, true) => format!("{end}, and more along the way"), (false, false) => end, (true, true) => "rewards along the way".into(), _ => "nothing but thanks".into() }
    }
}
fn rooms(j: &J) -> Vec<(u32, String)> { j.list().iter().map(|r| (r.at("rid").int(), r.at("name").str().to_string())).collect() }
fn npc(j: &J) -> Npc { Npc { name: j.at("name").str().into(), rooms: rooms(j.at("rooms")) } }
fn rewards(j: &J) -> Rewards {
    let items = |k: &str| j.at(k).list().iter().map(|i| (i.at("name").str().to_string(), i.at("count").int())).collect();
    Rewards { xp: j.at("xp").int(), shillings: j.at("shillings").int(), training: j.at("trainingPoints").int(), items: items("items"), one_of: items("oneOf"), special: j.at("special").list().iter().map(|s| s.str().to_string()).collect() }
}
fn catalogue(text: &str) -> Vec<Quest> {
    let j = J::parse(text).unwrap_or(J::Null);
    j.at("quests").list().iter().map(|q| Quest {
        id: q.at("id").int(), name: q.at("name").str().into(), tier: match q.at("tier").str() { "main" => 0, "story" => 1, _ => 2 }, giver: npc(q.at("giver")),
        min: q.at("band").at("min").int(), max: q.at("band").at("max").int(), prereqs: q.at("prereqs").list().iter().map(J::int).collect(),
        repeats: matches!(q.at("repeatHours"), J::Num(_)), limit_minutes: q.at("timeLimitMinutes").int(), offered: !q.at("paused").yes() && !q.at("onDeath").yes(),
        offer: q.at("text").at("offer").str().into(), progress: q.at("text").at("progress").str().into(), complete: q.at("text").at("complete").str().into(),
        steps: q.at("steps").list().iter().map(|s| Step { kind: s.at("kind").str().into(), objective: s.at("objective").str().into(), brief: s.at("brief").str().into(), count: s.at("count").int(), rooms: rooms(s.at("rooms")), turnin: npc(s.at("turnin")), auto: s.at("auto").yes(), rewards: rewards(s.at("rewards")) }).collect(),
        rewards: rewards(q.at("rewards")) }).collect()
}

/// UC_QUEST_OFFERS states (QO_* in questbook.kod)
pub const OFFER: u32 = 1; pub const READY: u32 = 2; pub const PENDING: u32 = 3; pub const SOON: u32 = 4;
#[derive(Clone)] pub struct Offered { pub id: u32, pub state: u32, pub step: u32 }
pub struct Active { pub id: u32, pub step: u32, pub count: u32, seconds: i32 }
pub struct Signet { pub id: u32, pub owner: String, pub room: String }
impl Signet {
    pub fn objective(&self) -> String { if self.room.is_empty() { format!("Return it to {}", self.owner) } else { format!("Return it to {} ({})", self.owner, self.room) } }
}
pub const SIGNET_NAME: &str = "A Lost Signet Ring";
/// an exit to take out of the room we're in
#[derive(PartialEq)] pub enum Mark { Door(f64, f64), Edge(char) }
#[derive(Default)] pub struct Way { pub wash: bool, pub marks: Vec<Mark> }
#[derive(Default)] struct Ways { exits: J2, roo: HashMap<u32, String>, loaded: bool, key: String, way: Way }
#[derive(Default)] struct J2(Option<J>);
const TRACK_MAX: usize = 3;
#[derive(Default)] pub struct Quests {
    assets: String, pub catalogue: Vec<Quest>, pub active: Vec<Active>, pub done: Vec<(u32, u32)>, pub signets: Vec<Signet>,
    /// what an NPC we talked to has for us, until the UI takes it
    pub offers: Option<(u32, Vec<Offered>)>,
    log_at: Option<Instant>, tracked: Vec<u32>, version: u32, ways: Ways,
}
fn file() -> Option<std::path::PathBuf> { Some(std::env::current_exe().ok()?.parent()?.join("quests.txt")) }
impl Quests {
    pub fn set_assets(&mut self, assets: &str) {
        self.assets = assets.into();
        self.catalogue = catalogue(&std::fs::read_to_string(format!("{assets}/quests.json")).unwrap_or_default());
        if self.catalogue.is_empty() { eprintln!("{assets}/quests.json: no quests read"); }
        self.tracked = file().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default().split_whitespace().filter_map(|n| n.parse().ok()).collect();
    }
    /// UC_QUEST_OFFERS 106, UC_QUEST_LOG 107, UC_QUEST_PROGRESS 108, UC_SIGNETS 114, positioned after that number; answers with lines for the chat
    pub fn read(&mut self, uc: u32, r: &mut R, rsc: &HashMap<i32, String>) -> Result<Vec<String>, String> {
        let mut say = vec![];
        match uc {
            106 => { let npc = r.u32()? & 0x0fff_ffff; let l = (0..r.u8()?).map(|_| Ok(Offered { id: r.u32()?, state: r.u8()?, step: r.u8()? })).collect::<Result<Vec<_>, String>>()?; if !l.is_empty() { self.offers = Some((npc, l)); } }
            107 => {
                r.u32()?;   // the catalogue's hash
                let active: Vec<Active> = (0..r.u8()?).map(|_| Ok(Active { id: r.u32()?, step: r.u8()?, count: r.u16()?, seconds: r.i32()? })).collect::<Result<_, String>>()?;
                self.done = (0..r.u16()?).map(|_| Ok((r.u32()?, r.u16()?))).collect::<Result<_, String>>()?;
                if self.log_at.is_some() {
                    for a in &active {
                        match self.active.iter().find(|o| o.id == a.id) {
                            // a quest just taken on is tracked, while there's room
                            None => if active.iter().filter(|x| self.tracked.contains(&x.id)).count() < TRACK_MAX && !self.tracked.contains(&a.id) { self.tracked.push(a.id); },
                            // a quest moved on to a step: its brief
                            Some(o) if a.step > o.step => if let Some(q) = self.quest(a.id) { if let Some(s) = q.steps.get(a.step as usize - 1).filter(|s| !s.brief.is_empty()) { say.push(format!("{}: {}", q.name, s.brief)); } },
                            _ => {}
                        }
                    }
                }
                self.active = active; self.log_at = Some(Instant::now()); self.save();
            }
            108 => { let (id, step, count) = (r.u32()?, r.u8()?, r.u16()?); if let Some(a) = self.active.iter_mut().find(|a| a.id == id) { (a.step, a.count) = (step, count); } }
            _ => {
                let text = |id: u32| rsc.get(&(id as i32)).cloned().unwrap_or_default();
                self.signets = (0..r.u8()?).map(|_| { let s = Signet { id: r.u32()? & 0x0fff_ffff, owner: text(r.u32()?), room: text(r.u32()?) }; r.u32()?; Ok(s) }).collect::<Result<_, String>>()?;
            }
        }
        self.version += 1; Ok(say)
    }
    pub fn quest(&self, id: u32) -> Option<&Quest> { self.catalogue.iter().find(|q| q.id == id) }
    pub fn active(&self, id: u32) -> Option<&Active> { self.active.iter().find(|a| a.id == id) }
    pub fn name(&self, id: u32) -> String { self.quest(id).map_or(format!("Quest {id}"), |q| q.name.clone()) }
    /// "3:05" left on a quest now, if it has a limit
    pub fn time_left(&self, a: &Active) -> Option<String> {
        if a.seconds < 0 { return None; }
        Some(clock((a.seconds as u64).saturating_sub(self.log_at.map_or(0, |t| t.elapsed().as_secs()))))
    }
    pub fn tracked(&self, id: u32) -> bool { self.tracked.contains(&id) && self.active(id).is_some() }
    pub fn set_tracked(&mut self, id: u32, on: bool) {
        let active = &self.active;
        self.tracked.retain(|x| *x != id && active.iter().any(|a| a.id == *x));
        if on { self.tracked.push(id); if self.tracked.len() > TRACK_MAX { self.tracked.remove(0); } }
        self.version += 1; self.save();
    }
    fn save(&self) {
        let Some(f) = file() else { return };
        let text = self.tracked.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(" ");
        if let Err(e) = std::fs::write(&f, text) { eprintln!("{}: {e}", f.display()); }
    }
    /// those whose band fits our health, not going, not done unless they repeat, prerequisites done; main first, then story, then errands
    pub fn suggested(&self, health: u32) -> Vec<&Quest> {
        let done = |id: u32| self.done.iter().any(|d| d.0 == id);
        let mut v: Vec<&Quest> = self.catalogue.iter().filter(|q| q.offered && self.active(q.id).is_none() && (!done(q.id) || q.repeats) && q.prereqs.iter().all(|p| done(*p)) && health >= q.min && health <= q.max).collect();
        v.sort_by_key(|q| (q.tier, q.min, q.id)); v
    }
    /// what the maps show of the tracked quests in this room: a gold wash in their area, and the exits to take toward them
    pub fn way(&mut self, here: &str) -> &Way {
        let key = format!("{here}|{}", self.version);
        if self.ways.key == key { return &self.ways.way; }
        if !self.ways.loaded {
            let read = |f: &str| J::parse(&std::fs::read_to_string(format!("{}/{f}", self.assets)).unwrap_or_default());
            self.ways.exits = J2(read("roomexits.json"));
            self.ways.roo = read("rooms.json").unwrap_or(J::Null).list().iter().map(|r| (r.at("rid").int(), r.at("roo").str().to_lowercase())).collect();
            self.ways.loaded = true;
        }
        let (here_l, mut way) = (here.to_lowercase(), Way::default());
        let exits = self.ways.exits.0.as_ref().unwrap_or(&NULL);
        for a in self.active.iter().filter(|a| self.tracked.contains(&a.id)) {
            let Some(step) = self.catalogue.iter().find(|q| q.id == a.id).and_then(|q| q.steps.get((a.step as usize).wrapping_sub(1))) else { continue };
            let files = |l: &[(u32, String)]| -> HashSet<String> { l.iter().filter_map(|r| self.ways.roo.get(&r.0).cloned()).collect() };
            let (area, counted) = (files(&step.rooms), step.counted(a.count));
            way.wash |= area.contains(&here_l) && !counted;
            let targets = if !counted && !step.spoken() { area } else { files(&step.turnin.rooms) };
            if targets.is_empty() || targets.contains(&here_l) { continue; }
            if let Some(next) = next_room(exits, &here_l, &targets) {
                for m in exits_to(exits, &here_l, &next) { if !way.marks.contains(&m) { way.marks.push(m); } }
            }
        }
        (self.ways.key, self.ways.way) = (key, way); &self.ways.way
    }
}
/// the first room on a shortest path (breadth first) from `from` to any of `targets`
fn next_room(exits: &J, from: &str, targets: &HashSet<String>) -> Option<String> {
    let mut first: HashMap<String, String> = HashMap::from([(from.to_string(), String::new())]);
    let mut frontier = vec![from.to_string()];
    while !frontier.is_empty() {
        let mut next = vec![];
        for room in &frontier {
            let e = exits.at(room);
            let out = e.at("doors").list().iter().map(|d| d.list().get(2).map_or("", J::str)).chain(e.at("edges").list().iter().map(|d| d.at("to").str()));
            for n in out.filter(|n| !n.is_empty()) {
                if first.contains_key(n) { continue; }
                let step = if room == from { n.to_string() } else { first[room].clone() };
                if targets.contains(n) { return Some(step); }
                first.insert(n.to_string(), step); next.push(n.to_string());
            }
        }
        frontier = next;
    }
    None
}
/// the exits of `room` that lead to `next`; door squares that touch are one mark, at their middle
fn exits_to(exits: &J, room: &str, next: &str) -> Vec<Mark> {
    let e = exits.at(room);
    let mut ways: Vec<Vec<(f64, f64)>> = vec![];
    for d in e.at("doors").list().iter().map(J::list).filter(|d| d.get(2).map_or(false, |t| t.str() == next)) {
        let mut merged = vec![(d[0].num(), d[1].num())]; let sq = merged[0];
        ways.retain(|w| { let touches = w.iter().any(|p| (p.0 - sq.0).abs() <= 1.0 && (p.1 - sq.1).abs() <= 1.0); if touches { merged.extend(w.iter().copied()); } !touches });
        merged.sort_by(|a, b| a.partial_cmp(b).unwrap()); merged.dedup();
        ways.push(merged);
    }
    let mut out: Vec<Mark> = ways.iter().map(|w| Mark::Door(w.iter().map(|p| p.0).sum::<f64>() / w.len() as f64, w.iter().map(|p| p.1).sum::<f64>() / w.len() as f64)).collect();
    out.extend(e.at("edges").list().iter().filter(|d| d.at("to").str() == next).filter_map(|d| d.at("side").str().chars().next().map(Mark::Edge)));
    out
}
pub fn clock(seconds: u64) -> String {
    let (h, m, s) = (seconds / 3600, seconds % 3600 / 60, seconds % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}
