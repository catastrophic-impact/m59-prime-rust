// Connection layer: frames, the login dance and the packet cipher (the other half of prime_rust/src/net.rs).
use crate::proto_gen as P;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};
use std::collections::HashMap;

pub fn rd16(m: &[u8], i: usize) -> usize { u16::from_le_bytes([m[i], m[i + 1]]) as usize }
pub fn rd32(m: &[u8], i: usize) -> i32 { i32::from_le_bytes([m[i], m[i + 1], m[i + 2], m[i + 3]]) }
pub fn put_str(v: &mut Vec<u8>, s: &str) { v.extend_from_slice(&(s.len() as u16).to_le_bytes()); v.extend_from_slice(s.as_bytes()); }

/// the resource strings of the game (.rsc files, language 0): names, messages, and the redbook text that keys the packet cipher
pub fn load_rsc(dir: &str) -> HashMap<i32, String> {
    let mut out = HashMap::new();
    let mut files: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().map_or(false, |x| x.eq_ignore_ascii_case("rsc"))).collect();
    files.sort();
    for f in files {
        let Ok(b) = std::fs::read(&f) else { continue };
        if b.len() < 12 || &b[0..3] != b"RSC" { continue; }
        let n = u32::from_le_bytes(b[8..12].try_into().unwrap()); let mut p = 12;
        for _ in 0..n {
            if p + 8 > b.len() { break; }
            let id = u32::from_le_bytes(b[p..p + 4].try_into().unwrap()) as i32; let lang = u32::from_le_bytes(b[p + 4..p + 8].try_into().unwrap()); p += 8;
            let e = b[p..].iter().position(|&c| c == 0).map_or(b.len(), |q| p + q);
            if lang == 0 { out.insert(id, b[p..e].iter().map(|&c| c as char).collect()); }
            p = e + 1;
        }
    }
    out
}

