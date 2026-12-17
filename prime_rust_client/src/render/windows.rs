// Glass that glows at night (web client packages/render/src/windowMask.ts, ADR 0018): windows.json gives each wall texture's openings in the picture's own pixels;
// a mask of the glass is made once per texture, and the room shader lights it warm at night and lets daylight in by day. A grid texture is stored transposed
// (its stored column is the picture's row), so the mask is made the stored way round and sampled with the texture's own uv.
use std::collections::HashMap;

#[derive(Clone)] pub struct Opening { shape: String, x: [f64; 2], y: [f64; 2], spring: Option<f64> }
pub struct Spec { pub gain: f64, pub openings: Vec<Opening> }

// ---- a small JSON reader (the client has no JSON crate; this file is the only big one it reads)
#[derive(Clone, Debug)] enum J { Num(f64), Str(String), Arr(Vec<J>), Obj(Vec<(String, J)>), Other }
struct P<'a> { b: &'a [u8], i: usize }
impl P<'_> {
    fn ws(&mut self) { while self.i < self.b.len() && self.b[self.i].is_ascii_whitespace() { self.i += 1; } }
    fn val(&mut self) -> Option<J> {
        self.ws();
        match *self.b.get(self.i)? {
            b'{' => { self.i += 1; let mut o = vec![]; loop { self.ws(); if self.b.get(self.i)? == &b'}' { self.i += 1; break; } let J::Str(k) = self.val()? else { return None }; self.ws(); if self.b.get(self.i)? != &b':' { return None; } self.i += 1; o.push((k, self.val()?)); self.ws(); if self.b.get(self.i)? == &b',' { self.i += 1; } } Some(J::Obj(o)) }
            b'[' => { self.i += 1; let mut a = vec![]; loop { self.ws(); if self.b.get(self.i)? == &b']' { self.i += 1; break; } a.push(self.val()?); self.ws(); if self.b.get(self.i)? == &b',' { self.i += 1; } } Some(J::Arr(a)) }
            b'"' => { self.i += 1; let mut s = Vec::new(); while *self.b.get(self.i)? != b'"' { if self.b[self.i] == b'\\' { self.i += 1; match *self.b.get(self.i)? { b'n' => s.push(b'\n'), b'u' => { self.i += 4; s.push(b'?'); } c => s.push(c) } } else { s.push(self.b[self.i]); } self.i += 1; } self.i += 1; Some(J::Str(String::from_utf8_lossy(&s).into())) }
            c if c == b'-' || c.is_ascii_digit() => { let st = self.i; while self.i < self.b.len() && (self.b[self.i] == b'-' || self.b[self.i] == b'+' || self.b[self.i] == b'.' || self.b[self.i] == b'e' || self.b[self.i] == b'E' || self.b[self.i].is_ascii_digit()) { self.i += 1; } std::str::from_utf8(&self.b[st..self.i]).ok()?.parse().ok().map(J::Num) }
            _ => { while self.i < self.b.len() && self.b[self.i].is_ascii_alphabetic() { self.i += 1; } Some(J::Other) }
        }
    }
}
fn get<'a>(o: &'a J, k: &str) -> Option<&'a J> { if let J::Obj(v) = o { v.iter().find(|(n, _)| n == k).map(|(_, v)| v) } else { None } }
fn pair(j: Option<&J>) -> Option<[f64; 2]> { if let Some(J::Arr(a)) = j { if let [J::Num(x), J::Num(y)] = a.as_slice() { return Some([*x, *y]); } } None }

/// windows.json: texture number -> its glass
pub fn load(assets: &str) -> HashMap<u16, Spec> {
    let mut out = HashMap::new();
    let Ok(d) = std::fs::read(format!("{assets}/windows.json")) else { return out };
    let Some(root) = (P { b: &d, i: 0 }).val() else { return out };
    let Some(J::Obj(tex)) = get(&root, "textures") else { return out };
    for (id, t) in tex {
        let (Ok(id), Some(J::Arr(ops))) = (id.parse::<u16>(), get(t, "openings")) else { continue };
        let gain = if let Some(J::Num(g)) = get(t, "gain") { *g } else { 1.0 };
        let openings = ops.iter().filter_map(|o| { let J::Str(shape) = get(o, "shape")? else { return None }; Some(Opening { shape: shape.clone(), x: pair(get(o, "x"))?, y: pair(get(o, "y"))?, spring: if let Some(J::Num(s)) = get(o, "spring") { Some(*s) } else { None } }) }).collect();
        out.insert(id, Spec { gain, openings });
    }
    out
}

