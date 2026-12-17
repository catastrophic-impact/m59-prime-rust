// Room triangles batched per grid texture, as the original D3D client builds them. Port of packages/render/src/roomGeometry.ts.
// Client fine coordinates (x east, y south, z up), wound counter-clockwise around the side they are seen from.
use crate::formats::{roo::{self, bt, sf, wf, Room, Sector, Sidedef, Slope, Wall}, Fnv};
#[derive(Clone, Copy)] pub struct TexInfo { pub width: i32, pub height: i32, pub shrink: i32 }
#[derive(Clone, PartialEq)] pub enum Anim { Cycle { period: i32 }, Scroll { period: i32, dx: i32, dy: i32, surface: u8, backwards: bool } }   // surface: 0 wall, 1 floor, 2 ceiling
pub struct Batch { pub texture: u16, pub anim: Option<Anim>, pub group: Option<i32>,
    /// per vertex: x, y, z, s, t, sector light, nx, ny, shaded
    pub verts: Vec<[f64; 9]> }
const F: f64 = 1024.0;
type Info<'a> = &'a dyn Fn(u16) -> Option<TexInfo>;
pub fn build(room: &Room, info: Info) -> Vec<Batch> {
    let mut out = vec![];
    for node in &room.nodes {
        match node {
            roo::Node::Internal { walls, .. } => for &wi in walls {
                let w = &room.walls[wi];
                for kind in 0..3 { if has_height(w, kind) { for side in [1.0, -1.0] { add_wall(room, w, kind, side, info, &mut out); } } }
            },
            roo::Node::Leaf { sector, points, .. } => {
                if *sector == 0 || points.len() < 3 { continue; }
                let s = &room.sectors[*sector as usize - 1];
                add_flat(points, s, false, info, &mut out);
                if s.ceiling_type != 0 { add_flat(points, s, true, info, &mut out); }
            }
        }
    }
    out
}
fn batch(out: &mut Vec<Batch>, texture: u16, anim: Option<Anim>, group: Option<i32>) -> &mut Batch {
    let anim = if group.is_some() { None } else { anim };
    if let Some(i) = out.iter().position(|b| b.texture == texture && b.anim == anim && b.group == group) { return &mut out[i]; }
    out.push(Batch { texture, anim, group, verts: vec![] }); out.last_mut().unwrap()
}
// kind: 0 normal, 1 below, 2 above
fn has_height(w: &Wall, kind: i32) -> bool {
    let s = |v: f64| v as i32 as i16;
    match kind { 0 => s(w.z2) != s(w.z1) || s(w.zz2) != s(w.zz1), 1 => s(w.z1) != s(w.z0) || s(w.zz1) != s(w.zz0), _ => s(w.z3) != s(w.z2) || s(w.zz3) != s(w.zz2) }
}
const SCROLL_DIR: [(i32, i32); 8] = [(0, -1), (-1, -1), (-1, 0), (-1, 1), (0, 1), (1, 1), (1, 0), (1, -1)];
fn wall_anim(sd: &Sidedef) -> Option<Anim> {
    if sd.animate_speed != 0 { return Some(Anim::Cycle { period: 10000 / sd.animate_speed as i32 }); }
    let speed = ((sd.flags & 0xc00) >> 10) as usize; if speed == 0 { return None; }
    let (dx, dy) = SCROLL_DIR[((sd.flags & 0x7000) >> 12) as usize];
    Some(Anim::Scroll { period: [0, 96, 32, 8][speed], dx, dy, surface: 0, backwards: sd.flags & wf::BACKWARDS != 0 })
}
fn sector_anim(s: &Sector, ceiling: bool) -> Option<Anim> {
    if s.animate_speed != 0 { return Some(Anim::Cycle { period: 10000 / s.animate_speed as i32 }); }
    let speed = ((s.flags & 0xc) >> 2) as usize;
    if speed == 0 || s.flags & (if ceiling { sf::SCROLL_CEILING } else { sf::SCROLL_FLOOR }) == 0 { return None; }
    let (dx, dy) = SCROLL_DIR[((s.flags & 0x70) >> 4) as usize];
    Some(Anim::Scroll { period: [0, 12, 6, 2][speed], dx, dy, surface: if ceiling { 2 } else { 1 }, backwards: false })
}
/// D3DRenderWallExtract for one side of one wall section.
fn add_wall(room: &Room, w: &Wall, kind: i32, side: f64, info: Info, out: &mut Vec<Batch>) {
    let pos = side > 0.0;
    let n = if pos { w.pos_sidedef } else { w.neg_sidedef }; if n == 0 { return; }
    let sd = &room.sidedefs[n as usize - 1];
    let tex = [sd.normal_type, sd.below_type, sd.above_type][kind as usize]; if tex == 0 { return; }
    let Some(dib) = info(tex) else { return };
    let sec = if pos { w.pos_sector } else { w.neg_sector };
    let light = if sec != 0 { room.sectors[sec as usize - 1].light } else { 0 };
    let (x_off, y_off) = if pos { (w.pos_x_offset, w.pos_y_offset) } else { (w.neg_x_offset, w.neg_y_offset) };
    // corners: 0 top at the side's start, 1 bottom at start, 2 bottom at end, 3 top at end
    let (x, y) = if pos { ([w.x0, w.x0, w.x1, w.x1], [w.y0, w.y0, w.y1, w.y1]) } else { ([w.x1, w.x1, w.x0, w.x0], [w.y1, w.y1, w.y0, w.y0]) };
    let mut z = match (pos, kind) {
        (true, 0) => [w.z2, w.z1, w.zz1, w.zz2],
        (true, 1) => if w.bowtie & (bt::BELOW_POS | bt::BELOW_NEG) != 0 { [w.z1_neg, w.z0, w.zz0, w.zz1_neg] } else { [w.z1, w.z0, w.zz0, w.zz1] },
        (true, _) => [w.z3, w.z2, w.zz2, w.zz3],
        (false, 0) => [w.zz2, w.zz1, w.z1, w.z2],
        (false, 1) => [w.zz1, w.zz0, w.z0, w.z1],
        (false, _) => [w.zz3, w.zz2, w.z2, w.z3],
    };
    let top_down = match kind { 0 => sd.flags & wf::NORMAL_TOPDOWN != 0, 1 => sd.flags & wf::BELOW_TOPDOWN != 0, _ => sd.flags & wf::ABOVE_BOTTOMUP == 0 };
    let no_vtile = kind == 0 && sd.flags & wf::NO_VTILE != 0;
    let (mut s, mut t) = ([0.0f64; 4], [0.0f64; 4]);
    let (yo, sh) = (y_off as f64, dib.shrink as f64);
    let (inv_w, inv_h, inv_wf) = (1.0 / dib.width as f64, 1.0 / dib.height as f64, 1.0 / (dib.width as f64 * 16.0));   // 16: PETER_FUDGE
    t[0] = x_off as f64 * sh * inv_h; t[1] = t[0];
    t[3] = t[0] + w.length * sh * inv_h; t[2] = t[1] + w.length * sh * inv_h;
    if !top_down {
        let bottom = if z[1] == z[2] { z[1] } else { (z[1].min(z[2]) as i32 & !1023) as f64 };
        s[1] = 1.0 - yo * sh * inv_w; s[2] = s[1];
        if z[1] != z[2] { s[1] -= (z[1] - bottom) * sh * inv_wf; s[2] -= (z[2] - bottom) * sh * inv_wf; }
        s[0] = s[1] - (z[0] - z[1]) * sh * inv_wf; s[3] = s[2] - (z[3] - z[2]) * sh * inv_wf;
    } else {
        let top = if z[0] == z[3] { z[0] } else { ((z[0].max(z[3]) + F - 1.0) as i32 & !1023) as f64 };
        if z[0] != z[3] { s[0] = (top - z[0]) * sh * inv_wf; s[3] = (top - z[3]) * sh * inv_wf; }
        s[0] -= yo * sh * inv_w; s[3] -= yo * sh * inv_w;
        s[1] = s[0] + (z[0] - z[1]) * sh * inv_wf; s[2] = s[3] + (z[3] - z[2]) * sh * inv_wf;
    }
    if sd.flags & wf::BACKWARDS != 0 { t.swap(0, 3); t.swap(1, 2); }
    if no_vtile {
        let or1 = |v: f64| if v == 0.0 { 1.0 } else { v };
        if s[0] < 0.0 { let d = or1(s[1] - s[0]); z[0] -= (z[0] - z[1]) * (-s[0] / d); s[0] = 0.0; }
        if s[3] < 0.0 { let d = or1(s[2] - s[3]); z[3] -= (z[3] - z[2]) * (-s[3] / d); s[3] = 0.0; }
        z[1] -= 16.0; z[2] -= 16.0;
    }
    s[0] += inv_w; s[3] += inv_w; s[1] -= inv_w; s[2] -= inv_w;
    if z[0] == z[1] && z[3] == z[2] { return; }
    let (nx, ny) = (w.separator.0 / F * side, w.separator.1 / F * side);
    let b = batch(out, tex, wall_anim(sd), sd.group);
    let v = |i: usize| [x[i], y[i], z[i], s[i], t[i], light as f64, nx, ny, 1.0];
    push_tri(b, [v(0), v(1), v(2)], [nx, ny, 0.0]);
    push_tri(b, [v(0), v(2), v(3)], [nx, ny, 0.0]);
}
/// D3DRenderFloorExtract / D3DRenderCeilingExtract
fn add_flat(points: &[(f64, f64)], sec: &Sector, ceiling: bool, info: Info, out: &mut Vec<Batch>) {
    let tex = if ceiling { sec.ceiling_type } else { sec.floor_type };
    if tex == 0 || info(tex).is_none() { return; }
    let slope = if ceiling { &sec.sloped_ceiling } else { &sec.sloped_floor };
    let (mut left, mut top) = (0.0f64, 0.0f64);
    match slope {
        Some(p) if !ceiling => (left, top) = (p.p0.x, p.p0.y),
        _ => for p in points { left = left.min(p.0); top = top.min(p.1); },
    }
    let (nx, ny, shaded) = match slope {
        Some(p) => { let l = (p.a * p.a + p.b * p.b + p.c * p.c).sqrt(); let l = if l == 0.0 { 1.0 } else { l }; (p.a / l, p.b / l, 1.0) }
        None => (0.0, 0.0, 0.0),
    };
    let v: Vec<[f64; 9]> = points.iter().map(|&(x, y)| match slope {
        Some(p) => { let z = (-p.a * x - p.b * y - p.d) / p.c; let (s, t) = slope_st(p, x, y, z, sec, ceiling); [x, y, z, s / F, t / F, sec.light as f64, nx, ny, shaded] }
        None => [x, y, if ceiling { sec.ceiling_height } else { sec.floor_height }, ((x - left).abs() - sec.tx as f64) / F, ((y - top).abs() - sec.ty as f64) / F, sec.light as f64, nx, ny, shaded],
    }).collect();
    let b = batch(out, tex, sector_anim(sec, ceiling), sec.group);
    for i in 1..v.len() - 1 { push_tri(b, [v[0], v[i], v[i + 1]], [0.0, 0.0, if ceiling { -1.0 } else { 1.0 }]); }
}
/// texture coordinates on a sloped plane: distances from the slope's own two axes, signed by side
fn slope_st(p: &Slope, x: f64, y: f64, z: f64, sec: &Sector, ceiling: bool) -> (f64, f64) {
    let p0 = p.p0;
    let dist = |q: roo::V3| {
        let (dx, dy, dz) = (q.x - p0.x, q.y - p0.y, q.z - p0.z);
        let mut l = dx * dx + dz * dz + dy * dy; if l == 0.0 { l = 1.0; }
        let u = ((x - p0.x) * dx + (z - p0.z) * dz + (y - p0.y) * dy) / l;
        ((x - (p0.x + u * dx)).powi(2) + (z - (p0.z + u * dz)).powi(2) + (y - (p0.y + u * dy)).powi(2)).sqrt()
    };
    let (mut t, mut s) = (dist(p.p1), dist(p.p2));
    let (tx, ty) = (sec.tx as f64 / 2.0, sec.ty as f64 / 2.0);
    if !ceiling { t += ty; s += tx; }
    let unit = |dx: f64, dy: f64| { let d = dx.hypot(dy); let d = if d == 0.0 { 1.0 } else { d }; (dx / d, dy / d) };
    let (u, v, q) = (unit(p.p1.x - p0.x, p.p1.y - p0.y), unit(p.p2.x - p0.x, p.p2.y - p0.y), unit(x - p0.x, y - p0.y));
    let du = q.0 * u.0 + q.1 * u.1;
    if if ceiling { du < 0.0 } else { du <= 0.0 } { s = -s; }
    if q.0 * v.0 + q.1 * v.1 > 0.0 { t = -t; }
    if ceiling { t -= ty; s -= tx; }
    (s, t)
}
pub fn face_normal(p: &[[f64; 9]]) -> [f64; 3] {
    let (a, c) = ([p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]], [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]]);
    let n = [a[1] * c[2] - a[2] * c[1], a[2] * c[0] - a[0] * c[2], a[0] * c[1] - a[1] * c[0]];
    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt(); let l = if l == 0.0 { 1.0 } else { l };
    n.map(|v| v / l)
}
/// A triangle's vertices as the shader takes them: after the nine of `Batch`, the surface (0 wall, 1 floor, 2 ceiling; the floor and ceiling heights
/// in front of a wall) and the face normal with 1 under open sky (web client roomAo.ts surfaceInfo, roomView.ts skyInfo)
pub fn enrich(room: &Room, t: &[[f64; 9]], texture: u16, land: &crate::critters::Land) -> Vec<[f32; 20]> {
    let n = face_normal(t);
    let kind = if n[2] > 0.5 { 1.0 } else if n[2] < -0.5 { 2.0 } else { 0.0 };
    let wall = kind == 0.0;
    let sector = |x: f64, y: f64| room.sector_at(x, y).filter(|&s| s != 0).map(|s| &room.sectors[s as usize - 1]);
    let (cx, cy) = ((t[0][0] + t[1][0] + t[2][0]) / 3.0, (t[0][1] + t[1][1] + t[2][1]) / 3.0);
    let k = if wall { 16.0 } else { 0.0 };
    let sky = n[2] > -0.5 && sector(cx + n[0] * k, cy + n[1] * k).map_or(false, |s| s.ceiling_type == 0);
    // whether it takes the season, whether it is water and how deep, whether it is grass
    let grass = kind == 1.0 && land.floors.get(&texture).map_or(false, |f| f.0 == "grass");
    let seasonal = kind != 2.0 && land.foliage.contains(&texture) || grass;
    let wet = kind == 1.0 && land.water.contains(&texture);
    let depth = if wet { sector(cx, cy).map_or(0.0, |s| (s.flags & sf::DEPTH_MASK) as f32 / 3.0) } else { 0.0 };
    let fx = [seasonal as i32 as f32, wet as i32 as f32, depth, grass as i32 as f32];
    t.iter().map(|v| {
        let (mut low, mut high) = (0.0, 0.0);
        if wall {
            let (fx, fy) = (v[0] + n[0] * 16.0, v[1] + n[1] * 16.0);
            (low, high) = sector(fx, fy).map_or((-1e6, 1e6), |s| (s.floor_at(fx, fy), s.ceiling_at(fx, fy)));
        }
        let mut o = [0.0f32; 20];
        for i in 0..9 { o[i] = v[i] as f32; }
        o[16..].copy_from_slice(&fx);
        o[9..16].copy_from_slice(&[kind, low as f32, high as f32, n[0] as f32, n[1] as f32, n[2] as f32, sky as i32 as f32]);
        o
    }).collect()
}
fn push_tri(b: &mut Batch, p: [[f64; 9]; 3], facing: [f64; 3]) {
    let (a, c) = ([p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]], [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]]);
    let n = [a[1] * c[2] - a[2] * c[1], a[2] * c[0] - a[0] * c[2], a[0] * c[1] - a[1] * c[0]];
    if n[0].abs() + n[1].abs() + n[2].abs() < 1e-6 { return; }
    let dot = n[0] * facing[0] + n[1] * facing[1] + n[2] * facing[2];
    b.verts.extend(if dot >= 0.0 { [p[0], p[1], p[2]] } else { [p[0], p[2], p[1]] });
}
/// The room's triangles through one hash, for comparing with roomGeometry.ts (`--formats` on a .roo). Every texture pretends to be 64x128, shrink 2.
pub fn digest(room: &Room) -> u32 {
    let mut h = Fnv::new();
    for b in build(room, &|_| Some(TexInfo { width: 64, height: 128, shrink: 2 })) {
        h.num(b.texture as f64); h.num((b.verts.len()) as f64);
        for v in &b.verts { for &x in v { h.num(x as f32 as f64); } }
    }
    h.0
}
