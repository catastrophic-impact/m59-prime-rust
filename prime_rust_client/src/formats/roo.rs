// .roo room files as the renderer needs them (textures, offsets, light, leaves). Port of packages/formats/src/roo.ts.
// Client coordinates: 1024 per grid square, x east, y south, z height. (The walk rule keeps using the server's room.rs.)
pub const FINENESS: f64 = 1024.0;
const SECURITY_XOR: u32 = 0x89ab786c;
pub mod sf { pub const DEPTH_MASK: i32 = 0x3; pub const SCROLL_FLOOR: i32 = 0x80; pub const SCROLL_CEILING: i32 = 0x100; pub const FLICKER: i32 = 0x200; pub const SLOPED_FLOOR: i32 = 0x400; pub const SLOPED_CEILING: i32 = 0x800; }
pub mod wf { pub const BACKWARDS: i32 = 0x1; pub const TRANSPARENT: i32 = 0x2; pub const PASSABLE: i32 = 0x4; pub const MAP_NEVER: i32 = 0x8; pub const MAP_ALWAYS: i32 = 0x10; pub const NOLOOKTHROUGH: i32 = 0x20; pub const ABOVE_BOTTOMUP: i32 = 0x40; pub const BELOW_TOPDOWN: i32 = 0x80; pub const NORMAL_TOPDOWN: i32 = 0x100; pub const NO_VTILE: i32 = 0x200; }
pub mod bt { pub const BELOW_POS: i32 = 0x1; pub const BELOW_NEG: i32 = 0x2; pub const ABOVE_POS: i32 = 0x4; pub const ABOVE_NEG: i32 = 0x8; }
#[derive(Clone, Copy, Default)] pub struct V3 { pub x: f64, pub y: f64, pub z: f64 }
#[derive(Clone)] pub struct Slope { pub a: f64, pub b: f64, pub c: f64, pub d: f64, pub p0: V3, pub p1: V3, pub p2: V3, pub angle: i32 }
#[derive(Clone)] pub struct Sector { pub server_id: u16, pub floor_type: u16, pub ceiling_type: u16, pub tx: i32, pub ty: i32, pub floor_height: f64, pub ceiling_height: f64, pub light: u8, pub flags: i32, pub animate_speed: u8, pub sloped_floor: Option<Slope>, pub sloped_ceiling: Option<Slope>, pub group: Option<i32> }
#[derive(Clone)] pub struct Sidedef { pub server_id: u16, pub normal_type: u16, pub above_type: u16, pub below_type: u16, pub flags: i32, pub animate_speed: u8, pub group: Option<i32> }
/// z* at (x0, y0), zz* at (x1, y1), from SetWallHeights. Sidedef and sector numbers are 1-based, 0 = none.
#[derive(Clone, Default)] pub struct Wall { pub pos_sidedef: u16, pub neg_sidedef: u16, pub x0: f64, pub y0: f64, pub x1: f64, pub y1: f64, pub length: f64,
    pub pos_x_offset: i16, pub neg_x_offset: i16, pub pos_y_offset: i16, pub neg_y_offset: i16, pub pos_sector: u16, pub neg_sector: u16,
    pub z0: f64, pub z1: f64, pub z2: f64, pub z3: f64, pub zz0: f64, pub zz1: f64, pub zz2: f64, pub zz3: f64,
    pub z0_neg: f64, pub z1_neg: f64, pub zz0_neg: f64, pub zz1_neg: f64, pub bowtie: i32, pub separator: (f64, f64, f64) }
#[derive(Clone)] pub enum Node {
    Internal { bbox: [f64; 4], a: f64, b: f64, c: f64, pos: u16, neg: u16, walls: Vec<usize> },
    Leaf { bbox: [f64; 4], sector: u16, points: Vec<(f64, f64)> },
}
#[derive(Clone)] pub struct Room { pub version: i32, pub security: i32, pub security_ok: bool, pub width: i32, pub height: i32, pub rows: i32, pub cols: i32,
    pub nodes: Vec<Node>, pub walls: Vec<Wall>, pub sidedefs: Vec<Sidedef>, pub sectors: Vec<Sector>, pub things_max: (i32, i32) }

