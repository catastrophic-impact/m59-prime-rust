// Mail (web client mailbox.ts + session.ts + MailNewsDialogs.tsx, original module/mailnews): the server hands each new message over once (BP_MAIL) and forgets it when we say
// we have it (BP_DELETE_MAIL). We keep ours in mail-<character>.txt next to the binary and tell the server only once the file is written.
use crate::{net::put_str, proto_gen as P, wire::R};
use std::collections::HashMap;

/// Kod's time is Unix time less this (blakserv ccode.c C_GetTime)
const KOD_TIME_BASE: i64 = 1760000000;
pub const MAX_SUBJECT: usize = 50; pub const MAX_RECIPIENTS: usize = 20; pub const MAX_BODY: usize = 4096;

#[derive(Clone, Default)] pub struct Message { pub num: u32, pub sender: String, pub recipients: Vec<String>, pub subject: String, pub time: u32, pub body: String }
#[derive(Default)] pub struct Mail {
    /// the kept messages, oldest first; the window shows them newest first
    pub list: Vec<Message>, owner: String,
    /// IDC_MAILINFO: what the last ask for mail found
    pub info: String,
    /// recipients' names waiting for the server to say who they are, with the text to send once it has
    pub sending: Option<(Vec<String>, String)>,
    /// a problem to show in the compose window
    pub problem: Option<String>, pub sent: bool,
}
fn file(owner: &str) -> Option<std::path::PathBuf> {
    let safe: String = owner.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    Some(std::env::current_exe().ok()?.parent()?.join(format!("mail-{safe}.txt")))
}
fn escape(s: &str) -> String { s.replace('\\', "\\\\").replace('\n', "\\n").replace('\t', "\\t") }
fn unescape(s: &str) -> String {
    let mut out = String::new(); let mut it = s.chars();
    while let Some(c) = it.next() { if c != '\\' { out.push(c); continue; } match it.next() { Some('n') => out.push('\n'), Some('t') => out.push('\t'), Some(o) => out.push(o), None => {} } }
    out
}
/// "Wed Oct 08, 2026 14:05" in UTC (the web client shows local time; no time zone data here)
pub fn date(time: u32) -> String {
    let secs = time as i64 + KOD_TIME_BASE; let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    let z = days + 719468; let era = z.div_euclid(146097); let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365; let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1; let month = if mp < 10 { mp + 3 } else { mp - 9 }; let year = yoe + era * 400 + (month <= 2) as i64;
    let weekday = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"][days.rem_euclid(7) as usize];
    let m = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][month as usize - 1];
    format!("{weekday} {m} {day:02}, {year:04} {:02}:{:02}", rem / 3600, rem % 3600 / 60)
}
/// mailfile.c MailNewMessage: the subject is the first line when it starts with "Subject: " (or the German "Betreff: ")
fn split_subject(text: &str) -> (String, String) {
    for lead in ["Subject: ", "Betreff: "] {
        if let Some(rest) = text.strip_prefix(lead) {
            return match rest.split_once('\n') { Some((s, b)) => (s.trim_end_matches('\r').to_string(), b.to_string()), None => (rest.trim_end_matches('\r').to_string(), String::new()) };
        }
    }
    (String::new(), text.to_string())
}
/// newssend.c MakeReplySubject
pub fn reply_subject(s: &str) -> String {
    let l = s.to_lowercase(); if l.starts_with("re: ") || l.starts_with("aw: ") { return s.to_string(); }
    format!("Re: {s}").chars().take(MAX_SUBJECT - 1).collect()
}
/// mailread.c UserMailReply: the sender, and with Reply All everyone else it went to but us
pub fn reply_names(m: &Message, all: bool, me: &str) -> Vec<String> {
    let mut names = vec![m.sender.clone()]; if all { names.extend(m.recipients.iter().cloned()); }
    let mut out: Vec<String> = vec![];
    for n in names { if !n.eq_ignore_ascii_case(me) && !out.iter().any(|o| o.eq_ignore_ascii_case(&n)) { out.push(n); } }
    if out.is_empty() { out.push(m.sender.clone()); } out
}
impl Mail {
    /// the character's mailbox, once we know who we are
    pub fn open(&mut self, owner: &str) {
        if self.owner == owner { return; }
        self.owner = owner.to_string(); self.list.clear();
        let Some(text) = file(owner).and_then(|f| std::fs::read_to_string(f).ok()) else { return };
        for l in text.lines() {
            let f: Vec<&str> = l.split('\t').collect(); if f.len() < 6 { continue; }
            self.list.push(Message { num: f[0].parse().unwrap_or(0), sender: unescape(f[1]), time: f[2].parse().unwrap_or(0), recipients: f[3].split('\x1f').filter(|s| !s.is_empty()).map(unescape).collect(), subject: unescape(f[4]), body: unescape(f[5]) });
        }
    }
    pub fn owner(&self) -> &str { &self.owner }
    fn save(&self) -> bool {
        let Some(f) = file(&self.owner) else { return false };
        let t: String = self.list.iter().map(|m| format!("{}\t{}\t{}\t{}\t{}\t{}\n", m.num, escape(&m.sender), m.time, m.recipients.iter().map(|r| escape(r)).collect::<Vec<_>>().join("\x1f"), escape(&m.subject), escape(&m.body))).collect();
        let tmp = f.with_extension("tmp"); std::fs::write(&tmp, t).and_then(|_| std::fs::rename(&tmp, &f)).is_ok()
    }
    pub fn delete(&mut self, num: u32) { self.list.retain(|m| m.num != num); self.save(); }
    /// BP_MAIL: one message (the server's index, sender, time, recipients, then the text as a server message); no recipients means no more mail.
    /// Answers the packet that tells the server it may forget the message, once we have it safe.
    pub fn read(&mut self, r: &mut R, rsc: &HashMap<i32, String>) -> Result<Option<Vec<u8>>, String> {
        let (index, sender, time) = (r.u32()?, r.string()?, r.u32()?); let n = r.u16()?;
        let recipients = (0..n).map(|_| r.string()).collect::<Result<Vec<_>, _>>()?;
        if recipients.is_empty() { if self.info.starts_with("Looking") { self.info = "You have no new mail.".into(); } return Ok(None); }
        let fmt = r.u32()?; let text = crate::wire::format_message(fmt, r, rsc, 0).unwrap_or_default();
        let (subject, body) = split_subject(&text); let body = body.replace("\r\n", "\n");
        let num = self.list.iter().map(|m| m.num).max().unwrap_or(0) + 1;
        self.list.push(Message { num, sender, recipients, subject, time, body });
        if !self.save() { self.list.pop(); self.info = "Could not keep the new mail: the server still has it.".into(); return Ok(None); }
        self.info = "You have new mail.".into();
        let mut d = vec![P::BP_DELETE_MAIL as u8]; d.extend_from_slice(&index.to_le_bytes()); Ok(Some(d))
    }
    pub fn ask() -> Vec<u8> { vec![P::BP_REQ_GET_MAIL as u8] }
    /// BP_REQ_LOOKUP_NAMES for the names we are about to write to
    pub fn lookup(names: &[String]) -> Vec<u8> {
        let mut m = vec![P::BP_REQ_LOOKUP_NAMES as u8]; m.extend_from_slice(&(names.len() as u16).to_le_bytes()); put_str(&mut m, &names.join(",")); m
    }
    /// BP_LOOKUP_NAMES: who the names are; the message goes out when all are players. Answers the BP_SEND_MAIL packet.
    pub fn looked_up(&mut self, r: &mut R) -> Result<Option<Vec<u8>>, String> {
        let ids = (0..r.u16()?).map(|_| r.u32()).collect::<Result<Vec<_>, _>>()?;
        let Some((names, text)) = self.sending.take() else { return Ok(None) };
        if let Some(i) = ids.iter().position(|&i| i == 0) { self.problem = Some(format!("{} is not a player.", names.get(i).cloned().unwrap_or_default())); return Ok(None); }
        if ids.len() != names.len() { self.problem = Some("The server could not find those names.".into()); return Ok(None); }
        let mut m = vec![P::BP_SEND_MAIL as u8]; m.extend_from_slice(&(ids.len() as u16).to_le_bytes());
        for i in ids { m.extend_from_slice(&i.to_le_bytes()); }
        put_str(&mut m, &text); self.sent = true; Ok(Some(m))
    }
}
/// the text as the original's edit boxes give it: the subject line, then the message, lines ending \r\n
pub fn outgoing(subject: &str, body: &str) -> String { format!("Subject: {subject}\n{body}").replace("\r\n", "\n").replace('\n', "\r\n") }
