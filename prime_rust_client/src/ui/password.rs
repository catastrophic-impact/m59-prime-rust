// Change password (web client Dialogs.tsx PasswordDialog, client.rc IDD_PASSWORD): the old password and the new one twice. The server answers BP_PASSWORD_OK or BP_PASSWORD_NOT_OK.
use super::*;
const GOLD: u32 = 0xffffd060;
/// maindlg.c MINPASSWORD
const MIN: usize = 6;
#[derive(Clone, PartialEq)] pub(super) enum Btn { Field(usize), Ok, Cancel }
#[derive(Default)] pub(super) struct Dialog { fields: [String; 3], focus: usize, message: String, sent: bool }
impl Ui {
    pub(super) fn password_open(&mut self) { (self.password, self.menu) = (Some(Dialog::default()), false); }
    pub(super) fn password_window(&mut self, fb: &mut Fb, g: &mut Game, sw: i32, sh: i32) {
        if let Some(ok) = g.password_answer.take() {
            if let Some(d) = self.password.as_mut().filter(|d| d.sent) {
                d.sent = false;
                if ok { self.new_password = Some(d.fields[1].clone()); self.password = None; self.note("Your password is changed.".into()); }
                else { d.message = "The old password is not right.".into(); }
            }
        }
        let Some(d) = self.password.as_ref() else { return };
        let (fields, focus, message, sent) = (d.fields.clone(), d.focus, d.message.clone(), d.sent);
        let b = [(sw - 420) / 2, (sh - 250) / 2, 420, 250]; let [x, y, w, h] = b;
        Self::frame(fb, b, PANEL); self.hits.push((b, Hit::Panel));
        fb.title(x + 12, y + 10, "Change password", GOLD);
        for (i, label) in ["Old password", "New password", "New password again"].into_iter().enumerate() {
            let yy = y + 42 + i as i32 * 50;
            fb.text(x + 16, yy, label, DIM);
            let r = [x + 16, yy + 14, w - 32, 27];
            Self::frame(fb, r, if focus == i { PICKED } else { SLOT }); self.hits.push((r, Hit::Password(Btn::Field(i))));
            let s = format!("{}{}", "*".repeat(fields[i].len()), if focus == i { "_" } else { "" }); fb.text(r[0] + 7, r[1] + 10, gfx::tail(&s, r[2] - 14), TEXT);
        }
        fb.text(x + 16, y + h - 58, gfx::fit(if sent { "Asking the server..." } else { &message }, w - 32), 0xffff6050);
        for (i, (label, hit)) in [("OK", Btn::Ok), ("Cancel", Btn::Cancel)].into_iter().enumerate() {
            let r = [x + 95 + i as i32 * 120, y + h - 38, 110, 28];
            Self::frame(fb, r, SLOT); self.hits.push((r, Hit::Password(hit)));
            fb.text(r[0] + (110 - gfx::width(label)) / 2, r[1] + 10, label, TEXT);
        }
    }
    pub(super) fn password_click(&mut self, b: Btn, g: &mut Game) -> Result<(), String> {
        let Some(d) = self.password.as_mut() else { return Ok(()) };
        match b {
            Btn::Field(i) => d.focus = i,
            Btn::Cancel => self.password = None,
            Btn::Ok if d.sent => {}
            Btn::Ok => {
                if d.fields[1] != d.fields[2] { d.message = "Type the new password twice, the same both times.".into(); }
                else if d.fields[1].len() < MIN { d.message = format!("The new password needs at least {MIN} characters."); }
                else {
                    let mut m = vec![crate::proto_gen::BP_CHANGE_PASSWORD as u8]; crate::net::put_str(&mut m, &d.fields[0]); crate::net::put_str(&mut m, &d.fields[1]);
                    (d.sent, d.message) = (true, String::new()); g.password_answer = None; g.conn.send(&m)?;
                }
            }
        }
        Ok(())
    }
    pub(super) fn password_typed(&mut self, c: char) {
        let Some(d) = self.password.as_mut().filter(|d| !d.sent) else { return };
        // what the login dialog can type
        if c.is_control() || !c.is_ascii() || d.fields[d.focus].len() >= 30 { return; }
        d.fields[d.focus].push(c);
    }
    /// true = the key was for the dialog
    pub(super) fn password_key(&mut self, k: K, g: &mut Game) -> Result<bool, String> {
        let Some(d) = self.password.as_mut() else { return Ok(false) };
        match k {
            K::Escape => self.password = None,
            K::Tab => d.focus = (d.focus + 1) % 3,
            K::Backspace => { if !d.sent { let f = d.focus; d.fields[f].pop(); } }
            K::Enter | K::KpEnter => if d.focus < 2 { d.focus += 1 } else { self.password_click(Btn::Ok, g)? },
            _ => {}
        }
        Ok(true)
    }
}
