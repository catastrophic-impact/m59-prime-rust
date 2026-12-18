// The server's path finding (port of prime_next/src/path.ts = patch 0075 roofile.c BSPFindPathStep with the grid planner, FPWalk, AvoidEntered; patch 0074 body radius).
// A per-room grid of 1/8-square cells holds which of the 8 neighbours a body can walk to by the player's own walk rule (room.rs Walker::walk_ok); A* runs over those links and the answer is the
// FARTHEST point of the way that can be walked to in a straight line. The grid files use the same name and format as the TS engine's cache (`<room>.<cols>x<rows>.grid`, one link byte per cell), so both can share a cache dir.
use crate::room::{Room, Walker};
use std::collections::HashMap;
use std::rc::Rc;

const CELL: f64 = 128.0; const MAX_CELLS: usize = 1_500_000; const MAX_EXPAND: usize = 900_000; const GOAL_RADIUS: f64 = 1536.0;
const DC: [i64; 8] = [1, 1, 0, -1, -1, -1, 0, 1]; const DR: [i64; 8] = [0, 1, 1, 1, 0, -1, -1, -1];
fn big_of(roo: f64) -> i64 { ((roo / 16.0).trunc() / 64.0).trunc() as i64 + 1 }   // ROOCOORDTOGRIDBIG
fn js_round(x: f64) -> f64 { (x + 0.5).floor() }

pub struct Door { pub row: i32, pub col: i32, pub lrow: i32, pub lcol: i32 }
/// what the planner needs of a Kod room (rd = its room data number: doors are kept per Kod room, grids per room model): its model, size in squares, file name (cache key) and the bodies that block (newest first: object id, x, y)
pub struct Place<'a> { pub rd: usize, pub room: &'a Rc<Room>, pub rows: i32, pub cols: i32, pub file: &'a str, pub blockers: &'a [(i32, f64, f64)] }

#[derive(Clone)] struct Waypoint { rd: usize, gx: f64, gy: f64, x: f64, y: f64 }
pub struct Grid { version: u32, ncols: usize, nrows: usize, links: Vec<u8>, g: Vec<f32>, parent: Vec<i32>, stamp: Vec<u32>, closed: Vec<u8>, cur: u32 }
#[derive(Clone)] pub struct PlannerState { avoid: Vec<(i64, i64)>, no_way: HashMap<String, f64>, wp: HashMap<i32, Waypoint> }
pub struct Pathing {
    pub body_radius: f64, pub avoid: Vec<(i64, i64)>, pub cache_dir: Option<String>, pub log: Vec<String>,
    pub mob_planner: bool, pub now_ms: f64, no_way: HashMap<String, f64>, wp: HashMap<i32, Waypoint>,   // now_ms: the clock of the no-way memory (a test sets it)
    pub grids: HashMap<usize, Option<Grid>>, pub doors: HashMap<usize, Vec<Door>>,   // by room data number
}
fn key(r: &Rc<Room>) -> usize { Rc::as_ptr(r) as usize }
/// which of its 8 neighbours a body in cell (c, r) can walk to
fn cell_links(w: &mut Walker, c: usize, r: usize, ncols: usize, nrows: usize) -> u8 {
    let (ax, ay) = ((c as f64 + 0.5) * CELL, (r as f64 + 0.5) * CELL); let mut m = 0u8;
    for kk in 0..8 {
        let (nc, nr) = (c as i64 + DC[kk], r as i64 + DR[kk]); if nc < 0 || nr < 0 || nc >= ncols as i64 || nr >= nrows as i64 { continue; }
        let (bx, by) = ((nc as f64 + 0.5) * CELL, (nr as f64 + 0.5) * CELL);
        if (w.block_free((ax / 256.0).floor() as i64, (ay / 256.0).floor() as i64) && w.block_free((bx / 256.0).floor() as i64, (by / 256.0).floor() as i64)) || w.walk_ok(ax, ay, bx, by) { m |= 1 << kk; }
    }
    m
}
impl Grid {
    /// a door or lift moved since the links were made (or they come from the file's cache): redo the cells around every sector that ever moved
    fn sync(&mut self, room: &Room) {
        if self.version == room.version { return; }
        let mut w = Walker::new(room, vec![]);
        let cell = |v: f64, n: usize| ((v / CELL).floor().max(0.0) as usize).min(n - 1);
        for b in &room.moved {
            for r in cell(b[1] - 1024.0, self.nrows)..=cell(b[3] + 1024.0, self.nrows) { for c in cell(b[0] - 1024.0, self.ncols)..=cell(b[2] + 1024.0, self.ncols) { self.links[r * self.ncols + c] = cell_links(&mut w, c, r, self.ncols, self.nrows); } }
        }
        self.version = room.version;
    }
}

