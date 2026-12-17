// Changes the server makes to the room we are in: lifting floors and ceilings (doors, lifts), animated walls and floors, new textures. Port of packages/world/src/roomAnim.ts.
// `room` is what the renderer draws; every change also goes into the walking room, so what opens on screen opens for our feet.
use crate::{formats::roo::{self, wf}, room, wire::{self, Anim, RoomChange}};
use std::collections::HashMap;

struct Lift { floor: bool, from: f64, to: f64, progress: f64, per_ms: f64 }
pub struct Live { pub room: roo::Room, lifts: HashMap<usize, Lift>, sides: HashMap<usize, (Anim, u32)>, flats: HashMap<usize, Anim>,
    /// bumped whenever something the renderer draws changed
    pub version: u32 }
impl Live {
    pub fn new(room: roo::Room) -> Live { Live { room, lifts: HashMap::new(), sides: HashMap::new(), flats: HashMap::new(), version: 0 } }
    fn sectors(&self, id: u32) -> Vec<usize> { (0..self.room.sectors.len()).filter(|&i| self.room.sectors[i].server_id as u32 == id).collect() }
    fn sidedefs(&self, id: u32) -> Vec<usize> { (0..self.room.sidedefs.len()).filter(|&i| self.room.sidedefs[i].server_id as u32 == id).collect() }
    pub fn apply(&mut self, c: RoomChange, walk: &mut room::Room) {
        match c {
            RoomChange::SectorMove { animation, sector, height, speed } => {
                if animation != 4 && animation != 5 { return; }   // ANIMATE floor lift, ceiling lift
                let (floor, to) = (animation == 4, (height * 16) as f64);
                for i in self.sectors(sector) {
                    let s = &self.room.sectors[i]; let from = if floor { s.floor_height } else { s.ceiling_height };
                    self.lifts.remove(&i);
                    if speed == 0 { self.set_height(i, floor, to, walk); }
                    else if from != to { self.lifts.insert(i, Lift { floor, from, to, progress: 0.0, per_ms: (speed * 16) as f64 / 1000.0 / (to - from).abs() }); }
                }
            }
            RoomChange::WallAnimate { wall, anim, action } => for i in self.sidedefs(wall) {
                // a new animation replaces the one in progress
                self.room.sidedefs[i].group = Some(anim.group);
                if anim.is_none() { self.side_done(i, action, walk); } else { self.sides.insert(i, (anim.clone(), action)); }
            },
            RoomChange::SectorAnimate { sector, anim } => for i in self.sectors(sector) {
                self.room.sectors[i].group = Some(anim.group);
                if anim.is_none() { self.flats.remove(&i); } else { self.flats.insert(i, anim.clone()); }
            },
            RoomChange::SectorChange { sector, depth, scroll } => for i in self.sectors(sector) {
                let f = &mut self.room.sectors[i].flags;
                if depth != 4 { *f = (*f & !3) | depth as i32; }   // 4 = CHANGE_OVERRIDE: keep
                if scroll == 0 { *f &= !0x1fc; } else if scroll != 4 { *f = (*f & !0x1fc) | (scroll as i32) << 2 | (*f & 0x1f0); }
                walk.sectors[i].flags = *f;
            },
            RoomChange::ChangeTexture { id, texture, flags } => {
                let t = texture as u16;
                for i in self.sidedefs(id) {
                    let s = &mut self.room.sidedefs[i];
                    if flags & 1 != 0 { s.above_type = t; } if flags & 2 != 0 { s.normal_type = t; } if flags & 4 != 0 { s.below_type = t; }
                    let w = &mut walk.sidedefs[i]; (w.above, w.normal, w.below) = (s.above_type, s.normal_type, s.below_type);
                }
                for i in self.sectors(id) {
                    let s = &mut self.room.sectors[i];
                    if flags & 8 != 0 { s.floor_type = t; } if flags & 0x10 != 0 { s.ceiling_type = t; }
                    let w = &mut walk.sectors[i]; (w.floor_type, w.ceil_type) = (s.floor_type, s.ceiling_type);
                }
            }
            // the D3D client's flicker keeps the sector's own light
            RoomChange::SectorLight => return,
        }
        self.version += 1;
    }
    /// roomanim.c AnimateRoom: advance by dt ms
    pub fn tick(&mut self, dt: f64, walk: &mut room::Room) {
        let mut changed = false;
        let mut heights = vec![];
        self.lifts.retain(|&i, l| {
            l.progress += l.per_ms * dt; let done = l.progress >= 1.0;
            heights.push((i, l.floor, if done { l.to } else { (l.from + l.progress * (l.to - l.from) + 0.5).floor() }));
            !done
        });
        for (i, floor, z) in heights { self.set_height(i, floor, z, walk); changed = true; }
        let mut done = vec![];
        for (&i, (a, action)) in self.sides.iter_mut() {
            if !a.step(0, dt) { continue; }
            self.room.sidedefs[i].group = Some(a.group); changed = true;
            if a.is_none() { done.push((i, *action)); }
        }
        for (i, action) in done { self.sides.remove(&i); self.side_done(i, action, walk); }
        let sectors = &mut self.room.sectors;
        self.flats.retain(|&i, a| {
            if a.step(0, dt) { sectors[i].group = Some(a.group); changed = true; }
            !a.is_none()
        });
        if changed { self.version += 1; }
    }
    fn set_height(&mut self, i: usize, floor: bool, z: f64, walk: &mut room::Room) {
        let s = &mut self.room.sectors[i];
        if floor { s.floor_height = z; } else { s.ceiling_height = z; }
        let n = i as u16 + 1;
        for w in &mut self.room.walls { if w.pos_sector == n || w.neg_sector == n { roo::set_wall_heights(w, &self.room.sectors); } }
        walk.set_sector_height(i, floor, z);
    }
    /// what a wall becomes when its animation ends: 1 passable, 2 impassable, 3 invisible (include/proto.h RA_*)
    fn side_done(&mut self, i: usize, action: u32, walk: &mut room::Room) {
        let s = &mut self.room.sidedefs[i];
        match action {
            1 => s.flags |= wf::PASSABLE,
            2 => s.flags &= !wf::PASSABLE,
            3 => { s.flags |= wf::PASSABLE; s.normal_type = 0; }
            _ => return,
        }
        (walk.sidedefs[i].flags, walk.sidedefs[i].normal) = (s.flags, s.normal_type);
    }
}

