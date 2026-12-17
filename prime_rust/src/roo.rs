// The header-level facts of a room file (.roo, version >= 14) the game needs at boot: rows, cols, the checksum the Kod gets as `security`, and the size of the room's things box.
// A port of the first part of the client's parseRoo (packages/formats/src/roo.ts); the BSP model for walking comes later.
use std::collections::HashMap;
use std::path::Path;

pub struct RoomFacts { pub rows: i32, pub cols: i32, pub security: i32, pub rows_high: i32, pub cols_high: i32 }
struct R<'a> { b: &'a [u8], p: usize }
impl<'a> R<'a> {
    fn u8(&mut self) -> u8 { let v = self.b[self.p]; self.p += 1; v }
    fn u16(&mut self) -> u16 { let v = u16::from_le_bytes([self.b[self.p], self.b[self.p + 1]]); self.p += 2; v }
    fn i32(&mut self) -> i32 { let v = i32::from_le_bytes(self.b[self.p..self.p + 4].try_into().unwrap()); self.p += 4; v }
    fn skip(&mut self, n: usize) { self.p += n; }
}

pub fn parse_facts(b: &[u8]) -> Result<RoomFacts, String> {
    let mut r = R { b, p: 0 };
    if b.len() < 40 || b[0..4] != [0x52, 0x4f, 0x4f, 0xb1] { return Err("not a .roo file".into()); }
    r.p = 4; let version = r.i32(); if version < 14 { return Err(format!(".roo version {version} too old")); }
    let mut sec: i32 = version; r.i32();   // stored checksum (not used)
    r.p = r.i32() as usize; let (width, height) = (r.i32(), r.i32());
    let (node_pos, wall_pos) = (r.i32() as usize, r.i32() as usize); r.i32();
    let (sidedef_pos, sector_pos, thing_pos) = (r.i32() as usize, r.i32() as usize, r.i32() as usize);
    r.p = node_pos; let n_nodes = r.u16();
    for _ in 0..n_nodes {
        let ty = r.u8(); r.skip(16);
        if ty == 1 { r.skip(12); r.u16(); r.u16(); let wn = r.u16(); sec = sec.wrapping_add(wn as i32); }
        else if ty == 2 { r.u16(); let n = r.u16() as usize; r.skip(n * 8); }
        else { return Err(format!("bad BSP node type {ty}")); }
    }
    r.p = wall_pos; let n_walls = r.u16();
    for _ in 0..n_walls { r.u16(); let (ps, ns) = (r.u16(), r.u16()); sec = sec.wrapping_add(ps as i32 + ns as i32); r.skip(20 + 8); let (p, n) = (r.u16(), r.u16()); sec = sec.wrapping_add(p as i32 + n as i32); }
    r.p = sidedef_pos; let n_side = r.u16();
    for _ in 0..n_side { let sid = r.u16(); let nt = r.u16(); let at = r.u16(); let bt = r.u16(); let flags = r.i32(); r.u8(); sec = sec.wrapping_add(sid as i32 + at as i32 + bt as i32 + nt as i32).wrapping_add(flags); }
    r.p = sector_pos; let n_sect = r.u16();
    for _ in 0..n_sect {
        let sid = r.u16(); let ft = r.u16(); let ct = r.u16(); sec = sec.wrapping_add(sid as i32 + ft as i32 + ct as i32);
        r.skip(4); let fh = r.u16(); let ch = r.u16(); sec = sec.wrapping_add(fh as i32 + ch as i32);
        let light = r.u8(); let flags = r.i32(); sec = sec.wrapping_add(light as i32).wrapping_add(flags);
        if version >= 10 { r.u8(); }
        if flags & 0x400 != 0 { r.skip(46); }
        if flags & 0x800 != 0 { r.skip(46); }
    }
    r.p = thing_pos; let n_things = r.u16(); if n_things != 2 { return Err(format!("expected 2 things, got {n_things}")); }
    let (tx0, ty0, tx1, ty1) = (r.i32(), r.i32(), r.i32(), r.i32());
    let (max_x, max_y) = ((tx1 - tx0).abs() * 16, (ty1 - ty0).abs() * 16);
    Ok(RoomFacts { rows: height >> 10, cols: width >> 10, security: (sec ^ 0x89ab786cu32 as i32), rows_high: max_y / 256, cols_high: max_x / 256 })
}

/// .rsc version 5: "RSC\x01", u32 version, u32 count, then count x { u32 id, u32 language, zero-terminated string }; the server keeps language 0 (loadrsc.c)
pub fn load_rsc(dir: &str) -> HashMap<i32, String> {
    let mut out = HashMap::new(); let mut files: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().map_or(false, |x| x.to_ascii_lowercase() == "rsc")).collect();
    files.sort();
    for f in files {
        let Ok(b) = std::fs::read(&f) else { continue }; if b.len() < 12 || &b[0..3] != b"RSC" { continue; }
        let n = u32::from_le_bytes(b[8..12].try_into().unwrap()); let mut p = 12;
        for _ in 0..n {
            if p + 8 > b.len() { break; }
            let id = u32::from_le_bytes(b[p..p + 4].try_into().unwrap()) as i32; let lang = u32::from_le_bytes(b[p + 4..p + 8].try_into().unwrap()); p += 8;
            let e = b[p..].iter().position(|&c| c == 0).map_or(b.len(), |q| p + q); let s: String = b[p..e].iter().map(|&c| c as char).collect();  // latin1: one byte = one char, so the bytes go back out unchanged
            p = e + 1;
            if lang == 0 || !out.contains_key(&id) { out.insert(id, s); }
        }
    }
    out
}

pub fn find_room_file(dir: &str, name: &str) -> Option<std::path::PathBuf> {
    let f = Path::new(dir).join(name); if f.exists() { return Some(f); }
    let f = Path::new(dir).join(name.to_lowercase()); if f.exists() { Some(f) } else { None }   // the Kod names a few rooms with capitals (Linux is case sensitive)
}