impl Pathing {
    pub fn save_state(&self) -> PlannerState { PlannerState { avoid: self.avoid.clone(), no_way: self.no_way.clone(), wp: self.wp.clone() } }
    pub fn restore_state(&mut self, s: &PlannerState) { self.avoid = s.avoid.clone(); self.no_way = s.no_way.clone(); self.wp = s.wp.clone(); }
    pub fn new(cache_dir: Option<String>) -> Self { Pathing { body_radius: 768.0, avoid: vec![], cache_dir, log: vec![], mob_planner: true, now_ms: 0.0, no_way: HashMap::new(), wp: HashMap::new(), grids: HashMap::new(), doors: HashMap::new() } }
    fn avoid_entered(&self, sx: f64, sy: f64, ex: f64, ey: f64) -> bool {
        if self.avoid.is_empty() { return false; }
        let (er, ec) = (big_of(ey), big_of(ex)); if er == big_of(sy) && ec == big_of(sx) { return false; }
        self.avoid.iter().any(|&(r, c)| r == er && c == ec)
    }
    fn point_avoided(&self, x: f64, y: f64) -> bool { let (r, c) = (big_of(y), big_of(x)); self.avoid.iter().any(|&(ar, ac)| ar == r && ac == c) }

    /// roofile.c BSPCanMoveInRoom: the player's own walk, a door square entered, then every other body (blocker circle of body_radius)
    pub fn can_move(&self, p: &Place, sx: f64, sy: f64, ex: f64, ey: f64, obj: i32, bodies: bool, check_room: bool) -> bool {
        if (sx - ex).abs() < 1e-5 && (sy - ey).abs() < 1e-5 { return true; }
        if check_room && !Walker::new(p.room, vec![]).walk_ok(sx, sy, ex, ey) { return false; }
        if self.avoid_entered(sx, sy, ex, ey) { return false; }
        if !bodies { return true; }
        let r = self.body_radius; let (dx, dy) = (ex - sx, ey - sy);
        for b in p.blockers {
            if b.0 == obj { continue; }
            let (fx, fy) = (sx - b.1, sy - b.2);
            if fx * fx + fy * fy <= r * r { if (ex - b.1).powi(2) + (ey - b.2).powi(2) <= fx * fx + fy * fy { return false; } continue; }
            let (a, bb, c) = (dx * dx + dy * dy, 2.0 * (fx * dx + fy * dy), fx * fx + fy * fy - r * r); let (div, disc) = (2.0 * a, bb * bb - 4.0 * a * c);
            if disc < 0.0 || div.abs() < 1e-5 { continue; }
            let sq = disc.sqrt(); let (t1, t2) = ((-bb - sq) / div, (-bb + sq) / div);
            if (0.0..=1.0).contains(&t1) || (0.0..=1.0).contains(&t2) { return false; }
        }
        true
    }

