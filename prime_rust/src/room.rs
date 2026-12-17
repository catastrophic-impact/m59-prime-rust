// The room model for walking: a port of the client's parseRoo (packages/formats/src/roo.ts) restricted to what the walk reads, plus leaf_at / floor_base and the client's walking step
// (prime_next/src/fastmove.ts FastStep: step, walk_ok = roofile.c BSPClientWalkOk of patch 0084). Same arithmetic, same wall order, f64 like the TS version (JS Math.round = floor(x+0.5)).
pub const FINENESS: f64 = 1024.0;
const MOVEUNITS: f64 = FINENESS / 4.0; const MOVE_DELAY: f64 = 85.0; const NUM_STEPS_PER_SECOND: f64 = 210.0; const STEPS_PER_MOVE: f64 = 20.0;
const MAX_STEP_HEIGHT: f64 = 24.0 * 16.0; const MIN_NOMOVEON: f64 = FINENESS / 4.0;
const PLAYER_WIDTH: f64 = 31.0 * 64.0 / 4.0; const PLAYER_HEIGHT: f64 = 3.0 * FINENESS / 4.0; const MIN_SIDE_MOVE: f64 = MOVEUNITS / 4.0;
const SECTOR_DEPTHS: [f64; 4] = [0.0, FINENESS / 5.0, 2.0 * FINENESS / 5.0, 3.0 * FINENESS / 5.0];
const SF_DEPTH_MASK: i32 = 3; const SF_SLOPED_FLOOR: i32 = 0x400; const SF_SLOPED_CEILING: i32 = 0x800; const WF_PASSABLE: i32 = 4;

#[derive(Clone)] pub struct Slope { a: f64, b: f64, c: f64, d: f64 }
#[derive(Clone)] pub struct Sector { pub server_id: u16, pub floor_type: u16, pub ceil_type: u16, orig: [Option<u16>; 2], pub flags: i32, pub floor_h: f64, pub ceil_h: f64, sloped_floor: Option<Slope>, sloped_ceil: Option<Slope> }
#[derive(Clone)] pub struct Sidedef { pub server_id: u16, pub normal: u16, pub above: u16, pub below: u16, pub flags: i32, orig: [Option<u16>; 3] }   // orig: the file's above/normal/below texture, kept by ChangeTexture for a reset
#[derive(Clone)] pub struct Wall { pos_side: u16, neg_side: u16, pub x0: f64, pub y0: f64, pub x1: f64, pub y1: f64, pos_sector: u16, neg_sector: u16, z1: f64, z2: f64 }
#[derive(Clone)] pub enum Node { Internal { bbox: [f64; 4], a: f64, b: f64, c: f64, pos: usize, neg: usize, walls: Vec<usize> }, Leaf { sector: usize, points: Vec<(f64, f64)> } }
#[derive(Clone)] pub struct Room { index: std::cell::OnceCell<Index>, pub nodes: Vec<Node>, pub walls: Vec<Wall>, pub sidedefs: Vec<Sidedef>, pub sectors: Vec<Sector>, pub max_x: f64, pub max_y: f64, order: Vec<usize>,
    /// bumped when a floor or ceiling moves (0 = as in the file), and the boxes of the sectors that ever moved: what a cached path grid has to look at again
    pub version: u32, pub moved: Vec<[f64; 4]> }