/// `--live FILE.roo...`: a fixed series of changes on each room, and a hash of the triangles after it (compared with the web client's LiveRoom).
pub fn check(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    let go = || -> Result<u32, String> {
        let d = std::fs::read(path).map_err(|e| e.to_string())?;
        let (mut live, mut walk) = (Live::new(roo::parse(&d)?), room::parse(&d)?);
        let mut h = crate::formats::Fnv::new();
        let mut ids: Vec<u32> = live.room.sectors.iter().map(|s| s.server_id as u32).filter(|&i| i != 0).collect();
        ids.sort(); ids.dedup();
        for &id in &ids {
            for (animation, height) in [(4, 40 + id % 50), (5, 300 + id % 70)] { live.apply(RoomChange::SectorMove { animation, sector: id, height, speed: 32 }, &mut walk); }
            live.apply(RoomChange::SectorChange { sector: id, depth: id % 5, scroll: (id + 1) % 5 }, &mut walk);
            live.apply(RoomChange::SectorAnimate { sector: id, anim: Anim::once(0, 3, 1, 100.0) }, &mut walk);
            live.apply(RoomChange::ChangeTexture { id, texture: 7, flags: 0x18 }, &mut walk);
        }
        let mut walls: Vec<u32> = live.room.sidedefs.iter().map(|s| s.server_id as u32).filter(|&i| i != 0).collect();
        walls.sort(); walls.dedup();
        for &id in &walls { live.apply(RoomChange::WallAnimate { wall: id, anim: Anim::once(0, 2, 1, 130.0), action: id % 4 }, &mut walk); }
        for _ in 0..6 {
            live.tick(170.0, &mut walk);
            h.num(crate::render::geometry::digest(&live.room) as f64);
            for s in &live.room.sectors { h.num(s.flags as f64); h.num(s.group.unwrap_or(-9) as f64); }
            for s in &live.room.sidedefs { h.num(s.flags as f64); h.num(s.group.unwrap_or(-9) as f64); }
        }
        Ok(h.0)
    };
    match go() { Ok(h) => format!("{name} {h:08x}"), Err(e) => format!("{name} ERROR {e}") }
}
