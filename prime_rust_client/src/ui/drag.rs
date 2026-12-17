// Dragging with the left button (web client: Sidebar.tsx, CharacterWindow.tsx, GameView.tsx onDrop, gameScene.ts onDragEnd): a bag item onto another takes its
// place, onto the bag's empty space goes last, onto the doll is put on; a worn one onto the bag comes off; either onto the view is dropped or put into the
// chest there; a thing close by in the view dragged onto the inventory is picked up, a chest looked inside.
use super::*;
const SLOP: f32 = 5.0;
#[derive(Clone, Copy)] pub(super) enum From { Bag(u32), View(u32), Spell(u32), Skill(u32), Slot(usize) }
pub(super) struct Drag { from: From, start: (f32, f32), at: (f32, f32), moving: bool }
impl Drag { pub(super) fn new(from: From, x: f32, y: f32) -> Drag { Drag { from, start: (x, y), at: (x, y), moving: false } } }
impl Ui {
    /// the left button went down in the view; true = on several things to get, and the list is open
    pub(super) fn press_view(&mut self, x: f32, y: f32, g: &Game, picks: &[(u32, [f32; 4], f32)]) -> bool {
        let close = |id: u32| g.things.get(&id).map_or(false, |t| t.info.flags & (GETTABLE | CONTAINER) != 0 && t.info.flags & PLAYER == 0 && (t.x - g.x).hypot(t.y - g.y) <= CLOSE);
        let near: Vec<u32> = picks.iter().filter(|(id, b, _)| close(*id) && x >= b[0] && x <= b[2] && y >= b[1] && y <= b[3]).map(|p| p.0).collect();
        match near[..] {
            [] => false,
            [id] => { self.drag = Some(Drag::new(From::View(id), x, y)); false }
            _ => { self.open_get(near.iter().map(|id| g.things[id].info.clone()).collect()); true }
        }
    }
    pub fn moved(&mut self, x: f32, y: f32) {
        self.hud_moved(x, y);
        if let Some(d) = self.drag.as_mut() { d.at = (x, y); d.moving |= (x - d.start.0).hypot(y - d.start.1) > SLOP; }
    }
    pub fn release(&mut self, x: f32, y: f32, g: &mut Game, picks: &[(u32, [f32; 4], f32)]) -> Result<(), String> {
        self.moved(x, y);
        if self.hud_release(g) { return Ok(()); }
        let Some(d) = self.drag.take() else { return Ok(()) };
        // a slot let go where it was pressed is a click on it
        if !d.moving { return if let From::Slot(i) = d.from { self.hotbar_use(g, i) } else { Ok(()) }; }
        self.last_click = None; self.view_click = None;
        let over = self.hit(x, y);
        if let Some(Hit::Slot(i)) = over { self.hotbar_drop(g, i, d.from); return Ok(()); }
        match d.from {
            From::Spell(_) | From::Skill(_) | From::Slot(_) => Ok(()),
            From::View(id) => {
                let inventory = self.open && self.tab == 0 && matches!(over, Some(Hit::Panel | Hit::Bag | Hit::Doll | Hit::Item(_) | Hit::Worn(_)));
                let Some(f) = g.things.get(&id).map(|t| t.info.flags).filter(|_| inventory) else { return Ok(()) };
                if f & CONTAINER != 0 && f & GETTABLE == 0 { g.look_inside(id) } else { g.pick_up(id) }
            }
            From::Bag(id) => {
                let Some(o) = g.inventory.iter().find(|o| o.id == id).cloned() else { return Ok(()) };
                let worn = g.in_use.contains(&id);
                // what the paper doll shows is taken off by a drop on the bag, not moved
                match over {
                    Some(Hit::Item(_) | Hit::Bag) if worn => g.use_item(id),
                    Some(Hit::Item(other)) => g.move_item(id, other),
                    Some(Hit::Bag) => match g.inventory.last().map(|l| l.id) { Some(l) => g.move_item(id, l), None => Ok(()) },
                    Some(Hit::Doll | Hit::Worn(_)) if !worn => g.use_item(id),
                    Some(_) => Ok(()),
                    None => {
                        let chest = Self::pick(g, x, y, picks).filter(|t| g.things.get(t).map_or(false, |t| t.info.flags & CONTAINER != 0 && t.info.flags & PLAYER == 0 && (t.x - g.x).hypot(t.y - g.y) <= CLOSE));
                        match (chest, o.amount) {
                            (Some(c), a) => g.put(id, a, c),
                            (None, Some(n)) if n > 1 => { self.amount = Some((id, n, String::new())); Ok(()) }
                            (None, a) => g.drop_item(id, a),
                        }
                    }
                }
            }
        }
    }
    pub(super) fn drag_draw(&mut self, fb: &mut Fb, g: &Game) {
        let Some(d) = self.drag.as_ref().filter(|d| d.moving) else { return };
        let ((x, y), from) = (d.at, d.from);
        let (From::Bag(id) | From::View(id)) = from else {
            if let Some(icon) = self.drag_icon(g, from) { self.picture(fb, g, icon, None, [x as i32 - 18, y as i32 - 18, 36, 36]); }
            return;
        };
        let Some(o) = g.inventory.iter().find(|o| o.id == id).cloned().or_else(|| g.things.get(&id).map(|t| t.info.clone())) else { return };
        self.picture(fb, g, o.icon, Some(&o), [x as i32 - 18, y as i32 - 18, 36, 36]);
    }
}