struct R<'a> { b: &'a [u8], p: usize }
impl<'a> R<'a> {
    fn u8(&mut self) -> u8 { let v = self.b[self.p]; self.p += 1; v }
    fn u16(&mut self) -> u16 { let v = u16::from_le_bytes([self.b[self.p], self.b[self.p + 1]]); self.p += 2; v }
    fn i16(&mut self) -> i16 { self.u16() as i16 }
    fn i32(&mut self) -> i32 { let v = i32::from_le_bytes(self.b[self.p..self.p + 4].try_into().unwrap()); self.p += 4; v }
    fn f32(&mut self) -> f64 { let v = f32::from_le_bytes(self.b[self.p..self.p + 4].try_into().unwrap()); self.p += 4; v as f64 }
}
fn js_round(x: f64) -> f64 { (x + 0.5).floor() }
fn floor_height_at(s: &Sector, x: f64, y: f64) -> f64 { match &s.sloped_floor { None => s.floor_h, Some(p) => js_round((-p.a * x.trunc() - p.b * y.trunc() - p.d) / p.c) } }
fn ceiling_height_at(s: &Sector, x: f64, y: f64) -> f64 { match &s.sloped_ceil { None => s.ceil_h, Some(p) => js_round((-p.a * x.trunc() - p.b * y.trunc() - p.d) / p.c) } }
fn read_slope(r: &mut R) -> Slope {
    let (mut a, mut b, mut c, mut d) = (r.f32(), r.f32(), r.f32(), r.f32());
    if c == 0.0 { a = 0.0; b = 0.0; c = 1024.0; d = 0.0; }
    r.i32(); r.i32(); r.i32(); r.p += 18; Slope { a, b, c, d }   // texture origin, angle, 3 x 6 unused bytes: not needed for walking
}
/// the two sector sides' floor/ceiling at the wall ends -> the wall's z1 (floor step height) and z2 (lower ceiling edge), like setWallHeights
fn wall_heights(w: &Wall, sectors: &[Sector]) -> (f64, f64) {
    let s1 = if w.pos_sector > 0 { sectors.get(w.pos_sector as usize - 1) } else { None };
    let s2 = if w.neg_sector > 0 { sectors.get(w.neg_sector as usize - 1) } else { None };
    match (s1, s2) {
        (None, None) => (0.0, FINENESS),
        (Some(s), None) | (None, Some(s)) => (floor_height_at(s, w.x0, w.y0), ceiling_height_at(s, w.x0, w.y0)),
        (Some(s1), Some(s2)) => {
            let (a0, b0, a1, b1) = (floor_height_at(s1, w.x0, w.y0), floor_height_at(s2, w.x0, w.y0), floor_height_at(s1, w.x1, w.y1), floor_height_at(s2, w.x1, w.y1));
            let z1 = if a0 > b0 { a0 } else if b1 >= a1 { b0 } else { a0 };
            let (a0, b0, a1, b1) = (ceiling_height_at(s1, w.x0, w.y0), ceiling_height_at(s2, w.x0, w.y0), ceiling_height_at(s1, w.x1, w.y1), ceiling_height_at(s2, w.x1, w.y1));
            let z2 = if a0 > b0 { b0 } else if b1 >= a1 { a0 } else { a0 };
            (z1, z2)
        }
    }
}

