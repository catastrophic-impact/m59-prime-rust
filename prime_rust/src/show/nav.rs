// A walking grid over an arena for the show's people (web client navGrid.ts): half-square cells, linked where the game's own walk rule lets a body through, split into connected areas
// (the fighting floor is one, the stands others).
use crate::room::{Room, Walker};
use std::{cmp::Reverse, collections::BinaryHeap, rc::Rc};
pub const CELL: f64 = 512.0;
pub type P = (f64, f64);
const DIRS: [(i32, i32); 8] = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)];
pub struct Grid { room: Rc<Room>, cols: i32, rows: i32, links: Vec<u8>, pub area: Vec<u16>, pub closed: Vec<u8> }
impl Grid {
    pub fn new(room: Rc<Room>) -> Grid {
        let (cols, rows) = ((room.max_x / CELL) as i32 + 1, (room.max_y / CELL) as i32 + 1);
        let n = (cols * rows) as usize; let mut links = vec![0u8; n]; let mut w = Walker::new(&room, vec![]);
        for i in 0..n as i32 {
            let (c, r) = (i % cols, i / cols); let (x, y) = (c as f64 * CELL, r as f64 * CELL);
            if room.height(x, y).is_none() { continue; }
            for (d, (dx, dy)) in DIRS.iter().enumerate() {
                let (nc, nr) = (c + dx, r + dy); if nc < 0 || nr < 0 || nc >= cols || nr >= rows { continue; }
                let (tx, ty) = (nc as f64 * CELL, nr as f64 * CELL);
                if room.height(tx, ty).is_some() && w.walk_ok(x, y, tx, ty) && w.walk_ok(tx, ty, x, y) { links[i as usize] |= 1 << d; }
            }
        }
        let mut area = vec![0u16; n]; let mut next = 0;
        for s in 0..n {
            if links[s] == 0 || area[s] != 0 { continue; }
            next += 1; area[s] = next; let mut q = vec![s];
            while let Some(i) = q.pop() {
                for (d, (dx, dy)) in DIRS.iter().enumerate() {
                    if links[i] & (1 << d) == 0 { continue; }
                    let j = (i as i32 + dy * cols + dx) as usize; if area[j] == 0 { area[j] = next; q.push(j); }
                }
            }
        }
        drop(w);
        Grid { room, cols, rows, links, closed: vec![0; n], area }
    }
    pub fn centre(&self, i: usize) -> P { ((i as i32 % self.cols) as f64 * CELL, (i as i32 / self.cols) as f64 * CELL) }
    pub fn cell(&self, p: P) -> Option<usize> {
        let (c, r) = ((p.0 / CELL + 0.5).floor() as i32, (p.1 / CELL + 0.5).floor() as i32);
        (c >= 0 && r >= 0 && c < self.cols && r < self.rows).then_some((r * self.cols + c) as usize)
    }
    pub fn open(&self, i: usize) -> bool { self.links[i] != 0 && self.closed[i] == 0 }
    fn nearest(&self, p: P) -> Option<usize> {
        let (c0, r0) = ((p.0 / CELL + 0.5).floor() as i32, (p.1 / CELL + 0.5).floor() as i32);
        let mut best: Option<(f64, usize)> = None;
        for r in r0 - 4..=r0 + 4 { for c in c0 - 4..=c0 + 4 {
            if c < 0 || r < 0 || c >= self.cols || r >= self.rows { continue; }
            let i = (r * self.cols + c) as usize; if !self.open(i) { continue; }
            let q = self.centre(i); let d = (q.0 - p.0).hypot(q.1 - p.1);
            if best.map_or(true, |b| d < b.0) { best = Some((d, i)); }
        } }
        best.map(|b| b.1)
    }
    pub fn random(&self, r: &mut super::look::Rand, area: u16) -> Option<usize> {
        let cells: Vec<usize> = (0..self.area.len()).filter(|&i| self.area[i] == area && self.open(i)).collect();
        (!cells.is_empty()).then(|| r.pick(&cells))
    }
    /// no closed cell on the way and the walk rule allows it
    pub fn clear(&self, a: P, b: P) -> bool {
        let steps = ((b.0 - a.0).hypot(b.1 - a.1) / (CELL / 3.0)).ceil() as i32;
        for k in 1..steps { let t = k as f64 / steps as f64; match self.cell((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)) { Some(i) if self.open(i) => {}, _ => return false } }
        Walker::new(&self.room, vec![]).walk_ok(a.0, a.1, b.0, b.1)
    }
    pub fn path(&self, from: P, to: P) -> Option<Vec<P>> {
        let (a, b) = (self.nearest(from)?, self.nearest(to)?);
        if self.area[a] != self.area[b] { return None; }
        let h = |i: usize| { let (p, q) = (self.centre(i), self.centre(b)); ((p.0 - q.0).hypot(p.1 - q.1) / CELL * 10.0) as u32 };
        let mut cost = vec![u32::MAX; self.links.len()]; let mut prev = vec![usize::MAX; self.links.len()];
        let mut heap = BinaryHeap::new(); cost[a] = 0; heap.push(Reverse((h(a), a)));
        while let Some(Reverse((f, i))) = heap.pop() {
            if i == b { break; }
            if f > cost[i].saturating_add(h(i)) { continue; }
            for (d, (dx, dy)) in DIRS.iter().enumerate() {
                if self.links[i] & (1 << d) == 0 { continue; }
                let j = (i as i32 + dy * self.cols + dx) as usize; if self.closed[j] != 0 { continue; }
                let c = cost[i] + if d & 1 == 1 { 14 } else { 10 };
                if c < cost[j] { cost[j] = c; prev[j] = i; heap.push(Reverse((c + h(j), j))); }
            }
        }
        if a != b && prev[b] == usize::MAX { return None; }
        let mut pts = vec![]; let mut i = b;
        while i != a { pts.push(self.centre(i)); i = prev[i]; }
        pts.push(from); pts.reverse();
        if self.clear(*pts.last().unwrap(), to) { pts.push(to); }
        // pulled tight: corners are kept only where a straight line won't do
        let mut out = vec![]; let mut i = 0;
        while i + 1 < pts.len() {
            let mut j = (i + 40).min(pts.len() - 1);
            while j > i + 1 && !self.clear(pts[i], pts[j]) { j -= 1; }
            out.push(pts[j]); i = j;
        }
        Some(out)
    }
}
