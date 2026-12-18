// Saving and loading the whole world (the role of blakserv's savegame.c/loadall.c, in our own plain format; port of prime_next/src/save.ts):
// objects, lists, strings, tables, timers, class variables, dynamic resources, the rooms' blockers and the network layer's accounts.
// Layout: magic line, then little-endian i32/i64 numbers and length-prefixed latin-1 byte strings. Written to a temp name and renamed, so a crash never leaves half a save.
use crate::vm::*;
use std::collections::HashMap;

const MAGIC: &[u8] = b"M59PRIME-RUST-SAVE-1\n";

pub struct Wr(Vec<u8>);
impl Wr {
    fn i32(&mut self, v: i32) { self.0.extend_from_slice(&v.to_le_bytes()); }
    fn i64(&mut self, v: i64) { self.0.extend_from_slice(&v.to_le_bytes()); }
    fn f64(&mut self, v: f64) { self.0.extend_from_slice(&v.to_le_bytes()); }
    fn n(&mut self, v: usize) { self.i32(v as i32); }
    pub fn str(&mut self, t: &str) { let b: Vec<u8> = t.chars().map(|c| c as u32 as u8).collect(); self.n(b.len()); self.0.extend_from_slice(&b); }
}
pub struct Rd<'a> { b: &'a [u8], p: usize }
impl<'a> Rd<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> { if self.p + n > self.b.len() { return Err("save file is cut short".into()); } let s = &self.b[self.p..self.p + n]; self.p += n; Ok(s) }
    fn i32(&mut self) -> Result<i32, String> { Ok(i32::from_le_bytes(self.take(4)?.try_into().unwrap())) }
    fn i64(&mut self) -> Result<i64, String> { Ok(i64::from_le_bytes(self.take(8)?.try_into().unwrap())) }
    fn f64(&mut self) -> Result<f64, String> { Ok(f64::from_le_bytes(self.take(8)?.try_into().unwrap())) }
    fn n(&mut self) -> Result<usize, String> { let v = self.i32()?; if v < 0 { return Err("save file: negative count".into()); } Ok(v as usize) }
    pub fn str(&mut self) -> Result<String, String> { let n = self.n()?; Ok(self.take(n)?.iter().map(|&c| c as char).collect()) }
    pub fn i32_(&mut self) -> Result<i32, String> { self.i32() }
}
pub fn w_i32(w: &mut Wr, v: i32) { w.i32(v); }

/// the network layer's part: written after the world by `save_world`, read back by `load_world`
pub trait Extra { fn write(&self, w: &mut Wr); fn read(&mut self, r: &mut Rd) -> Result<(), String>; }

pub fn save_world(file: &str, vm: &Vm, extra: &dyn Extra) -> Result<(), String> {
    let mut w = Wr(MAGIC.to_vec());
    w.i64(vm.now_ms); w.i32(vm.next_timer); for v in vm.built_in { w.i32(v); }
    w.n(vm.objects.len());
    for o in &vm.objects { w.i32(o.class); w.i32(o.deleted as i32); w.n(o.p.len()); for &v in &o.p { w.i32(v); } }
    w.n(vm.lists.len()); for &(a, b) in &vm.lists { w.i32(a); w.i32(b); }
    w.n(vm.strings.len()); for s in &vm.strings { w.str(s); }
    w.n(vm.tables.len()); for t in &vm.tables { let mut e: Vec<_> = t.iter().collect(); e.sort(); w.n(e.len()); for (k, (a, b)) in e { w.i64(*k); w.i32(*a); w.i32(*b); } }
    let mut cv: Vec<_> = vm.game.classes.values().filter(|k| !k.vars.is_empty()).collect(); cv.sort_by_key(|k| k.id);
    w.n(cv.len()); for k in cv { w.i32(k.id); w.n(k.vars.len()); for &v in &k.vars { w.i32(v); } }
    let mut t: Vec<_> = vm.timers.iter().collect(); t.sort_by_key(|(id, _)| **id);
    w.n(t.len()); for (id, x) in t { w.i32(*id); w.i32(x.obj); w.i32(x.msg); w.i64((x.at - vm.now_ms).max(0)); }   // relative: the clock restarts where it stopped
    let mut d: Vec<_> = vm.resources.iter().filter(|(id, _)| **id >= vm.first_dynamic_resource).collect(); d.sort();
    w.n(d.len()); for (id, s) in d { w.i32(*id); w.str(s); }
    w.n(vm.rooms.len()); for r in &vm.rooms { w.str(&r.file); w.n(r.blockers.len()); for &(id, x, y) in &r.blockers { w.i32(id); w.f64(x); w.f64(y); } }
    extra.write(&mut w);
    let tmp = format!("{file}.tmp");
    if let Some(dir) = std::path::Path::new(file).parent() { let _ = std::fs::create_dir_all(dir); }
    std::fs::write(&tmp, &w.0).map_err(|e| format!("{tmp}: {e}"))?; std::fs::rename(&tmp, file).map_err(|e| format!("{file}: {e}"))
}

