// Server packet readers (a port of packages/protocol/src/messages.ts: readPlayer, readRoomContents, readMove...). Only what a walking client needs;
// unknown packets are skipped by their id. Objects are read in full because ROOM_CONTENTS has no length per object.
pub struct R<'a> { pub b: &'a [u8], pub p: usize }
impl<'a> R<'a> {
    pub fn new(b: &'a [u8]) -> Self { R { b, p: 1 } }   // byte 0 = packet id
    pub fn u8(&mut self) -> Result<u32, String> { let v = *self.b.get(self.p).ok_or("short packet")? as u32; self.p += 1; Ok(v) }
    pub fn u16(&mut self) -> Result<u32, String> { let v = self.b.get(self.p..self.p + 2).ok_or("short packet")?; self.p += 2; Ok(u16::from_le_bytes([v[0], v[1]]) as u32) }
    pub fn remaining(&self) -> usize { self.b.len().saturating_sub(self.p) }
    pub fn i32(&mut self) -> Result<i32, String> { Ok(self.u32()? as i32) }
    pub fn string(&mut self) -> Result<String, String> { let n = self.u16()? as usize; let v = self.b.get(self.p..self.p + n).ok_or("short packet")?; self.p += n; Ok(v.iter().map(|&c| c as char).collect()) }
    pub fn u32(&mut self) -> Result<u32, String> { let v = self.b.get(self.p..self.p + 4).ok_or("short packet")?; self.p += 4; Ok(u32::from_le_bytes([v[0], v[1], v[2], v[3]])) }
}
const ANIM_NONE: u32 = 1; const ANIM_CYCLE: u32 = 2; const ANIM_ONCE: u32 = 3; const ANIM_TRANSLATION: u32 = 9; const ANIM_EFFECT: u32 = 10; const ANIM_DYE: u32 = 11;

/// not on the wire: a player's walking arm
const ANIM_SWING: u32 = 0x100;
/// a bitmap-group animation (animate.c AnimateSingle); groups are 0-based here, 1-based on the wire
/// the arm groups of a walk step: the files only have the two ends of the swing, the hanging arm (0) goes between them
const SWING: [i32; 4] = [1, 0, 2, 0];
#[derive(Clone, Default)] pub struct Anim { kind: u32, pub group: i32, low: i32, high: i32, last: i32, period: f64, tick: f64 }
impl Anim {
    pub fn once(low: i32, high: i32, last: i32, period: f64) -> Anim { Anim { kind: ANIM_ONCE, group: low, low, high, last, period, tick: period } }
    pub fn cycle(low: i32, high: i32, period: f64) -> Anim { Anim { kind: ANIM_CYCLE, group: low, low, high, last: 0, period, tick: period } }
    pub fn is_none(&self) -> bool { self.kind != ANIM_CYCLE && self.kind != ANIM_ONCE && self.kind != ANIM_SWING }
    /// advance by dt ms; true if it took a step
    pub fn step(&mut self, groups: i32, dt: f64) -> bool {
        if self.is_none() { return false; }
        self.tick -= dt; if self.tick > 0.0 { return false; }
        if self.kind == ANIM_SWING { self.last = (self.last + 1) % 4; self.group = SWING[self.last as usize]; }
        else if self.kind == ANIM_CYCLE {
            self.group = if self.low == self.high { if groups == 0 { self.group + 1 } else { (self.group + 1) % groups } } else { self.low + (self.group - self.low + 1) % (self.high - self.low + 1) };
        } else if self.group == self.high { self.kind = ANIM_NONE; self.group = self.last; } else { self.group += 1; }
        self.tick = self.period; true
    }
}
#[derive(Clone)] pub struct Overlay { pub icon: u32, pub hotspot: u32, pub translation: u32, pub anim: Anim }
#[derive(Clone, Default)] pub struct Look { pub translation: u32, pub anim: Anim, pub overlays: Vec<Overlay> }
#[derive(Clone, Default)] pub struct Light { pub flags: u32, pub intensity: u32, pub color: u32 }
#[derive(Clone)] pub struct Object { pub id: u32,
    /// Some for things that come in amounts (shillings, arrows): their id carries a tag on the wire
    pub amount: Option<u32>, pub icon: u32, pub name: u32, pub flags: u32, pub drawing: u32, pub minimap: u32, pub name_color: u32, pub move_on: u32, pub light: Light, pub look: Look }