    /// FPWalk: exactly the walker's steps (PlayerBot.PathStep): integer Kod fine units, the larger axis moves 16 per step; every step must be allowed
    pub fn walk(&self, p: &Place, ax0: f64, ay0: f64, bx0: f64, by0: f64, obj: i32) -> bool {
        let (mut ax, mut ay) = (js_round(ax0 / 16.0), js_round(ay0 / 16.0)); let (bx, by) = (js_round(bx0 / 16.0), js_round(by0 / 16.0));
        let (mut px, mut py) = (ax0, ay0);
        for _ in 0..4000 {
            let (dx, dy) = (bx - ax, by - ay); let dist = dx.abs().max(dy.abs()); if dist == 0.0 { return true; }
            let (nx, ny) = if dist <= 16.0 { (bx, by) } else { (ax + (dx * 16.0 / dist).trunc(), ay + (dy * 16.0 / dist).trunc()) };
            if !self.can_move(p, px, py, nx * 16.0, ny * 16.0, obj, true, true) { return false; }
            px = nx * 16.0; py = ny * 16.0; ax = nx; ay = ny;
            if nx == bx && ny == by { return true; }
        }
        false
    }

    /// roofile.c BSPGetStepTowards: one 16-fine-unit step from S towards E (monsters, bots on foot). flags carries ESTATE_AVOIDING 0x4000 / ESTATE_CLOCKWISE 0x8000 / MSTATE_MOVE_OUTSIDE_BSP 0x100000 between calls.
    /// A mob follows its cached planner waypoint (the goal itself when a straight walk exists); "no way" answers are remembered for 3 s. Returns (x, y, flags).
    pub fn step_towards(&mut self, p: &Place, rng: &mut crate::rng::Rng, sx: f64, sy: f64, ex: f64, ey: f64, flags: i32, obj: i32) -> Option<(f64, f64, i32)> {
        let outside = flags & 0x100000 != 0; let mut flags = flags & !0x100000;
        let rnd = |v: f64| if v < 0.0 { -js_round(-v) } else { js_round(v) };
        let (mut sex, mut sey) = (ex - sx, ey - sy); let len = sex.hypot(sey);
        if len.abs() < 1e-5 { return Some((ex, ey, flags & !0xc000)); }
        let scale = (1.0 / len) * 256.0; sex *= scale; sey *= scale;
        if !outside && self.mob_planner {
            let key = format!("{}:{},{}:{},{}", p.file, (ex / 512.0).trunc(), (ey / 512.0).trunc(), (sx / 4096.0).trunc(), (sy / 4096.0).trunc()); let now = self.now_ms;
            if self.no_way.get(&key).copied().unwrap_or(0.0) < now {
                let mut w: Option<(f64, f64)> = None;
                let cached = self.wp.get(&obj).filter(|c| c.rd == p.rd && (c.gx - ex).hypot(c.gy - ey) < 512.0 && (c.x - sx).hypot(c.y - sy) > 300.0).map(|c| (c.x, c.y));
                if let Some((cx, cy)) = cached.filter(|&(cx, cy)| self.walk(p, sx, sy, cx, cy, obj)) { w = Some((cx, cy)); }
                else {
                    w = self.find_step(p, sx, sy, ex, ey, obj, 192.0);
                    if w.is_none() {
                        let near = self.find_step(p, sx, sy, ex, ey, obj, GOAL_RADIUS);
                        match near { Some(n) if (n.0 - ex).hypot(n.1 - ey) > 1.0 => w = Some(n), Some(_) => return None, None => {} }
                    }
                    match w { Some((x, y)) => { if self.wp.len() > 5000 { self.wp.clear(); } self.wp.insert(obj, Waypoint { rd: p.rd, gx: ex, gy: ey, x, y }); } None => { self.wp.remove(&obj); } }
                }
                match w {
                    None => { if self.no_way.len() > 4000 { self.no_way.clear(); } self.no_way.insert(key, now + 3000.0); }
                    Some((wx0, wy0)) => {
                        let (wx, wy) = (wx0 - sx, wy0 - sy); let wl = wx.hypot(wy);
                        if wl > 1e-5 { for l in [256.0, 128.0, 64.0, 32.0, 16.0] {
                            let (x, y) = (rnd((sx + wx / wl * l) / 16.0) * 16.0, rnd((sy + wy / wl * l) / 16.0) * 16.0);
                            if self.can_move(p, sx, sy, x, y, obj, true, true) { return Some((x, y, flags & !0xc000)); }
                        } }
                    }
                }
            }
        }
        let try_step = |me: &Self, vx: f64, vy: f64| -> Option<(f64, f64)> { let (x, y) = (rnd((sx + vx) / 16.0) * 16.0, rnd((sy + vy) / 16.0) * 16.0); if me.can_move(p, sx, sy, x, y, obj, true, !outside) { Some((x, y)) } else { None } };
        if let Some((x, y)) = try_step(self, sex, sey) { return Some((x, y, flags & !0xc000)); }
        let mut is_left = flags & 0x8000 != 0;
        if flags & 0x4000 == 0 { is_left = rng.rand() % 2 == 1; }
        for _ in 0..2 {
            let ang = (if is_left { -1.0 } else { 1.0 }) * 0.5 * (std::f64::consts::PI / 4.0); let (mut vx, mut vy) = (sex, sey);
            for _ in 0..6 {
                let (cs, sn, px) = (ang.cos(), ang.sin(), vx); vx = px * cs - vy * sn; vy = px * sn + vy * cs;
                if let Some((x, y)) = try_step(self, vx, vy) { return Some((x, y, if is_left { flags | 0x4000 | 0x8000 } else { (flags | 0x4000) & !0x8000 })); }
            }
            flags |= 0x4000; if is_left { flags &= !0x8000; } else { flags |= 0x8000; } is_left = !is_left;
        }
        None
    }
    /// roofile.c BSPExplainMove: the verdict of can_move with the reason: 0 allowed, 1 the walk refuses, 2 a body (o1 = object, o2/o3 = position), 4 a door square entered (o1, o2 = row, col)
    pub fn explain(&self, p: &Place, sx: f64, sy: f64, ex: f64, ey: f64, obj: i32) -> [i32; 5] {
        if (sx - ex).abs() < 1e-5 && (sy - ey).abs() < 1e-5 { return [0; 5]; }
        if !Walker::new(p.room, vec![]).walk_ok(sx, sy, ex, ey) { return [1, 0, 0, 0, 0]; }
        if self.avoid_entered(sx, sy, ex, ey) { return [4, big_of(ey) as i32, big_of(ex) as i32, 0, 0]; }
        let r = self.body_radius; let (dx, dy) = (ex - sx, ey - sy);
        for b in p.blockers {
            if b.0 == obj { continue; }
            let (fx, fy) = (sx - b.1, sy - b.2); let mut hit = false;
            if fx * fx + fy * fy <= r * r { hit = (ex - b.1).powi(2) + (ey - b.2).powi(2) <= fx * fx + fy * fy; }
            else { let (a, bb, c) = (dx * dx + dy * dy, 2.0 * (fx * dx + fy * dy), fx * fx + fy * fy - r * r); let (div, disc) = (2.0 * a, bb * bb - 4.0 * a * c);
                if disc >= 0.0 && div.abs() >= 1e-5 { let sq = disc.sqrt(); let (t1, t2) = ((-bb - sq) / div, (-bb + sq) / div); hit = (0.0..=1.0).contains(&t1) || (0.0..=1.0).contains(&t2); } }
            if hit { return [2, b.0, b.1.trunc() as i32, b.2.trunc() as i32, 0]; }
        }
        [0; 5]
    }
    fn grid(&mut self, p: &Place) -> bool {
        let k = key(p.room); if let Some(g) = self.grids.get_mut(&k) { if let Some(g) = g.as_mut() { g.sync(p.room); } return g.is_some(); }
        let (ncols, nrows) = (((p.cols as f64 * 1024.0) / CELL).trunc() as usize + 1, ((p.rows as f64 * 1024.0) / CELL).trunc() as usize + 1);
        if ncols <= 1 || nrows <= 1 || ncols * nrows > MAX_CELLS { self.grids.insert(k, None); return false; }
        let total = ncols * nrows; let mut links = vec![0u8; total]; let t0 = std::time::Instant::now();
        let cache_file = self.cache_dir.as_ref().map(|d| format!("{d}/{}.{ncols}x{nrows}.grid", p.file.to_lowercase()));
        let mut cached = false;
        if let Some(f) = &cache_file { if let Ok(b) = std::fs::read(f) { if b.len() == total { links.copy_from_slice(&b); cached = true; } } }
        if !cached {
            let mut w = Walker::new(p.room, vec![]);
            for r in 0..nrows { for c in 0..ncols { links[r * ncols + c] = cell_links(&mut w, c, r, ncols, nrows); } }
            if let Some(d) = &self.cache_dir { let _ = std::fs::create_dir_all(d); }   // a missing cache folder meant EVERY room grid was rebuilt on the game thread (seconds of lag) and never saved
            if let Some(f) = cache_file.as_ref().filter(|_| p.room.version == 0) { let _ = std::fs::write(format!("{f}.tmp"), &links).and_then(|_| std::fs::rename(format!("{f}.tmp"), f)); }
        }
        self.log.push(format!("path grid: {} {ncols} x {nrows} cells {}", p.file, if cached { "from the cache".into() } else { format!("built in {} ms", t0.elapsed().as_millis()) }));
        let mut grid = Grid { version: if cached { 0 } else { p.room.version }, ncols, nrows, links, g: vec![0.0; total], parent: vec![-1; total], stamp: vec![0; total], closed: vec![0; total], cur: 0 };
        grid.sync(p.room);
        self.grids.insert(k, Some(grid)); true
    }