pub fn parse(b: &[u8]) -> Result<Room, String> {
    let mut r = R { b, p: 0 };
    if b.len() < 40 || b[0..4] != [0x52, 0x4f, 0x4f, 0xb1] { return Err("not a .roo file".into()); }
    r.p = 4; let version = r.i32(); if version < 14 { return Err(format!(".roo version {version} too old")); }
    r.i32(); r.p = r.i32() as usize; r.i32(); r.i32();
    let (node_pos, wall_pos) = (r.i32() as usize, r.i32() as usize); r.i32();
    let (sidedef_pos, sector_pos, thing_pos) = (r.i32() as usize, r.i32() as usize, r.i32() as usize);
    r.p = node_pos; let n_nodes = r.u16(); let mut nodes = Vec::new(); let mut first_wall = vec![0usize; n_nodes as usize];
    for i in 0..n_nodes as usize {
        let ty = r.u8(); let bbox = [r.f32(), r.f32(), r.f32(), r.f32()];
        if ty == 1 { let (a, b2, c) = (r.f32(), r.f32(), r.f32()); let (pos, neg, wn) = (r.u16() as usize, r.u16() as usize, r.u16() as usize); first_wall[i] = wn; nodes.push(Node::Internal { bbox, a, b: b2, c, pos, neg, walls: vec![] }); }
        else if ty == 2 { let sector = r.u16() as usize; let n = r.u16() as usize; let mut points = Vec::new(); for _ in 0..n { let (x, y) = (r.f32(), r.f32()); points.push((x, y)); } nodes.push(Node::Leaf { sector, points }); }
        else { return Err(format!("bad BSP node type {ty}")); }
    }
    r.p = wall_pos; let n_walls = r.u16(); let mut walls = Vec::new(); let mut next_num = Vec::new();
    for _ in 0..n_walls {
        next_num.push(r.u16() as usize); let (pos_side, neg_side) = (r.u16(), r.u16());
        let (x0, y0, x1, y1) = (r.f32(), r.f32(), r.f32(), r.f32()); r.f32(); r.p += 8;
        let (pos_sector, neg_sector) = (r.u16(), r.u16());
        walls.push(Wall { pos_side, neg_side, x0, y0, x1, y1, pos_sector, neg_sector, z1: 0.0, z2: 0.0 });
    }
    r.p = sidedef_pos; let n_side = r.u16(); let mut sidedefs = Vec::new();
    for _ in 0..n_side { let server_id = r.u16(); let normal = r.u16(); let above = r.u16(); let below = r.u16(); let flags = r.i32(); r.u8(); sidedefs.push(Sidedef { server_id, normal, above, below, flags, orig: [None; 3] }); }
    r.p = sector_pos; let n_sect = r.u16(); let mut sectors = Vec::new();
    for _ in 0..n_sect {
        let server_id = r.u16(); let floor_type = r.u16(); let ceil_type = r.u16(); r.u16(); r.u16(); let fh = r.u16(); let ch = r.u16(); r.u8(); let flags = r.i32();
        if version >= 10 { r.u8(); }
        let sloped_floor = if flags & SF_SLOPED_FLOOR != 0 { Some(read_slope(&mut r)) } else { None };
        let sloped_ceil = if flags & SF_SLOPED_CEILING != 0 { Some(read_slope(&mut r)) } else { None };
        sectors.push(Sector { orig: [None; 2], server_id, floor_type, ceil_type, flags, floor_h: ((fh as i32) << 4) as f64, ceil_h: ((ch as i32) << 4) as f64, sloped_floor, sloped_ceil });
    }
    r.p = thing_pos; let n_things = r.u16(); if n_things != 2 { return Err(format!("expected 2 things, got {n_things}")); }
    let (tx0, ty0, tx1, ty1) = (r.i32(), r.i32(), r.i32(), r.i32());
    let (max_x, max_y) = (((tx1 - tx0).abs() * 16) as f64, ((ty1 - ty0).abs() * 16) as f64);
    // swizzle: per node wall list + normalised separator (RoomSwizzle)
    for i in 0..nodes.len() {
        let first = first_wall[i]; if first == 0 { continue; }
        let w0 = &walls[first - 1]; let (w0x0, w0y0, w0x1, w0y1) = (w0.x0, w0.y0, w0.x1, w0.y1);
        let mut list = Vec::new(); let mut w = first; while w != 0 { list.push(w - 1); w = next_num[w - 1]; }
        for &wi in &list { let (z1, z2) = wall_heights(&walls[wi], &sectors); walls[wi].z1 = z1; walls[wi].z2 = z2; }
        if let Node::Internal { a, b, c, walls: nw, .. } = &mut nodes[i] {
            let (mut na, mut nb) = (*a * FINENESS, *b * FINENESS); let norm = na.hypot(nb); let norm = if norm == 0.0 { 1.0 } else { norm };
            na = na * FINENESS / norm; nb = nb * FINENESS / norm;
            *a = na; *b = nb; *c = -(na * w0x1 + nb * w0y1 + (na * w0x0 + nb * w0y0)) / 2.0; *nw = list;
        }
    }
    // preorder rank of the internal nodes (the order the real code visits them)
    let mut order = Vec::new(); let mut stack = if nodes.is_empty() { vec![] } else { vec![0usize] };
    while let Some(i) = stack.pop() { if let Node::Internal { pos, neg, .. } = &nodes[i] { order.push(i); if *neg > 0 { stack.push(neg - 1); } if *pos > 0 { stack.push(pos - 1); } } }
    Ok(Room { index: std::cell::OnceCell::new(), nodes, walls, sidedefs, sectors, max_x, max_y, order, version: 0, moved: vec![] })
}

