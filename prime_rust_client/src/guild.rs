// Guilds (web client session.ts + messages.ts, original merintr guild*.c): our guild for the guild window, the other guilds, shields, and the two windows the guild creator
// opens (found a guild, rent a hall). Commands are BP_USERCOMMAND with the UC_* numbers below.
use crate::{net::put_str, proto_gen as P, wire::R};

pub const REQ_INFO: u8 = 10; pub const INVITE: u8 = 12; pub const EXILE: u8 = 13; pub const RENOUNCE: u8 = 14; pub const ABDICATE: u8 = 15; pub const VOTE: u8 = 16;
pub const DISBAND: u8 = 20; pub const REQ_LIST: u8 = 21; pub const MAKE_ALLIANCE: u8 = 23; pub const END_ALLIANCE: u8 = 24; pub const MAKE_ENEMY: u8 = 25; pub const END_ENEMY: u8 = 26;
pub const ABANDON_HALL: u8 = 28; pub const REQ_SHIELD: u8 = 31; pub const REQ_SHIELDS: u8 = 32;
/// guild.h GC_*: what our rank lets us do
pub const CAN_INVITE: u32 = 0x1; pub const CAN_EXILE: u32 = 0x2; pub const CAN_RENOUNCE: u32 = 0x4; pub const CAN_VOTE: u32 = 0x20; pub const CAN_ABDICATE: u32 = 0x40;
pub const CAN_ALLY: u32 = 0x100; pub const CAN_UNALLY: u32 = 0x200; pub const CAN_ENEMY: u32 = 0x400; pub const CAN_UNENEMY: u32 = 0x800; pub const CAN_SET_RANK: u32 = 0x1000;
pub const CAN_DISBAND: u32 = 0x2000; pub const CAN_ABANDON: u32 = 0x4000;

#[derive(Clone)] pub struct Member { pub id: u32, pub name: String, pub rank: u32, pub male: bool }
/// ranks are lowest first; password is None without a guild hall
#[derive(Clone)] pub struct Info { pub name: String, pub password: Option<String>, pub flags: u32, pub id: u32, pub male: Vec<String>, pub female: Vec<String>, pub vote: u32, pub members: Vec<Member> }
#[derive(Clone, Default)] pub struct List { pub guilds: Vec<(u32, String)>, pub allies: Vec<u32>, pub enemies: Vec<u32>, pub other_allies: Vec<u32>, pub other_enemies: Vec<u32> }
/// who has a design (id 0: nobody)
#[derive(Clone)] pub struct Shield { pub id: u32, pub name: String, pub design: [u8; 3] }
#[derive(Clone)] pub struct Hall { pub id: u32, pub name: u32, pub cost: i32, pub rent: i32 }

/// guildshi.c: grey on grey is not allowed
pub fn legal(d: [u8; 3]) -> bool { d[0] != 9 || d[1] != 9 }

#[derive(Default)] pub struct Guild {
    /// Some = the guild window is open
    pub info: Option<Info>,
    /// the server just sent `info`: the window starts over
    pub fresh: bool,
    pub list: List, pub shield: Option<Shield>, pub patterns: Vec<u32>, pub own_shield: bool,
    /// Some = Create New Guild is open, with the price (plain, secret)
    pub create: Option<(i32, i32)>,
    /// Some = Rent Guild Hall is open
    pub halls: Option<Vec<Hall>>,
}
fn id(r: &mut R) -> Result<u32, String> { Ok(r.u32()? & 0x0fff_ffff) }
fn ids(r: &mut R) -> Result<Vec<u32>, String> { (0..r.u16()?).map(|_| id(r)).collect() }
impl Guild {
    /// UC_GUILDINFO 11, GUILD_ASK 18, GUILD_LIST 22, GUILD_HALLS 27, GUILD_SHIELD 31, GUILD_SHIELDS 32
    pub fn read(&mut self, uc: u32, r: &mut R) -> Result<(), String> {
        match uc {
            11 => {
                let name = r.string()?; let password = if r.u8()? != 0 { Some(r.string()?) } else { None };
                let (flags, gid) = (r.u32()?, id(r)?); let (mut male, mut female) = (vec![], vec![]);
                for _ in 0..5 { male.push(r.string()?); female.push(r.string()?); }
                let vote = id(r)?;
                let members = (0..r.u16()?).map(|_| Ok(Member { id: id(r)?, name: r.string()?, rank: r.u8()?, male: r.u8()? == 1 })).collect::<Result<_, String>>()?;
                self.info = Some(Info { name, password, flags, id: gid, male, female, vote, members }); self.fresh = true;
            }
            18 => self.create = Some((r.i32()?, r.i32()?)),
            22 => {
                let guilds = (0..r.u16()?).map(|_| Ok((id(r)?, r.string()?))).collect::<Result<_, String>>()?;
                self.list = List { guilds, allies: ids(r)?, enemies: ids(r)?, other_allies: ids(r)?, other_enemies: ids(r)? };
            }
            27 => self.halls = Some((0..r.u16()?).map(|_| Ok(Hall { id: id(r)?, name: r.u32()?, cost: r.i32()?, rent: r.i32()? })).collect::<Result<_, String>>()?),
            31 => {
                let s = Shield { id: id(r)?, name: r.string()?, design: [r.u8()? as u8, r.u8()? as u8, r.u8()? as u8] };
                // GuildGotShield: once our own (legal) shield has come, Claim stays off
                self.own_shield |= legal(s.design) && self.info.as_ref().map_or(false, |i| i.id == s.id);
                self.shield = Some(s);
            }
            32 => self.patterns = (0..r.u16()?).map(|_| r.u32()).collect::<Result<_, String>>()?,
            _ => {}
        }
        Ok(())
    }
    pub fn close(&mut self) { (self.info, self.fresh, self.list, self.shield, self.own_shield) = (None, false, List::default(), None, false); }
}

fn head(uc: u8) -> Vec<u8> { vec![P::BP_USERCOMMAND as u8, uc] }
pub fn plain(uc: u8) -> Vec<u8> { head(uc) }
/// a command naming one player or guild
pub fn about(uc: u8, id: u32) -> Vec<u8> { let mut m = head(uc); m.extend_from_slice(&id.to_le_bytes()); m }
pub fn set_rank(id: u32, rank: u32) -> Vec<u8> { let mut m = about(17, id); m.push(rank as u8); m }
pub fn found(name: &str, male: &[String], female: &[String], secret: bool) -> Vec<u8> {
    let mut m = head(19); put_str(&mut m, name);
    for (a, b) in male.iter().zip(female) { put_str(&mut m, a); put_str(&mut m, b); }
    m.push(secret as u8); m
}
pub fn rent(hall: u32, password: &str) -> Vec<u8> { let mut m = about(29, hall); put_str(&mut m, password); m }
pub fn password(p: &str) -> Vec<u8> { let mut m = head(30); put_str(&mut m, p); m }
/// claim false only asks who has the design
pub fn shield(d: [u8; 3], claim: bool) -> Vec<u8> { let mut m = head(33); m.extend_from_slice(&d); m.push(claim as u8); m }
