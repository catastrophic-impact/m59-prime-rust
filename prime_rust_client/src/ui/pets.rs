// The Pets tab of the character window (web client PetsPanel.tsx): the kinds as pictures, locked ones showing the health they need; ours with its name.
use super::*;
use crate::pets::{icon, KINDS};
#[derive(Clone, PartialEq)] pub(super) enum Btn { Pick(usize), None, Field }
#[derive(Default)] pub(super) struct Panel { name: String, pub(super) typing: bool }
impl Ui {
    pub(super) fn pets_tab(&mut self, fb: &mut Fb, g: &Game, b: [i32; 4]) {
        let [x, top, w, _] = b;
        let ours = g.pets.of.get(&g.me).cloned();
        let health = g.stats.get(&1).and_then(|l| l.iter().find_map(|s| match s.value { StatValue::Bar { current_max, .. } if s.num == 1 => Some(current_max), _ => None })).unwrap_or(0);
        fb.title(x + 2, top + 6, "Your pet", 0xffffd060);
        match &ours {
            Some(p) => {
                Self::frame(fb, [x, top + 22, 76, 76], SLOT); self.picture(fb, g, icon(p.kind), None, [x + 6, top + 28, 64, 64]);
                fb.text(x + 88, top + 28, KINDS[p.kind].label, TEXT);
                let f = [x + 88, top + 42, w - 88, 26];
                Self::frame(fb, f, SLOT); self.hits.push((f, Hit::Pet(Btn::Field)));
                if self.pets.typing { let s = format!("{}_", self.pets.name); fb.text(f[0] + 7, f[1] + 9, gfx::tail(&s, f[2] - 14), TEXT); }
                else { fb.text(f[0] + 7, f[1] + 9, if p.name.is_empty() { "Give it a name" } else { &p.name }, if p.name.is_empty() { DIM } else { TEXT }); }
                let n = [x + 88, top + 74, 90, 24];
                Self::frame(fb, n, SLOT); self.hits.push((n, Hit::Pet(Btn::None)));
                fb.text(n[0] + (90 - gfx::width("No pet")) / 2, n[1] + 8, "No pet", TEXT);
            }
            None => fb.text(x + 4, top + 34, "No pet. Pick one below.", DIM),
        }
        let y0 = top + 108;
        fb.title(x + 2, y0 + 6, "Choose", 0xffffd060);
        let cw = (w - 8) / 3;
        for (i, k) in KINDS.iter().take(14).enumerate() {
            let r = [x + i as i32 % 3 * (cw + 4), y0 + 24 + i as i32 / 3 * 56, cw, 52];
            let mine = ours.as_ref().map_or(false, |p| p.kind == i);
            let open = health >= k.health || mine;
            Self::frame(fb, r, if mine { PICKED } else { SLOT });
            if open { self.hits.push((r, Hit::Pet(Btn::Pick(i)))); }
            self.picture(fb, g, icon(i), None, [r[0] + (cw - 34) / 2, r[1] + 3, 34, 32]);
            let t = if open { k.label.to_string() } else { format!("{} health", k.health) };
            let t = gfx::fit(&t, cw - 6);
            fb.text(r[0] + (cw - gfx::width(t)) / 2, r[1] + 38, t, if open { TEXT } else { DIM });
        }
    }
    fn pet_set(&self, g: &mut Game, kind: usize, name: &str) -> Result<(), String> {
        let name = name.trim();
        crate::friends::command(&mut g.conn, &format!("pet set {} 0{}{name}", KINDS[kind].key, if name.is_empty() { "" } else { " " }))
    }
    pub(super) fn pet_click(&mut self, b: Btn, g: &mut Game) -> Result<(), String> {
        self.pets.typing = b == Btn::Field;
        let name = g.pets.of.get(&g.me).map_or(String::new(), |p| p.name.clone());
        match b {
            Btn::Pick(k) => self.pet_set(g, k, &name),
            Btn::None => crate::friends::command(&mut g.conn, "pet clear"),
            Btn::Field => { self.pets.name = name; Ok(()) }
        }
    }
    pub(super) fn pet_typed(&mut self, c: char) {
        if self.pets.typing && !c.is_control() && c.is_ascii() && self.pets.name.len() < 16 { self.pets.name.push(c); }
    }
    /// true = the key was for the name field
    pub(super) fn pet_key(&mut self, k: K, g: &mut Game) -> Result<bool, String> {
        if !self.pets.typing { return Ok(false); }
        match k {
            K::Escape => self.pets.typing = false,
            K::Backspace => { self.pets.name.pop(); }
            K::Enter | K::KpEnter => {
                self.pets.typing = false;
                if let Some(kind) = g.pets.of.get(&g.me).map(|p| p.kind) { let name = self.pets.name.clone(); self.pet_set(g, kind, &name)?; }
            }
            _ => {}
        }
        Ok(true)
    }
}
