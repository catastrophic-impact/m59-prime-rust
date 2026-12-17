// Our group, our companion bots and the old faction companion, as our server tells us (web client packages/world/src/primeGroup.ts and companion.ts):
// UC_PRIME_GROUP = group rows, an invitation, monsters' health and combat numbers; UC_COMPANION = the faction companion. Commands go back as UC_SHARDS lines (friends::command).
use crate::wire::R;
use std::{collections::HashMap, time::Instant};

/// a row's flags (GRP_* in prime.khd)
pub const LEADER: u32 = 1; pub const COMPANION: u32 = 2; pub const OFF_ROOM: u32 = 8; pub const DEAD: u32 = 16;
/// COMP_FOLLOW..COMP_PASSIVE: the number, the command word, the label
pub const STANCES: [(u32, &str, &str); 4] = [(1, "follow", "Follow"), (2, "defend", "Defend"), (3, "stay", "Stay"), (4, "passive", "Passive")];
/// companionbook.kod status flags
pub const LEFT_BEHIND: u32 = 1; pub const FOREVER_ARMED: u32 = 2;
/// COMP_* states
pub const ACTIVE: u32 = 1; pub const WAITING: u32 = 2; pub const FALLEN: u32 = 3; pub const RECOVERING: u32 = 4;

pub struct Member { pub id: u32, pub flags: u32, pub name: String, pub hp: u32, pub max_hp: u32, pub mana: u32, pub max_mana: u32 }
pub struct State { pub in_group: bool, pub leader: bool, pub members: Vec<Member> }
/// gender, hair, eyes, nose, mouth, beard, hair colour, skin (places in BP_CHARINFO's lists), shirt, legs (places in the palette)
pub type Look = [u32; 10];
pub struct Bot { pub id: u32, pub name: String, pub kind: u32, pub stance: u32, pub away: bool, pub hp: u32, pub max_hp: u32, pub mana: u32, pub max_mana: u32, pub look: Look, pub palette: Vec<u32> }
pub struct Bots { pub enabled: bool, pub max: u32, wait: u32, at: Instant, pub list: Vec<Bot> }
impl Bots {
    /// seconds until another may be summoned
    pub fn wait(&self) -> u32 { self.wait.saturating_sub(self.at.elapsed().as_secs() as u32) }
}
pub struct Companion { pub state: u32, pub flags: u32, pub id: u32, pub name: String, pub kind_name: String, pub hp: u32, pub max_hp: u32,
    pub bond: u32, pub tier: u32, pub tier_floor: u32, pub next_tier: u32, pub stance: u32, pub room: String, pub seconds_left: u32, pub fee: u32,
    pub pack_count: u32, pub pack_bulk: u32, pub bulk_max: u32, pub look: Look, pub palette: Vec<u32> }
