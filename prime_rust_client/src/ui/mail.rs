// The mail window (web client MailNewsDialogs.tsx, original IDD_MAILREAD and IDD_MAILSEND): the kept messages with the chosen one below, and the window for writing one.
// Opened from the menu or by the chat command "mail". Mail itself is in mail.rs.
use super::*;
use crate::mail as M;
const GOLD: u32 = 0xffffd060; const BAD: u32 = 0xffff6050;
const W: i32 = 640; const H: i32 = 460; const ROWS: usize = 7; const ROW: i32 = 18; const BODY_LINES: usize = 14;
#[derive(Clone, PartialEq)] pub(super) enum Btn { Open, Row(u32), Write, Reply, ReplyAll, Rescan, Delete, Close, Field(u8), Send, Cancel }
#[derive(Default)] pub(super) struct Panel { open: bool, writing: bool, picked: Option<u32>, scroll: i32, text_scroll: i32, to: String, subject: String, body: String, focus: u8 }
impl Ui {
    fn mail_button(&mut self, fb: &mut Fb, b: [i32; 4], label: &str, hit: Btn, on: bool) {
        Self::frame(fb, b, SLOT); if on { self.hits.push((b, Hit::Mail(hit))); }
        let t = gfx::fit(label, b[2] - 4); fb.text(b[0] + (b[2] - gfx::width(t)) / 2, b[1] + (b[3] - 8) / 2, t, if on { TEXT } else { DIM });
    }
    pub(super) fn mail_wants_keys(&self) -> bool { self.mail.open && self.mail.writing }
    /// the window for a new message, for these names (Mail author, Reply)
    pub(super) fn mail_write(&mut self, g: &mut Game, to: &str, subject: &str) {
        (self.mail.open, self.mail.writing, self.mail.to, self.mail.subject, self.mail.body, self.mail.focus) = (true, true, to.to_string(), subject.to_string(), String::new(), 2);
        g.mail.problem = None; g.mail.sent = false;
    }
    fn mail_ask(&mut self, g: &mut Game) -> Result<(), String> { g.mail.info = "Looking for new messages...".into(); g.conn.send(&crate::mail::Mail::ask()) }
    pub(super) fn mail_show(&mut self, g: &mut Game) -> Result<(), String> { self.mail.open = true; self.mail.writing = false; self.mail_ask(g) }
    pub(super) fn mail_window(&mut self, fb: &mut Fb, g: &mut Game, sw: i32, sh: i32) {
        if !self.mail.open { return; }
        let b = [(sw - W) / 2, ((sh - H) / 2).max(0), W, H];
        Self::frame(fb, b, PANEL); self.hits.push((b, Hit::Panel));
        fb.title(b[0] + 12, b[1] + 10, if self.mail.writing { "Write mail" } else { "Mail" }, GOLD);
        fb.text(b[0] + W - 16, b[1] + 12, "x", DIM); self.hits.push(([b[0] + W - 30, b[1], 30, 30], Hit::Mail(Btn::Close)));
        if self.mail.writing { self.mail_compose(fb, g, b); } else { self.mail_read(fb, g, b); }
    }
    fn mail_read(&mut self, fb: &mut Fb, g: &mut Game, b: [i32; 4]) {
        let [x, y, w, h] = b;
        fb.text(x + 130, y + 14, &g.mail.info, DIM);
        let n = g.mail.list.len();
        let shown: Vec<M::Message> = g.mail.list.iter().rev().cloned().collect();
        let picked = self.mail.picked.filter(|p| shown.iter().any(|m| m.num == *p)).or_else(|| shown.first().map(|m| m.num));
        self.mail.scroll = self.mail.scroll.min(n.saturating_sub(ROWS) as i32).max(0);
        let (c1, c2, c3) = (x + 12, x + 60, x + 200); let right = x + w - 12;
        fb.text(c1, y + 36, "#", DIM); fb.text(c2, y + 36, "From", DIM); fb.text(c3, y + 36, "Subject", DIM); fb.text(right - 176, y + 36, "Date", DIM);
        for (i, m) in shown.iter().skip(self.mail.scroll as usize).take(ROWS).enumerate() {
            let r = [x + 8, y + 48 + i as i32 * ROW, w - 16, ROW];
            Self::frame(fb, r, if picked == Some(m.num) { PICKED } else { SLOT }); self.hits.push((r, Hit::Mail(Btn::Row(m.num))));
            fb.text(c1, r[1] + 5, &m.num.to_string(), TEXT);
            fb.text(c2, r[1] + 5, gfx::fit(&m.sender, c3 - c2 - 8), TEXT);
            fb.text(c3, r[1] + 5, gfx::fit(&m.subject, right - 176 - c3 - 8), TEXT);
            fb.text(right - 176, r[1] + 5, gfx::fit(&M::date(m.time), 172), DIM);
        }
        if n == 0 { fb.text(x + 16, y + 52, "No mail kept.", DIM); }
        let top = y + 48 + ROWS as i32 * ROW + 8;
        let area = [x + 8, top, w - 16, y + h - 48 - top];
        Self::frame(fb, area, SLOT);
        let sel = shown.iter().find(|m| Some(m.num) == picked);
        if let Some(m) = sel {
            let mut lines = vec![format!("From: {}", m.sender), format!("To: {}", m.recipients.join(", ")), format!("Subject: {}", m.subject), format!("Date: {}", M::date(m.time)), String::new()];
            lines.extend(gfx::wrap(&m.body, area[2] - 20));
            let fit = ((area[3] - 12) / 14).max(1) as usize;
            self.mail.text_scroll = self.mail.text_scroll.min(lines.len().saturating_sub(fit) as i32).max(0);
            for (i, l) in lines.iter().skip(self.mail.text_scroll as usize).take(fit).enumerate() { fb.text(area[0] + 10, area[1] + 8 + i as i32 * 14, l, TEXT); }
        }
        let by = y + h - 38; let on = sel.is_some();
        for (i, (label, hit, needs)) in [("Write", Btn::Write, false), ("Reply", Btn::Reply, true), ("Reply All", Btn::ReplyAll, true), ("Rescan", Btn::Rescan, false), ("Delete", Btn::Delete, true), ("Close", Btn::Close, false)].into_iter().enumerate() {
            self.mail_button(fb, [x + 8 + i as i32 * 104, by, 100, 28], label, hit, !needs || on);
        }
        self.mail.picked = picked;
    }
    fn mail_field(&mut self, fb: &mut Fb, r: [i32; 4], label: &str, text: &str, n: u8) {
        fb.text(r[0] - 64, r[1] + 9, label, DIM);
        Self::frame(fb, r, if self.mail.focus == n { PICKED } else { SLOT }); self.hits.push((r, Hit::Mail(Btn::Field(n))));
        let s = format!("{text}{}", if self.mail.focus == n { "_" } else { "" }); fb.text(r[0] + 7, r[1] + 9, gfx::tail(&s, r[2] - 14), TEXT);
    }
    fn mail_compose(&mut self, fb: &mut Fb, g: &mut Game, b: [i32; 4]) {
        let [x, y, w, h] = b;
        let (to, subject, body) = (self.mail.to.clone(), self.mail.subject.clone(), self.mail.body.clone());
        self.mail_field(fb, [x + 80, y + 40, w - 92, 28], "To", &to, 0);
        self.mail_field(fb, [x + 80, y + 74, w - 92, 28], "Subject", &subject, 1);
        let area = [x + 8, y + 112, w - 16, h - 112 - 76];
        Self::frame(fb, area, if self.mail.focus == 2 { PICKED } else { SLOT }); self.hits.push((area, Hit::Mail(Btn::Field(2))));
        let cursor = if self.mail.focus == 2 { "_" } else { "" };
        let lines = gfx::wrap(&format!("{body}{cursor}"), area[2] - 20); let fit = ((area[3] - 12) / 14).max(1).min(BODY_LINES as i32 + 4) as usize;
        for (i, l) in lines.iter().skip(lines.len().saturating_sub(fit)).enumerate() { fb.text(area[0] + 10, area[1] + 8 + i as i32 * 14, l, TEXT); }
        let note = self.mail_note(g);
        fb.text(x + 12, y + h - 64, &note.0, note.1);
        self.mail_button(fb, [x + 8, y + h - 38, 100, 28], "Send", Btn::Send, true);
        self.mail_button(fb, [x + 112, y + h - 38, 100, 28], "Cancel", Btn::Cancel, true);
        fb.text(x + 230, y + h - 28, "Tab = next field, commas between names", DIM);
    }
    fn mail_note(&self, g: &Game) -> (String, u32) {
        if let Some(p) = &g.mail.problem { return (p.clone(), BAD); }
        if g.mail.sending.is_some() { return ("Looking up the names...".into(), DIM); }
        (format!("{}/{} letters", self.mail.body.len(), M::MAX_BODY), DIM)
    }
    pub(super) fn mail_click(&mut self, b: Btn, g: &mut Game) -> Result<(), String> {
        match b {
            Btn::Open => self.mail_show(g)?,
            Btn::Close => { self.mail.open = false; self.mail.writing = false; }
            Btn::Row(n) => { self.mail.picked = Some(n); self.mail.text_scroll = 0; }
            Btn::Write => { self.mail.writing = true; (self.mail.to, self.mail.subject, self.mail.body, self.mail.focus) = (String::new(), String::new(), String::new(), 0); g.mail.problem = None; g.mail.sent = false; }
            Btn::Reply | Btn::ReplyAll => if let Some(m) = self.mail.picked.and_then(|p| g.mail.list.iter().find(|m| m.num == p)).cloned() {
                let me = g.mail.owner().to_string();
                self.mail.to = M::reply_names(&m, b == Btn::ReplyAll, &me).join(", "); self.mail.subject = M::reply_subject(&m.subject); self.mail.body.clear(); self.mail.focus = 2;
                self.mail.writing = true; g.mail.problem = None; g.mail.sent = false;
            },
            Btn::Rescan => self.mail_ask(g)?,
            Btn::Delete => if let Some(n) = self.mail.picked { g.mail.delete(n); self.mail.picked = None; },
            Btn::Field(n) => self.mail.focus = n,
            Btn::Cancel => self.mail.writing = false,
            Btn::Send => self.mail_send(g)?,
        }
        Ok(())
    }
    /// mailsend.c: the names are looked up first; the message goes out when each is a player
    fn mail_send(&mut self, g: &mut Game) -> Result<(), String> {
        let names: Vec<String> = self.mail.to.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        g.mail.problem = None;
        if names.is_empty() { g.mail.problem = Some("Write the name of at least one player in To.".into()); self.mail.focus = 0; return Ok(()); }
        if names.len() > M::MAX_RECIPIENTS { g.mail.problem = Some(format!("At most {} names.", M::MAX_RECIPIENTS)); return Ok(()); }
        g.mail.sending = Some((names.clone(), M::outgoing(&self.mail.subject, &self.mail.body)));
        g.conn.send(&crate::mail::Mail::lookup(&names))
    }
    /// the server accepted the message: back to the list
    pub(super) fn mail_tick(&mut self, g: &mut Game) {
        if std::mem::take(&mut g.mail.sent) { self.mail.writing = false; g.mail.info = "Your message was sent.".into(); }
    }
    pub(super) fn mail_typed(&mut self, c: char) {
        if !self.mail.open || !self.mail.writing || c.is_control() || (c as u32) > 255 { return; }
        match self.mail.focus { 0 => if self.mail.to.len() < 200 { self.mail.to.push(c) }, 1 => if self.mail.subject.len() < M::MAX_SUBJECT - 1 { self.mail.subject.push(c) }, _ => if self.mail.body.len() < M::MAX_BODY { self.mail.body.push(c) } }
    }
    /// true = the key was for the mail window
    pub(super) fn mail_key(&mut self, k: K, g: &mut Game) -> Result<bool, String> {
        if !self.mail.open { return Ok(false); }
        if !self.mail.writing { if k == K::Escape { self.mail.open = false; return Ok(true); } return Ok(false); }
        match k {
            K::Escape => self.mail.writing = false,
            K::Tab => self.mail.focus = (self.mail.focus + 1) % 3,
            K::Backspace => { match self.mail.focus { 0 => self.mail.to.pop(), 1 => self.mail.subject.pop(), _ => self.mail.body.pop() }; }
            K::Enter | K::KpEnter => match self.mail.focus { 2 => if self.mail.body.len() < M::MAX_BODY { self.mail.body.push('\n') }, f => self.mail.focus = f + 1 },
            _ => {}
        }
        let _ = g; Ok(true)
    }
    pub(super) fn mail_wheel(&mut self, y: f32, g: &Game) -> bool {
        if !self.mail.open || self.mail.writing { return false; }
        let (_, py) = self.hud.pointer(); let top = ((fbh() - H) / 2).max(0);
        let list = py < top + 48 + ROWS as i32 * ROW + 4;
        if list { self.mail.scroll = (self.mail.scroll - y.signum() as i32).clamp(0, g.mail.list.len().saturating_sub(ROWS) as i32); } else { self.mail.text_scroll = (self.mail.text_scroll - y.signum() as i32).max(0); }
        true
    }
}
fn fbh() -> i32 { 640 }