fn translation(r: &mut R) -> Result<u32, String> {   // optional prefix: a palette translation, a dye, or an effect
    Ok(match r.b.get(r.p).copied().map(|x| x as u32) {
        Some(ANIM_TRANSLATION) => { r.p += 1; r.u8()? }
        Some(ANIM_DYE) => { r.p += 1; 0x10000 | r.u16()? }
        Some(ANIM_EFFECT) => { r.p += 2; 0 }
        _ => 0,
    })
}
fn animation(r: &mut R) -> Result<Anim, String> {
    let kind = r.u8()?; let g = |v: u32| v as i32 - 1;
    Ok(match kind {
        ANIM_NONE => Anim { kind, group: g(r.u16()?), ..Default::default() },
        ANIM_CYCLE | ANIM_ONCE => { let period = r.u32()? as f64; let (low, high) = (g(r.u16()?), g(r.u16()?)); let last = if kind == ANIM_ONCE { g(r.u16()?) } else { 0 };
            Anim { kind, group: low, low, high, last, period, tick: period } }
        _ => Anim::default(),
    })
}
/// a projectile's look: translation and animation, no overlays
pub fn shot_look(r: &mut R) -> Result<Look, String> { let t = translation(r)?; Ok(Look { translation: t, anim: animation(r)?, overlays: vec![] }) }
fn look(r: &mut R) -> Result<Look, String> {
    let t = translation(r)?; let anim = animation(r)?; let mut overlays = vec![];
    for _ in 0..r.u8()? { let icon = r.u32()?; let hotspot = r.u8()?; let translation = translation(r)?; let mut a = animation(r)?;
        if matches!(hotspot, 21 | 31) && (a.kind, a.low, a.high, a.period) == (ANIM_CYCLE, 1, 2, 200.0) { (a.kind, a.period, a.tick) = (ANIM_SWING, 100.0, 100.0); }
        overlays.push(Overlay { icon, hotspot, translation, anim: a }); }
    Ok(Look { translation: t, anim, overlays })
}
/// server.c ExtractObject
pub fn object(r: &mut R) -> Result<Object, String> { object_with(r, true) }
/// BP_PLAYER_OVERLAY: the screen hotspot (0 = hide), then what is in that hand as an object without lighting; its id is the hand, 1 or 2
pub fn player_overlay(r: &mut R) -> Result<(i32, Object), String> { Ok((r.u8()? as i8 as i32, object_with(r, false)?)) }
fn object_with(r: &mut R, with_light: bool) -> Result<Object, String> {
    let id = r.u32()?; let amount = if (id >> 28) & 0xf == 1 { Some(r.u32()?) } else { None };
    let (icon, name, flags, drawing) = (r.u32()?, r.u32()?, r.u32()?, r.u8()?);
    let minimap = r.u32()?; let name_color = r.u32()?; r.u8()?; let move_on = r.u8()?;
    let mut light = Light::default();
    if with_light { light.flags = r.u16()?; } if light.flags != 0 { light.intensity = r.u8()?; light.color = r.u16()?; }
    Ok(Object { id: id & 0x0fff_ffff, amount, icon, name, flags, drawing, minimap, name_color, move_on, light, look: look(r)? })
}
/// the sun or the moon (boverlay.h BackgroundOverlay): client angle, pixels above the horizon
pub struct BgOverlay { pub id: u32, pub icon: u32, pub anim: Anim, pub angle: u32, pub height: u32 }
pub fn bg_overlay(r: &mut R) -> Result<BgOverlay, String> {
    let (id, icon) = (r.u32()?, r.u32()?); r.u32()?; translation(r)?;
    Ok(BgOverlay { id, icon, anim: animation(r)?, angle: r.u16()?, height: r.u16()? })
}
pub fn object_list(r: &mut R) -> Result<Vec<Object>, String> { (0..r.u16()?).map(|_| object(r)).collect() }
/// BP_BUY_LIST / BP_WITHDRAWAL_LIST: a shop's wares or our vault, each thing with its price
pub struct TradeList { pub buying: bool, pub seller: Object, pub items: Vec<(Object, u32)> }
pub fn trade_list(r: &mut R, buying: bool) -> Result<TradeList, String> {
    let seller = object(r)?; let n = r.u16()?;
    Ok(TradeList { buying, seller, items: (0..n).map(|_| Ok((object(r)?, r.u32()?))).collect::<Result<_, String>>()? })
}
/// merintr.c ExtractStatistic: a number with limits (a bar), a resource string, or a list entry (spell, skill: object id, percent, icon)
pub enum StatValue { Bar { value: i32, min: i32, max: i32, current_max: i32 }, Text(u32), List { id: u32, value: i32, icon: u32 } }
pub struct Stat { pub num: u32, pub name: u32, pub value: StatValue }
pub fn stat(r: &mut R) -> Result<Stat, String> {
    let (num, name) = (r.u8()?, r.u32()?);
    let value = match r.u8()? {
        1 => match r.u8()? { 1 => StatValue::Bar { value: r.i32()?, min: r.i32()?, max: r.i32()?, current_max: r.i32()? }, _ => StatValue::Text(r.u32()?) },
        2 => StatValue::List { id: r.u32()? & 0x0fff_ffff, value: r.i32()?, icon: r.u32()? },
        t => return Err(format!("unknown stat type {t}")),
    };
    Ok(Stat { num, name, value })
}
pub struct Spell { pub object: Object, pub targets: u32 }
pub fn spell(r: &mut R) -> Result<Spell, String> { let s = Spell { object: object(r)?, targets: r.u8()? }; r.u8()?; Ok(s) }
/// What an examined thing says about itself (BP_LOOK, or UC_LOOK_PLAYER for a player)
pub struct Examined { pub object: Object, pub text: String, /** DF_EDITABLE: we may change this description (our own character) */ pub editable: bool, /** the player's own description (what an editable window lets us change) */ pub desc: String }
pub fn examined(r: &mut R, player: bool, rsc: &std::collections::HashMap<i32, String>) -> Result<Examined, String> {
    let object = object(r)?; let flags = r.u8()?;
    let mut text = message(r, rsc).unwrap_or_default(); let desc: String = markup(&text, 0).into_iter().map(|s| s.0).collect();
    if player { let fixed = message(r, rsc).unwrap_or_default(); text = [fixed, text].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n\n"); }
    else if flags & 3 != 0 && r.remaining() >= 4 { if let Some(i) = message(r, rsc).filter(|s| !s.is_empty()) { text += "\n\n"; text += &i; } }
    Ok(Examined { editable: flags & 1 != 0, desc, object, text: markup(&text, 0).into_iter().map(|s| s.0).collect() })
}
pub struct RoomObject { pub info: Object, pub moving: Look, pub kod_row: i32, pub kod_col: i32, pub angle: i32 }
/// server.c ExtractNewRoomObject
pub fn room_object(r: &mut R) -> Result<RoomObject, String> {
    let info = object(r)?; let (kod_row, kod_col, angle) = (r.u16()? as i32, r.u16()? as i32, r.u16()? as i32 & 4095);
    Ok(RoomObject { info, moving: look(r)?, kod_row, kod_col, angle })
}
/// BP_CHANGE: the object and its look while moving
pub fn change(r: &mut R) -> Result<(Object, Look), String> { Ok((object(r)?, look(r)?)) }
pub struct Player { pub background: u32, pub id: u32, pub room_id: u32, pub room_name: u32, pub room_res: u32, pub ambient: u32, pub player_light: u32, pub wading_sound: u32, pub room_flags: u32 }
pub fn player(r: &mut R) -> Result<Player, String> {
    let id = r.u32()?; r.u32()?; r.u32()?; let room_id = r.u32()?; let room_res = r.u32()?; let room_name = r.u32()?; r.u32()?; let (ambient, player_light) = (r.u8()?, r.u8()?); Ok(Player { background: r.u32()?, wading_sound: r.u32()?, room_flags: r.u32()?, id, room_id, room_res, room_name, ambient, player_light })
}
pub fn room_contents(r: &mut R) -> Result<(u32, Vec<RoomObject>), String> { let room = r.u32()?; let n = r.u16()?; let mut v = vec![]; for _ in 0..n { v.push(room_object(r)?); } Ok((room, v)) }
pub fn mv(r: &mut R) -> Result<(u32, i32, i32, u32), String> { let id = r.u32()? & 0x0fff_ffff; let row = r.u16()? as i32; let col = r.u16()? as i32; Ok((id, row, col, r.u8()?)) }
/// fine coordinates of the client (16 per Kod unit, 1-based Kod: first square starts at 64)
pub fn kod_to_fine(k: i32) -> f64 { ((k - 64) * 16) as f64 }
pub fn fine_to_kod(f: f64) -> i32 { ((f as i32) >> 4) + 64 }

/// world/src/text.ts formatServerMessage (simplified: one pass, %s names are not expanded further): a resource with %d %s %q %r filled from the packet
pub fn format_message(fmt: u32, r: &mut R, rsc: &std::collections::HashMap<i32, String>, depth: u32) -> Option<String> {
    let f = rsc.get(&(fmt as i32))?; if !f.contains('%') || depth > 8 { return Some(f.clone()); }
    if let Some(fixed) = reorder_params(f, r) { let mut r2 = R { b: &fixed, p: 0 }; let out = format_plain(f, &mut r2, rsc, depth); r.p = r.b.len().min(r.p + fixed.len()); return out; }
    format_plain(f, r, rsc, depth)
}
/// world/src/text.ts reorderParams: a format like "%s$2 %d$1" sends its parameters in field-number order; put them back in format order. None = nothing to do.
fn reorder_params(fmt: &str, r: &R) -> Option<Vec<u8>> {
    let c: Vec<char> = fmt.chars().collect(); let mut fields: Vec<(usize, char)> = vec![]; let (mut i, mut n) = (0, 0usize); let mut numbered = false;
    while i < c.len() {
        if c[i] == '%' && i + 1 < c.len() && "dsiqr".contains(c[i + 1]) {
            let ty = c[i + 1]; if ty == 'r' { return None; } i += 2; let mut num = n;
            if i < c.len() && c[i] == '$' { let mut j = i + 1; let mut d = String::new(); while j < c.len() && c[j].is_ascii_digit() { d.push(c[j]); j += 1; } if !d.is_empty() { numbered = true; let v: usize = d.parse().unwrap_or(0); let m = v.saturating_sub(1); if m != 0 { num = m; } i = j; } }
            fields.push((num, ty)); n += 1;
        } else { i += 1; }
    }
    if !numbered { return None; }
    let mut sorted = fields.clone(); sorted.sort_by_key(|f| f.0);
    let mut rr = R { b: r.b, p: r.p }; let mut chunks: std::collections::HashMap<usize, Vec<u8>> = Default::default();
    for (num, ty) in sorted { let p0 = rr.p; if ty == 'q' { rr.string().ok()?; } else { rr.u32().ok()?; } chunks.insert(num, r.b[p0..rr.p].to_vec()); }
    let mut out = vec![]; for (num, _) in &fields { out.extend_from_slice(chunks.get(num)?); }
    out.extend_from_slice(&r.b[rr.p..]); Some(out)
}
fn format_plain(f: &str, r: &mut R, rsc: &std::collections::HashMap<i32, String>, depth: u32) -> Option<String> {
    // text.ts: passes over (raw, text) segments; %s lookups become raw segments of the next pass, so their own % fields take parameters after the outer ones
    let mut segs: Vec<(bool, String)> = vec![(true, f.to_string())];
    for _ in 0..16 {
        if !segs.iter().any(|s| s.0) { break; }
        let mut next: Vec<(bool, String)> = vec![];
        for (raw, s) in segs {
            if !raw { next.push((false, s)); continue; }
            let c: Vec<char> = s.chars().collect(); let mut lit = String::new(); let mut i = 0;
            while i < c.len() {
                let Some(p) = c[i..].iter().position(|&x| x == '%').map(|q| q + i) else { lit.extend(&c[i..]); break };
                if p == c.len() - 1 { lit.extend(&c[i..]); break; }
                lit.extend(&c[i..p]); let k = c[p + 1]; i = p + 2; let mut hide = false;
                if i < c.len() && c[i] == '$' { hide = c.get(i + 1) == Some(&'0'); i += 2; if i < c.len() && c[i].is_ascii_digit() { i += 1; } }
                match k {
                    '%' => lit.push('%'),
                    'd' | 'i' => { let v = if r.remaining() >= 4 { r.i32().unwrap_or(0) } else { 0 }; if !hide { lit += &v.to_string(); } }
                    's' => { let id = if r.remaining() >= 4 { r.u32().unwrap_or(0) } else { 0 }; if !hide { next.push((false, std::mem::take(&mut lit))); next.push((true, rsc.get(&(id as i32)).cloned().unwrap_or_default())); } }
                    'q' => { let v = if r.remaining() >= 2 { r.string().unwrap_or_default() } else { String::new() }; if !hide { lit += &v; } }
                    'r' => { let id = if r.remaining() >= 4 { r.u32().unwrap_or(0) } else { 0 }; let v = format_message(id, r, rsc, depth + 1).unwrap_or_default(); if !hide { lit += &v; } }
                    other => { lit.push('%'); lit.push(other); }
                }
            }
            next.push((false, lit));
        }
        segs = next;
    }
    Some(segs.into_iter().map(|s| s.1).collect())
}
/// text.ts parseMarkup: ~ and ` codes (srvrstr.c code_table) split a message into coloured spans
pub fn markup(m: &str, start: u32) -> Vec<(String, u32)> {
    let colors = [('r', 0x800000), ('f', 0xc80000), ('g', 0x006400), ('l', 0x00ff00), ('b', 0x4040ff), ('k', 0x000000), ('w', 0xffffff), ('y', 0xe6e619), ('p', 0xff69d2), ('o', 0xff9600), ('a', 0x7fffd4), ('c', 0x2eeafa), ('q', 0x8f26aa), ('t', 0x0b3b70), ('s', 0x3c3c3c), ('v', 0x800080), ('m', 0xcd00cd)];
    let c: Vec<char> = m.chars().collect(); let (mut out, mut text, mut color, mut i) = (vec![], String::new(), start, 0);
    while i < c.len() {
        if (c[i] == '~' || c[i] == '`') && i + 1 < c.len() {
            let code = c[i + 1];
            if let Some(col) = colors.iter().find(|x| x.0 == code) { if !text.is_empty() { out.push((std::mem::take(&mut text), color)); } color = col.1; i += 2; continue; }
            if "BIUn".contains(code) { if !text.is_empty() { out.push((std::mem::take(&mut text), color)); } if code == 'n' { color = start; } i += 2; continue; }
        }
        text.push(c[i]); i += 1;
    }
    if !text.is_empty() { out.push((text, color)); } out
}
/// BP_MESSAGE / BP_SYS_MESSAGE: format resource, then its parameters
pub fn message(r: &mut R, rsc: &std::collections::HashMap<i32, String>) -> Option<String> { let f = r.u32().ok()?; format_message(f, r, rsc, 0) }
/// BP_SAID: sender id, sender name resource, say type, then a message
/// who said it, how (messages.ts SAY), and the line
pub fn said(r: &mut R, rsc: &std::collections::HashMap<i32, String>) -> Option<(u32, u32, String)> {
    let sender = r.u32().ok()? & 0x0fff_ffff; let _name = r.u32().ok()?; let ty = r.u8().ok()?; let f = r.u32().ok()?;
    Some((sender, ty, format_message(f, r, rsc, 0)?))
}
pub struct PlayWave { pub resource: u32, pub object: u32, pub flags: u32, pub row: i32, pub col: i32 }
pub fn play_wave(r: &mut R) -> Result<PlayWave, String> {
    let w = PlayWave { resource: r.u32()?, object: r.u32()? & 0x0fff_ffff, flags: r.u8()?, row: r.i32()?, col: r.i32()? };
    r.i32()?; r.i32()?; Ok(w)   // radius, max volume: unused, as in the web client
}
/// A change to the room we are in (messages.ts readRoomChange). Walls and sectors are named by their server id.
pub enum RoomChange {
    SectorMove { animation: u32, sector: u32, height: u32, speed: u32 },
    WallAnimate { wall: u32, anim: Anim, action: u32 },
    SectorAnimate { sector: u32, anim: Anim },
    SectorChange { sector: u32, depth: u32, scroll: u32 },
    ChangeTexture { id: u32, texture: u32, flags: u32 },
    SectorLight,
}
pub fn room_change(kind: i32, r: &mut R) -> Result<RoomChange, String> {
    use crate::proto_gen as P;
    Ok(match kind {
        P::BP_SECTOR_MOVE => RoomChange::SectorMove { animation: r.u8()?, sector: r.u16()?, height: r.u16()?, speed: r.u8()? },
        P::BP_WALL_ANIMATE => { let c = RoomChange::WallAnimate { wall: r.u16()?, anim: animation(r)?, action: r.u8()? }; c }
        P::BP_SECTOR_ANIMATE => { let c = RoomChange::SectorAnimate { sector: r.u16()?, anim: animation(r)? }; r.u8()?; c }
        P::BP_SECTOR_CHANGE => RoomChange::SectorChange { sector: r.u16()?, depth: r.u8()?, scroll: r.u8()? },
        P::BP_CHANGE_TEXTURE => RoomChange::ChangeTexture { id: r.u16()?, texture: r.u16()?, flags: r.u8()? },
        _ => { r.u16()?; r.u8()?; RoomChange::SectorLight }
    })
}
/// UC_COSMETICS / UC_ITEM_SERVICE: what a tailor, barber, smith or elder can do for us. The commands name items by their place in the list, from 1.
#[derive(Clone)] pub struct Service { pub npc: u32, pub work: Work }
#[derive(Clone)] pub enum Work {
    /// dyes: the dye's number and the resource id of its name
    Tailor { dye_price: u32, undye_price: u32, dyes: Vec<(u32, u32)>, items: Vec<Dyeable> },
    /// look: gender, hair, beard, hair colour, head, eyes, nose, mouth, skin (places in BP_CHARINFO's lists)
    Barber { price: u32, look: [u32; 9] },
    Items { reveal: bool, items: Vec<Serviced> },
}
#[derive(Clone)] pub struct Dyeable { pub id: u32, pub ramp: u32, pub field: u32 }
#[derive(Clone)] pub struct Serviced { pub id: u32, pub price: u32, pub hits: u32, pub max_hits: u32 }
pub fn cosmetics(r: &mut R) -> Result<Option<Service>, String> {
    let kind = r.u8()?; let npc = r.u32()? & 0x0fff_ffff;
    let work = match kind {
        1 => {
            let (dye_price, undye_price) = (r.u32()?, r.u32()?);
            let dyes = (0..r.u8()?).map(|_| Ok((r.u8()?, r.u32()?))).collect::<Result<_, String>>()?;
            let items = (0..r.u8()?).map(|_| { let d = Dyeable { id: r.u32()? & 0x0fff_ffff, ramp: r.u8()?, field: r.u8()? }; r.u8()?; Ok(d) }).collect::<Result<_, String>>()?;
            Work::Tailor { dye_price, undye_price, dyes, items }
        }
        2 => { let price = r.u32()?; let mut look = [0; 9]; for v in look.iter_mut() { *v = r.u8()?; } Work::Barber { price, look } }
        _ => return Ok(None),
    };
    Ok(Some(Service { npc, work }))
}
pub fn item_service(r: &mut R) -> Result<Option<Service>, String> {
    let kind = r.u8()?; if kind != 1 && kind != 2 { return Ok(None); }
    let npc = r.u32()? & 0x0fff_ffff;
    let items = (0..r.u8()?).map(|_| Ok(Serviced { id: r.u32()? & 0x0fff_ffff, price: r.u32()?, hits: r.u32()?, max_hits: r.u32()? })).collect::<Result<_, String>>()?;
    Ok(Some(Service { npc, work: Work::Items { reveal: kind == 1, items } }))
}
/// BP_CHARINFO, the parts of it a barber needs: hair colours, skins and each gender's face pictures
pub struct FaceParts { pub hair: Vec<u32>, pub head: u32, pub eyes: Vec<u32>, pub noses: Vec<u32>, pub mouths: Vec<u32>, pub beards: Vec<u32> }
pub struct CharInfo { pub hair_colours: Vec<u32>, pub skins: Vec<u32>, pub parts: [FaceParts; 2] }
pub fn char_info(r: &mut R) -> Result<CharInfo, String> {
    fn bytes(r: &mut R) -> Result<Vec<u32>, String> { (0..r.u8()?).map(|_| r.u8()).collect() }
    fn ids(r: &mut R) -> Result<Vec<u32>, String> { (0..r.i32()?).map(|_| r.u32()).collect() }
    fn face(r: &mut R) -> Result<FaceParts, String> { Ok(FaceParts { hair: ids(r)?, head: r.u32()?, eyes: ids(r)?, noses: ids(r)?, mouths: ids(r)?, beards: vec![] }) }
    let (hair_colours, skins) = (bytes(r)?, bytes(r)?);
    let mut parts = [face(r)?, face(r)?];
    for _ in 0..2 { for _ in 0..r.i32()? { r.i32()?; r.u32()?; r.u32()?; r.i32()?; r.u8()?; } }   // the creator's spells and skills
    if r.remaining() >= 8 { parts[0].beards = ids(r)?; parts[1].beards = ids(r)?; }
    Ok(CharInfo { hair_colours, skins, parts })
}
