// The client's world: what the server told us (room, things, chat) and our own walking. No drawing here.
use crate::{net::*, wire, room, live::Live, formats::roo, proto_gen as P};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// what the player is asking for this frame: forward/back, strafe right/left, turn right/left as -1, 0, 1
#[derive(Default)] pub struct Input { pub forward: i32, pub strafe: i32, pub turn: i32, pub run: bool }
/// the room's splash and the flags that switch a water depth off, and when we last splashed
#[derive(Default)] struct Wading { sound: u32, flags: u32, last: Option<Instant> }
#[derive(Default)] struct Mover { server: (f64, f64), server_at: Option<Instant>, edge_at: Option<Instant>, dest_z: f64, vz: f64, fast: bool, bounce_t: f64, turn: f64 }
pub(crate) struct Motion { from: (f64, f64), to: (f64, f64), progress: f64, per_ms: f64, speed: f64 }
pub struct Thing { pub info: wire::Object, pub moving: wire::Look, pub x: f64, pub y: f64, pub angle: i32, pub(crate) motion: Option<Motion>,
    /// for things of our own (pets): drawn this many times the art's size, this high over the floor, and labelled with this name
    pub scale: f64, pub fly: f64, pub name: String,
    /// drawn at full brightness, whatever the light (projectiles)
    pub bright: bool }