    /// BSPFindPathStep: a straight walk, else the grid search. Returns the next point to walk to (the farthest straight-walkable point of the way) or None (no way / no grid)
    /// every grid cell the planner can reach from (sx, sy) (ROO units): the start is the nearest cell reachable by a straight walk (as `search`), links are the grid's, plus the room's own door squares -> landing cells
    /// returns (ncols, nrows, reached) or None (no grid: room too big) ; Some with start=false when no cell can be walked to from the point
    pub fn flood(&mut self, p: &Place, sx: f64, sy: f64) -> Option<(usize, usize, bool, Vec<bool>)> {
        if !self.grid(p) { return None; }
        let k = key(p.room); let gr = self.grids.remove(&k).unwrap().unwrap();
        let (ncols, nrows) = (gr.ncols, gr.nrows);
        let cx = |cell: usize| ((cell % ncols) as f64 + 0.5) * CELL; let cy = |cell: usize| ((cell / ncols) as f64 + 0.5) * CELL;
        let cell_of = |x: f64, y: f64| -> (usize, usize) { ((ncols as f64 - 1.0).min(0f64.max((x / CELL).trunc())) as usize, (nrows as f64 - 1.0).min(0f64.max((y / CELL).trunc())) as usize) };
        let (sc, sr) = cell_of(sx, sy); let mut start: i64 = -1; let mut best_d = 1e30;
        for dr in -2i64..=2 { for dc in -2i64..=2 {
            let (c, r) = (sc as i64 + dc, sr as i64 + dr); if c < 0 || r < 0 || c >= ncols as i64 || r >= nrows as i64 { continue; }
            let cell = r as usize * ncols + c as usize; let dd = (cx(cell) - sx).powi(2) + (cy(cell) - sy).powi(2);
            if dd < best_d && (dd < 1.0 || self.walk(p, sx, sy, cx(cell), cy(cell), -1)) { best_d = dd; start = cell as i64; }
        } }
        let mut seen = vec![false; ncols * nrows];
        if start < 0 { self.grids.insert(k, Some(gr)); return Some((ncols, nrows, false, seen)); }
        let mut door_at: HashMap<usize, usize> = HashMap::new();
        if let Some(ds) = self.doors.get(&p.rd) { for dr in ds {
            let lc = cell_of((dr.lcol as f64 - 0.5) * 1024.0, (dr.lrow as f64 - 0.5) * 1024.0); let land = lc.1 * ncols + lc.0;
            let mut y = (dr.row - 1) as f64 * 1024.0 + CELL / 2.0; while y < dr.row as f64 * 1024.0 { let mut x = (dr.col - 1) as f64 * 1024.0 + CELL / 2.0; while x < dr.col as f64 * 1024.0 { let cc = cell_of(x, y); door_at.insert(cc.1 * ncols + cc.0, land); x += CELL; } y += CELL; }
        } }
        let mut stack = vec![start as usize]; seen[start as usize] = true;
        while let Some(c) = stack.pop() {
            if let Some(&dl) = door_at.get(&c) { if !seen[dl] { seen[dl] = true; stack.push(dl); } }
            let (col, row, m) = ((c % ncols) as i64, (c / ncols) as i64, gr.links[c]);
            for kk in 0..8 { if m & (1 << kk) == 0 { continue; } let nb = ((row + DR[kk]) * ncols as i64 + (col + DC[kk])) as usize; if !seen[nb] { seen[nb] = true; stack.push(nb); } }
        }
        self.grids.insert(k, Some(gr)); Some((ncols, nrows, true, seen))
    }
    pub fn find_step(&mut self, p: &Place, sx: f64, sy: f64, ex: f64, ey: f64, obj: i32, goal_radius: f64) -> Option<(f64, f64)> {
        if self.walk(p, sx, sy, ex, ey, obj) { return Some((ex, ey)); }
        if !self.grid(p) { return None; }
        let k = key(p.room); let mut gr = self.grids.remove(&k).unwrap().unwrap();
        let out = self.search(p, &mut gr, k, sx, sy, ex, ey, obj, goal_radius);
        self.grids.insert(k, Some(gr)); out
    }
    #[allow(clippy::too_many_arguments)]
    fn search(&self, p: &Place, gr: &mut Grid, k: usize, sx: f64, sy: f64, ex: f64, ey: f64, obj: i32, goal_radius: f64) -> Option<(f64, f64)> {
        let (ncols, nrows) = (gr.ncols, gr.nrows);
        let cx = |cell: usize| ((cell % ncols) as f64 + 0.5) * CELL; let cy = |cell: usize| ((cell / ncols) as f64 + 0.5) * CELL;
        let cell_of = |x: f64, y: f64| -> (usize, usize) { ((ncols as f64 - 1.0).min(0f64.max((x / CELL).trunc())) as usize, (nrows as f64 - 1.0).min(0f64.max((y / CELL).trunc())) as usize) };
        let (sc, sr) = cell_of(sx, sy); let mut start: i64 = -1; let mut best_d = 1e30;
        for dr in -2i64..=2 { for dc in -2i64..=2 {
            let (c, r) = (sc as i64 + dc, sr as i64 + dr); if c < 0 || r < 0 || c >= ncols as i64 || r >= nrows as i64 { continue; }
            let cell = r as usize * ncols + c as usize; let dd = (cx(cell) - sx).powi(2) + (cy(cell) - sy).powi(2);
            if dd < best_d && (dd < 1.0 || self.walk(p, sx, sy, cx(cell), cy(cell), obj)) { best_d = dd; start = cell as i64; }
        } }
        if start < 0 { return None; }
        gr.cur = gr.cur.wrapping_add(1); if gr.cur == 0xffffffff || gr.cur == 0 { gr.stamp.fill(0); gr.cur = 1; }
        let cur = gr.cur;
        macro_rules! touch { ($c:expr) => {{ let c = $c; if gr.stamp[c] != cur { gr.stamp[c] = cur; gr.g[c] = 1e30; gr.parent[c] = -1; gr.closed[c] = 0; } }}; }
        let h = |c: usize| (cx(c) - ex).hypot(cy(c) - ey);
        let mut heap: Vec<(f64, usize)> = vec![];
        fn push(heap: &mut Vec<(f64, usize)>, f: f64, cell: usize) { heap.push((f, cell)); let mut i = heap.len() - 1; while i > 0 { let p = (i - 1) >> 1; if heap[p].0 <= heap[i].0 { break; } heap.swap(p, i); i = p; } }
        fn pop(heap: &mut Vec<(f64, usize)>) -> (f64, usize) { let top = heap[0]; let last = heap.pop().unwrap(); if !heap.is_empty() { heap[0] = last; let mut i = 0; loop { let mut m = i; let (l, r) = (2 * i + 1, 2 * i + 2); if l < heap.len() && heap[l].0 < heap[m].0 { m = l; } if r < heap.len() && heap[r].0 < heap[m].0 { m = r; } if m == i { break; } heap.swap(m, i); i = m; } } top }
        let mut door_at: HashMap<usize, usize> = HashMap::new();
        if let Some(ds) = self.doors.get(&p.rd) { for dr in ds {
            let lc = cell_of((dr.lcol as f64 - 0.5) * 1024.0, (dr.lrow as f64 - 0.5) * 1024.0); let land = lc.1 * ncols + lc.0;
            let mut y = (dr.row - 1) as f64 * 1024.0 + CELL / 2.0; while y < dr.row as f64 * 1024.0 { let mut x = (dr.col - 1) as f64 * 1024.0 + CELL / 2.0; while x < dr.col as f64 * 1024.0 { let cc = cell_of(x, y); door_at.insert(cc.1 * ncols + cc.0, land); x += CELL; } y += CELL; }
        } }
        let start = start as usize; touch!(start); gr.g[start] = 0.0; push(&mut heap, h(start), start);
        let t0 = std::time::Instant::now(); let mut found: i64 = -1; let mut expanded = 0usize;
        while !heap.is_empty() {
            let c = pop(&mut heap).1; if gr.closed[c] != 0 { continue; } gr.closed[c] = 1; expanded += 1;
            if (cx(c) - ex).powi(2) + (cy(c) - ey).powi(2) <= goal_radius * goal_radius { found = c as i64; break; }
            if expanded >= MAX_EXPAND || ((expanded & 1023) == 0 && t0.elapsed().as_millis() > 250) { break; }
            if let Some(&dl) = door_at.get(&c) { touch!(dl); if gr.closed[dl] == 0 { let ng = gr.g[c] + 256.0; if ng < gr.g[dl] { gr.g[dl] = ng; gr.parent[dl] = c as i32; push(&mut heap, ng as f64 + h(dl), dl); } } }
            let (col, row, m) = ((c % ncols) as i64, (c / ncols) as i64, gr.links[c]); let avoiding_here = !self.avoid.is_empty() && self.point_avoided(cx(c), cy(c));
            for kk in 0..8 {
                if m & (1 << kk) == 0 { continue; }
                let nb = ((row + DR[kk]) * ncols as i64 + (col + DC[kk])) as usize; touch!(nb); if gr.closed[nb] != 0 { continue; }
                if !self.avoid.is_empty() && self.point_avoided(cx(nb), cy(nb)) && !avoiding_here { continue; }
                let ng = gr.g[c] + if kk & 1 != 0 { 181.0 } else { 128.0 };
                if ng < gr.g[nb] { gr.g[nb] = ng; gr.parent[nb] = c as i32; push(&mut heap, ng as f64 + h(nb), nb); }
            }
        }
        if found < 0 { return None; }
        let mut way: Vec<usize> = vec![]; let mut c = found as i64; while c != -1 && way.len() < ncols * nrows { way.push(c as usize); c = gr.parent[c as usize] as i64; }
        let mut pt = if way.len() > 1 { (cx(way[way.len() - 2]), cy(way[way.len() - 2])) } else { (ex, ey) };
        let mut lim = 0usize; for i in (1..way.len()).rev() { if door_at.get(&way[i]) == Some(&way[i - 1]) { lim = i; break; } }
        if lim > 0 {
            pt = (cx(way[lim]), cy(way[lim]));
            if !self.walk(p, sx, sy, pt.0, pt.1, obj) {
                let q = if way.len() > lim + 1 { lim + 1 } else { lim }; pt = (cx(way[q]), cy(way[q]));
                for i in lim..way.len() - 1 { if self.walk(p, sx, sy, cx(way[i]), cy(way[i]), obj) { pt = (cx(way[i]), cy(way[i])); break; } }
            }
            return Some(pt);
        }
        for i in 0..way.len().saturating_sub(1) { if self.walk(p, sx, sy, cx(way[i]), cy(way[i]), obj) { pt = (cx(way[i]), cy(way[i])); break; } }
        Some(pt)
    }
}
pub const DEFAULT_GOAL_RADIUS: f64 = GOAL_RADIUS;