pub struct Conn { pub s: TcpStream, pub admin: bool, buf: Vec<u8>, token: i32, idx: i32, redbook: Vec<u8>, secure: bool }
impl Conn {
    pub fn connect(addr: &str) -> Result<Conn, String> {
        let s = TcpStream::connect(addr).map_err(|e| format!("connect {addr}: {e}"))?; s.set_nodelay(true).ok();
        Ok(Conn { s, admin: false, buf: vec![], token: 0, idx: -1, redbook: vec![], secure: false })
    }
    pub fn send(&mut self, body: &[u8]) -> Result<(), String> {   // frame: len u16, 2 zero bytes, len u16, 1 zero byte, body (client packets are not ciphered)
        let l = (body.len() as u16).to_le_bytes(); let mut f = vec![l[0], l[1], 0, 0, l[0], l[1], 0]; f.extend_from_slice(body); self.s.write_all(&f).map_err(|e| e.to_string())
    }
    /// next server packet, deciphered (first byte xor the sliding token, as commcli.c SecurePacketBufferList)
    pub fn recv(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
        let end = Instant::now() + wait;
        loop {
            if self.buf.len() >= 7 {
                let (l, l2) = (rd16(&self.buf, 0), rd16(&self.buf, 4));
                if l != l2 { return Err("corrupt frame".into()); }
                if self.buf.len() >= 7 + l {
                    let mut body: Vec<u8> = self.buf[7..7 + l].to_vec(); self.buf.drain(..7 + l);
                    if self.secure && !body.is_empty() {
                        body[0] ^= (self.token & 0xff) as u8;
                        if self.idx >= 0 && !self.redbook.is_empty() { self.token = self.token.wrapping_add((self.redbook[self.idx as usize] & 0x7f) as i32); self.idx = (self.idx + 1) % self.redbook.len() as i32; }
                    }
                    // an echo in game mode (answer to our keepalive ping) starts the cipher over: token = byte ^ 0xED, back to the start of the redbook text (game.c GameEchoPing)
                    if self.idx >= 0 && body.len() >= 2 && body[0] as i32 == P::BP_ECHO_PING { self.token = (body[1] ^ 0xed) as i32; self.idx = 0; continue; }
                    return Ok(Some(body));
                }
            }
            if Instant::now() >= end { return Ok(None); }
            // a short wait (the game loop checking once per frame) must never block: look, and go on when nothing is there
            let quick = wait <= Duration::from_millis(2);
            let mut tmp = [0u8; 8192]; if quick { self.s.set_nonblocking(true).ok(); } else { self.s.set_read_timeout(Some(Duration::from_millis(5))).ok(); }
            let got = self.s.read(&mut tmp);
            if quick { self.s.set_nonblocking(false).ok(); if matches!(&got, Err(e) if e.kind() == std::io::ErrorKind::WouldBlock) { return Ok(None); } }
            match got { Ok(0) => return Err("server closed the connection".into()), Ok(n) => self.buf.extend_from_slice(&tmp[..n]), Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}, Err(e) => return Err(e.to_string()) }
        }
    }
    pub fn expect(&mut self, cmd: i32, what: &str) -> Result<Vec<u8>, String> {
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end { if let Some(b) = self.recv(Duration::from_millis(500))? { if b.first().map(|&c| c as i32) == Some(cmd) { return Ok(b); } } }
        Err(format!("timeout waiting for {what}"))
    }
    /// login, then the character `want`, created when it does not exist
    pub fn login(&mut self, user: &str, pass: &str, secret: &str, want: &str, rsc: &HashMap<i32, String>) -> Result<(), String> {
        let (chars, _) = self.open(user, pass, secret, rsc)?; self.enter(chars, want)
    }
    /// login, menu, enter game mode, cipher: answers with the account's character list (id, name, flags; 0 = playable, 1 or 3 = a free slot, 2 = made in the other class mode) and the message of the day
    pub fn open(&mut self, user: &str, pass: &str, secret: &str, rsc: &HashMap<i32, String>) -> Result<(Vec<(i32, String, u8)>, String), String> {
        self.expect(P::AP_GETLOGIN, "login request")?;
        let mut l = vec![P::AP_LOGIN as u8]; l.extend_from_slice(&[0, 0]); l.extend_from_slice(&[0u8; 24]); l.extend_from_slice(&[0u8; 12]);   // version, OS/RAM/CPU/screen numbers (not used by the server), reserved
        put_str(&mut l, user); put_str(&mut l, pass); put_str(&mut l, secret);
        self.send(&l)?; self.secure = true;
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            let b = self.recv(Duration::from_millis(500))?.unwrap_or_default();
            match b.first().map(|&c| c as i32) {
                Some(P::AP_LOGINOK) => { self.admin = b.get(1) == Some(&1); break; }
                Some(P::AP_LOGINFAILED) => return Err("Wrong name or password, or this server has no account for you yet. Ask whoever runs it.".into()),
                Some(P::AP_TOOMANYLOGINS) => return Err("Too many wrong passwords. Try again later.".into()),
                _ if Instant::now() >= end => return Err("The server did not answer the login.".into()),
                _ => {}
            }
        }
        let ch = self.expect(P::AP_GETCHOICE, "menu")?; let seed0 = rd32(&ch, 1);
        self.send(&[P::AP_REQ_GAME as u8])?; self.expect(P::AP_GAME, "enter game")?;
        // game mode: the ping answer carries the redbook resource id; from then on every server packet is ciphered with a token that slides over the redbook text
        self.send(&[P::BP_PING as u8])?;
        let echo = self.expect(P::BP_ECHO_PING, "ping answer")?; let rid = rd32(&echo, 2);
        self.redbook = rsc.get(&rid).map(|s| s.bytes().collect()).unwrap_or_else(|| b"BLAKSTON: Greenwich Q Zjiria".to_vec());
        self.token = seed0 & 0xff; self.idx = 0;
        self.characters()
    }
    /// plays the character `want`, creating it first when it does not exist (first free slot, default looks, warrior)
    pub fn enter(&mut self, mut chars: Vec<(i32, String, u8)>, want: &str) -> Result<(), String> {
        if !chars.iter().any(|(_, n, f)| *f == 0 && n.eq_ignore_ascii_case(want)) {
            // Prime picks the class with a pseudo skill 1000 + class (1 warrior)
            let Some((slot, _, _)) = chars.iter().find(|(_, _, f)| *f == 1 || *f == 3) else { return Err(format!("no playable character {want:?} and no free slot")) };
            let mut w = vec![P::BP_SYSTEM as u8, P::BP_NEW_CHARINFO as u8]; w.extend_from_slice(&slot.to_le_bytes()); put_str(&mut w, want); put_str(&mut w, ""); w.push(1);
            w.extend_from_slice(&0u16.to_le_bytes()); w.extend_from_slice(&[0, 3]);
            w.extend_from_slice(&6u16.to_le_bytes()); for _ in 0..6 { w.extend_from_slice(&35i32.to_le_bytes()); }
            w.extend_from_slice(&0u16.to_le_bytes()); w.extend_from_slice(&1u16.to_le_bytes()); w.extend_from_slice(&1001i32.to_le_bytes());
            self.send(&w)?; chars = self.characters()?.0;
        }
        let Some((id, _, _)) = chars.iter().find(|(_, n, f)| *f == 0 && n.eq_ignore_ascii_case(want)) else { return Err(format!("character {want:?} is not playable: {chars:?}")) };
        let id = *id; let mut u = vec![P::BP_USE_CHARACTER as u8]; u.extend_from_slice(&id.to_le_bytes()); self.send(&u)?; Ok(())
    }
    pub fn characters(&mut self) -> Result<(Vec<(i32, String, u8)>, String), String> {
        self.send(&[P::BP_SEND_CHARACTERS as u8])?;
        let list = self.expect(P::BP_CHARACTERS, "character list")?;
        let n = rd16(&list, 1); let mut p = 3; let mut chars = vec![];
        for _ in 0..n { let id = rd32(&list, p); let nl = rd16(&list, p + 4); let name: String = list[p + 6..p + 6 + nl].iter().map(|&c| c as char).collect(); let flags = list[p + 6 + nl]; p += 7 + nl; chars.push((id, name, flags)); }
        let motd = if p + 2 <= list.len() { list[p + 2..(p + 2 + rd16(&list, p)).min(list.len())].iter().map(|&c| c as char).collect() } else { String::new() };
        Ok((chars, motd))
    }
}