impl Thing {
    fn new(o: wire::RoomObject) -> Thing { Thing { x: wire::kod_to_fine(o.kod_col), y: wire::kod_to_fine(o.kod_row), angle: o.angle, info: o.info, moving: o.moving, motion: None, scale: 1.0, fly: 0.0, name: String::new(), bright: false } }
    pub fn local(info: wire::Object, moving: wire::Look, at: (f64, f64), angle: i32, scale: f64, fly: f64) -> Thing { Thing { x: at.0, y: at.1, angle, info, moving, motion: None, scale, fly, name: String::new(), bright: false } }
    /// squares per 10 s while gliding
    pub fn speed(&self) -> f64 { self.motion.as_ref().map_or(0.0, |m| m.speed) }
    pub fn look(&self) -> &wire::Look { if self.motion.is_some() { &self.moving } else { &self.info.look } }
    pub fn look_mut(&mut self) -> &mut wire::Look { if self.motion.is_some() { &mut self.moving } else { &mut self.info.look } }
    /// state.ts moveObject: glide there at the server's speed; bit 7 = turn to face the way
    fn move_to(&mut self, x: f64, y: f64, speed: u32) {
        if speed & 0x80 != 0 && (x, y) != (self.x, self.y) {
            let (dx, dy) = ((x - self.x).partial_cmp(&0.0).unwrap() as i32, (y - self.y).partial_cmp(&0.0).unwrap() as i32);
            let dir = match (dx, dy) { (1, 1) => 1, (-1, 1) => 3, (0, 1) => 2, (1, -1) => 7, (-1, -1) => 5, (0, -1) => 6, (-1, 0) => 4, _ => 0 };
            self.angle = dir * 512;
        }
        let speed = (speed & 0x7f) as f64;
        if speed == 0.0 { (self.x, self.y, self.motion) = (x, y, None); return; }
        let mut s = speed;
        if let Some(m) = &self.motion {
            s = m.speed.max(speed);
            let left = (self.x - x).hypot(self.y - y) / 1024.0;
            if left > 1.0 { let old = ((m.to.0 - m.from.0).hypot(m.to.1 - m.from.1) / 1024.0).max(0.00001); if left / old > 1.0 { s *= left / old; } }
        }
        let dist = (x - self.x).hypot(y - self.y) / 1024.0;
        self.motion = Some(Motion { from: (self.x, self.y), to: (x, y), progress: 0.0, per_ms: if dist == 0.0 { 1.0 } else { s / 10000.0 / dist }, speed: s });
    }
    fn glide(&mut self, dt: f64) {
        let Some(m) = self.motion.as_mut() else { return };
        m.progress += m.per_ms * dt;
        if m.progress >= 1.0 { (self.x, self.y) = m.to; self.motion = None; }
        else { self.x = m.from.0 + m.progress * (m.to.0 - m.from.0); self.y = m.from.1 + m.progress * (m.to.1 - m.from.1); }
    }
}
/// where an offer stands (offer.c): we offered `mine` (from = None), or `from` offers us `theirs`
pub struct Offer { pub mine: Vec<wire::Object>, pub theirs: Option<Vec<wire::Object>>, pub from: Option<wire::Object> }
pub struct Game {
    /// when we last sent a keepalive ping (the server hangs up a client it has not heard from for 30 minutes)
    last_ping: Instant,
    /// what a chest or bag we looked into holds (BP_OBJECT_CONTENTS), until the UI takes it
    pub contents: Option<(u32, Vec<wire::Object>)>,
    /// messages naming a player we have not been told of yet, shown when the name comes
    nameless: Vec<Vec<u8>>,
    /// who is logged on: id and name
    pub players: Vec<(u32, String)>,
    pub trade: Option<wire::TradeList>, pub offer: Option<Offer>,
    /// a tailor's, barber's, smith's or elder's menu until the UI takes it, and the barber's styles
    /// what we see in our two hands: screen hotspot and picture
    pub hands: [Option<(i32, wire::Object)>; 2],
    pub service: Option<wire::Service>, pub charinfo: Option<wire::CharInfo>,
    /// what a buyer would take from us: the buyer, then price by object
    pub sellable: Option<(u32, HashMap<u32, u32>)>,
    pub fx: crate::effects::Effects,
    /// the game options the server keeps for us (UC_RECEIVE_PREFERENCES), once asked for
    pub prefs: Option<i32>,
    pub conn: Conn, pub rsc: HashMap<i32, String>, pub rooms_dir: String,
    /// 0 spring .. 3 winter, once the server has said
    pub season: Option<u8>,
    pub background: u32, pub bg_overlays: HashMap<u32, wire::BgOverlay>, pub ambient: u32, pub player_light: u32, pub shade: u32, pub sun_angle: u32,
    pub me: u32, pub room_id: u32, pub room_name: String, pub room_file: String, pub room: Option<room::Room>, pub live: Option<Live>,
    /// counts BP_PLAYERs: each one starts the room over as the file has it
    pub room_epoch: u32,
    pub things: HashMap<u32, Thing>, pub x: f64, pub y: f64, pub angle: i32, pub in_room: bool,
    pub chat: Vec<Vec<(String, u32)>>, pub snaps: u32, pub moves_sent: u32,
    pub me_info: Option<wire::Object>, pub me_moving: Option<wire::Look>, pub me_version: u32, pub inventory: Vec<wire::Object>, pub in_use: std::collections::HashSet<u32>,
    pub land: crate::critters::Land, pub critters: crate::critters::Critters, pub nature: crate::nature::Nature, pub flyers: crate::flyers::Flyers, pub ambient_sounds: crate::ambient_sounds::Sounds,
    /// the admin interface's answers, and the server's answer to a password change
    pub admin_text: String, pub password_answer: Option<bool>,
    pub mail: crate::mail::Mail, pub news: crate::news::News, pub guild: crate::guild::Guild, pub chess: crate::chess::Chess, pub arena: crate::arena::Arena, pub show: crate::arena_show::Show, pub friends: crate::friends::Friends, pub group: crate::group::Group, pub quests: crate::quests::Quests, pub follow: crate::follow::Follow, pub pets: crate::pets::Pets,
    /// enchantments on us and on the room (state.ts enchantments)
    pub enchants: [Vec<wire::Object>; 2],
    /// command.c pinfo.resting: after "rest" until "stand"; no walking, attacking, doors or casting meanwhile
    pub resting: bool,
    pub stats: HashMap<u32, Vec<wire::Stat>>, pub spells: Vec<wire::Spell>, pub examined: Option<wire::Examined>, asked: bool,
    pub z: f64, pub bounce: f64, wading: Wading, mv: Mover, last_tick: Instant, last_turn_sent: i32,
}
/// messages.ts SAY: a tell, said to us alone
const SAY_TELL: u32 = 4;
impl Game {
    pub fn new(conn: Conn, rsc: HashMap<i32, String>, rooms_dir: String) -> Game {
        Game { last_ping: Instant::now(), season: None, fx: Default::default(), prefs: None, hands: [None, None], service: None, charinfo: None, players: vec![], contents: None, nameless: vec![], trade: None, offer: None, sellable: None, conn, rsc, rooms_dir, background: 0, bg_overlays: HashMap::new(), ambient: 0, player_light: 0, shade: 0, sun_angle: 0, me: 0, room_id: 0, room_file: String::new(), room_name: String::new(), room: None, live: None, room_epoch: 0, things: HashMap::new(), x: 0.0, y: 0.0, angle: 0, in_room: false, chat: vec![], snaps: 0, moves_sent: 0, me_info: None, me_moving: None, me_version: 0, inventory: vec![], in_use: Default::default(), land: Default::default(), critters: Default::default(), nature: Default::default(), flyers: Default::default(), ambient_sounds: Default::default(), admin_text: String::new(), password_answer: None, mail: Default::default(), news: Default::default(), guild: Default::default(), chess: Default::default(), arena: Default::default(), show: Default::default(), friends: Default::default(), group: Default::default(), quests: Default::default(), follow: Default::default(), pets: Default::default(), enchants: Default::default(), resting: false, stats: HashMap::new(), spells: vec![], examined: None, asked: false, z: 0.0, bounce: 0.0, wading: Default::default(), mv: Mover::default(), last_tick: Instant::now(), last_turn_sent: -1 }
    }
    /// a new character is announced before the player list has its name
    fn name_to_come(&self, m: &[u8]) -> bool {
        let id = |i: usize| m.get(i..i + 4).map(|b| i32::from_le_bytes(b.try_into().unwrap()));
        let (Some(f), Some(who)) = (id(0), id(4)) else { return false };
        !self.rsc.contains_key(&who) && self.rsc.get(&f).map_or(false, |f| f.contains("%s has just logged on for the first time"))
    }
    pub fn name(&self, res: u32) -> String { self.rsc.get(&(res as i32)).cloned().unwrap_or_default() }
    pub fn say_line(&mut self, s: String) { for l in s.split('\n') { let mut line = wire::markup(l, 0xc8c8d0); if crate::settings::on("chatTimestamps") { line.insert(0, (clock(), 0x8d8374)); } self.chat.push(line); } while self.chat.len() > 200 { self.chat.remove(0); } }
    /// read what the server sent for up to `wait` and apply it
    pub fn pump(&mut self, wait: Duration) -> Result<(), String> {
        if self.last_ping.elapsed() >= Duration::from_secs(30) { self.last_ping = Instant::now(); self.conn.send(&[P::BP_PING as u8])?; }
        let end = Instant::now() + wait; let mut first = true;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            let Some(b) = self.conn.recv(if first { left } else { Duration::ZERO })? else { return Ok(()) }; first = false;
            if b.is_empty() { continue; }
            // a message we cannot read is skipped (the frame is whole, so the stream stays in step), not a lost connection
            let handled = (|| -> Result<(), String> {
            let mut r = wire::R::new(&b);
            match b[0] as i32 {
                P::BP_PLAYER => { crate::audio::stop_loops(); let p = wire::player(&mut r)?; self.me = p.id & 0x0fff_ffff; if self.room_id != p.room_id { self.enchants[1].clear(); } self.room_id = p.room_id; self.wading = Wading { sound: p.wading_sound, flags: p.room_flags, last: None }; (self.background, self.ambient, self.player_light) = (p.background, p.ambient, p.player_light); self.room_file = self.name(p.room_res); self.room_name = self.name(p.room_name); self.in_room = false; self.things.clear();
                    let file = find_room(&self.rooms_dir, &self.room_file).and_then(|f| std::fs::read(f).ok());
                    self.room = file.as_ref().and_then(|b| room::parse(b).ok());
                    self.live = file.as_ref().and_then(|b| roo::parse(b).map_err(|e| eprintln!("room {}: {e}", self.room_file)).ok()).map(Live::new); self.room_epoch += 1; }
                P::BP_ROOM_CONTENTS => { let (_, objs) = wire::room_contents(&mut r)?; self.things.clear();
                    for o in objs { if o.info.id == self.me { self.me_info = Some(o.info.clone()); self.me_moving = Some(o.moving.clone()); self.me_version += 1; self.place(wire::kod_to_fine(o.kod_col), wire::kod_to_fine(o.kod_row)); self.angle = o.angle; self.in_room = true; self.last_turn_sent = o.angle; }
                        else { self.things.insert(o.info.id, Thing::new(o)); } }
                    // once we are in: what we carry, know and are (session.ts, on entering the game)
                    if self.in_room && !self.asked { self.asked = true; for p in [P::BP_SEND_PLAYERS, P::BP_REQ_INVENTORY, P::BP_SEND_STAT_GROUPS, P::BP_SEND_SKILLS, P::BP_SEND_SPELLS] { self.conn.send(&[p as u8])?; } self.conn.send(&[P::BP_SEND_ENCHANTMENTS as u8, 1])?; if let Some(n) = self.me_info.as_ref().map(|i| self.name(i.name)) { self.mail.open(&n); } self.conn.send(&crate::mail::Mail::ask())?; crate::friends::command(&mut self.conn, "friend list")?; crate::friends::command(&mut self.conn, "pet list")?; } }
                P::BP_CREATE => { let o = wire::room_object(&mut r)?; if o.info.id != self.me { self.things.insert(o.info.id, Thing::new(o)); } }
                P::BP_CHANGE => { let (o, moving) = wire::change(&mut r)?;
                    if let Some(i) = self.inventory.iter_mut().find(|i| i.id == o.id) { *i = o.clone(); }
                    if o.id == self.me { self.me_info = Some(o); self.me_moving = Some(moving); self.me_version += 1; } else if let Some(t) = self.things.get_mut(&o.id) { (t.info, t.moving) = (o, moving); } }
                P::BP_INVENTORY => self.inventory = wire::object_list(&mut r)?,
                P::BP_INVENTORY_ADD => { let o = wire::object(&mut r)?; match self.inventory.iter_mut().find(|i| i.id == o.id) { Some(i) => *i = o, None => self.inventory.push(o) } }
                P::BP_INVENTORY_REMOVE => { let id = r.u32()? & 0x0fff_ffff; self.inventory.retain(|i| i.id != id); self.in_use.remove(&id); }
                P::BP_USE_LIST => { self.in_use.clear(); for _ in 0..r.u16()? { self.in_use.insert(r.u32()? & 0x0fff_ffff); } }
                P::BP_USE => { self.in_use.insert(r.u32()? & 0x0fff_ffff); }
                P::BP_UNUSE => { self.in_use.remove(&(r.u32()? & 0x0fff_ffff)); }
                P::BP_ADD_ENCHANTMENT => { let l = &mut self.enchants[(r.u8()? == 2) as usize]; let o = wire::object(&mut r)?; match l.iter_mut().find(|e| e.id == o.id) { Some(e) => *e = o, None => l.push(o) } }
                P::BP_REMOVE_ENCHANTMENT => { let kind = r.u8()?; let id = r.u32()? & 0x0fff_ffff; self.enchants[(kind == 2) as usize].retain(|e| e.id != id); }
                P::BP_STAT_GROUPS => self.request_stats(1)?,
                P::BP_STAT_GROUP => { let group = r.u8()?; let n = r.u8()?; let v = (0..n).map(|_| wire::stat(&mut r)).collect::<Result<Vec<_>, _>>()?; self.stats.insert(group, v); }
                P::BP_STAT => { let group = r.u8()?; let s = wire::stat(&mut r)?; let l = self.stats.entry(group).or_default(); match l.iter_mut().find(|x| x.num == s.num) { Some(x) => *x = s, None => l.push(s) } }
                P::BP_SPELLS => { let n = r.u16()?; self.spells = (0..n).map(|_| wire::spell(&mut r)).collect::<Result<_, _>>()?; }
                P::BP_SPELL_ADD => self.spells.push(wire::spell(&mut r)?),
                P::BP_SPELL_REMOVE => { let id = r.u32()? & 0x0fff_ffff; self.spells.retain(|s| s.object.id != id); }
                P::BP_CHARINFO => self.charinfo = Some(wire::char_info(&mut r)?),
                P::BP_PLAYER_OVERLAY => { let (hs, o) = wire::player_overlay(&mut r)?; if let Some(h) = (o.id as usize).checked_sub(1).and_then(|i| self.hands.get_mut(i)) { *h = Some((hs, o)); } }
                P::BP_EFFECT => self.fx.read(&mut r)?,
                k @ (P::BP_SHOOT | P::BP_RADIUS_SHOOT) => self.shoot(k, &mut r)?,
                P::BP_LOOK => self.examined = Some(wire::examined(&mut r, false, &self.rsc)?),
                P::BP_USERCOMMAND => match r.u8()? {
                    uc @ (11 | 18 | 22 | 27 | 31 | 32) => self.guild.read(uc, &mut r)?,
                    uc @ (45 | 47 | 48) => { let me = self.me_info.as_ref().map(|o| o.name).map(|n| self.name(n)).unwrap_or_default(); self.chess.read(uc, &mut r, &me)? }
                    34 => self.prefs = Some(r.u32()? as i32),
                    103 => self.friends.read(&mut r)?,
                    110 => self.service = wire::cosmetics(&mut r)?.or(self.service.take()),
                    118 => self.service = wire::item_service(&mut r)?.or(self.service.take()),
                    104 => self.pets.read(&mut r)?,
                    116 => self.arena.read(&mut r, &self.rsc)?,
                    201 => self.show.read(&mut r),
                    115 => self.season = Some(r.u8()? as u8),
                    109 => self.group.read_companion(&mut r, &self.rsc)?,
                    200 => self.group.read(&mut r)?,
                    uc @ (106 | 107 | 108 | 114) => for l in self.quests.read(uc, &mut r, &self.rsc)? { self.say_line(l); },
                    2 => self.examined = Some(wire::examined(&mut r, true, &self.rsc)?),
                    117 => { let npc = r.u32()? & 0x0fff_ffff; let mut m = HashMap::new(); for _ in 0..r.u16()? { m.insert(r.u32()? & 0x0fff_ffff, r.u32()?); } self.sellable = Some((npc, m)); }
                    _ => {}
                },
                P::BP_ADMIN => { self.admin_text.push_str(&r.string()?.replace('\r', "")); if self.admin_text.len() > 60000 { let mut cut = self.admin_text.len() - 30000; while !self.admin_text.is_char_boundary(cut) { cut += 1; } self.admin_text.drain(..cut); } }
                k @ (P::BP_PASSWORD_OK | P::BP_PASSWORD_NOT_OK) => self.password_answer = Some(k == P::BP_PASSWORD_OK),
                k @ (P::BP_LOAD_MODULE | P::BP_UNLOAD_MODULE) => { let res = r.u32()?; if self.name(res).to_lowercase().starts_with("chess") { self.chess.module(k == P::BP_LOAD_MODULE); } }
                P::BP_LOOK_NEWSGROUP => { if let Some(d) = self.news.look(&mut r, &self.rsc)? { self.conn.send(&d)?; } }
                P::BP_ARTICLES => self.news.articles(&mut r)?,
                P::BP_ARTICLE => self.news.article(&mut r)?,
                P::BP_MAIL => { if let Some(d) = self.mail.read(&mut r, &self.rsc)? { self.conn.send(&d)?; } }
                P::BP_LOOKUP_NAMES => { if let Some(d) = self.mail.looked_up(&mut r)? { self.conn.send(&d)?; } }
                k @ (P::BP_BUY_LIST | P::BP_WITHDRAWAL_LIST) => self.trade = Some(wire::trade_list(&mut r, k == P::BP_BUY_LIST)?),
                P::BP_OBJECT_CONTENTS => { let id = r.u32()? & 0x0fff_ffff; self.contents = Some((id, wire::object_list(&mut r)?)); }
                P::BP_OFFERED => self.offer = Some(Offer { mine: wire::object_list(&mut r)?, theirs: None, from: None }),
                P::BP_COUNTEROFFER => { let l = wire::object_list(&mut r)?; self.offer.get_or_insert(Offer { mine: vec![], theirs: None, from: None }).theirs = Some(l); }
                P::BP_COUNTEROFFERED => { let l = wire::object_list(&mut r)?; if let Some(o) = self.offer.as_mut().filter(|o| o.from.is_some()) { o.mine = l; } }
                P::BP_OFFER => { let from = wire::object(&mut r)?; let l = wire::object_list(&mut r)?; if self.offer.is_none() { self.offer = Some(Offer { mine: vec![], theirs: Some(l), from: Some(from) }); } }
                P::BP_OFFER_CANCELED => self.offer = None,
                P::BP_REMOVE => { let id = r.u32()? & 0x0fff_ffff; self.things.remove(&id); }
                P::BP_MOVE => { let (id, row, col, speed) = wire::mv(&mut r)?; let (nx, ny) = (wire::kod_to_fine(col), wire::kod_to_fine(row));
                    if id == self.me { if (nx - self.x).abs() > 16.0 || (ny - self.y).abs() > 16.0 { self.snaps += 1; } self.place(nx, ny); } else if let Some(t) = self.things.get_mut(&id) { t.move_to(nx, ny, speed); } }
                P::BP_TURN => { let id = r.u32()? & 0x0fff_ffff; let a = r.u16()? as i32 & 4095; if id == self.me { self.angle = a; self.last_turn_sent = a; } else if let Some(t) = self.things.get_mut(&id) { t.angle = a; } }
                k @ (P::BP_SECTOR_MOVE | P::BP_WALL_ANIMATE | P::BP_SECTOR_ANIMATE | P::BP_SECTOR_CHANGE | P::BP_CHANGE_TEXTURE | P::BP_SECTOR_LIGHT) => {
                    let c = wire::room_change(k, &mut r)?; if let (Some(l), Some(rm)) = (self.live.as_mut(), self.room.as_mut()) { l.apply(c, rm); } }
                P::BP_BACKGROUND => self.background = r.u32()?,
                // after a save renumbers objects the same picture comes under a new id: it replaces the old one
                P::BP_ADD_BG_OVERLAY | P::BP_CHANGE_BG_OVERLAY => { let o = wire::bg_overlay(&mut r)?; self.bg_overlays.retain(|_, b| b.icon != o.icon); self.bg_overlays.insert(o.id, o); }
                P::BP_REMOVE_BG_OVERLAY => { self.bg_overlays.remove(&r.u32()?); }
                P::BP_LIGHT_AMBIENT => self.ambient = r.u8()?,
                P::BP_LIGHT_PLAYER => self.player_light = r.u8()?,
                P::BP_LIGHT_SHADING => { self.shade = r.u8()?; self.sun_angle = r.u16()?; }
                P::BP_CHANGE_RESOURCE => { let id = r.u32()?; let s = r.string()?; self.rsc.insert(id as i32, s); }   // player names and other strings that change at runtime
                P::BP_PLAYER_REMOVE => { let id = r.u32()? & 0x0fff_ffff; self.players.retain(|p| p.0 != id); }
                P::BP_PLAYERS => { self.players.clear(); for _ in 0..r.u16()? { self.add_player(&mut r)?; } }
                P::BP_PLAYER_ADD => self.add_player(&mut r)?,
                P::BP_MESSAGE | P::BP_SYS_MESSAGE => { let raw = r.b[r.p..].to_vec(); if self.name_to_come(&raw) { self.nameless.push(raw); } else if let Some(s) = wire::message(&mut r, &self.rsc) { self.say_line(s); } }
                P::BP_SAID => { if let Some((from, kind, s)) = wire::said(&mut r, &self.rsc) {
                    // msgfiltr.c: speech from a player we ignore is not shown; a blocked tell is reported to the server (BP_SAY_BLOCKED)
                    let who = self.players.iter().find(|p| p.0 == from).map(|p| p.1.to_lowercase());
                    let hidden = from != self.me && who.map_or(false, |n| crate::settings::get().ignored.contains(&n));
                    if hidden { if kind == SAY_TELL { let mut m = vec![P::BP_SAY_BLOCKED as u8]; m.extend_from_slice(&from.to_le_bytes()); self.conn.send(&m)?; } }
                    else { if kind == SAY_TELL && from != self.me { crate::audio::play("imp.ogg", 0, None); } let s = if crate::settings::on("profanityFilter") { crate::profanity::incoming(&s, crate::settings::on("profanityIgnore"), crate::settings::on("profanityExtra")) } else { s }; self.say_line(s); } } }
                P::BP_PLAY_WAVE => { let w = wire::play_wave(&mut r)?;
                    let at = if w.object != 0 { if w.object == self.me { Some((self.x, self.y)) } else { self.things.get(&w.object).map(|t| (t.x, t.y)) } }
                        // big row and column, 1-based: the middle of that square
                        else if w.row > 0 || w.col > 0 { Some(((w.col - 1) as f64 * 1024.0 + 512.0, (w.row - 1) as f64 * 1024.0 + 512.0)) } else { None };
                    let file = self.name(w.resource); if !file.is_empty() { crate::audio::play(&file, w.flags, at); } }
                P::BP_STOP_WAVE => { let file = self.name(r.u32()?); if !file.is_empty() { crate::audio::stop(&file); } }
                P::BP_PLAY_MUSIC | P::BP_PLAY_MIDI => { let file = self.name(r.u32()?); if !file.is_empty() { crate::audio::music(&file, 0.0); } }
                _ => {}
            }
            Ok(())
            })();
            if let Err(e) = handled { eprintln!("skipped message {}: {e}", b[0]); }
        }
    }
    fn add_player(&mut self, r: &mut wire::R) -> Result<(), String> {   // state.ts addPlayer: the name arrives with the player entry
        let id = r.u32()? & 0x0fff_ffff; let name_res = r.u32()?; let name = r.string()?; r.u32()?; r.u8()?; r.u32()?; r.u32()?; r.u8()?; r.u8()?;
        self.players.retain(|p| p.0 != id); self.players.push((id, name.clone())); self.rsc.insert(name_res as i32, name);
        for m in std::mem::take(&mut self.nameless) {
            if self.name_to_come(&m) { self.nameless.push(m); } else if let Some(s) = wire::message(&mut wire::R { b: &m, p: 0 }, &self.rsc) { self.say_line(s); }
        }
        Ok(())
    }
    pub fn say(&mut self, text: &str) -> Result<(), String> { self.say_as(1, text) }
    /// say.c FilterSayMessage: outgoing speech with profanity is not sent
    fn profane(&mut self, text: &str) -> bool { if crate::profanity::blocks(text) { self.say_line(crate::profanity::WARNING.into()); true } else { false } }
    /// messages.ts SAY: 1 normal, 2 yell, 3 broadcast, 6 emote, 10 guild
    pub fn say_as(&mut self, kind: u8, text: &str) -> Result<(), String> { if self.profane(text) { return Ok(()); } let mut s = vec![P::BP_SAY_TO as u8, kind]; put_str(&mut s, text); self.conn.send(&s) }
    pub fn tell(&mut self, to: &[u32], text: &str) -> Result<(), String> {
        if self.profane(text) { return Ok(()); }
        let mut s = vec![P::BP_SAY_GROUP as u8]; s.extend_from_slice(&(to.len() as u16).to_le_bytes());
        for id in to { s.extend_from_slice(&id.to_le_bytes()); }
        put_str(&mut s, text); self.conn.send(&s)
    }
    fn send_id(&mut self, kind: i32, id: u32) -> Result<(), String> { let mut m = vec![kind as u8]; m.extend_from_slice(&id.to_le_bytes()); self.conn.send(&m) }
    pub fn request_stats(&mut self, group: u8) -> Result<(), String> { self.conn.send(&[P::BP_SEND_STATS as u8, group]) }
    pub fn use_item(&mut self, id: u32) -> Result<(), String> { self.send_id(if self.in_use.contains(&id) { P::BP_REQ_UNUSE } else { P::BP_REQ_USE }, id) }
    /// inventry.c InventoryMoveCurrentItem: `id` takes `target`'s place, here and on the server
    pub fn move_item(&mut self, id: u32, target: u32) -> Result<(), String> {
        let at = |v: u32| self.inventory.iter().position(|o| o.id == v);
        let (Some(from), Some(to)) = (at(id), at(target)) else { return Ok(()) };
        if from == to { return Ok(()); }
        let o = self.inventory.remove(from); self.inventory.insert(to, o);
        let mut m = vec![P::BP_REQ_INVENTORY_MOVE as u8]; m.extend_from_slice(&id.to_le_bytes()); m.extend_from_slice(&target.to_le_bytes()); self.conn.send(&m)
    }
    pub fn examine(&mut self, id: u32) -> Result<(), String> { if crate::critters::is(id) { return Ok(()); } if let Some(s) = self.show.describe(id) { self.say_line(s); return Ok(()); } self.send_id(P::BP_REQ_LOOK, id) }
    pub fn apply(&mut self, item: u32, target: u32) -> Result<(), String> { let mut m = vec![P::BP_REQ_APPLY as u8]; m.extend_from_slice(&item.to_le_bytes()); m.extend_from_slice(&target.to_le_bytes()); self.conn.send(&m) }
    pub fn look_inside(&mut self, id: u32) -> Result<(), String> { self.flush()?; self.send_id(P::BP_SEND_OBJECT_CONTENTS, id) }
    pub fn take_out(&mut self, id: u32, amount: Option<u32>) -> Result<(), String> {
        let mut m = vec![P::BP_REQ_GET_FROM_CONTAINER as u8]; m.extend_from_slice(&(id | if amount.is_some() { 0x1000_0000 } else { 0 }).to_le_bytes());
        if let Some(n) = amount { m.extend_from_slice(&n.to_le_bytes()); }
        self.conn.send(&m)
    }
    pub fn put(&mut self, id: u32, amount: Option<u32>, into: u32) -> Result<(), String> {
        self.flush()?;
        let mut m = vec![P::BP_REQ_PUT as u8]; m.extend_from_slice(&(id | if amount.is_some() { 0x1000_0000 } else { 0 }).to_le_bytes());
        if let Some(n) = amount { m.extend_from_slice(&n.to_le_bytes()); }
        m.extend_from_slice(&into.to_le_bytes()); self.conn.send(&m)
    }
    /// BP_REQ_DROP: a thing that comes in amounts keeps its tag and says how many
    pub fn drop_item(&mut self, id: u32, amount: Option<u32>) -> Result<(), String> {
        let mut m = vec![P::BP_REQ_DROP as u8]; m.extend_from_slice(&(id | if amount.is_some() { 0x1000_0000 } else { 0 }).to_le_bytes());
        if let Some(n) = amount { m.extend_from_slice(&n.to_le_bytes()); }
        self.conn.send(&m)
    }
    pub fn cast(&mut self, spell: u32, target: Option<u32>) -> Result<(), String> {
        self.unfollow("you cast a spell")?;
        let amount = target.and_then(|t| self.inventory.iter().find(|i| i.id == t).and_then(|i| i.amount));
        let mut m = vec![P::BP_REQ_CAST as u8]; m.extend_from_slice(&spell.to_le_bytes()); m.extend_from_slice(&(target.is_some() as u16).to_le_bytes());
        if let Some(t) = target { m.extend_from_slice(&(t | if amount.is_some() { 0x1000_0000 } else { 0 }).to_le_bytes()); if let Some(n) = amount { m.extend_from_slice(&n.to_le_bytes()); } }
        self.conn.send(&m)
    }
    /// protocol.c PARAM_OBJECT_LIST: u16 count, ids; a thing that comes in amounts keeps its tag and says how many
    fn send_list(&mut self, kind: i32, to: Option<u32>, items: &[(u32, Option<u32>)]) -> Result<(), String> {
        let mut m = vec![kind as u8]; if let Some(id) = to { m.extend_from_slice(&id.to_le_bytes()); }
        let sent: Vec<_> = items.iter().filter(|i| i.1 != Some(0)).collect();
        m.extend_from_slice(&(sent.len() as u16).to_le_bytes());
        for &(id, amount) in sent { m.extend_from_slice(&(id | if amount.is_some() { 0x1000_0000 } else { 0 }).to_le_bytes()); if let Some(n) = amount { m.extend_from_slice(&n.to_le_bytes()); } }
        self.conn.send(&m)
    }
    pub fn buy_list(&mut self, id: u32) -> Result<(), String> { self.send_id(P::BP_REQ_BUY, id) }
    pub fn withdrawal(&mut self, id: u32) -> Result<(), String> { self.send_id(P::BP_REQ_WITHDRAWAL, id) }
    pub fn buy_items(&mut self, id: u32, l: &[(u32, Option<u32>)]) -> Result<(), String> { self.send_list(P::BP_REQ_BUY_ITEMS, Some(id), l) }
    pub fn withdraw_items(&mut self, id: u32, l: &[(u32, Option<u32>)]) -> Result<(), String> { self.send_list(P::BP_REQ_WITHDRAWAL_ITEMS, Some(id), l) }
    pub fn deposit_items(&mut self, id: u32, l: &[(u32, Option<u32>)]) -> Result<(), String> { self.send_list(P::BP_REQ_DEPOSIT, Some(id), l) }
    pub fn offer_items(&mut self, id: u32, l: &[(u32, Option<u32>)]) -> Result<(), String> { self.send_list(P::BP_REQ_OFFER, Some(id), l) }
    pub fn counteroffer(&mut self, l: &[(u32, Option<u32>)]) -> Result<(), String> { self.send_list(P::BP_REQ_COUNTEROFFER, None, l) }
    pub fn accept_offer(&mut self) -> Result<(), String> { self.offer = None; self.conn.send(&[P::BP_ACCEPT_OFFER as u8]) }
    pub fn cancel_offer(&mut self) -> Result<(), String> { self.offer = None; self.conn.send(&[P::BP_CANCEL_OFFER as u8]) }
    /// UC_DEPOSIT 35 / UC_WITHDRAW 36 with an amount of shillings, UC_BALANCE 37
    pub fn bank(&mut self, uc: u8, amount: Option<i32>) -> Result<(), String> {
        let mut m = vec![P::BP_USERCOMMAND as u8, uc]; if let Some(n) = amount { m.extend_from_slice(&n.to_le_bytes()); }
        self.conn.send(&m)
    }
    /// UC_SHARDS_OBJECT: a command line about one object
    pub fn shards_object(&mut self, id: u32, line: &str) -> Result<(), String> {
        let mut m = vec![P::BP_USERCOMMAND as u8, 111]; m.extend_from_slice(&id.to_le_bytes()); put_str(&mut m, line); self.conn.send(&m)
    }
    pub fn request_charinfo(&mut self) -> Result<(), String> { self.conn.send(&[P::BP_SYSTEM as u8, P::BP_SEND_CHARINFO as u8]) }
    pub fn pick_up(&mut self, id: u32) -> Result<(), String> { self.send_id(P::BP_REQ_GET, id) }
    pub fn activate(&mut self, id: u32) -> Result<(), String> { self.flush()?; self.send_id(P::BP_REQ_ACTIVATE, id) }
    /// ATTACK_NORMAL at the target, from where we really stand
    pub fn attack(&mut self, id: u32) -> Result<(), String> {
        self.unfollow("you attacked")?; self.flush()?; let mut m = vec![P::BP_REQ_ATTACK as u8, 1]; m.extend_from_slice(&id.to_le_bytes()); self.conn.send(&m)
    }
    /// GameView.tsx setResting
    pub fn rest(&mut self, on: bool) -> Result<(), String> {
        if on == self.resting { self.say_line(if on { "You're already resting." } else { "You're not resting." }.into()); return Ok(()); }
        self.conn.send(&[P::BP_USERCOMMAND as u8, if on { P::UC_REST } else { P::UC_STAND } as u8])?;
        self.resting = on;
        self.say_line(if on { "You rest." } else { "You stop resting." }.into()); Ok(())
    }
    pub fn go(&mut self) -> Result<(), String> { if self.resting { return Ok(()); } self.flush()?; self.conn.send(&[P::BP_REQ_GO as u8]) }
    /// The server placed us (room entry, teleport, refused move): PlayerMover.place
    fn place(&mut self, x: f64, y: f64) {
        (self.x, self.y) = (x, y);
        self.mv = Mover { server: (x, y), server_at: Some(Instant::now()), ..Mover::default() };
        self.z = self.room.as_ref().and_then(|r| r.floor_base(x, y)).unwrap_or(self.z);
        self.mv.dest_z = self.z;
    }
    pub fn turn_by(&mut self, delta: f64) { self.mv.turn = (self.angle as f64 + self.mv.turn.fract() + delta).rem_euclid(4096.0); self.angle = self.mv.turn as i32; }
    /// one frame, as the web client's PlayerMover.update: move by the input, settle the height, tell the server now and then
    pub fn update(&mut self, i: Input) -> Result<(), String> {
        let dt = self.last_tick.elapsed().as_secs_f64() * 1000.0; self.last_tick = Instant::now();
        if !self.in_room { return Ok(()); }
        for t in self.things.values_mut() { t.glide(dt); }
        if let (Some(l), Some(rm)) = (self.live.as_mut(), self.room.as_mut()) {
            l.tick(dt, rm);
            // a floor that moved under us takes us with it
            if let Some(f) = rm.floor_base(self.x, self.y) { if f != self.mv.dest_z { self.mv.dest_z = f; self.z = f; self.mv.vz = 0.0; } }
        }
        let dt = dt.min(340.0);
        let tired = self.stats.get(&1).and_then(|l| l.iter().find(|s| s.num == 3)).map_or(false, |s| matches!(s.value, wire::StatValue::Bar { value, .. } if value < 10));
        let i = Input { run: i.run && !tired, ..i };
        let i = if self.fx.paralyzed { Input::default() } else if self.resting { Input { forward: 0, strafe: 0, ..i } } else { i };
        if i.turn != 0 { self.turn_by(i.turn as f64 * if i.run { 3.0 } else { 1.0 } * 64.0 * dt / 85.0); }
        self.bounce = 0.0;
        if i.forward != 0 || i.strafe != 0 {
            if let Some(rm) = self.room.as_ref() {
                let eighths = match (i.forward.signum(), i.strafe.signum()) { (1, 1) => 1, (1, -1) => 7, (1, _) => 0, (-1, 1) => 3, (-1, -1) => 5, (-1, _) => 4, (_, 1) => 2, _ => 6 };
                let mut wk = room::Walker::new(rm, self.things.values().filter(|t| t.info.move_on == 1).map(|t| (t.x, t.y)).collect()); wk.run = i.run;
                let from = (self.x, self.y);
                let (nx, ny) = wk.step(self.x, self.y, (self.angle + eighths * 512) & 4095, dt); let edge = wk.exit_side;
                let (mx, my) = (rm.max_x, rm.max_y);
                if (nx, ny) != (self.x, self.y) {
                    (self.x, self.y) = (nx, ny); self.mv.fast = i.run;
                    if let Some(f) = rm.floor_base(nx, ny) {
                        self.mv.dest_z = f;
                        if f > self.z && self.mv.vz <= 0.0 { self.mv.vz = 1024.0 * 4.5; } else if f < self.z && self.mv.vz >= 0.0 { self.mv.vz = -1024.0 * 2.0 / 3.0; }
                    }
                    self.mv.bounce_t += dt.min(85.0) / 85.0; self.bounce = if crate::settings::on("bounce") { 32.0 * self.mv.bounce_t.sin() } else { 0.0 };
                }
                if (self.x, self.y) != from { self.wade(from); }
                if edge != ' ' && self.mv.edge_at.map_or(true, |t| t.elapsed() >= Duration::from_secs(1)) {
                    // against the room's edge: ask the server for the edge exit, with a position just outside
                    let (sx, sy) = (self.x, self.y);
                    match edge { 'W' => self.x = -1.0, 'E' => self.x = mx + 1.0, 'N' => self.y = -1.0, _ => self.y = my + 1.0 }
                    let r = self.send_move(25); (self.x, self.y) = (sx, sy); r?; self.mv.edge_at = Some(Instant::now());
                }
            }
        }
        if self.mv.vz != 0.0 {   // moveobj.c MoveSingleVertically
            self.z += dt * self.mv.vz / 1000.0;
            if (self.mv.vz > 0.0 && self.z >= self.mv.dest_z) || (self.mv.vz < 0.0 && self.z <= self.mv.dest_z) { self.z = self.mv.dest_z; self.mv.vz = 0.0; }
            else if self.mv.vz < 0.0 { self.mv.vz -= 5.0 * 1024.0 * dt / 1000.0; }
        }
        if self.mv.server_at.map_or(true, |t| t.elapsed() >= Duration::from_millis(250)) {
            self.flush()?;
            if self.angle != self.last_turn_sent {
                let mut t = vec![P::BP_REQ_TURN as u8]; t.extend_from_slice(&(self.me & 0x0fff_ffff).to_le_bytes()); t.extend_from_slice(&(self.angle as u16).to_le_bytes()); self.conn.send(&t)?;
                self.last_turn_sent = self.angle; self.mv.server_at = Some(Instant::now());
            }
        }
        Ok(())
    }
    /// move.c: a splash while walking in water, spaced out more the deeper it is
    fn wade(&mut self, from: (f64, f64)) {
        let Some(room) = self.live.as_ref().map(|l| &l.room) else { return };
        let depth = room.sector_at(from.0, from.1).filter(|&s| s != 0).map_or(0, |s| room.sectors[s as usize - 1].flags & roo::sf::DEPTH_MASK);
        if depth == 0 { self.wading.last = None; return; }
        if self.wading.flags & (1 << (depth - 1)) != 0 { return; }
        if self.room.as_ref().and_then(|r| r.floor_base(from.0, from.1)).map_or(false, |f| self.z > f) { return; }
        if self.wading.last.map_or(false, |t| t.elapsed() <= Duration::from_millis(500 * depth as u64)) { return; }
        self.wading.last = Some(Instant::now());
        let file = self.name(self.wading.sound); if !file.is_empty() { crate::audio::play(&file, 0, None); }
    }
    /// move.c MoveUpdatePosition: send our position now if it changed enough (also before using a door)
    pub fn flush(&mut self) -> Result<(), String> {
        if !self.in_room { return Ok(()); }
        let (dx, dy) = (self.mv.server.0 - self.x, self.mv.server.1 - self.y);
        if dx * dx + dy * dy > 256.0 {
            self.send_move(if self.mv.fast { 55 } else { 25 })?; self.moves_sent += 1;
            self.mv.server = (self.x, self.y); self.mv.server_at = Some(Instant::now());
        }
        Ok(())
    }
    fn send_move(&mut self, speed: u8) -> Result<(), String> {
        let mut m = vec![P::BP_REQ_MOVE as u8]; m.extend_from_slice(&(wire::fine_to_kod(self.y) as u16).to_le_bytes()); m.extend_from_slice(&(wire::fine_to_kod(self.x) as u16).to_le_bytes()); m.push(speed); m.extend_from_slice(&self.room_id.to_le_bytes()); self.conn.send(&m)
    }
}
pub fn find_room(dir: &str, name: &str) -> Option<std::path::PathBuf> {   // the Kod names a few rooms with capitals, Linux is case sensitive
    let f = std::path::Path::new(dir).join(name); if f.exists() { return Some(f); }
    let f = std::path::Path::new(dir).join(name.to_lowercase()); if f.exists() { Some(f) } else { None }
}
/// "[14:05] ", local time
fn clock() -> String {
    #[repr(C)] struct Tm { sec: i32, min: i32, hour: i32, rest: [i32; 6], off: i64, zone: *const u8 }
    extern "C" { fn time(t: *mut i64) -> i64; fn localtime_r(t: *const i64, out: *mut Tm) -> *mut Tm; }
    let mut tm = Tm { sec: 0, min: 0, hour: 0, rest: [0; 6], off: 0, zone: std::ptr::null() };
    let t = unsafe { time(std::ptr::null_mut()) };
    unsafe { localtime_r(&t, &mut tm) };
    format!("[{:02}:{:02}] ", tm.hour, tm.min)
}
