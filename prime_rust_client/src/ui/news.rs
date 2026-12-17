// The newsgroup window (web client MailNewsDialogs.tsx, original IDD_NEWSREAD and IDD_NEWSPOST): a news globe's description, its articles with the chosen one's text, and the
// window for posting. The globe opens it: the server answers looking at one with BP_LOOK_NEWSGROUP. State is in news.rs.
use super::*;
use crate::{mail as M, news as N};
const GOLD: u32 = 0xffffd060;
const W: i32 = 640; const H: i32 = 460; const ROWS: usize = 6; const ROW: i32 = 18;
#[derive(Clone, PartialEq)] pub(super) enum Btn { Row(u32), Reply, MailAuthor, Post, Rescan, Delete, Close, Field(u8), Send, Cancel }
#[derive(Default)] pub(super) struct Panel { picked: Option<u32>, scroll: i32, text_scroll: i32, pub(super) posting: bool, subject: String, body: String, focus: u8 }
impl Ui {
    fn news_button(&mut self, fb: &mut Fb, b: [i32; 4], label: &str, hit: Btn, on: bool) {
        Self::frame(fb, b, SLOT); if on { self.hits.push((b, Hit::News(hit))); }
        let t = gfx::fit(label, b[2] - 4); fb.text(b[0] + (b[2] - gfx::width(t)) / 2, b[1] + (b[3] - 8) / 2, t, if on { TEXT } else { DIM });
    }
    pub(super) fn news_window(&mut self, fb: &mut Fb, g: &mut Game, sw: i32, sh: i32) {
        let Some(group) = g.news.group.clone() else { return };
        let b = [(sw - W) / 2, ((sh - H) / 2).max(0), W, H]; let [x, y, w, h] = b;
        Self::frame(fb, b, PANEL); self.hits.push((b, Hit::Panel));
        fb.title(x + 12, y + 10, &format!("Newsgroup: {}", group.name), GOLD);
        fb.text(x + w - 16, y + 12, "x", DIM); self.hits.push(([x + w - 30, y, 30, 30], Hit::News(Btn::Close)));
        if self.news.posting { return self.news_compose(fb, b, &group); }
        for (i, l) in gfx::wrap(&group.description, w - 24).iter().take(2).enumerate() { fb.text(x + 12, y + 34 + i as i32 * 14, l, DIM); }
        let can_post = group.permission & N::POST != 0;
        let list = g.news.articles.clone().unwrap_or_default();
        if group.permission & N::READ == 0 { fb.text(x + 16, y + 82, "You may not read this newsgroup.", DIM); }
        else if g.news.articles.is_none() { fb.text(x + 16, y + 82, "Asking for the articles...", DIM); }
        else if list.is_empty() { fb.text(x + 16, y + 82, "No articles.", DIM); }
        let picked = self.news.picked.filter(|p| list.iter().any(|a| a.num == *p)).or_else(|| list.first().map(|a| a.num));
        self.news.scroll = self.news.scroll.clamp(0, list.len().saturating_sub(ROWS) as i32);
        let (c1, right) = (x + 12, x + w - 12); let (c2, c3) = (right - 330, right - 170);
        fb.text(c1, y + 68, "Subject", DIM); fb.text(c2, y + 68, "Author", DIM); fb.text(c3, y + 68, "Date", DIM);
        for (i, a) in list.iter().skip(self.news.scroll as usize).take(ROWS).enumerate() {
            let r = [x + 8, y + 80 + i as i32 * ROW, w - 16, ROW];
            Self::frame(fb, r, if picked == Some(a.num) { PICKED } else { SLOT }); self.hits.push((r, Hit::News(Btn::Row(a.num))));
            fb.text(c1, r[1] + 5, gfx::fit(&a.title, c2 - c1 - 8), TEXT); fb.text(c2, r[1] + 5, gfx::fit(&a.poster, c3 - c2 - 8), TEXT); fb.text(c3, r[1] + 5, gfx::fit(&M::date(a.time), 172), DIM);
        }
        self.news.picked = picked;
        let top = y + 80 + ROWS as i32 * ROW + 8; let area = [x + 8, top, w - 16, y + h - 48 - top];
        Self::frame(fb, area, SLOT);
        let cur = list.iter().find(|a| Some(a.num) == picked).cloned();
        let have = cur.as_ref().map_or(false, |a| g.news.text.as_ref().map_or(false, |t| t.0 == a.num));
        if have {
            let lines = gfx::wrap(&g.news.text.as_ref().unwrap().1, area[2] - 20); let fit = ((area[3] - 12) / 14).max(1) as usize;
            self.news.text_scroll = self.news.text_scroll.clamp(0, lines.len().saturating_sub(fit) as i32);
            for (i, l) in lines.iter().skip(self.news.text_scroll as usize).take(fit).enumerate() { fb.text(area[0] + 10, area[1] + 8 + i as i32 * 14, l, TEXT); }
        }
        let by = y + h - 38;
        for (i, (label, hit, on)) in [("Reply", Btn::Reply, can_post && have), ("Mail author", Btn::MailAuthor, have), ("Post", Btn::Post, can_post), ("Rescan", Btn::Rescan, group.permission & N::READ != 0), ("Delete", Btn::Delete, can_post && cur.is_some()), ("Close", Btn::Close, true)].into_iter().enumerate() {
            self.news_button(fb, [x + 8 + i as i32 * 104, by, 100, 28], label, hit, on);
        }
    }
    fn news_compose(&mut self, fb: &mut Fb, b: [i32; 4], group: &N::Group) {
        let [x, y, w, h] = b;
        fb.text(x + 12, y + 36, &format!("Article in newsgroup {}", group.name), DIM);
        let r = [x + 80, y + 54, w - 92, 28]; fb.text(r[0] - 64, r[1] + 9, "Subject", DIM);
        Self::frame(fb, r, if self.news.focus == 0 { PICKED } else { SLOT }); self.hits.push((r, Hit::News(Btn::Field(0))));
        let s = format!("{}{}", self.news.subject, if self.news.focus == 0 { "_" } else { "" }); fb.text(r[0] + 7, r[1] + 9, gfx::tail(&s, r[2] - 14), TEXT);
        let area = [x + 8, y + 92, w - 16, h - 92 - 56];
        Self::frame(fb, area, if self.news.focus == 1 { PICKED } else { SLOT }); self.hits.push((area, Hit::News(Btn::Field(1))));
        let lines = gfx::wrap(&format!("{}{}", self.news.body, if self.news.focus == 1 { "_" } else { "" }), area[2] - 20); let fit = ((area[3] - 12) / 14).max(1) as usize;
        for (i, l) in lines.iter().skip(lines.len().saturating_sub(fit)).enumerate() { fb.text(area[0] + 10, area[1] + 8 + i as i32 * 14, l, TEXT); }
        self.news_button(fb, [x + 8, y + h - 38, 100, 28], "Post", Btn::Send, !self.news.body.is_empty());
        self.news_button(fb, [x + 112, y + h - 38, 100, 28], "Cancel", Btn::Cancel, true);
        fb.text(x + 230, y + h - 28, &format!("Tab = next field   {}/{} letters", self.news.body.len(), M::MAX_BODY), DIM);
    }
    /// each time the chosen article changes, its text is asked for
    pub(super) fn news_tick(&mut self, g: &mut Game) -> Result<(), String> {
        if g.news.group.is_none() { self.news = Default::default(); return Ok(()); }
        if let Some(n) = self.news.picked { if g.news.asked != Some(n) && g.news.articles.is_some() { if let Some(m) = g.news.request(n) { g.conn.send(&m)?; } } }
        Ok(())
    }
    pub(super) fn news_click(&mut self, b: Btn, g: &mut Game) -> Result<(), String> {
        let send = |g: &mut Game, m: Option<Vec<u8>>| -> Result<(), String> { match m { Some(m) => g.conn.send(&m), None => Ok(()) } };
        let cur = self.news.picked.and_then(|n| g.news.articles.as_ref()?.iter().find(|a| a.num == n).cloned());
        match b {
            Btn::Row(n) => { self.news.picked = Some(n); self.news.text_scroll = 0; }
            Btn::Close => { g.news.group = None; self.news = Default::default(); }
            Btn::Post => { self.news.posting = true; (self.news.subject, self.news.body, self.news.focus) = (String::new(), String::new(), 0); }
            Btn::Reply => if let Some(a) = cur { self.news.posting = true; (self.news.subject, self.news.body, self.news.focus) = (M::reply_subject(&a.title), String::new(), 1); },
            Btn::MailAuthor => if let Some(a) = cur { self.mail_write(g, &a.poster, &M::reply_subject(&a.title)); },
            Btn::Rescan => { g.news.articles = None; send(g, g.news.rescan())?; }
            Btn::Delete => if let Some(a) = cur { send(g, g.news.delete(a.num))?; self.news.picked = None; g.news.articles = None; send(g, g.news.rescan())?; },
            Btn::Field(n) => self.news.focus = n,
            Btn::Cancel => self.news.posting = false,
            Btn::Send => { send(g, g.news.post(&self.news.subject, &self.news.body))?; self.news.posting = false; g.news.articles = None; send(g, g.news.rescan())?; }
        }
        Ok(())
    }
    pub(super) fn news_typed(&mut self, c: char) {
        if !self.news.posting || c.is_control() || (c as u32) > 255 { return; }
        if self.news.focus == 0 { if self.news.subject.len() < M::MAX_SUBJECT - 1 { self.news.subject.push(c); } } else if self.news.body.len() < M::MAX_BODY { self.news.body.push(c); }
    }
    /// true = the key was for the newsgroup window
    pub(super) fn news_key(&mut self, k: K, g: &mut Game) -> bool {
        if g.news.group.is_none() { return false; }
        if !self.news.posting { if k == K::Escape { g.news.group = None; self.news = Default::default(); return true; } return false; }
        match k {
            K::Escape => self.news.posting = false,
            K::Tab => self.news.focus = 1 - self.news.focus,
            K::Backspace => { if self.news.focus == 0 { self.news.subject.pop(); } else { self.news.body.pop(); } }
            K::Enter | K::KpEnter => if self.news.focus == 0 { self.news.focus = 1 } else if self.news.body.len() < M::MAX_BODY { self.news.body.push('\n') },
            _ => {}
        }
        true
    }
    pub(super) fn news_wheel(&mut self, y: f32, g: &Game) -> bool {
        let Some(n) = g.news.articles.as_ref().map(|a| a.len()).or(g.news.group.as_ref().map(|_| 0)) else { return false };
        if self.news.posting { return true; }
        let (_, py) = self.hud.pointer();
        if py < ((640 - H) / 2).max(0) + 80 + ROWS as i32 * ROW + 4 { self.news.scroll = (self.news.scroll - y.signum() as i32).clamp(0, n.saturating_sub(ROWS) as i32); } else { self.news.text_scroll = (self.news.text_scroll - y.signum() as i32).max(0); }
        true
    }
}
