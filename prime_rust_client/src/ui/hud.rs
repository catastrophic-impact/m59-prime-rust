// The HUD (web client ModernHud.tsx, ui/MiniMap.tsx): our face with the bars beside it top left, the round minimap top right with the room's name, and the chat box.
// The chat box is dragged by its title and sized by its bottom right corner; where it is stays in chatbox.txt next to the binary, with the window's size then: it keeps its distance to the nearest corner.
use super::*;
use crate::gfx;
const GOLD: u32 = 0xffd6b45a; const RIM: u32 = 0xff3a3222;
const MAP_R: i32 = 84;
const MIN_W: i32 = 220; const MIN_H: i32 = 90; const HEAD: i32 = 18; const LINE: i32 = 15;
#[derive(Clone, Copy)] enum Grab { Move(i32, i32), Size(i32, i32) }
pub(super) struct Hud { chat: Option<Place>, grab: Option<Grab>, scroll: i32, pointer: (i32, i32), screen: (i32, i32), zoom: f64, paper: Option<Option<Vec<u32>>>, rest: Option<Option<Vec<u8>>>, pub(super) typing: Option<String> }
impl Hud {
    pub(super) fn new() -> Hud {
        let saved: Vec<i32> = file().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default().split_whitespace().filter_map(|n| n.parse().ok()).collect();
        Hud { chat: place_of(&saved), grab: None, scroll: 0, pointer: (0, 0), screen: (960, 640), zoom: 1.0, paper: None, rest: None, typing: None }
    }
    pub(super) fn pointer(&self) -> (i32, i32) { self.pointer }
    pub(super) fn screen(&self) -> (i32, i32) { self.screen }
    /// where the chat box is now, kept inside the window
    fn chat_box(&self) -> [i32; 4] {
        let (sw, sh) = self.screen;
        let [x, y, w, h] = self.chat.map_or([8, sh - 54 - 190, 400, 190], |p| p.on(sw, sh));
        let (w, h) = (w.clamp(MIN_W, sw.max(MIN_W)), h.clamp(MIN_H, sh.max(MIN_H)));
        [x.clamp(0, (sw - w).max(0)), y.clamp(0, (sh - h).max(0)), w, h]
    }
}
/// a box somebody put somewhere, and how big the window was then
#[derive(Clone, Copy)] pub(super) struct Place { pub b: [i32; 4], pub screen: (i32, i32) }
impl Place {
    /// where it goes in a window of another size: as far from the nearest edges as it was
    pub(super) fn on(&self, sw: i32, sh: i32) -> [i32; 4] {
        let ([mut x, mut y, w, h], (ow, oh)) = (self.b, self.screen);
        if x > ow - x - w { x += sw - ow; }
        if y > oh - y - h { y += sh - oh; }
        [x, y, w, h]
    }
    pub(super) fn text(&self) -> String { let [x, y, w, h] = self.b; format!("{x} {y} {w} {h} {} {}", self.screen.0, self.screen.1) }
}
pub(super) fn place_of(n: &[i32]) -> Option<Place> {
    match *n { [x, y, w, h, sw, sh] => Some(Place { b: [x, y, w, h], screen: (sw, sh) }), _ => None }
}
fn file() -> Option<std::path::PathBuf> { Some(std::env::current_exe().ok()?.parent()?.join("chatbox.txt")) }
/// mapbkgnd.bmp: 64 x 64, 8 bits with a palette, bottom row first
fn paper(b: &[u8]) -> Option<Vec<u32>> {
    let at = u32::from_le_bytes(b.get(10..14)?.try_into().ok()?) as usize;
    let px = b.get(at..at + 4096)?;
    Some((0..4096).map(|i| { let k = 54 + px[(63 - i / 64) * 64 + i % 64] as usize * 4; 0xff00_0000 | (b[k + 2] as u32) << 16 | (b[k + 1] as u32) << 8 | b[k] as u32 }).collect())
}
/// words in their colours, broken into lines no wider than `px`
fn wrap(line: &[(String, u32)], px: i32) -> Vec<Vec<(char, u32)>> {
    let chars: Vec<(char, u32)> = line.iter().flat_map(|(s, c)| s.chars().map(move |ch| (ch, *c))).collect();
    let (mut out, mut rest) = (vec![], chars.as_slice());
    loop {
        let all: String = rest.iter().map(|c| c.0).collect();
        let per = gfx::fit(&all, px).chars().count().max(1);
        if rest.len() <= per { break; }
        let cut = rest[..=per].iter().rposition(|c| c.0 == ' ').filter(|&i| i > 0);
        let (take, skip) = cut.map_or((per, per), |i| (i, i + 1));
        out.push(rest[..take].to_vec()); rest = &rest[skip..];
    }
    out.push(rest.to_vec()); out
}
/// a small outlined glyph standing on a spot of the map
fn map_glyph(fb: &mut Fb, s: &str, c: u32, x: i32, y: i32) {
    let (tx, ty) = (x - gfx::title_width(s) / 2, y - 7);
    for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] { fb.title(tx + dx, ty + dy, s, 0xff281400); }
    fb.title(tx, ty, s, c);
}
fn dot_colour(mm: u32) -> Option<(u32, f64)> {
    Some(match () {
        _ if mm & 0x1 != 0 => (0xff0000ff, 1.0),      // player
        _ if mm & 0x200 != 0 => (0xff00aaff, 1.0),    // temporarily safe
        _ if mm & 0x2000 != 0 => (0xffffffff, 1.0),   // no PvP
        _ if mm & 0x100 != 0 => (0xff00c800, 1.0),    // our minion
        _ if mm & 0x80 != 0 => (0xff460582, 1.0),     // another's minion
        _ if mm & 0x20 != 0 => (0xffff0000, 1.0),     // monster
        _ if mm & 0x40 != 0 => (0xff000000, 1.0),     // NPC
        _ if mm & 0x1000 != 0 => (0xffedff09, 1.6),   // rare item
        _ if mm & 0x400 != 0 => (0xffa042c2, 2.0),    // miniboss
        _ if mm & 0x800 != 0 => (0xff7f0000, 2.4),    // boss
        _ => return None,
    })
}
impl Ui {
    pub(super) fn zoom_map(&mut self, dir: i32) { self.hud.zoom = (self.hud.zoom * if dir > 0 { 1.25 } else { 0.8 }).clamp(0.5, 8.0); }
    /// the left button went down on the chat box's title or corner
    pub(super) fn grab_chat(&mut self, x: f32, y: f32, size: bool) {
        let b = self.hud.chat_box(); let (x, y) = (x as i32, y as i32);
        self.hud.chat = Some(Place { b, screen: self.hud.screen });
        self.hud.grab = Some(if size { Grab::Size(b[0] + b[2] - x, b[1] + b[3] - y) } else { Grab::Move(x - b[0], y - b[1]) });
    }
    pub(super) fn hud_moved(&mut self, x: f32, y: f32) {
        self.options_moved(x);
        self.quest_moved(x, y);
        let (x, y) = (x as i32, y as i32); self.hud.pointer = (x, y);
        let Some(grab) = self.hud.grab else { return };
        let mut b = self.hud.chat_box();
        match grab { Grab::Move(dx, dy) => (b[0], b[1]) = (x - dx, y - dy), Grab::Size(dx, dy) => (b[2], b[3]) = (x + dx - b[0], y + dy - b[1]) }
        let screen = self.hud.screen;
        self.hud.chat = Some(Place { b, screen }); self.hud.chat = Some(Place { b: self.hud.chat_box(), screen });
    }
    /// true = the chat box was being moved or sized
    pub(super) fn hud_release(&mut self, g: &mut Game) -> bool {
        if self.options_release() || self.quest_release() { return true; }
        if self.hud.grab.take().is_none() { return false; }
        if let (Some(f), Some(b)) = (file(), self.hud.chat) { if let Err(e) = std::fs::write(&f, b.text()) { g.say_line(format!("The chat box's place could not be saved: {e}")); } }
        true
    }
    pub(super) fn chat_wheel(&mut self, y: f32) -> bool {
        let (b, (x, py)) = (self.hud.chat_box(), self.hud.pointer);
        if !matches!(self.hit(x as f32, py as f32), Some(Hit::Chat | Hit::ChatMove | Hit::ChatSize)) || !(b[0]..b[0] + b[2]).contains(&x) { return false; }
        self.hud.scroll = (self.hud.scroll + y.signum() as i32 * 3).max(0); true
    }
    pub(super) fn chat_draw(&mut self, fb: &mut Fb, g: &Game) {
        self.hud.screen = (fb.w as i32, fb.h as i32);
        let b = self.hud.chat_box(); let [x, y, w, h] = b;
        let typing = self.hud.typing.clone();
        fb.rect(x, y, w, h, if typing.is_some() { 0xc0100e0a } else { 0x90100e0a });
        fb.rect(x, y, w, HEAD, 0xc0221f1c);
        for r in [[x, y, w, 1], [x, y + h - 1, w, 1], [x, y, 1, h], [x + w - 1, y, 1, h], [x, y + HEAD, w, 1]] { fb.rect(r[0], r[1], r[2], r[3], gfx::edge()); }
        fb.text(x + 8, y + 5, "Chat", DIM);
        for i in 0..3 { fb.rect(x + w - 22, y + 5 + i * 3, 14, 1, DIM); }
        self.hits.push((b, Hit::Chat)); self.hits.push(([x, y, w, HEAD], Hit::ChatMove));
        let fit = ((h - HEAD - 24) / LINE).max(1) as usize;
        let mut lines: Vec<Vec<(char, u32)>> = vec![];
        for l in &g.chat { lines.extend(wrap(l, w - 16)); }
        self.hud.scroll = self.hud.scroll.min(lines.len().saturating_sub(fit) as i32);
        let end = lines.len() - self.hud.scroll as usize; let start = end.saturating_sub(fit);
        for (row, l) in lines[start..end].iter().enumerate() {
            let mut tx = x + 8;
            for run in l.chunk_by(|a, b| a.1 == b.1) {
                let (s, c): (String, u32) = (run.iter().map(|c| c.0).collect(), run[0].1);
                // the server's darkest colours are made for parchment
                let c = if matches!(c, 0x000000 | 0x0b3b70 | 0x3c3c3c) { 0x9090a0 } else { c | 0x404040 };
                fb.text(tx, y + HEAD + 6 + row as i32 * LINE, &s, 0xff000000 | c);
                tx += gfx::width(&s);
            }
        }
        if self.hud.scroll > 0 { fb.text(x + w - 16, y + h - 32, "v", GOLD); }
        let iy = y + h - 18;
        fb.rect(x + 1, iy, w - 2, 1, gfx::edge());
        match typing {
            Some(t) => { fb.text(x + 8, iy + 6, &format!("{}_", gfx::tail(&t, w - 40)), 0xffffffff); }
            None => fb.text(x + 8, iy + 6, "Press Enter to chat", DIM),
        }
        for i in 0..3 { for j in 0..=i { fb.rect(x + w - 5 - j * 4, y + h - 13 + i * 4, 2, 2, GOLD); } }
        self.hits.push(([x + w - 18, y + h - 18, 18, 18], Hit::ChatSize));
    }
    /// ModernHud.tsx Enchantments: ours in rows under our face, the room's leftwards from the minimap's top; the one under the pointer is named
    pub(super) fn enchantments(&mut self, fb: &mut Fb, g: &Game, sw: i32) {
        let bars = g.stats.get(&1).map_or(0, |l| l.iter().filter(|s| matches!(s.value, StatValue::Bar { .. })).count() as i32);
        let under = 6 + (bars * 20 + 6).max(72) + 4;
        let mut named = None;
        for (room, list) in g.enchants.iter().enumerate() {
            let per = if room == 1 { 7 } else { 9 };
            for (i, o) in list.iter().enumerate() {
                let (col, row) = (i as i32 % per * 29, i as i32 / per * 29);
                let b = if room == 1 { [sw - 2 * MAP_R - 12 - 5 - 32 - col, 23 + row, 26, 26] } else { [6 + col, under + row, 26, 26] };
                Self::frame(fb, b, PANEL);
                self.picture(fb, g, o.icon, Some(o), [b[0] + 2, b[1] + 2, 22, 22]);
                self.hits.push((b, Hit::Enchant(o.id, room == 0)));
                if self.hit(self.hud.pointer.0 as f32, self.hud.pointer.1 as f32) == Some(Hit::Enchant(o.id, room == 0)) { named = Some((g.name(o.name), b)); }
            }
        }
        if let Some((name, b)) = named {
            let w = gfx::width(&name) + 12; let x = b[0].min(sw - w - 2);
            fb.rect(x, b[1] + 30, w, 20, 0xe0100e0a); fb.text(x + 6, b[1] + 36, &name, TEXT);
        }
    }
    /// our face, and the bars beside it
    pub(super) fn unit_frame(&mut self, fb: &mut Fb, g: &Game) {
        let Some(main) = g.stats.get(&1) else { return };
        let mut bars: Vec<_> = main.iter().filter_map(|s| match s.value { StatValue::Bar { value, min, max, current_max } => Some((s.num, s.name, (value, min, max, current_max))), _ => None }).collect();
        bars.sort_by_key(|b| b.0);
        let h = (bars.len() as i32 * 20 + 6).max(72);
        let face = [6, 6, 64, h];
        Self::frame(fb, face, PANEL); self.hits.push((face, Hit::Me));
        if let Some(me) = g.me_info.clone() { self.picture_of(fb, &g.rsc, me.icon, Some(&me), me.look.overlays.len() >= 7, [face[0] + 4, face[1] + 4, 56, h - 8]); }
        let b = [74, 6, 196, h];
        Self::frame(fb, b, PANEL); self.hits.push((b, Hit::Me));
        for (i, (num, name, v)) in bars.into_iter().enumerate() {
            let y = b[1] + 4 + i as i32 * 20;
            self.picture(fb, g, name, None, [b[0] + 4, y, 18, 18]);
            Self::bar(fb, [b[0] + 26, y, 164, 17], v, Some(num));
        }
    }
    /// MiniMap.tsx draw: paper scrolling with us, the room's walls, a dot per thing and our arrow, centred on us, wherever `inside` allows
    fn map_draw(&mut self, fb: &mut Fb, g: &mut Game, b: [i32; 4], round: bool) {
        let assets = &self.assets;
        let paper = self.hud.paper.get_or_insert_with(|| std::fs::read(format!("{assets}/ui/mapbkgnd.bmp")).ok().and_then(|b| paper(&b))).as_ref();
        let room = g.live.as_ref().map(|l| &l.room);
        let scale = room.map_or(0.0, |rm| (b[2] as f64 / rm.width.max(1) as f64).min(b[3] as f64 / rm.height.max(1) as f64) * self.hud.zoom);
        let (cx, cy, r) = (b[0] + b[2] / 2, b[1] + b[3] / 2, b[2] / 2);
        let (px, py) = ((g.x * scale) as i32, (g.y * scale) as i32);
        let inside = |x: i32, y: i32| if round { (x - cx) * (x - cx) + (y - cy) * (y - cy) <= r * r } else { (b[0]..b[0] + b[2]).contains(&x) && (b[1]..b[1] + b[3]).contains(&y) };
        for y in b[1]..=b[1] + b[3] { for x in b[0]..=b[0] + b[2] { if inside(x, y) {
            fb.dot(x, y, paper.map_or(0xffbbbbaa, |p| p[((y - cy + py).rem_euclid(64) * 64 + (x - cx + px).rem_euclid(64)) as usize]));
        } } }
        let to = |x: f64, y: f64| (cx as f64 + (x - g.x) * scale, cy as f64 + (y - g.y) * scale);
        if let Some(rm) = room {
            for w in &rm.walls {
                let side = if w.pos_sidedef != 0 { w.pos_sidedef } else { w.neg_sidedef };
                let Some(sd) = (side as usize).checked_sub(1).and_then(|i| rm.sidedefs.get(i)) else { continue };
                if sd.flags & 8 != 0 { continue; }   // WF_MAP_NEVER
                let ((ax, ay), (bx, by)) = (to(w.x0, w.y0), to(w.x1, w.y1));
                if ax.max(bx) < b[0] as f64 || ax.min(bx) > (b[0] + b[2]) as f64 || ay.max(by) < b[1] as f64 || ay.min(by) > (b[1] + b[3]) as f64 { continue; }
                let n = (bx - ax).abs().max((by - ay).abs()).ceil().max(1.0);
                for i in 0..=n as i32 {
                    let t = i as f64 / n; let (x, y) = ((ax + (bx - ax) * t) as i32, (ay + (by - ay) * t) as i32);
                    if inside(x, y) { fb.dot(x, y, 0xff000000); }
                }
            }
        }
        let size = if round { (256.0 * scale).clamp(1.5, 4.0) } else { (256.0 * scale).max(2.5) };
        let file = g.room_file.clone();
        let none = crate::quests::Way::default();
        let way = if crate::settings::on("questWay") { g.quests.way(&file) } else { &none };
        let to = |x: f64, y: f64| (cx as f64 + (x - g.x) * scale, cy as f64 + (y - g.y) * scale);
        if way.wash {
            for y in b[1]..=b[1] + b[3] { for x in b[0]..=b[0] + b[2] { if inside(x, y) && x >= 0 && y >= 0 && (x as usize) < fb.w && (y as usize) < fb.h {
                let p = &mut fb.px[y as usize * fb.w + x as usize];
                let mix = |s: u32, to: u32| ((*p >> s & 255) * 82 + to * 18) / 100 << s;
                *p = 0xff00_0000 | mix(16, 255) | mix(8, 196) | mix(0, 40);
            } } }
        }
        for t in g.things.values().filter(|t| t.info.id != g.me) {
            let ((ox, oy), mark) = (to(t.x, t.y), crate::quests::marker(t.info.minimap));
            let ring = match mark { Some(crate::quests::Marker::Ring) => Some(crate::quests::GOLD), Some(crate::quests::Marker::Portal) => Some(0xffb060e0), _ => None };
            if let Some(c) = ring {
                let r = 2.4 * size + 1.0;
                for y in (oy - r - 2.0) as i32..=(oy + r + 2.0) as i32 { for x in (ox - r - 2.0) as i32..=(ox + r + 2.0) as i32 {
                    if ((x as f64 - ox).hypot(y as f64 - oy) - r).abs() <= 1.0 && inside(x, y) { fb.dot(x, y, c); }
                } }
            }
            if let Some(crate::quests::Marker::Glyph(s, c)) = mark { if inside(ox as i32, oy as i32) { map_glyph(fb, s, c, ox as i32, oy as i32); continue; } }
            let Some((c, k)) = dot_colour(t.info.minimap) else { continue };
            let d = size * k;
            for y in (oy - d) as i32..=(oy + d) as i32 { for x in (ox - d) as i32..=(ox + d) as i32 {
                if (x as f64 - ox).hypot(y as f64 - oy) <= d && inside(x, y) { fb.dot(x, y, c); }
            } }
        }
        // the way to a tracked quest: a gold chevron on each exit to take, or at the rim toward it
        for m in &way.marks {
            let (wx, wy) = match m {
                crate::quests::Mark::Door(row, col) => ((col - 0.5) * 1024.0, (row - 0.5) * 1024.0),
                crate::quests::Mark::Edge(side) => match (side, room) { ('N', _) => (g.x, 0.0), ('S', Some(rm)) => (g.x, rm.height as f64), ('W', _) => (0.0, g.y), ('E', Some(rm)) => (rm.width as f64, g.y), _ => continue },
            };
            let (mut tx, mut ty) = to(wx, wy);
            let ang = (ty - cy as f64).atan2(tx - cx as f64);
            let (s, c) = ang.sin_cos();
            let far = (tx - cx as f64).hypot(ty - cy as f64);
            let rim = if round { r as f64 - 10.0 } else { ((b[2] as f64 / 2.0 - 12.0) / c.abs()).min((b[3] as f64 / 2.0 - 12.0) / s.abs()) };
            if far > rim { (tx, ty) = (cx as f64 + c * rim, cy as f64 + s * rim); }
            for y in -11..=11 { for x in -11..=11 {
                let (d, side) = (x as f64 * c + y as f64 * s, (-x as f64 * s + y as f64 * c).abs());
                let v = d + side;
                let (px, py) = (tx as i32 + x, ty as i32 + y);
                if side > 8.0 || !inside(px, py) { continue; }
                if (0.0..=4.5).contains(&v) { fb.dot(px, py, crate::quests::GOLD); } else if (-1.5..=6.0).contains(&v) && side <= 7.0 { fb.dot(px, py, 0xff281400); }
            } }
        }
        // friends with a Map marker: a pin whose point is on them
        for t in g.things.values().filter(|t| t.info.flags & PLAYER != 0 && t.info.id != g.me) {
            let name = g.name(t.info.name);
            if !g.friends.is(&name) || !g.friends.prefs(&name).marker { continue; }
            let ((ox, oy), rr) = (to(t.x, t.y), if round { 5.0 } else { (2.2 * size).max(7.0) });
            for y in (oy - 3.0 * rr - 2.0) as i32..=oy as i32 { for x in (ox - rr - 2.0) as i32..=(ox + rr + 2.0) as i32 {
                if !inside(x, y) { continue; }
                let (dx, dy) = (x as f64 - ox, y as f64 - (oy - 2.0 * rr));
                let d = if dy <= rr * 0.7 { dx.hypot(dy) - rr } else { dx.abs() - (oy - y as f64) * 0.55 };
                if d > 1.2 { continue; }
                fb.dot(x, y, if d > 0.0 { 0xff000000 } else if dx.hypot(dy) <= rr * 0.4 { 0xffffffff } else { 0xff3cdc78 });
            } }
        }
        self.notes_draw(fb, g, cx, cy, scale, round, &inside);
        // us: an arrowhead, outlined
        let k = if round { 1.0 } else { (372.0 * scale / 9.0).max(1.0) };
        let a = g.angle as f64 * std::f64::consts::TAU / 4096.0; let (s, c) = a.sin_cos();
        let reach = (12.0 * k) as i32;
        for y in -reach..=reach { for x in -reach..=reach {
            let (d, side) = ((x as f64 * c + y as f64 * s) / k, (-x as f64 * s + y as f64 * c) / k);
            let head = |grow: f64| { let len = 9.0 + grow; d <= len && d >= -6.0 - grow + (6.0 + grow - side.abs()).max(0.0) * 0.45 && side.abs() <= (len - d) * 0.42 };
            if !inside(cx + x, cy + y) { continue; }
            if head(0.0) { fb.dot(cx + x, cy + y, 0xff2040ff); } else if head(1.4 / k) { fb.dot(cx + x, cy + y, 0xff000000); }
        } }
    }
    /// the map over the whole view (GameView.tsx full-map), under the rest of the HUD; a click on it closes it
    pub(super) fn full_map(&mut self, fb: &mut Fb, g: &mut Game) {
        let b = [24, 24, fb.w as i32 - 48, fb.h as i32 - 48];
        if b[2] < 10 || b[3] < 10 { return; }
        fb.rect(b[0], b[1], b[2], b[3], EDGE);
        self.map_draw(fb, g, [b[0] + 3, b[1] + 3, b[2] - 7, b[3] - 7], false);
        self.hits.push((b, Hit::Map));
    }
    /// the round Rest/Stand button on the map's ring (ModernHud.tsx map-tool); rest.bmp holds both states side by side, 24 x 20 each, 8 bits, bottom row first
    fn rest_button(&mut self, fb: &mut Fb, g: &Game, b: [i32; 4]) {
        let assets = &self.assets;
        let bmp = self.hud.rest.get_or_insert_with(|| std::fs::read(format!("{assets}/ui/rest.bmp")).ok().filter(|b| b.len() >= 1078 + 48 * 20));
        let (cx, cy, r) = (b[0] + b[2] / 2, b[1] + b[3] / 2, b[2] as f64 / 2.0);
        for y in b[1]..b[1] + b[3] { for x in b[0]..b[0] + b[2] {
            let d = ((x - cx) as f64).hypot((y - cy) as f64);
            if d <= r { fb.dot(x, y, if d < r - if g.resting { 2.0 } else { 1.0 } { PANEL } else if g.resting { GOLD } else { EDGE }); }
        } }
        if let Some(f) = bmp {
            for y in 0..17 { for x in 0..20 {
                let (sx, sy) = (x * 24 / 20 + if g.resting { 24 } else { 0 }, y * 20 / 17);
                let k = 54 + f[1078 + (19 - sy) * 48 + sx] as usize * 4;
                fb.dot(b[0] + 5 + x as i32, b[1] + 6 + y as i32, 0xff00_0000 | (f[k + 2] as u32) << 16 | (f[k + 1] as u32) << 8 | f[k] as u32);
            } }
        }
        self.hits.push((b, Hit::Rest));
    }
    pub(super) fn minimap(&mut self, fb: &mut Fb, g: &mut Game, sw: i32) {
        let (cx, cy, r) = (sw - MAP_R - 12, MAP_R + 28, MAP_R);
        if !crate::settings::on("dynamicMap") { return self.rest_button(fb, g, [cx - r - 7, cy - r - 7, 30, 30]); }
        self.map_draw(fb, g, [cx - r, cy - r, 2 * r, 2 * r], true);
        for y in cy - r - 5..=cy + r + 5 { for x in cx - r - 5..=cx + r + 5 {
            let d = ((x - cx) as f64).hypot((y - cy) as f64) - r as f64;
            if (0.0..5.0).contains(&d) { fb.dot(x, y, if d < 2.0 { GOLD } else { RIM }); }
        } }
        self.hits.push(([cx - r, cy - r, 2 * r, 2 * r], Hit::Map));
        self.rest_button(fb, g, [cx - r - 7, cy - r - 7, 30, 30]);
        for (label, dir, x) in [("-", -1, cx - r - 4), ("+", 1, cx + r - 20)] {
            let b = [x, cy + r - 20, 24, 24];
            Self::frame(fb, b, PANEL); fb.text(b[0] + (24 - gfx::width(label)) / 2, b[1] + 8, label, TEXT); self.hits.push((b, Hit::Zoom(dir)));
        }
        let name = gfx::fit(&g.room_name, 224);
        if !name.is_empty() {
            let w = gfx::width(name) + 12; let x = (cx - w / 2).min(sw - w - 2);
            fb.rect(x, cy + r + 10, w, 16, 0xa0100e0a); fb.text(x + 6, cy + r + 14, name, TEXT);
        }
    }
}
