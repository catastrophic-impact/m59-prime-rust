// Map notes (web client annotations.ts, AnnotateDialog.tsx; annotate.c): a right click on either map writes a note on that spot, or opens the one there; up to 20 a
// room. Kept per server and room file in mapnotes.txt next to the binary.
use super::*;
use crate::gfx;
const MOST: usize = 20; const LEN: usize = 99; const HALF: f64 = 1024.0;
const GOLD: u32 = 0xffffd060;
#[derive(Clone, PartialEq)] pub(super) enum Btn { Ok, Delete, Cancel, Body }
struct Note { x: f64, y: f64, text: String }
struct Edit { index: usize, x: f64, y: f64, text: String }
#[derive(Default)] pub(super) struct Notes { owner: String, list: Vec<Note>, edit: Option<Edit>, views: [(i32, i32, f64); 2] }
fn file() -> Option<std::path::PathBuf> { Some(std::env::current_exe().ok()?.parent()?.join("mapnotes.txt")) }
impl Ui {
    pub(super) fn note_editing(&self) -> bool { self.notes.edit.is_some() }
    fn notes_load(&mut self, g: &Game) {
        let owner = format!("{}\t{}", g.conn.s.peer_addr().map_or(String::new(), |a| a.to_string()), g.room_file.to_lowercase());
        if owner == self.notes.owner { return; }
        let text = file().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
        self.notes.list = text.lines().filter_map(|l| {
            let mut f = l.strip_prefix(owner.as_str())?.strip_prefix('\t')?.splitn(3, '\t');
            Some(Note { x: f.next()?.parse().ok()?, y: f.next()?.parse().ok()?, text: f.next()?.to_string() })
        }).take(MOST).collect();
        (self.notes.owner, self.notes.edit) = (owner, None);
    }
    /// the notes on a map just drawn with its middle at (cx, cy) on us, and the one under the pointer named
    pub(super) fn notes_draw(&mut self, fb: &mut Fb, g: &Game, cx: i32, cy: i32, scale: f64, round: bool, inside: &dyn Fn(i32, i32) -> bool) {
        self.notes_load(g);
        self.notes.views[round as usize] = (cx, cy, scale);
        let (px, py) = self.hud.pointer();
        let r = (HALF * scale).max(6.0) as i32;
        let mut named = None;
        for n in &self.notes.list {
            let (x, y) = ((cx as f64 + (n.x - g.x) * scale) as i32, (cy as f64 + (n.y - g.y) * scale) as i32);
            for dy in -r..=r { for dx in -r..=r {
                let d = (dx as f64).hypot(dy as f64);
                if d <= r as f64 && inside(x + dx, y + dy) { fb.dot(x + dx, y + dy, if d > r as f64 - 1.5 { 0xff281400 } else { GOLD }); }
            } }
            if inside(x, y) { fb.text(x - gfx::width("!") / 2, y - 4, "!", 0xff281400); }
            if (px - x).abs() <= r && (py - y).abs() <= r && inside(px, py) { named = Some(n.text.clone()); }
        }
        if let Some(t) = named {
            let w = gfx::width(&t) + 12; let x = (px - w / 2).clamp(2, (fb.w as i32 - w - 2).max(2));
            fb.rect(x, py + 18, w, 20, 0xe0100e0a); fb.text(x + 6, py + 24, &t, TEXT);
        }
    }
    /// a right click on a map; true = it was on one
    pub(super) fn notes_click(&mut self, x: f32, y: f32, g: &mut Game) -> bool {
        let at = self.hits.iter().rev().find(|(b, _)| (b[0]..b[0] + b[2]).contains(&(x as i32)) && (b[1]..b[1] + b[3]).contains(&(y as i32)));
        let Some((b, Hit::Map)) = at else { return false };
        let (cx, cy, scale) = self.notes.views[(b[2] == b[3] && b[2] < 200) as usize];
        if scale <= 0.0 { return true; }
        let (wx, wy) = (g.x + (x as f64 - cx as f64) / scale, g.y + (y as f64 - cy as f64) / scale);
        let reach = HALF.max(6.0 / scale);
        let list = &self.notes.list;
        self.notes.edit = match list.iter().position(|n| (n.x - wx).abs() <= reach && (n.y - wy).abs() <= reach) {
            Some(i) => Some(Edit { index: i, x: list[i].x, y: list[i].y, text: list[i].text.clone() }),
            None if list.len() >= MOST => { g.say_line(format!("You may only have {MOST} map annotations per room.")); None }
            None => Some(Edit { index: list.len(), x: wx, y: wy, text: String::new() }),
        };
        true
    }
    pub(super) fn notes_button(&mut self, b: Btn, g: &mut Game) {
        if b == Btn::Body { return; }
        let Some(mut e) = self.notes.edit.take() else { return };
        if b == Btn::Cancel { return; }
        if b == Btn::Delete { e.text.clear(); }
        let text = e.text.trim().to_string();
        let list = &mut self.notes.list;
        if e.index < list.len() { if text.is_empty() { list.remove(e.index); } else { list[e.index].text = text; } }
        else if !text.is_empty() { list.push(Note { x: e.x, y: e.y, text }); }
        let Some(f) = file() else { return };
        let owner = &self.notes.owner;
        let mut out: String = std::fs::read_to_string(&f).unwrap_or_default().lines().filter(|l| !l.strip_prefix(owner.as_str()).map_or(false, |r| r.starts_with('\t'))).map(|l| format!("{l}\n")).collect();
        for n in list.iter() { out += &format!("{owner}\t{}\t{}\t{}\n", n.x.round(), n.y.round(), n.text); }
        if let Err(e) = std::fs::write(&f, out) { g.say_line(format!("Your map note could not be saved: {e}")); }
    }
    pub(super) fn notes_typed(&mut self, c: char) {
        if let Some(e) = self.notes.edit.as_mut() { if !c.is_control() && e.text.chars().count() < LEN { e.text.push(c); } }
    }
    pub(super) fn notes_key(&mut self, k: K, g: &mut Game) -> bool {
        if self.notes.edit.is_none() { return false; }
        match k {
            K::Escape => self.notes_button(Btn::Cancel, g),
            K::Enter | K::KpEnter => self.notes_button(Btn::Ok, g),
            K::Backspace => { if let Some(e) = self.notes.edit.as_mut() { e.text.pop(); } }
            _ => {}
        }
        true
    }
    pub(super) fn notes_window(&mut self, fb: &mut Fb, sw: i32, sh: i32) {
        let Some(text) = self.notes.edit.as_ref().map(|e| e.text.clone()) else { return };
        // modal
        self.hits.clear();
        let (w, h) = (380.min(sw - 8), 132); let b = [(sw - w) / 2, (sh - h) / 2, w, h];
        Self::frame(fb, b, PANEL); self.hits.push((b, Hit::Note(Btn::Body)));
        fb.title(b[0] + (w - gfx::title_width("Map note")) / 2, b[1] + 12, "Map note", GOLD);
        let f = [b[0] + 16, b[1] + 42, w - 32, 26];
        Self::frame(fb, f, SLOT); fb.text(f[0] + 8, f[1] + 9, gfx::tail(&format!("{text}_"), f[2] - 16), TEXT);
        let bw = (w - 32 - 16) / 3;
        for (i, (label, btn)) in [("OK", Btn::Ok), ("Delete", Btn::Delete), ("Cancel", Btn::Cancel)].into_iter().enumerate() {
            let r = [b[0] + 16 + i as i32 * (bw + 8), b[1] + h - 42, bw, 28];
            Self::frame(fb, r, SLOT); fb.text(r[0] + (bw - gfx::width(label)) / 2, r[1] + 10, label, TEXT); self.hits.push((r, Hit::Note(btn)));
        }
    }
}
