// News (web client session.ts + MailNewsDialogs.tsx, original module/mailnews): looking at a news globe opens its newsgroup. The server sends the index in parts (BP_ARTICLES)
// and one article's text on request (BP_ARTICLE). Nothing is kept here: the server holds the articles.
use crate::{net::put_str, proto_gen as P, wire::R};
use std::collections::HashMap;

/// news.h NEWS_READ, NEWS_POST
pub const READ: u32 = 1; pub const POST: u32 = 2;
#[derive(Clone)] pub struct Group { pub id: u32, pub permission: u32, pub name: String, pub description: String }
#[derive(Clone)] pub struct Article { pub num: u32, pub time: u32, pub poster: String, pub title: String }
#[derive(Default)] pub struct News {
    pub group: Option<Group>, pub articles: Option<Vec<Article>>,
    /// the chosen article's text, with its number (the packet does not carry it); and the number asked for last
    pub text: Option<(u32, String)>, pub asked: Option<u32>, last_part: u32, parts: Vec<Article>,
}
fn send_group(kind: i32, group: u32) -> Vec<u8> { let mut m = vec![kind as u8]; m.extend_from_slice(&(group as u16).to_le_bytes()); m }
impl News {
    /// BP_LOOK_NEWSGROUP: the globe's newsgroup; its index is asked for at once when we may read
    pub fn look(&mut self, r: &mut R, rsc: &HashMap<i32, String>) -> Result<Option<Vec<u8>>, String> {
        let (id, permission) = (r.u16()?, r.u8()?); let o = crate::wire::object(r)?;
        let description = crate::wire::format_message(r.u32()?, r, rsc, 0).unwrap_or_default();
        let name = rsc.get(&(o.name as i32)).cloned().unwrap_or_default();
        *self = News { group: Some(Group { id, permission, name, description }), ..Default::default() };
        Ok(if permission & READ != 0 { Some(send_group(P::BP_REQ_ARTICLES, id)) } else { None })
    }
    /// BP_ARTICLES: parts arrive in order; the index is whole at the last one
    pub fn articles(&mut self, r: &mut R) -> Result<(), String> {
        let (id, part, max, n) = (r.u16()?, r.u8()?, r.u8()?, r.u16()?);
        let list = (0..n).map(|_| Ok(Article { num: r.u32()?, time: r.u32()?, poster: r.string()?, title: r.string()? })).collect::<Result<Vec<_>, String>>()?;
        if part != self.last_part + 1 { self.last_part = 0; return Ok(()); }
        self.last_part = part; if part == 1 { self.parts.clear(); } self.parts.extend(list);
        if part == max && self.group.as_ref().map_or(false, |g| g.id == id) { self.last_part = 0; self.articles = Some(std::mem::take(&mut self.parts)); }
        Ok(())
    }
    pub fn article(&mut self, r: &mut R) -> Result<(), String> { let t = r.string()?.replace("\r\n", "\n"); if let Some(n) = self.asked { self.text = Some((n, t)); } Ok(()) }
    pub fn rescan(&self) -> Option<Vec<u8>> { self.group.as_ref().map(|g| send_group(P::BP_REQ_ARTICLES, g.id)) }
    pub fn request(&mut self, num: u32) -> Option<Vec<u8>> {
        let g = self.group.as_ref()?; self.asked = Some(num);
        let mut m = send_group(P::BP_REQ_ARTICLE, g.id); m.extend_from_slice(&num.to_le_bytes()); Some(m)
    }
    pub fn post(&self, title: &str, text: &str) -> Option<Vec<u8>> {
        let g = self.group.as_ref()?; let mut m = send_group(P::BP_POST_ARTICLE, g.id); put_str(&mut m, title); put_str(&mut m, &text.replace('\n', "\r\n")); Some(m)
    }
    pub fn delete(&self, num: u32) -> Option<Vec<u8>> {
        let g = self.group.as_ref()?; let mut m = send_group(P::BP_DELETE_NEWS, g.id); m.extend_from_slice(&num.to_le_bytes()); Some(m)
    }
}