/// roofile.c BSPGetRandomPoint: a point inside the things box, on a floor with a texture, 768 away from every blocker; X is drawn first, as in C. Returns the Kod (row, col, finerow, finecol).
pub fn random_point(p: &Place, rng: &mut crate::rng::Rng, attempts: i32) -> Option<(i32, i32, i32, i32)> {
    for _ in 0..attempts {
        let fx = (((rng.rand() as f64) / 2147483647.0) as f32 as f64 * p.room.max_x) as f32; let fy = (((rng.rand() as f64) / 2147483647.0) as f32 as f64 * p.room.max_y) as f32;
        let (x, y) = (js_round((fx as f64 * 0.0625) as f32 as f64) * 16.0, js_round((fy as f64 * 0.0625) as f32 as f64) * 16.0);
        let Some(h) = p.room.height(x, y) else { continue }; if h.3.floor_type == 0 { continue; }
        if p.blockers.iter().any(|b| (x - b.1).powi(2) + (y - b.2).powi(2) < 768.0 * 768.0) { continue; }
        let (kx, ky) = ((x / 16.0).trunc() as i32, (y / 16.0).trunc() as i32);
        return Some((ky / 64 + 1, kx / 64 + 1, ky % 64, kx % 64));
    }
    None
}
#[cfg(test)]
mod door_tests {
    use super::*;
    /// the Tos death arena's entrance door (sector server id 1): closed it blocks, opened it must not, for the walk and for the planner's grid
    #[test]
    fn opened_door_is_walkable() {
        let file = "tosarena_death.roo";
        let bytes = std::fs::read(format!("{}/{file}", std::env::var("M59_ASSETS").unwrap_or(format!("{}/src/prime_work/assets", std::env::var("HOME").unwrap())))).unwrap();
        let dir = std::env::temp_dir().join(format!("prime-doortest-{}", std::process::id())); let _ = std::fs::remove_dir_all(&dir);
        let cache = Some(dir.to_string_lossy().to_string());
        let mut room = Rc::new(crate::room::parse(&bytes).unwrap());
        let (s, e) = ((24.05 * 1024.0, 11.2 * 1024.0), (24.05 * 1024.0, 7.9 * 1024.0));
        let probe = |pa: &mut Pathing, room: &Rc<Room>| {
            let p = Place { rd: 0, room, rows: 24, cols: 25, file, blockers: &[] };
            let (nc, _, _, seen) = pa.flood(&p, s.0, s.1).unwrap();
            (pa.walk(&p, s.0, s.1, e.0, e.1, 0), seen[(e.1 / CELL) as usize * nc + (e.0 / CELL) as usize])
        };
        let mut pa = Pathing::new(cache.clone());
        let closed = probe(&mut pa, &room);
        Rc::make_mut(&mut room).move_sector(1, 4, 120);
        let open = probe(&mut pa, &room);
        let from_disk = probe(&mut Pathing::new(cache), &room);
        Rc::make_mut(&mut room).move_sector(1, 4, 200);
        let shut_again = probe(&mut pa, &room);
        let _ = std::fs::remove_dir_all(&dir);
        println!("(walk, grid) closed {closed:?} open {open:?} open+disk cache {from_disk:?} shut again {shut_again:?}");
        assert!(!closed.0); assert_eq!(open, (true, true)); assert_eq!(from_disk, (true, true)); assert_eq!(shut_again, closed);
    }
}