/// spatial index of the BSP nodes for the walk: per cell of 2048 units the internal nodes whose (grown) bounding box covers it, in the tree's own depth-first order (fastmove.ts FastStep: same wall as the full tree walk)
#[derive(Clone)] struct Index { g0x: f64, g0y: f64, gn: usize, gm: usize, cells: Vec<Vec<u32>> }
const CELL: f64 = 2048.0;
impl Index {
    fn build(room: &Room, md: f64) -> Index {
        let (mut x0, mut y0, mut x1, mut y1) = (1e18f64, 1e18f64, -1e18f64, -1e18f64);
        for n in &room.nodes { if let Node::Internal { bbox, .. } = n { x0 = x0.min(bbox[0] - md); y0 = y0.min(bbox[1] - md); x1 = x1.max(bbox[2] + md); y1 = y1.max(bbox[3] + md); } }
        if x0 > x1 { return Index { g0x: 0.0, g0y: 0.0, gn: 0, gm: 0, cells: vec![] }; }
        let (gn, gm) = (((x1 - x0) / CELL).ceil() as usize + 1, ((y1 - y0) / CELL).ceil() as usize + 1);
        let mut cells = vec![Vec::new(); gn * gm];
        for &i in &room.order { if let Node::Internal { bbox, .. } = &room.nodes[i] {   // room.order is the preorder rank
            let (cx0, cx1, cy0, cy1) = (((bbox[0] - md - x0) / CELL).floor() as i64, ((bbox[2] + md - x0) / CELL).floor() as i64, ((bbox[1] - md - y0) / CELL).floor() as i64, ((bbox[3] + md - y0) / CELL).floor() as i64);
            for cy in cy0..=cy1 { for cx in cx0..=cx1 { cells[cy as usize * gn + cx as usize].push(i as u32); } }
        } }
        Index { g0x: x0, g0y: y0, gn, gm, cells }
    }
}
impl Sector {
    /// rooms.ts sectorFloor / sectorCeiling: the plane height with no rounding and no truncation
    pub fn floor_exact(&self, x: f64, y: f64) -> f64 { match &self.sloped_floor { None => self.floor_h, Some(p) => (-p.a * x - p.b * y - p.d) / p.c } }
    pub fn ceiling_exact(&self, x: f64, y: f64) -> f64 { match &self.sloped_ceil { None => self.ceil_h, Some(p) => (-p.a * x - p.b * y - p.d) / p.c } }
}
type V3 = (f64, f64, f64);
const EPS: f64 = 0.0001; const EPSBIG: f64 = 0.1;
fn in_box(ax: f64, ay: f64, bx: f64, by: f64, px: f64, py: f64) -> bool { ax.min(bx) - EPSBIG <= px && px <= ax.max(bx) + EPSBIG && ay.min(by) - EPSBIG <= py && py <= ay.max(by) + EPSBIG }
fn sub(a: V3, b: V3) -> V3 { (a.0 - b.0, a.1 - b.1, a.2 - b.2) }
fn cross(a: V3, b: V3) -> V3 { (a.1 * b.2 - a.2 * b.1, a.2 * b.0 - a.0 * b.2, a.0 * b.1 - a.1 * b.0) }
fn dot(a: V3, b: V3) -> f64 { a.0 * b.0 + a.1 * b.1 + a.2 * b.2 }
/// Moeller-Trumbore (geometry.h): true when the segment S-E crosses the triangle P1 P2 P3
fn hits_triangle(p1: V3, p2: V3, p3: V3, s: V3, e: V3) -> bool {
    let (d, e1, e2) = (sub(e, s), sub(p2, p1), sub(p3, p1)); let p = cross(d, e2); let det = dot(e1, p);
    if det > -EPS && det < EPS { return false; }
    let inv = 1.0 / det; let t = sub(s, p1); let u = dot(t, p) * inv; if u < 0.0 || u > 1.0 { return false; }
    let q = cross(t, e1); let v = dot(d, q) * inv; if v < 0.0 || u + v > 1.0 { return false; }
    let f = dot(e2, q) * inv; f >= 0.0 && f <= 1.0
}
impl Room {
    fn ray_clear(&self, idx: i64, s: V3, e: V3) -> bool {
        if idx < 0 || idx as usize >= self.nodes.len() { return true; }
        match &self.nodes[idx as usize] {
            Node::Leaf { sector, points } => {
                let Some(sec) = (if *sector > 0 { self.sectors.get(sector - 1) } else { None }) else { return true };
                if s.2 > e.2 && sec.floor_type > 0 {
                    for i in 0..points.len().saturating_sub(2) { let pt = |k: usize| (points[k].0, points[k].1, sec.floor_exact(points[k].0, points[k].1)); if hits_triangle(pt(i + 2), pt(i + 1), pt(0), s, e) { return false; } }
                } else if s.2 < e.2 && sec.ceil_type > 0 {
                    for i in 0..points.len().saturating_sub(2) { let pt = |k: usize| (points[k].0, points[k].1, sec.ceiling_exact(points[k].0, points[k].1)); if hits_triangle(pt(i + 2), pt(i + 1), pt(0), s, e) { return false; } }
                }
                true
            }
            Node::Internal { a, b, c, pos, neg, walls, .. } => {
                let (na, nb, nc) = (a / 1024.0, b / 1024.0, c / 1024.0); let (dist_s, dist_e) = (na * s.0 + nb * s.1 + nc, na * e.0 + nb * e.1 + nc);
                if dist_s > EPS && dist_e > EPS { return self.ray_clear(*pos as i64 - 1, s, e); }
                if dist_s < -EPS && dist_e < -EPS { return self.ray_clear(*neg as i64 - 1, s, e); }
                let (a1, b1) = (e.1 - s.1, s.0 - e.0); let c1 = a1 * s.0 + b1 * s.1; let (a2, b2, c2) = (-na, -nb, nc); let det = a1 * b2 - a2 * b1;
                if !(det > -EPS && det < EPS) {
                    let (qx, qy) = ((b2 * c1 - b1 * c2) / det, (a1 * c2 - a2 * c1) / det);
                    if in_box(s.0, s.1, e.0, e.1, qx, qy) {
                        for &wi in walls {
                            let w = &self.walls[wi]; if !in_box(w.x0, w.y0, w.x1, w.y1, qx, qy) { continue; }
                            let rs = if w.pos_sector > 0 { self.sectors.get(w.pos_sector as usize - 1) } else { None }; let ls = if w.neg_sector > 0 { self.sectors.get(w.neg_sector as usize - 1) } else { None };
                            if rs.is_none() && ls.is_none() { continue; }
                            let sd_num = if dist_s > 0.0 { w.pos_side } else { w.neg_side }; if sd_num == 0 { continue; }
                            let Some(side) = self.sidedefs.get(sd_num as usize - 1) else { continue };
                            let (sex, sey, sez) = (e.0 - s.0, e.1 - s.1, e.2 - s.2); let mut lambda = 1.0;
                            if !(sex > -EPS && sex < EPS) { lambda = (qx - s.0) / sex; } else if !(sey > -EPS && sey < EPS) { lambda = (qy - s.1) / sey; }
                            let ray = s.2 + lambda * sez;
                            let (r, l) = (rs.or(ls).unwrap(), ls.or(rs).unwrap());
                            let (fr, fl, cr, cl) = (r.floor_exact(qx, qy), l.floor_exact(qx, qy), r.ceiling_exact(qx, qy), l.ceiling_exact(qx, qy));
                            let h3 = cr.max(cl); let h2 = cr.min(cl).max(fr.max(fl)); let h1 = cr.min(cl).min(fr.max(fl)); let h0 = fr.min(fl);
                            if ray > h3 || ray < h0 { continue; }
                            if ray <= h2 && ray >= h1 && side.normal > 0 { let no_look = side.flags & 0x20 != 0; let transparent = side.flags & 2 != 0; if !transparent || no_look { return false; } }
                            if ray <= h3 && ray >= h2 && side.above > 0 { return false; }
                            if ray <= h1 && ray >= h0 && side.below > 0 { return false; }
                        }
                    }
                }
                self.ray_clear(*pos as i64 - 1, s, e) && self.ray_clear(*neg as i64 - 1, s, e)
            }
        }
    }
    /// roofile.c BSPLineOfSight: the centre ray, then the end lowered, then the end moved 64 units diagonally; any one that gets through counts
    pub fn line_of_sight(&self, s: V3, e: V3) -> bool {
        if self.nodes.is_empty() { return false; }
        [e, (e.0, e.1, e.2 - 768.0 + 1.0), (e.0 + 64.0, e.1 + 64.0, e.2), (e.0 - 64.0, e.1 - 64.0, e.2), (e.0 + 64.0, e.1 - 64.0, e.2), (e.0 - 64.0, e.1 + 64.0, e.2)].iter().any(|&x| self.ray_clear(0, s, x))
    }
    /// one straight line, nothing in its way (line_of_sight above also passes when only the feet or a shoulder can be seen): for the client's camera
    pub fn sight_line(&self, s: V3, e: V3) -> bool { !self.nodes.is_empty() && self.ray_clear(0, s, e) }
    /// roofile.c BSPChangeTexture: flags 1 above, 2 normal, 4 below wall, 8 floor, 0x10 ceiling, 0x20 reset to the file's texture
    pub fn change_texture(&mut self, id: i32, tex: i32, f: i32) {
        let t = (tex & 0xffff) as u16; let reset = f & 0x20 != 0;
        if f & 7 != 0 { for sd in self.sidedefs.iter_mut().filter(|s| s.server_id as i32 == id) {
            let fields = [(1, 0usize), (2, 1), (4, 2)];
            for (bit, k) in fields { if f & bit != 0 { let cur = [sd.above, sd.normal, sd.below][k]; let o = *sd.orig[k].get_or_insert(cur); let v = if reset { o } else { t }; match k { 0 => sd.above = v, 1 => sd.normal = v, _ => sd.below = v } } }
        } }
        if f & 0x18 != 0 { for sc in self.sectors.iter_mut().filter(|s| s.server_id as i32 == id) {
            for (bit, k) in [(8, 0usize), (0x10, 1)] { if f & bit != 0 { let cur = if k == 0 { sc.floor_type } else { sc.ceil_type }; let o = *sc.orig[k].get_or_insert(cur); let v = if reset { o } else { t }; if k == 0 { sc.floor_type = v } else { sc.ceil_type = v } } }
        } }
    }
    /// roofile.c BSPMoveSector: floor (animation 4) or ceiling height of the sectors with that server id, instantly (height in Kod units, x16 = ROO)
    pub fn move_sector(&mut self, id: i32, animation: i32, height: i32) {
        for i in 0..self.sectors.len() { if self.sectors[i].server_id as i32 == id { self.set_sector_height(i, animation == 4, (height * 16) as f64); } }
    }
    /// roomanim.c SectorAdjustHeight: one sector (0-based) and then the heights of its walls, which the walk reads
    pub fn set_sector_height(&mut self, index: usize, floor: bool, z: f64) {
        let h = if floor { &mut self.sectors[index].floor_h } else { &mut self.sectors[index].ceil_h };
        if *h == z { return; }
        *h = z;
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for i in 0..self.walls.len() {
            let w = &self.walls[i]; if w.pos_sector as usize != index + 1 && w.neg_sector as usize != index + 1 { continue; }
            b = [b[0].min(w.x0.min(w.x1)), b[1].min(w.y0.min(w.y1)), b[2].max(w.x0.max(w.x1)), b[3].max(w.y0.max(w.y1))];
            let (z1, z2) = wall_heights(w, &self.sectors); (self.walls[i].z1, self.walls[i].z2) = (z1, z2);
        }
        self.version += 1;
        if b[0] <= b[2] && !self.moved.contains(&b) { self.moved.push(b); }
    }
    /// the sector number (1-based, 0 = none) of the leaf containing the point (drawbsp.c BSPFindLeafByPoint); None = outside the tree
    pub fn leaf_sector(&self, x: f64, y: f64) -> Option<usize> {
        let mut idx = if self.nodes.is_empty() { return None } else { 0 };
        loop {
            match &self.nodes[idx] {
                Node::Leaf { sector, .. } => return Some(*sector),
                Node::Internal { a, b, c, pos, neg, .. } => { let side = a * x + b * y + c; let next = if side == 0.0 { if *pos != 0 { *pos } else { *neg } } else if side > 0.0 { *pos } else { *neg }; if next == 0 { return None; } idx = next - 1; }
            }
        }
    }
    /// roofile.c BSPGetHeight: (floor, floor with depth, ceiling, sector) at a point, None = not on a floor
    pub fn height(&self, x: f64, y: f64) -> Option<(f64, f64, f64, &Sector)> {
        let s = self.leaf_sector(x, y)?; if s == 0 { return None; } let sec = self.sectors.get(s - 1)?;
        let (f, c) = (sec.floor_exact(x, y), sec.ceiling_exact(x, y));
        Some((f, f - [0.0, FINENESS / 5.0, 2.0 * FINENESS / 5.0, 3.0 * FINENESS / 5.0][(sec.flags & 3) as usize], c, sec))
    }
    pub fn floor_base(&self, x: f64, y: f64) -> Option<f64> {
        let s = self.leaf_sector(x, y)?; if s == 0 { return None; }
        let sec = &self.sectors[s - 1]; Some(floor_height_at(sec, x, y) - SECTOR_DEPTHS[(sec.flags & SF_DEPTH_MASK) as usize])
    }
}