struct R<'a> { d: &'a [u8], p: usize }
impl R<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], String> { let s = self.d.get(self.p..self.p + N).ok_or("truncated .roo")?; self.p += N; Ok(s.try_into().unwrap()) }
    fn u8(&mut self) -> Result<u8, String> { Ok(self.take::<1>()?[0]) }
    fn u16(&mut self) -> Result<u16, String> { Ok(u16::from_le_bytes(self.take()?)) }
    fn i16(&mut self) -> Result<i16, String> { Ok(i16::from_le_bytes(self.take()?)) }
    fn i32(&mut self) -> Result<i32, String> { Ok(i32::from_le_bytes(self.take()?)) }
    fn f32(&mut self) -> Result<f64, String> { Ok(f32::from_le_bytes(self.take()?) as f64) }
}
pub fn parse(data: &[u8]) -> Result<Room, String> {
    let mut r = R { d: data, p: 0 };
    if r.take::<4>()? != [0x52, 0x4f, 0x4f, 0xb1] { return Err("not a .roo file".into()); }
    let version = r.i32()?; if version < 14 { return Err(format!(".roo version {version} too old")); }
    let mut sec = version as u32;
    macro_rules! add { ($($e:expr),*) => { $( sec = sec.wrapping_add($e as u32); )* } }
    let stored = r.i32()?;
    r.p = r.i32()? as usize;
    let (width, height) = (r.i32()?, r.i32()?);
    let (node_pos, wall_pos) = (r.i32()?, r.i32()?); r.i32()?;
    let (sidedef_pos, sector_pos, thing_pos) = (r.i32()?, r.i32()?, r.i32()?);

    r.p = node_pos as usize;
    let mut nodes = vec![]; let mut node_wall = vec![];
    for _ in 0..r.u16()? {
        let t = r.u8()?; let bbox = [r.f32()?, r.f32()?, r.f32()?, r.f32()?];
        match t {
            1 => { let (a, b, c) = (r.f32()?, r.f32()?, r.f32()?); let (pos, neg, w) = (r.u16()?, r.u16()?, r.u16()?);
                   add!(w); nodes.push(Node::Internal { bbox, a, b, c, pos, neg, walls: vec![] }); node_wall.push(w); }
            2 => { let sector = r.u16()?; let mut points = vec![]; for _ in 0..r.u16()? { points.push((r.f32()?, r.f32()?)); }
                   nodes.push(Node::Leaf { bbox, sector, points }); node_wall.push(0); }
            _ => return Err(format!("bad BSP node type {t}")),
        }
    }
    r.p = wall_pos as usize;
    let mut walls = vec![]; let mut next = vec![];
    for _ in 0..r.u16()? {
        next.push(r.u16()?);
        let w = Wall { pos_sidedef: r.u16()?, neg_sidedef: r.u16()?, x0: r.f32()?, y0: r.f32()?, x1: r.f32()?, y1: r.f32()?, length: r.f32()?,
            pos_x_offset: r.i16()?, neg_x_offset: r.i16()?, pos_y_offset: r.i16()?, neg_y_offset: r.i16()?, pos_sector: r.u16()?, neg_sector: r.u16()?, ..Default::default() };
        add!(w.pos_sidedef, w.neg_sidedef, w.pos_sector, w.neg_sector);
        walls.push(w);
    }
    r.p = sidedef_pos as usize;
    let mut sidedefs = vec![];
    for _ in 0..r.u16()? {
        let s = Sidedef { server_id: r.u16()?, normal_type: r.u16()?, above_type: r.u16()?, below_type: r.u16()?, flags: r.i32()?, animate_speed: r.u8()?, group: None };
        add!(s.server_id, s.above_type, s.below_type, s.normal_type, s.flags);
        sidedefs.push(s);
    }
    r.p = sector_pos as usize;
    let mut sectors = vec![];
    for _ in 0..r.u16()? {
        let (server_id, floor_type, ceiling_type) = (r.u16()?, r.u16()?, r.u16()?);
        add!(server_id, floor_type, ceiling_type);
        let (tx, ty, fh, ch) = ((r.u16()? as i32) << 4, (r.u16()? as i32) << 4, r.u16()?, r.u16()?);
        add!(fh, ch);
        let (light, flags) = (r.u8()?, r.i32()?);
        add!(light, flags);
        let animate_speed = r.u8()?;
        let sloped_floor = if flags & sf::SLOPED_FLOOR != 0 { Some(read_slope(&mut r)?) } else { None };
        let sloped_ceiling = if flags & sf::SLOPED_CEILING != 0 { Some(read_slope(&mut r)?) } else { None };
        sectors.push(Sector { server_id, floor_type, ceiling_type, tx, ty, floor_height: ((fh as i32) << 4) as f64, ceiling_height: ((ch as i32) << 4) as f64, light, flags, animate_speed, sloped_floor, sloped_ceiling, group: None });
    }
    r.p = thing_pos as usize;
    let n = r.u16()?; if n != 2 { return Err(format!("expected 2 things, got {n}")); }
    let (x0, y0, x1, y1) = (r.i32()?, r.i32()?, r.i32()?, r.i32()?);

    for (node, &first) in nodes.iter_mut().zip(&node_wall) {
        let Node::Internal { a, b, c, walls: list, .. } = node else { continue };
        if first == 0 { continue; }
        let w0 = &walls[first as usize - 1];
        let (na, nb) = (*a * FINENESS, *b * FINENESS);
        let norm = match na.hypot(nb) { n if n == 0.0 => 1.0, n => n };
        (*a, *b) = (na * FINENESS / norm, nb * FINENESS / norm);
        *c = -(*a * w0.x1 + *b * w0.y1 + (*a * w0.x0 + *b * w0.y0)) / 2.0;
        let mut w = first as usize;
        while w != 0 {
            list.push(w - 1);
            walls[w - 1].separator = (*a, *b, *c);
            set_wall_heights(&mut walls[w - 1], &sectors);
            w = next[w - 1] as usize;
        }
    }
    Ok(Room { version, security: stored, security_ok: (sec ^ SECURITY_XOR) as i32 == stored, width, height, rows: height >> 10, cols: width >> 10,
        nodes, walls, sidedefs, sectors, things_max: ((x1 - x0).abs() * 16, (y1 - y0).abs() * 16) })
}
fn read_slope(r: &mut R) -> Result<Slope, String> {
    let (mut a, mut b, mut c, mut d) = (r.f32()?, r.f32()?, r.f32()?, r.f32()?);
    if c == 0.0 { (a, b, c, d) = (0.0, 0.0, 1024.0, 0.0); }
    let (x, y, angle) = (r.i32()? as f64, r.i32()? as f64, r.i32()?);
    r.p += 18;
    let f = |v: f64| v as f32 as f64;
    let p0 = V3 { x, y, z: f((-a * x - b * y - d) / c) };
    let [v1, v2] = slope_axes(a, b, c, angle);
    let add = |v: V3| V3 { x: f(p0.x + v.x), y: f(p0.y + v.y), z: f(p0.z + v.z) };
    Ok(Slope { a, b, c, d, p0, p1: add(v1), p2: add(v2), angle })
}
// bspload.c LoadSlopeInfo's texture axes, with the client's fixed-point helpers (8 fractional bits).
fn long(v: f64) -> i32 { v.trunc() as i64 as i32 }
fn fp_mul(a: f64, b: f64) -> f64 { ((long(a) as i64 * long(b) as i64 + 128) >> 8) as i32 as f64 }
fn mul_div(v: f64, by: f64, div: f64) -> f64 { (long(v) as i64 * long(by) as i64 / long(div) as i64) as i32 as f64 }
fn dbl2fp(v: f64) -> f64 {
    let x = v * 256.0 + 0.5; let r = (x + 0.5).floor();
    (if (x % 1.0).abs() == 0.5 && r % 2.0 != 0.0 { r - 1.0 } else { r }) as i64 as i32 as f64
}
fn cross(a: V3, b: V3) -> V3 { V3 { x: fp_mul(a.y, b.z) - fp_mul(a.z, b.y), y: fp_mul(a.z, b.x) - fp_mul(a.x, b.z), z: fp_mul(a.x, b.y) - fp_mul(a.y, b.x) } }
fn scale(v: V3, new_len: f64) -> V3 {
    let len = dbl2fp(((fp_mul(v.x, v.x) + fp_mul(v.y, v.y) + fp_mul(v.z, v.z)) / 256.0).sqrt());
    if len == 0.0 || len.is_nan() { return v; }
    V3 { x: mul_div(v.x, new_len, len), y: mul_div(v.y, new_len, len), z: mul_div(v.z, new_len, len) }
}
fn slope_axes(a: f64, b: f64, c: f64, angle: i32) -> [V3; 2] {
    let t = (angle & 4095) as f64 * 2.0 * std::f64::consts::PI / 4096.0;
    let normal = V3 { x: a, y: b, z: c };
    let o = V3 { x: (((t.cos() * 65536.0) as i32) >> 6) as f64, y: (((t.sin() * 65536.0) as i32) >> 6) as f64, z: 0.0 };
    let v2 = scale(cross(normal, o), FINENESS);
    [scale(cross(v2, normal), FINENESS), v2]
}
fn height_at(flat: f64, slope: &Option<Slope>, x: f64, y: f64) -> f64 {
    match slope { None => flat, Some(p) => ((-p.a * x.trunc() - p.b * y.trunc() - p.d) / p.c + 0.5).floor() }
}
impl Sector {
    pub fn floor_at(&self, x: f64, y: f64) -> f64 { height_at(self.floor_height, &self.sloped_floor, x, y) }
    pub fn ceiling_at(&self, x: f64, y: f64) -> f64 { height_at(self.ceiling_height, &self.sloped_ceiling, x, y) }
}
/// bspload.c SetWallHeights (the D3D branch for bowties).
pub fn set_wall_heights(w: &mut Wall, sectors: &[Sector]) {
    let get = |n: u16| if n == 0 { None } else { Some(&sectors[n as usize - 1]) };
    let (s1, s2) = match (get(w.pos_sector), get(w.neg_sector)) {
        (None, None) => { (w.z0, w.z1, w.z2, w.z3, w.zz0, w.zz1, w.zz2, w.zz3) = (0.0, 0.0, FINENESS, FINENESS, 0.0, 0.0, FINENESS, FINENESS); return; }
        (Some(s), None) | (None, Some(s)) => {
            (w.z0, w.zz0, w.z2, w.zz2) = (s.floor_at(w.x0, w.y0), s.floor_at(w.x1, w.y1), s.ceiling_at(w.x0, w.y0), s.ceiling_at(w.x1, w.y1));
            (w.z1, w.zz1, w.z3, w.zz3) = (w.z0, w.zz0, w.z2, w.zz2); return;
        }
        (Some(a), Some(b)) => (a, b),
    };
    let (a0, b0, a1, b1) = (s1.floor_at(w.x0, w.y0), s2.floor_at(w.x0, w.y0), s1.floor_at(w.x1, w.y1), s2.floor_at(w.x1, w.y1));
    if a0 > b0 {
        if a1 >= b1 { w.bowtie = 0; (w.z1, w.zz1, w.z0, w.zz0) = (a0, a1, b0, b1); }
        else { w.bowtie = bt::BELOW_POS; (w.z1, w.zz1, w.z0, w.zz0) = (a0, a1, b0, a1); (w.z1_neg, w.zz1_neg, w.z0_neg, w.zz0_neg) = (b0, b1, b0, a1); }
    } else if b1 >= a1 { w.bowtie = 0; (w.z1, w.zz1, w.z0, w.zz0) = (b0, b1, a0, a1); }
    else { w.bowtie = bt::BELOW_NEG; (w.z1, w.zz1, w.z0, w.zz0) = (a0, a1, a0, b1); (w.z1_neg, w.zz1_neg, w.z0_neg, w.zz0_neg) = (b0, b1, a0, b1); }
    let (a0, b0, a1, b1) = (s1.ceiling_at(w.x0, w.y0), s2.ceiling_at(w.x0, w.y0), s1.ceiling_at(w.x1, w.y1), s2.ceiling_at(w.x1, w.y1));
    if a0 > b0 {
        if a1 >= b1 { (w.z3, w.zz3, w.z2, w.zz2) = (a0, a1, b0, b1); }
        else { w.bowtie |= bt::ABOVE_POS; (w.z3, w.zz3, w.z2, w.zz2) = (a0, b1, b0, a1); }
    } else if b1 >= a1 { (w.z3, w.zz3, w.z2, w.zz2) = (b0, b1, a0, a1); }
    else { w.bowtie |= bt::ABOVE_NEG; (w.z3, w.zz3, w.z2, w.zz2) = (b0, a1, a0, b1); }
}
impl Room {
    /// drawbsp.c BSPFindLeafByPoint: the leaf's (1-based) sector at a point.
    pub fn sector_at(&self, x: f64, y: f64) -> Option<u16> {
        let mut i = 0;
        loop {
            match self.nodes.get(i)? {
                Node::Leaf { sector, .. } => return Some(*sector),
                Node::Internal { a, b, c, pos, neg, .. } => {
                    let side = a * x + b * y + c;
                    let next = if side == 0.0 { if *pos != 0 { *pos } else { *neg } } else if side > 0.0 { *pos } else { *neg };
                    if next == 0 { return None; }
                    i = next as usize - 1;
                }
            }
        }
    }
}
/// Every parsed value through one FNV-1a hash, for comparing with the TypeScript parser (`--formats FILE...`).
pub fn digest(r: &Room) -> u32 {
    let mut h = super::Fnv::new();
    for v in [r.version, r.security, r.security_ok as i32, r.width, r.height, r.rows, r.cols, r.things_max.0, r.things_max.1] { h.num(v as f64); }
    for n in &r.nodes { match n {
        Node::Internal { bbox, a, b, c, pos, neg, walls } => { for v in bbox { h.num(*v); } for v in [a, b, c] { h.num(*v as f32 as f64); } h.num(*pos as f64); h.num(*neg as f64); for w in walls { h.num(*w as f64); } }
        Node::Leaf { bbox, sector, points } => { for v in bbox { h.num(*v); } h.num(*sector as f64); for p in points { h.num(p.0); h.num(p.1); } }
    } }
    for w in &r.walls { for v in [w.pos_sidedef as f64, w.neg_sidedef as f64, w.x0, w.y0, w.x1, w.y1, w.length, w.pos_x_offset as f64, w.neg_x_offset as f64, w.pos_y_offset as f64, w.neg_y_offset as f64, w.pos_sector as f64, w.neg_sector as f64,
        w.z0, w.z1, w.z2, w.z3, w.zz0, w.zz1, w.zz2, w.zz3, w.z0_neg, w.z1_neg, w.zz0_neg, w.zz1_neg, w.bowtie as f64, w.separator.0 as f32 as f64, w.separator.1 as f32 as f64, w.separator.2 as f32 as f64] { h.num(v); } }
    for s in &r.sidedefs { for v in [s.server_id as i32, s.normal_type as i32, s.above_type as i32, s.below_type as i32, s.flags, s.animate_speed as i32] { h.num(v as f64); } }
    for s in &r.sectors {
        for v in [s.server_id as f64, s.floor_type as f64, s.ceiling_type as f64, s.tx as f64, s.ty as f64, s.floor_height, s.ceiling_height, s.light as f64, s.flags as f64, s.animate_speed as f64] { h.num(v); }
        for p in [&s.sloped_floor, &s.sloped_ceiling].into_iter().flatten() { for v in [p.a, p.b, p.c, p.d, p.p0.x, p.p0.y, p.p0.z, p.p1.x, p.p1.y, p.p1.z, p.p2.x, p.p2.y, p.p2.z, p.angle as f64] { h.num(v); } }
    }
    h.0
}