/// a number floating up over something that was hit or healed
pub struct Number { pub id: u32, pub amount: u32, pub heal: bool, pub born: Instant, pub at: Option<(f64, f64, f64)> }
/// the admin tools' lists (primeadmin.kod), and the character picked on the Character tab
pub struct Ability { pub kind: u8, pub num: u16, pub name: String, pub school: u8, pub level: u8 }
pub struct Known { pub kind: u8, pub num: u16, pub name: String, pub percent: u8 }
pub struct AdminChar { pub id: u32, pub name: String, pub class: u8, pub base_hp: u32, pub hp: u32 }
#[derive(Default)] pub struct Admin { pub items: Vec<String>, pub monsters: Vec<String>, pub abilities: Vec<Ability>, pub chr: Option<AdminChar>, pub known: Vec<Known> }
impl Admin {
    fn read(&mut self, r: &mut R) -> Result<(), String> {
        match r.u8()? {
            1 => {
                let (list, _total, start) = (r.u8()?, r.u16()?, r.u16()?);
                if start == 0 { match list { 1 => self.items.clear(), 3 => self.abilities.clear(), _ => self.monsters.clear() } }
                for _ in 0..r.u8()? {
                    match list {
                        3 => self.abilities.push(Ability { kind: r.u8()? as u8, num: r.u16()? as u16, name: r.string()?, school: r.u8()? as u8, level: r.u8()? as u8 }),
                        1 => self.items.push(r.string()?),
                        _ => self.monsters.push(r.string()?),
                    }
                }
            }
            2 => { self.chr = Some(AdminChar { id: r.u32()? & 0x0fff_ffff, name: r.string()?, class: r.u8()? as u8, base_hp: r.u16()?, hp: r.u16()? }); self.known.clear(); }
            3 => {
                let (_total, start) = (r.u16()?, r.u16()?);
                if start == 0 { self.known.clear(); }
                for _ in 0..r.u8()? { self.known.push(Known { kind: r.u8()? as u8, num: r.u16()? as u16, name: r.string()?, percent: r.u8()? as u8 }); }
            }
            _ => {}
        }
        Ok(())
    }
}
#[derive(Default)] pub struct Group {
    pub admin: Admin,
    pub state: Option<State>, pub invite: Option<String>, pub bots: Option<Bots>, pub companion: Option<Companion>,
    /// health in percent of what can be fought in our room, by object
    pub health: HashMap<u32, u32>, pub numbers: Vec<Number>,
}
fn look(r: &mut R) -> Result<(Look, Vec<u32>), String> {
    let mut l = [0; 10]; for v in l.iter_mut() { *v = r.u8()?; }
    Ok((l, (0..r.u8()?).map(|_| r.u8()).collect::<Result<_, String>>()?))
}
impl Group {
    /// UC_PRIME_GROUP, positioned after the user command's number
    pub fn read(&mut self, r: &mut R) -> Result<(), String> {
        match r.u8()? {
            1 => {
                let (in_group, leader, _max) = (r.u8()? != 0, r.u8()? != 0, r.u8()?);
                let members = (0..r.u8()?).map(|_| Ok(Member { id: r.u32()? & 0x0fff_ffff, flags: r.u8()?, name: r.string()?, hp: r.u16()?, max_hp: r.u16()?, mana: r.u16()?, max_mana: r.u16()? })).collect::<Result<_, String>>()?;
                self.state = Some(State { in_group, leader, members }); self.drop_empty();
            }
            2 => self.invite = Some(r.string()?),
            3 => self.health = (0..r.u8()?).map(|_| Ok((r.u32()? & 0x0fff_ffff, r.u8()?))).collect::<Result<_, String>>()?,
            4 => { let n = Number { id: r.u32()? & 0x0fff_ffff, amount: r.u16()?, heal: r.u8()? != 0, born: Instant::now(), at: None }; if self.numbers.len() < 64 { self.numbers.push(n); } }
            5 => {
                let (enabled, max, wait) = (r.u8()? != 0, r.u8()?, r.u16()?);
                let list: Vec<Bot> = (0..r.u8()?).map(|_| {
                    let (id, name, kind, stance, away) = (r.u32()? & 0x0fff_ffff, r.string()?, r.u8()?, r.u8()?, r.u8()? & 1 != 0);
                    let (hp, max_hp, mana, max_mana) = (r.u16()?, r.u16()?, r.u16()?, r.u16()?);
                    let (look, palette) = look(r)?;
                    Ok(Bot { id, name, kind, stance, away, hp, max_hp, mana, max_mana, look, palette })
                }).collect::<Result<_, String>>()?;
                // the server stops sending the group once we are alone: a bot that left takes its row with it
                if let (Some(old), Some(s)) = (&self.bots, self.state.as_mut()) {
                    s.members.retain(|m| !old.list.iter().any(|b| b.id == m.id) || list.iter().any(|b: &Bot| b.id == m.id));
                    self.drop_empty();
                }
                self.bots = Some(Bots { enabled, max, wait, at: Instant::now(), list });
            }
            6 => self.admin.read(r)?,
            _ => {}
        }
        Ok(())
    }
    /// no group and nobody with us: no window
    fn drop_empty(&mut self) { if self.state.as_ref().map_or(false, |s| !s.in_group && s.members.len() <= 1) { self.state = None; } }
    /// UC_COMPANION, positioned after the user command's number
    pub fn read_companion(&mut self, r: &mut R, rsc: &HashMap<i32, String>) -> Result<(), String> {
        let text = |id: u32| rsc.get(&(id as i32)).cloned();
        match r.u8()? {
            2 => { let (hp, max) = (r.u16()?, r.u16()?); if let Some(c) = self.companion.as_mut() { (c.hp, c.max_hp) = (hp, max); } }
            1 => {
                let state = r.u8()?;
                if state == 0 { self.companion = None; return Ok(()); }
                let (flags, id) = (r.u8()?, r.u32()? & 0x0fff_ffff);
                let (name, kind_name) = (text(r.u32()?).unwrap_or("Companion".into()), text(r.u32()?).unwrap_or_default()); r.u8()?;
                let (hp, max_hp) = (r.u16()?, r.u16()?);
                let (bond, tier, tier_floor, next_tier, stance) = (r.u32()?, r.u8()?, r.u32()?, r.u32()?, r.u8()?);
                let room = match r.u32()? { 0 => String::new(), id => text(id).unwrap_or_default() };
                let (seconds_left, fee, pack_count, pack_bulk, bulk_max) = (r.u32()?, r.u32()?, r.u16()?, r.u16()?, r.u16()?);
                let (look, palette) = look(r)?;
                self.companion = Some(Companion { state, flags, id, name, kind_name, hp, max_hp, bond, tier, tier_floor, next_tier, stance, room, seconds_left, fee, pack_count, pack_bulk, bulk_max, look, palette });
            }
            _ => {}
        }
        Ok(())
    }
    /// someone in our group (or their companion)
    pub fn has(&self, id: u32) -> bool { self.state.as_ref().map_or(false, |s| s.members.iter().any(|m| m.id == id)) }
    /// the percent for the bar under a name, if it gets one
    pub fn bar(&self, id: u32, target: Option<u32>) -> Option<u32> {
        if let Some(c) = self.companion.as_ref().filter(|c| c.id == id && c.id != 0) { return Some(c.hp * 100 / c.max_hp.max(1)); }
        self.health.get(&id).copied().filter(|p| crate::settings::on("allHealthBars") || *p < 100 || target == Some(id)).map(|p| p.min(100))
    }
}