/// Restores a save into a fresh VM (resources loaded, no objects yet). Errors when the save does not fit the compiled game.
pub fn load_world(file: &str, vm: &mut Vm, extra: &mut dyn Extra) -> Result<(), String> {
    let b = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?;
    if !b.starts_with(MAGIC) { return Err(format!("{file}: not a save of this engine")); }
    let mut r = Rd { b: &b, p: MAGIC.len() };
    vm.now_ms = r.i64()?; vm.next_timer = r.i32()?; for i in 0..4 { vm.built_in[i] = r.i32()?; }
    vm.objects.clear(); let mut grown_seen: std::collections::HashSet<i32> = Default::default();
    for i in 0..r.n()? {
        let (class, deleted, len) = (r.i32()?, r.i32()? == 1, r.n()?);
        let Some(k) = vm.game.classes.get(&class) else { return Err(format!("save: object {i} has class {class}, which the compiled game no longer has")) };
        // DEV CONVENIENCE: a Kod change that only ADDED properties at the end of a class (a leaf class's own new ones) loads: the missing ones get the class defaults. Said once per class.
        let grown = len > 0 && len < 1 + k.num_props && 1 + k.num_props - len <= 16 && !deleted;
        if grown {
            let mut chain = vec![]; let mut x = class; loop { chain.push(x); let sup = vm.game.classes[&x].super_id; if sup <= 0 || !vm.game.classes.contains_key(&sup) { break; } x = sup; }
            let mut defaults = vec![0i32; 1 + k.num_props]; for &c in chain.iter().rev() { for &(i, v) in &vm.game.classes[&c].prop_defaults { if (i as usize) < defaults.len() { defaults[i as usize] = v; } } }
            let mut p = Vec::with_capacity(1 + k.num_props); for _ in 0..len { p.push(r.i32()?); } p.extend_from_slice(&defaults[len..]);
            if grown_seen.insert(class) { println!("save: class {} grew from {} to {} properties: the new ones start at their defaults", k.name, len, 1 + k.num_props); }
            vm.objects.push(Obj { id: i as i32, class, p, deleted }); continue;
        }
        if len != 1 + k.num_props && !(deleted && len == 0) {   // a collected object (gc_objects) keeps its id but no properties
             return Err(format!("save: object {i} ({}) has {len} properties, the compiled game has {}: the Kod changed since the save", k.name, 1 + k.num_props)); }
        let mut p = Vec::with_capacity(len); for _ in 0..len { p.push(r.i32()?); }
        vm.objects.push(Obj { id: i as i32, class, p, deleted });
    }
    let nodes: Vec<(i32, i32)> = (0..r.n()?).map(|_| Ok((r.i32()?, r.i32()?))).collect::<Result<_, String>>()?; vm.set_lists(&nodes);
    vm.strings = (0..r.n()?).map(|_| r.str()).collect::<Result<_, String>>()?;
    vm.tables.clear(); for _ in 0..r.n()? { let mut t = HashMap::new(); for _ in 0..r.n()? { let k = r.i64()?; t.insert(k, (r.i32()?, r.i32()?)); } vm.tables.push(t); }
    for _ in 0..r.n()? { let (id, n) = (r.i32()?, r.n()?); let v: Vec<i32> = (0..n).map(|_| r.i32()).collect::<Result<_, _>>()?; if let Some(k) = vm.game.classes.get_mut(&id) { if k.vars.len() == n { k.vars = v; } } }
    vm.timers.clear(); for _ in 0..r.n()? { let (id, obj, msg, inn) = (r.i32()?, r.i32()?, r.i32()?, r.i64()?); vm.timers.insert(id, Timer { obj, msg, at: vm.now_ms + inn }); }
    for _ in 0..r.n()? { let (id, s) = (r.i32()?, r.str()?); vm.resources.insert(id, s); }
    vm.rekey_tables();
    vm.rooms.clear(); for _ in 0..r.n()? {
        let name = r.str()?; let id = vm.load_room_data(&name)?; vm.rooms[id].blockers = (0..r.n()?).map(|_| Ok((r.i32()?, r.f64()?, r.f64()?))).collect::<Result<_, String>>()?;
    }
    extra.read(&mut r)
}
