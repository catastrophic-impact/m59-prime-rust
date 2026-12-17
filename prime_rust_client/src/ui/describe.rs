// The description window of our own character (original IDD_DESCRIPTION, web client GameView.tsx description dialog): right click yourself and type
// into the text area; OK saves it for everyone. Other players see the same window without the text area (ui.rs examine). BP_CHANGE_DESCRIPTION.
use super::*;
const GOLD: u32 = 0xffffd060;
/// the longest description we send (the character creator allows the same)
pub(super) const MAX: usize = 1000;
#[derive(Clone, PartialEq)] pub(super) enum Btn { Ok, Cancel, Area }
pub(super) struct Edit { id: u32, text: String }
impl Ui {
    pub(super) fn describe_window(&mut self, fb: &mut Fb, g: &mut Game, sw: i32, sh: i32) {
        let Some(e) = g.examined.as_ref() else { return };
        let (object, fixed) = (e.object.clone(), e.text.strip_suffix(e.desc.as_str()).unwrap_or(&e.text).trim().to_string());
        if self.describe.as_ref().map_or(true, |d| d.id != object.id) { self.describe = Some(Edit { id: object.id, text: e.desc.clone() }); }
        let text = self.describe.as_ref().map(|d| d.text.clone()).unwrap_or_default();
        let w = 460.min(sw - 20); let fixed_lines = gfx::wrap(&fixed, w - 28);
        let h = 130 + fixed_lines.len() as i32 * 15 + 10 + 110 + 44; let b = [(sw - w) / 2, ((sh - h) / 2).max(4), w, h]; let [x, y, _, _] = b;
        Self::frame(fb, b, PANEL); self.hits.push((b, Hit::Panel));
        let name = g.name(object.name);
        fb.title(x + (w - gfx::title_width(&name)) / 2, y + 10, &name, GOLD);
        self.picture(fb, g, object.icon, Some(&object), [x + w / 2 - 45, y + 26, 90, 90]);
        for (i, l) in fixed_lines.iter().enumerate() { fb.text(x + 14, y + 124 + i as i32 * 15, l, TEXT); }
        let ay = y + 124 + fixed_lines.len() as i32 * 15 + 10;
        fb.text(x + 14, ay - 2, "Describe yourself (others see this when they look at you):", DIM);
        let area = [x + 14, ay + 14, w - 28, 96];
        Self::frame(fb, area, PICKED); self.hits.push((area, Hit::Describe(Btn::Area)));
        let lines = gfx::wrap(&format!("{text}_"), area[2] - 14); let fit = 6usize;
        for (i, l) in lines.iter().skip(lines.len().saturating_sub(fit)).enumerate() { fb.text(area[0] + 7, area[1] + 7 + i as i32 * 15, l, TEXT); }
        for (i, (label, hit)) in [("OK", Btn::Ok), ("Cancel", Btn::Cancel)].into_iter().enumerate() {
            let r = [x + w / 2 - 115 + i as i32 * 120, y + h - 36, 110, 26];
            Self::frame(fb, r, SLOT); self.hits.push((r, Hit::Describe(hit)));
            fb.text(r[0] + (110 - gfx::width(label)) / 2, r[1] + 9, label, TEXT);
        }
    }
    pub(super) fn describe_click(&mut self, b: Btn, g: &mut Game) -> Result<(), String> {
        match b {
            Btn::Area => {}
            Btn::Cancel => { self.describe = None; g.examined = None; self.examining = false; }
            Btn::Ok => {
                if let Some(d) = self.describe.take() {
                    let mut m = vec![crate::proto_gen::BP_CHANGE_DESCRIPTION as u8]; m.extend_from_slice(&(d.id & 0x0fff_ffff).to_le_bytes());
                    crate::net::put_str(&mut m, &d.text); g.conn.send(&m)?;
                }
                g.examined = None; self.examining = false; self.note("Your description is changed.".into());
            }
        }
        Ok(())
    }
    pub(super) fn describe_typed(&mut self, c: char) {
        let Some(d) = self.describe.as_mut() else { return };
        if c.is_control() || !c.is_ascii() || d.text.len() >= MAX { return; }
        d.text.push(c);
    }
    /// true = the key was for the window
    pub(super) fn describe_key(&mut self, k: K, g: &mut Game) -> Result<bool, String> {
        let Some(d) = self.describe.as_mut() else { return Ok(false) };
        match k {
            K::Escape => { self.describe = None; g.examined = None; self.examining = false; }
            K::Backspace => { d.text.pop(); }
            K::Enter | K::KpEnter => if d.text.len() < MAX { d.text.push('\n'); },
            _ => {}
        }
        Ok(true)
    }
}