type Pt = (f64, f64);
fn arc(cx: f64, cy: f64, r: f64, a0: f64, a1: f64, n: usize) -> Vec<Pt> { (0..=n).map(|i| { let a = a0 + (a1 - a0) * i as f64 / n as f64; (cx + r * a.cos(), cy + r * a.sin()) }).collect() }
/// facades.py opening_outline, in the picture's pixels
fn outline(op: &Opening, seg: usize) -> Vec<Pt> {
    let ([xl, xr], [ya, yb]) = (op.x, op.y);
    if op.shape == "circle" { let (cx, cy, rx, ry) = ((xl + xr) / 2.0, (ya + yb) / 2.0, (xr - xl) / 2.0, (yb - ya) / 2.0); let n = seg * 3; return (0..n).map(|i| { let a = 2.0 * std::f64::consts::PI * i as f64 / n as f64; (cx + rx * a.sin(), cy + ry * a.cos()) }).collect(); }
    let Some(ys) = op.spring.filter(|_| op.shape != "rect") else { return vec![(xl, yb), (xr, yb), (xr, ya), (xl, ya)] };
    if op.shape == "gable" { return vec![(xl, yb), (xr, yb), (xr, ys), ((xl + xr) / 2.0, ya), (xl, ys)]; }
    let (a, h, xm) = ((xr - xl) / 2.0, ys - ya, (xl + xr) / 2.0);
    let mut pts = vec![(xl, yb), (xr, yb), (xr, ys)];
    if op.shape == "round" || h <= 0.0 || (h - a).abs() < 1e-6 {
        let r = if h > 0.0 { (a * a + h * h) / (2.0 * h) } else { a }; let cy = ya + r;
        let start = (ys - cy).atan2(xr - xm); let mut end = (ys - cy).atan2(xl - xm); if end > start { end -= 2.0 * std::f64::consts::PI; }
        let v = arc(xm, cy, r, start, end, seg * 2); pts.extend_from_slice(&v[1..v.len() - 1]);
    } else {
        let r = (a * a + h * h) / (2.0 * a); let cxr = xr - r;
        let v = arc(cxr, ys, r, 0.0, (ya - ys).atan2(xm - cxr), seg); pts.extend_from_slice(&v[1..]);
        let cxl = xl + r; let v = arc(cxl, ys, r, (ya - ys).atan2(xm - cxl), -std::f64::consts::PI, seg); pts.extend_from_slice(&v[1..v.len() - 1]);
    }
    pts.push((xl, ys)); pts
}
fn inside(poly: &[Pt], x: f64, y: f64) -> bool {
    let mut hit = false; let mut j = poly.len() - 1;
    for i in 0..poly.len() { let ((xi, yi), (xj, yj)) = (poly[i], poly[j]); if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi { hit = !hit; } j = i; }
    hit
}
/// the glass mask of a stored bitmap width x height: 255 on glass, softened by a one pixel blur (picture (x, y) is stored (column y, row x))
pub fn mask(openings: &[Opening], width: usize, height: usize) -> Vec<u8> {
    let polys: Vec<Vec<Pt>> = openings.iter().map(|o| outline(o, 8)).collect();
    let mut hard = vec![0u8; width * height];
    for row in 0..height { for col in 0..width { let (px, py) = (row as f64 + 0.5, col as f64 + 0.5); if polys.iter().any(|p| inside(p, px, py)) { hard[row * width + col] = 255; } } }
    let mut out = vec![0u8; width * height];
    for row in 0..height { for col in 0..width {
        let (mut sum, mut n) = (0u32, 0u32);
        for dy in -1i32..=1 { for dx in -1i32..=1 { let (r, c) = (row as i32 + dy, col as i32 + dx); if r < 0 || c < 0 || r >= height as i32 || c >= width as i32 { continue; } sum += hard[r as usize * width + c as usize] as u32; n += 1; } }
        out[row * width + col] = ((sum as f64 / n as f64).round()) as u8;
    } }
    out
}
/// how brightly a texture's glass glows: dark glass more, so every window reads alike (0.04 over the glass's mean linear luminance, between 1 and 4, times the texture's gain)
pub fn gain(mask: &[u8], pixels: &[u8], rgb: &[u8], g: f64) -> f64 {
    let (mut sum, mut n) = (0.0, 0u32); let lin = |v: u8| (v as f64 / 255.0).powf(2.2);
    for (i, &m) in mask.iter().enumerate() { if m <= 127 || pixels[i] == 254 { continue; } let p = pixels[i] as usize * 3; sum += 0.2126 * lin(rgb[p]) + 0.7152 * lin(rgb[p + 1]) + 0.0722 * lin(rgb[p + 2]); n += 1; }
    if n == 0 { return 0.0; }
    (0.04 / (sum / n as f64).max(1e-4)).clamp(1.0, 4.0) * g
}