/// objs = the "can not move on" objects (x, y) of the room
pub struct Walker<'a> { pub room: &'a Room, pub objs: Vec<(f64, f64)>, md: f64, pub exit_side: char, pub run: bool, free_cache: std::collections::HashMap<(i64, i64), bool> }
impl<'a> Walker<'a> {
    pub fn new(room: &'a Room, objs: Vec<(f64, f64)>) -> Self { Walker { room, objs, md: (PLAYER_WIDTH / 2.0).max(1.0), exit_side: ' ', run: false, free_cache: Default::default() } }
    /// FREE BLOCKS (fastmove.ts blockFree): a 256-unit block, grown by the player radius + a step, inside ONE BSP leaf with a floor, touching no wall box, no blocking object and not the room edge: every step starting there is a plain translation
    pub fn block_free(&mut self, bx: i64, by: i64) -> bool {
        if let Some(&v) = self.free_cache.get(&(bx, by)) { return v; }
        let e = self.md + 330.0; let blk = 256.0; let (x0, y0, x1, y1) = (bx as f64 * blk - e, by as f64 * blk - e, (bx + 1) as f64 * blk + e, (by + 1) as f64 * blk + e); let room = self.room;
        let mut ok = x0 > 0.0 && y0 > 0.0 && x1 < room.max_x && y1 < room.max_y;
        if ok { for w in &room.walls { if w.x0.max(w.x1) + self.md >= x0 && w.x0.min(w.x1) - self.md <= x1 && w.y0.max(w.y1) + self.md >= y0 && w.y0.min(w.y1) - self.md <= y1 { ok = false; break; } } }
        if ok { for &(ox, oy) in &self.objs { if ox + MIN_NOMOVEON >= x0 && ox - MIN_NOMOVEON <= x1 && oy + MIN_NOMOVEON >= y0 && oy - MIN_NOMOVEON <= y1 { ok = false; break; } } }
        if ok && !room.nodes.is_empty() {
            let mut idx = 0usize;
            loop { match &room.nodes[idx] {
                Node::Leaf { sector, .. } => { ok = *sector > 0; break; }
                Node::Internal { a, b, c, pos, neg, .. } => {
                    let sv = [a * x0 + b * y0 + c, a * x1 + b * y0 + c, a * x0 + b * y1 + c, a * x1 + b * y1 + c];
                    let next = if sv.iter().all(|&v| v > 0.0) { *pos } else if sv.iter().all(|&v| v < 0.0) { *neg } else { 0 };
                    if next == 0 { ok = false; break; } idx = next - 1;
                }
            } }
        }
        self.free_cache.insert((bx, by), ok); ok
    }
    fn find(&self, ox: f64, oy: f64, nx: f64, ny: f64, z: f64) -> Option<usize> {
        let md = self.md; let idx = self.room.index.get_or_init(|| Index::build(self.room, md));
        let (cx, cy) = (((nx - idx.g0x) / CELL).floor(), ((ny - idx.g0y) / CELL).floor());
        if cx < 0.0 || cy < 0.0 || cx >= idx.gn as f64 || cy >= idx.gm as f64 { return None; }
        for &i in &idx.cells[cy as usize * idx.gn + cx as usize] {
            let i = i as usize;
            let Node::Internal { bbox, a, b, c, walls, .. } = &self.room.nodes[i] else { continue };
            if bbox[0] - nx > md || nx - bbox[2] > md || bbox[1] - ny > md || ny - bbox[3] > md { continue; }
            let plane = a * nx + b * ny + c; let old = a * ox + b * oy + c;
            if plane.abs() / FINENESS > md || plane.abs() > old.abs() { continue; }
            let md2 = md * md;
            for &wi in walls {
                let w = &self.room.walls[wi];
                if nx < w.x0.min(w.x1) - md || nx > w.x0.max(w.x1) + md { continue; }
                if ny < w.y0.min(w.y1) - md || ny > w.y0.max(w.y1) + md { continue; }
                let (sd_num, other) = if old > 0.0 { (w.pos_side, w.neg_sector) } else { (w.neg_side, w.pos_sector) };
                if sd_num == 0 { continue; }
                let sd = &self.room.sidedefs[sd_num as usize - 1];
                let below_h = if other > 0 { SECTOR_DEPTHS[(self.room.sectors[other as usize - 1].flags & SF_DEPTH_MASK) as usize] } else { 0.0 };
                if (sd.below == 0 || w.z1 - below_h - z <= MAX_STEP_HEIGHT) && (sd.above == 0 || w.z2 - z >= PLAYER_HEIGHT) && sd.flags & WF_PASSABLE != 0 { continue; }
                let (mut ddx, mut ddy) = (nx - w.x0, ny - w.y0); let d0 = ddx * ddx + ddy * ddy; ddx = nx - w.x1; ddy = ny - w.y1; let d1 = ddx * ddx + ddy * ddy;
                let (lx, ly) = (w.x1 - w.x0, w.y1 - w.y0); let len2 = lx * lx + ly * ly;
                if d0 > len2 { let (px, py) = (ox - w.x1, oy - w.y1); if d1 < md2 && d1 <= px * px + py * py { return Some(wi); } }
                else if d1 > len2 { let (px, py) = (ox - w.x0, oy - w.y0); if d0 < md2 && d0 <= px * px + py * py { return Some(wi); } }
                else { return Some(wi); }
            }
        }
        None
    }
    fn slide(&self, wi: usize, xo: f64, yo: f64, xn: f64, yn: f64) -> (f64, f64) {
        let w = &self.room.walls[wi]; let (dx, dy, wx, wy) = (xn - xo, yn - yo, w.x1 - w.x0, w.y1 - w.y0); let num = dx * wx + dy * wy; let den = wx * wx + wy * wy; let den = if den == 0.0 { 1.0 } else { den };
        (xo + js_round(wx * num / den), yo + js_round(wy * num / den))
    }
    /// one key press of walking from (x0,y0) for dt ms (client PlayerMover.step); the same position back = blocked
    pub fn step(&mut self, x0: f64, y0: f64, angle: i32, dt: f64) -> (f64, f64) {
        self.exit_side = ' ';
        let room = self.room; let z0 = self.floor_base_or(x0, y0, 0.0);
        let depth = match room.leaf_sector(x0, y0) { Some(s) if s > 0 => (room.sectors[s - 1].flags & SF_DEPTH_MASK) as usize, _ => 0 };
        let mut distance = [1.0, 0.75, 0.5, 0.25][depth] * if self.run { 2.0 * MOVEUNITS } else { MOVEUNITS };
        let dt = dt.max(1.0); if dt < MOVE_DELAY { distance = distance * dt / MOVE_DELAY; }
        let rad = angle as f64 * 2.0 * std::f64::consts::PI / 4096.0; let (dx, dy) = ((distance * rad.cos()).trunc(), (distance * rad.sin()).trunc());
        let num_steps = 1f64.max(STEPS_PER_MOVE.min((NUM_STEPS_PER_SECOND * dt / 1000.0).floor())); let (xinc, yinc) = ((dx / num_steps).trunc(), (dy / num_steps).trunc());
        let (mut last_x, mut last_y) = (x0, y0);
        for _ in 0..num_steps as i32 {
            let (mut x, mut y) = (last_x + xinc, last_y + yinc);
            let z = z0.max(self.floor_base_or(last_x, last_y, z0));
            match room.leaf_sector(x, y) { Some(s) if s > 0 => {} _ => { x = last_x; y = last_y; let _ = (x, y); break; } }
            if let Some(w) = self.find(last_x, last_y, x, y, z) { (x, y) = self.slide(w, last_x, last_y, x, y); }
            if let Some(w) = self.find(last_x, last_y, x, y, z) {
                (x, y) = self.slide(w, last_x, last_y, x, y);
                if self.find(last_x, last_y, x, y, z).is_some() {
                    let mut hit = true;
                    for side in [3.0f64, 1.0] { let a = ((angle as f64 + side * 4096.0 / 4.0) % 4096.0) * (2.0 * std::f64::consts::PI / 4096.0); x = last_x + (MIN_SIDE_MOVE * a.cos()).trunc(); y = last_y + (MIN_SIDE_MOVE * a.sin()).trunc(); if self.find(last_x, last_y, x, y, z).is_none() { hit = false; break; } }
                    if hit { x = last_x; y = last_y; break; }
                }
            }
            if x <= 0.0 || x >= room.max_x || y <= 0.0 || y >= room.max_y { self.exit_side = if x <= 0.0 { 'W' } else if x >= room.max_x { 'E' } else if y <= 0.0 { 'N' } else { 'S' }; break; }
            for &(ox, oy) in &self.objs {
                let (odx, ody) = ((ox - x).abs(), (oy - y).abs());
                if odx > MIN_NOMOVEON || ody > MIN_NOMOVEON || odx * odx + ody * ody > MIN_NOMOVEON * MIN_NOMOVEON { continue; }
                let nd = odx * odx + ody * ody; let (px, py) = ((ox - x0).abs(), (oy - y0).abs()); if nd > px * px + py * py { continue; }
                let (mut nx, mut ny) = (x, y);
                if odx < MIN_NOMOVEON { nx = if ox > nx { ox - MIN_NOMOVEON } else { ox + MIN_NOMOVEON }; } else if ody < MIN_NOMOVEON { ny = if oy > ny { oy - MIN_NOMOVEON } else { oy + MIN_NOMOVEON }; }
                if self.find(last_x, last_y, nx, ny, z).is_some() { return (last_x, last_y); } else { return (nx, ny); }
            }
            last_x = x; last_y = y;
        }
        (last_x, last_y)
    }
    fn floor_base_or(&self, x: f64, y: f64, d: f64) -> f64 { self.room.floor_base(x, y).unwrap_or(d) }
    /// roofile.c BSPClientWalkOk (patch 0084): aim at E tick by tick, every tick within 24 units of the line S-E and getting closer; arrive within 6
    pub fn walk_ok(&mut self, sx: f64, sy: f64, ex: f64, ey: f64) -> bool {
        if self.room.floor_base(sx, sy).is_none() { return false; }
        let (lx, ly) = (ex - sx, ey - sy); let len = lx.hypot(ly); let (mut x, mut y) = (sx, sy); let max_ticks = (len / 128.0).floor() as i32 + 8;
        for _ in 0..max_ticks {
            let (dx, dy) = (ex - x, ey - y); let dist = dx.hypot(dy); if dist <= 6.0 { return true; }
            let angle = (js_round(dy.atan2(dx) * 4096.0 / (2.0 * std::f64::consts::PI)) as i64 & 4095) as i32;
            let mut dt = if dist >= MOVEUNITS { MOVE_DELAY } else { (dist * MOVE_DELAY / MOVEUNITS).ceil() }; if dt < 1.0 { dt = 1.0; }
            let (nx, ny) = self.step(x, y, angle, dt); if nx == x && ny == y { return false; }
            if len > 0.0 && ((nx - sx) * ly - (ny - sy) * lx).abs() / len > 24.0 { return false; }
            let (ndx, ndy) = (ex - nx, ey - ny); if ndx * ndx + ndy * ndy >= dist * dist { return false; }
            x = nx; y = ny;
        }
        false
    }
}
