// The arenas' mock bouts, as our server tells us (web client packages/world/src/arenaBouts.ts, shards-server util/arenabouts.kod SendStatus). The bouts are fought on the server;
// commands go back as UC_SHARDS lines "arena ...".
use crate::wire::R;
use std::collections::HashMap;

pub const KRAANAN: u32 = 1; pub const DEATH: u32 = 2;
/// a bout's state, or ours (QUEUED: waiting in line; ENDING: its player beaten, a moment before it ends)
pub const IDLE: u32 = 0; pub const QUEUED: u32 = 1; pub const COUNTDOWN: u32 = 2; pub const FIGHTING: u32 = 3; pub const ENDING: u32 = 4;
pub const PVP_BUSY: u32 = 1;
pub struct Opponent { pub id: u32, pub name: String, pub kind_name: String, pub hp: u32, pub max_hp: u32 }
#[derive(Default, Clone, Copy)] pub struct Record { pub wins: u32, pub losses: u32, pub streak: u32, pub best: u32 }
pub struct Status {
    pub arena: u32, pub state: u32, pub place: u32, pub floor: u32, pub seconds_left: u32, pub flags: u32, pub bout_player: u32,
    pub opponents: Vec<Opponent>, pub records: [Record; 2], pub title: String, pub ended: u32,
}
#[derive(Default)] pub struct Arena { pub status: Option<Status>, asked_in: String }
pub fn in_arena(file: &str) -> bool { matches!(file.to_lowercase().as_str(), "tosarena.roo" | "tosarena_death.roo") }
impl Arena {
    /// UC_ARENA, positioned after the user command's number
    pub fn read(&mut self, r: &mut R, rsc: &HashMap<i32, String>) -> Result<(), String> {
        if r.u8()? != 1 { return Ok(()); }
        let text = |id: u32| rsc.get(&(id as i32)).cloned();
        let (arena, state, place, _queue, floor) = (r.u8()?, r.u8()?, r.u8()?, r.u8()?, r.u8()?);
        let (seconds_left, flags, bout_player) = (r.u16()?, r.u8()?, r.u32()? & 0x0fff_ffff);
        let opponents = (0..r.u8()?).map(|_| {
            let (id, name, kind_name, _kind) = (r.u32()? & 0x0fff_ffff, text(r.u32()?).unwrap_or("Fighter".into()), text(r.u32()?).unwrap_or_default(), r.u8()?);
            Ok(Opponent { id, name, kind_name, hp: r.u16()?, max_hp: r.u16()? })
        }).collect::<Result<_, String>>()?;
        let mut records = [Record::default(); 2];
        for k in records.iter_mut() { *k = Record { wins: r.u16()?, losses: r.u16()?, streak: r.u16()?, best: r.u16()? }; }
        let title = text(r.u32()?).unwrap_or_default(); r.u8()?;
        let mut ended = r.u8()?;
        // how our bout went comes once; it stays until we join again
        if ended == 0 && state == IDLE { ended = self.status.as_ref().map_or(0, |s| s.ended); }
        self.status = Some(Status { arena, state, place, floor, seconds_left, flags, bout_player, opponents, records, title, ended });
        Ok(())
    }
    /// each time we come into an arena we ask where we stand
    pub fn entered(&mut self, file: &str) -> bool {
        if file == self.asked_in { return false; }
        self.asked_in = file.to_string(); in_arena(file)
    }
    /// the percent for the bar under a bout fighter's name
    pub fn bar(&self, id: u32, file: &str) -> Option<u32> {
        let s = self.status.as_ref().filter(|s| s.floor != IDLE && in_arena(file))?;
        s.opponents.iter().find(|o| o.id == id && id != 0).map(|o| (o.hp * 100 / o.max_hp.max(1)).min(100))
    }
}
