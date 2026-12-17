// Chatter under the bots and players in towns, inns and castles, sounds of the small life and the arena's crowd (web client apps/client/src/game/ambientSounds.ts), only where people live, none of them the server's.
// The web's chatter plays under client-side townsfolk; here the bots are the townsfolk (owner), so it follows who is really there.
use crate::{audio::{self, Cue}, game::Game};
use std::time::Instant;

const SQ: f64 = 1024.0;
const HEARING: f64 = 14.0 * SQ; const VOICE_RANGE: f64 = 8.0 * SQ;
const ARENAS: &str = "tosarena tosaren2 tosarena_death";
const PEOPLED: &str = "tos toseast tosinn tostavern barln barls barlport barinn barlbar1 duke1 duke2 duke3 duke4 castle2a castle2b castle2c castle2d marion marinn greenplantation jaseast jaswest jasinn jastavrn cornoth corinn raza razainn razabar settle1 settle2 kocinn koctav bergcity berginn jixa jixa_inn ojas omar obarln obarls ocornoth ocoruniv tossmith tosapoth tosbank toshall barsmith barapoth barmerch barhall barlmarket marsmith marhall marheal jassmith jasstore jasbank jashall corgroc cortail corhall razasmith razaapoth razabank kocapoth kocstore koctail kocblack bergsmith bergstore bergbank berghall bergauc jixa_smith jixa_hall";
const TOWNS: &str = "tos toseast barln barls barlport marion greenplantation jaseast jaswest cornoth raza settle1 settle2 bergcity jixa ojas omar obarln obarls ocornoth ocoruniv";
const INNS: &str = "tosinn tostavern barinn barlbar1 marinn jasinn jastavrn corinn razainn razabar kocinn koctav berginn jixa_inn";
const CASTLES: &str = "duke1 duke2 duke3 duke4 castle2a castle2b castle2c castle2d";
/// the chatter for a room: the file, how loud, and how many people make it full
fn chatter(g: &Game) -> Option<(&'static str, f32, f32)> {
    let f = &g.room_file;
    if among(ARENAS, f) { return Some(("amb_hall_talk.ogg", 0.29, 10.0)); }
    if among(INNS, f) { return Some(("amb_inn_talk.ogg", 0.45, 4.0)); }
    if among(CASTLES, f) {
        let roofed = g.live.as_ref().and_then(|l| { let s = l.room.sector_at(g.x, g.y).filter(|&s| s != 0)?; Some(l.room.sectors[s as usize - 1].ceiling_type != 0) }).unwrap_or(false);
        return Some((if roofed { "amb_hall_talk.ogg" } else { "amb_town_talk.ogg" }, 0.15, 5.0));
    }
    let night = crate::critters::hour(g).map_or(false, |h| h >= 20 || h < 5);
    (among(TOWNS, f) && !night).then_some(("amb_town_talk.ogg", 0.18, 7.0))
}
/// another player, or a bot: bots wear a player's body (bta.bgf and the like) and are no shopkeeper. Our own drawn things and the invisible don't count
fn person(g: &Game, o: &crate::wire::Object) -> bool {
    if o.id == g.me || o.id >= 0xf000_0000 || o.drawing == 5 { return false; }
    let icon = g.name(o.icon).to_lowercase();
    o.flags & 4 != 0 || (o.flags & 0x2600 == 0 && icon.len() == 7 && icon.starts_with("bt") && icon.ends_with(".bgf"))
}
fn among(list: &str, file: &str) -> bool { let f = file.to_lowercase(); list.split(' ').any(|x| f.strip_suffix(".roo") == Some(x)) }
pub fn populated(g: &Game) -> bool {
    among(PEOPLED, &g.room_file) || among(ARENAS, &g.room_file) || g.land.terrain(&g.room_file).iter().any(|t| ["CITY", "CASTLE", "GUILDHALL", "RESIDENCE", "TEMPLE", "SHOP"].contains(&t.as_str()))
}
#[derive(Default)] pub struct Sounds { last: Option<Instant>, inn_ms: f64, critter_ms: f64, pet_ms: f64, seed: u64 }
impl Sounds {
    fn rand(&mut self) -> f64 {
        if self.seed == 0 { self.seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64 | 1); (self.critter_ms, self.pet_ms) = (4000.0, 30000.0); }
        self.seed ^= self.seed << 13; self.seed ^= self.seed >> 7; self.seed ^= self.seed << 17;
        (self.seed >> 11) as f64 / (1u64 << 53) as f64
    }
    fn rnd(&mut self, lo: f64, hi: f64) -> f64 { lo + self.rand() * (hi - lo) }
    fn voice(&mut self, about: Vec<(f64, f64, String)>) {
        if about.is_empty() { return; }
        let (x, y, file) = &about[(self.rand() * about.len() as f64) as usize];
        audio::ambient(file, Cue { volume: 0.28, rate: self.rnd(1.15, 1.4), at: Some((*x, *y)), range: 12.0 * SQ, ..Cue::default() });
    }
    fn update(&mut self, g: &Game) {
        let dt = self.last.map_or(0.0, |t| t.elapsed().as_secs_f64() * 1000.0).min(100.0);
        self.last = Some(Instant::now());
        self.rand();
        if !g.in_room || !crate::settings::on("ambientSounds") || !populated(g) { audio::bed(None); return; }
        let others: Vec<(f64, f64)> = g.things.values().filter(|t| person(g, &t.info) && (t.x - g.x).hypot(t.y - g.y) < HEARING).map(|t| (t.x, t.y)).collect();
        let people = others.len() + if among(ARENAS, &g.room_file) { g.show.people_within(g, HEARING) } else { 0 };
        audio::bed(chatter(g).filter(|_| people > 0).map(|(file, volume, full)| (file, volume * (0.25 + 0.75 * people as f32 / full).min(1.0))));
        if among(INNS, &g.room_file) && !others.is_empty() {
            self.inn_ms -= dt;
            if self.inn_ms <= 0.0 {
                self.inn_ms = self.rnd(8000.0, 25000.0);
                let at = Some(others[(self.rand() * others.len() as f64) as usize]);
                let (file, volume, range) = if self.rand() < 0.4 { ("dice.ogg", 0.45, 12.0) } else { ("drink.ogg", 0.175, 10.0) };
                audio::ambient(file, Cue { volume, at, range: range * SQ, ..Cue::default() });
            }
        } else { self.inn_ms = 5000.0; }
        self.critter_ms -= dt;
        if self.critter_ms <= 0.0 { self.critter_ms = self.rnd(5000.0, 14000.0); let v = g.critters.voices(g, VOICE_RANGE); self.voice(v); }
        self.pet_ms -= dt;
        if self.pet_ms <= 0.0 { self.pet_ms = self.rnd(60000.0, 120000.0); let v = g.pets.voices(g, VOICE_RANGE); self.voice(v); }
    }
}
impl Game {
    pub fn update_ambient_sounds(&mut self) { let mut s = std::mem::take(&mut self.ambient_sounds); s.update(self); self.ambient_sounds = s; }
}
