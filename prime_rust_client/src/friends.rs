// A character's friends as our server keeps them (web client packages/world/src/social/friends.ts): the server holds the list, the requests either way, who is in
// the game and where. Kept here: each friend's Locate and Map marker, and health bars (friends.txt next to the binary). Friends are known by name, any case.
use crate::{proto_gen as P, wire::R};
use std::{collections::HashMap, time::{Duration, Instant}};

/// util/shardssocial.kod SF_*: the server's options, off by default
pub const HIDE_LOCATION: u32 = 1; pub const HIDE_SEARCH: u32 = 2; pub const REFUSE_FOLLOW: u32 = 4;
/// kod time is Unix time less this
const KOD_TIME_BASE: u64 = 1760000000;
const HEALTH_MIN: Duration = Duration::from_millis(250); const HEALTH_EVERY: Duration = Duration::from_secs(5); const HEALTH_STALE: Duration = Duration::from_secs(12);

pub struct Friend { pub name: String, pub online: bool, pub last_seen: u32 }
impl Friend {
    /// minutes, hours or days since they left the game, if ever
    pub fn seen(&self) -> Option<String> {
        if self.last_seen == 0 { return None; }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let min = (now.saturating_sub(self.last_seen as u64 + KOD_TIME_BASE) + 30) / 60;
        Some(match min { 0..=59 => format!("{} min", min.max(1)), 60..=2879 => format!("{} h", (min + 30) / 60), _ => format!("{} days", (min + 720) / 1440) })
    }
}
#[derive(Clone, Copy)] pub struct Prefs { pub locate: bool, pub marker: bool }
#[derive(Default)] pub struct Friends {
    pub ready: bool, pub flags: u32, pub list: Vec<Friend>, pub incoming: Vec<String>, pub outgoing: Vec<String>,
    /// where a friend is, by name in lower case: the room's number, or None when they don't say
    pub locations: HashMap<String, Option<u32>>,
    pub found: Option<Vec<String>>,
    /// whom we follow and who follows us, as the server has it; and the rooms they left that follow.rs hasn't read: name, from and to (room file resources), row, column
    pub following: Option<String>, pub followers: Vec<String>, pub exits: Vec<(String, u32, u32, u32, u32)>,
    health: HashMap<String, (u8, Instant)>, health_sent: Option<(u8, Instant)>, here: usize,
    /// lines of friends.txt: "bars off", or locate marker name
    prefs: Option<(bool, HashMap<String, Prefs>)>,
}
fn file() -> Option<std::path::PathBuf> { Some(std::env::current_exe().ok()?.parent()?.join("friends.txt")) }
fn names(r: &mut R) -> Result<Vec<String>, String> { (0..r.u16()?).map(|_| r.string()).collect() }
impl Friends {
    /// UC_FRIENDS, positioned after the user command's number
    pub fn read(&mut self, r: &mut R) -> Result<(), String> {
        match r.u8()? {
            1 => {
                self.flags = r.u8()?;
                self.list = (0..r.u16()?).map(|_| Ok(Friend { name: r.string()?, online: r.u8()? != 0, last_seen: r.u32()? })).collect::<Result<_, String>>()?;
                self.list.sort_by_key(|f| f.name.to_lowercase());
                (self.incoming, self.outgoing) = (names(r)?, names(r)?);
                self.following = if r.u8()? != 0 { Some(r.string()?) } else { None };
                self.followers = names(r)?;
                let online: Vec<String> = self.list.iter().filter(|f| f.online).map(|f| f.name.to_lowercase()).collect();
                self.locations.retain(|k, _| online.contains(k)); self.health.retain(|k, _| online.contains(k));
                self.ready = true;
            }
            2 => { let key = r.string()?.to_lowercase(); let shown = r.u8()? != 0; let rid = r.u32()?; self.locations.insert(key, shown.then_some(rid)); }
            3 => { let key = r.string()?.to_lowercase(); let pct = r.u8()?.min(100) as u8; self.health.insert(key, (pct, Instant::now())); }
            4 => self.exits.push((r.string()?, r.u32()?, r.u32()?, r.u16()?, r.u16()?)),
            5 => { let mut l = names(r)?; l.sort_by_key(|n| n.to_lowercase()); self.found = Some(l); }
            _ => {}
        }
        Ok(())
    }
    pub fn is(&self, name: &str) -> bool { self.list.iter().any(|f| f.name.eq_ignore_ascii_case(name)) }
    fn saved(&mut self) -> &mut (bool, HashMap<String, Prefs>) {
        self.prefs.get_or_insert_with(|| {
            let (mut bars, mut map) = (true, HashMap::new());
            for l in file().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default().lines() {
                if l == "bars off" { bars = false; continue; }
                let mut w = l.splitn(3, ' ');
                if let (Some(a), Some(b), Some(name)) = (w.next(), w.next(), w.next()) { map.insert(name.to_string(), Prefs { locate: a == "on", marker: b == "on" }); }
            }
            (bars, map)
        })
    }
    fn save(&mut self) {
        let (bars, map) = self.saved();
        let word = |b: bool| if b { "on" } else { "off" };
        let mut s = if *bars { String::new() } else { "bars off\n".into() };
        for (k, p) in map.iter() { s += &format!("{} {} {k}\n", word(p.locate), word(p.marker)); }
        if let Some(f) = file() { if let Err(e) = std::fs::write(&f, s) { eprintln!("{}: {e}", f.display()); } }
    }
    pub fn prefs(&mut self, name: &str) -> Prefs { *self.saved().1.get(&name.to_lowercase()).unwrap_or(&Prefs { locate: true, marker: true }) }
    pub fn set_prefs(&mut self, name: &str, p: Prefs) { self.saved().1.insert(name.to_lowercase(), p); self.save(); }
    pub fn bars(&mut self) -> bool { self.saved().0 }
    pub fn toggle_bars(&mut self) { let b = &mut self.saved().0; *b = !*b; self.save(); }
    /// a friend's health, if they've said lately
    pub fn health(&self, name: &str) -> Option<u8> { self.health.get(&name.to_lowercase()).filter(|h| h.1.elapsed() < HEALTH_STALE).map(|h| h.0) }
    /// whether to tell the server our health now: friends are in the room (`here` of them) and it changed, or it's been a while
    pub fn health_due(&mut self, ours: u8, here: usize) -> bool {
        if here > self.here { self.health_sent = None; }
        self.here = here;
        if here == 0 { return false; }
        let due = self.health_sent.map_or(true, |(pct, at)| (pct != ours && at.elapsed() >= HEALTH_MIN) || at.elapsed() >= HEALTH_EVERY);
        if due { self.health_sent = Some((ours, Instant::now())); }
        due
    }
}
pub fn command(conn: &mut crate::net::Conn, line: &str) -> Result<(), String> {
    let mut m = vec![P::BP_USERCOMMAND as u8, P::UC_SHARDS as u8]; crate::net::put_str(&mut m, line); conn.send(&m)
}
