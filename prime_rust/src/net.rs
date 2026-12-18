// The network side of the server: what blakserv's C code does around the game code (async_windows/synched.c/game.c/parsecli.c/commcli.c). A port of prime_next/src/net.ts.
// Plain std TCP, one thread, non-blocking sockets polled from the main loop (no async runtime: fewer parts to keep alive for decades). Frames, login, the character list, the redbook token,
// and the translation of client commands into the Kod message ReceiveClient. The game code answers through AddPacket/SendPacket, which fill vm.outbox; flush() sends it.
use crate::proto_gen as P;
use crate::vm::*;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};

// blakserv.h: ids the C server and the Kod agree on
const USER_CLASS: i32 = 1; const USER_ENTER_GAME_MSG: i32 = 2; const SESSION_ID_PARM: i32 = 3; const SYSTEM_PARM: i32 = 5; const RECEIVE_CLIENT_MSG: i32 = 6; const CLIENT_PARM: i32 = 7; const NUMBER_STUFF_PARM: i32 = 12;
const USER_NAME_MSG: i32 = 16; const NAME_PARM: i32 = 21; pub const NEW_HOUR_MSG: i32 = 19; const SYSTEM_ENTER_GAME_MSG: i32 = 24; const IS_FIRST_TIME_MSG: i32 = 28; const TYPE_PARM: i32 = 31;
pub const ACCOUNT_ADMIN: u8 = 1;
const MIN_DYNAMIC_RSC: i32 = 1_000_000; const DEFAULT_REDBOOK: &str = "BLAKSTON: Greenwich Q Zjiria";

pub struct Account { pub id: i32, pub name: String, pub password: String, pub kind: u8 }
pub struct User { pub account: i32, pub obj: i32 }
struct Session { sock: TcpStream, inbuf: Vec<u8>, outbuf: Vec<u8>, game: bool, account: Option<i32>, seeds: [i32; 5], secure_token: i32, sliding_idx: i32, game_obj: i32, failed: u32, dead: bool, last_heard: std::time::Instant }
pub struct Net { pub closed: bool, pub idle_drop: std::time::Duration, listener: TcpListener, sessions: HashMap<i32, Session>, next_session: i32, accounts: HashMap<String, Account>, users: Vec<User>, next_account: i32, next_dynamic_rsc: i32, redbook: Vec<u8>, redbook_id: i32, secret: String, pub log: Vec<String>, pub admin_lines: Vec<(i32, String)> }

struct W(Vec<u8>);
impl W { fn u8(&mut self, v: i32) { self.0.push(v as u8); } fn u16(&mut self, v: i32) { self.0.extend_from_slice(&(v as u16).to_le_bytes()); } fn i32(&mut self, v: i32) { self.0.extend_from_slice(&v.to_le_bytes()); }
    fn str(&mut self, t: &str) { let b: Vec<u8> = t.chars().map(|c| c as u32 as u8).collect(); self.u16(b.len() as i32); self.0.extend_from_slice(&b); } }
fn tag_of_type(t: &str) -> u32 { match t.trim_start_matches("TAG_") { "INT" => T_INT, "OBJECT" => T_OBJECT, "LIST" => T_LIST, "RESOURCE" => T_RESOURCE, "TIMER" => T_TIMER, "SESSION" => T_SESSION, "ROOM_DATA" => T_ROOM_DATA, "TEMP_STRING" => T_TEMP_STRING, "STRING" => T_STRING, "CLASS" => T_CLASS, "MESSAGE" => T_MESSAGE, _ => T_NIL } }
fn rd16(m: &[u8], i: usize) -> usize { u16::from_le_bytes([m[i], m[i + 1]]) as usize }
fn rd32(m: &[u8], i: usize) -> i32 { i32::from_le_bytes([m[i], m[i + 1], m[i + 2], m[i + 3]]) }
fn latin1(b: &[u8]) -> String { b.iter().map(|&c| c as char).collect() }

impl Net {
    pub fn listen(vm: &mut Vm, host: &str, port: u16, secret: &str, kodbase: &str, redbook_rsc: &str) -> Result<Net, String> {
        let listener = TcpListener::bind((host, port)).map_err(|e| format!("listen {host}:{port}: {e}"))?; listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        vm.first_dynamic_resource = MIN_DYNAMIC_RSC;
        let mut redbook_id = 0;   // the redbook is a named static resource
        for line in std::fs::read_to_string(kodbase).map_err(|e| e.to_string())?.lines() { let f: Vec<&str> = line.split_whitespace().collect(); if f.len() >= 3 && f[0] == "R" && f[1] == redbook_rsc { redbook_id = f[2].parse().unwrap_or(0); } }
        let redbook: Vec<u8> = match vm.resources.get(&redbook_id) { Some(r) => r.chars().map(|c| c as u32 as u8).collect(), None => { redbook_id = 0; DEFAULT_REDBOOK.as_bytes().to_vec() } };
        Ok(Net { closed: false, idle_drop: std::time::Duration::from_secs(30 * 60), listener, sessions: HashMap::new(), next_session: 1, accounts: HashMap::new(), users: vec![], next_account: 1, next_dynamic_rsc: MIN_DYNAMIC_RSC, redbook, redbook_id, secret: secret.to_string(), log: vec![], admin_lines: vec![] })
    }
    pub fn account_count(&self) -> usize { self.accounts.len() }
    fn system_obj(vm: &Vm) -> i32 { vm.built_in[0] }

    /// the sessions in the game and the character each plays
    pub fn playing(&self) -> Vec<(i32, i32)> { self.sessions.iter().filter(|(_, s)| s.game && s.game_obj >= 0 && !s.dead).map(|(id, s)| (*id, s.game_obj)).collect() }
    pub fn user_objects(&self) -> Vec<i32> { self.users.iter().map(|u| mk(T_OBJECT, u.obj)).collect() }
    /// one pass of the network: accept, read, run what arrived, write. Call every few milliseconds.
    pub fn poll(&mut self, vm: &mut Vm) {
        for rq in std::mem::take(&mut vm.net_requests) { match rq {
            NetRequest::RecycleUser(old) => {   // ccode.c C_RecycleUser: a new character object for the same account and class, the old one deleted
                let (Some(u), Some(class)) = (self.users.iter().position(|u| u.obj == old), vm.obj(old).map(|o| o.class)) else { self.log.push(format!("RecycleUser: no user for object {old}")); continue };
                let account = self.users[u].account; self.create_user_of(vm, account, class); self.users.remove(u);
                if let Some(del) = vm.msg_id_by_name("delete") { vm.post(old, del); }
            } } }
        while let Ok((sock, _)) = self.listener.accept() {
            if self.sessions.len() >= 200 { continue; }   // connection limit: the socket is dropped
            let _ = sock.set_nonblocking(true); let _ = sock.set_nodelay(true);
            let id = self.next_session; self.next_session += 1;
            if let Ok(a) = sock.peer_addr() { let mut b = [0u8; 16]; match a.ip() { std::net::IpAddr::V4(x) => { b[10] = 255; b[11] = 255; b[12..].copy_from_slice(&x.octets()); } std::net::IpAddr::V6(x) => b = x.octets() } vm.session_ip.insert(id, b); }
            self.sessions.insert(id, Session { sock, inbuf: vec![], outbuf: vec![], game: false, account: None, seeds: [0; 5], secure_token: 0, sliding_idx: -1, game_obj: -1, failed: 0, dead: false, last_heard: std::time::Instant::now() });
            self.send_raw(id, &[P::AP_GETLOGIN as u8]);   // async_windows.c: a new connection is synched at once and asks for the login
        }
        let mut ids: Vec<i32> = self.sessions.keys().cloned().collect(); ids.sort();
        for id in ids {
            let mut buf = [0u8; 8192];
            loop { let Some(s) = self.sessions.get_mut(&id) else { break }; match s.sock.read(&mut buf) { Ok(0) => { s.dead = true; break; } Ok(n) => { s.inbuf.extend_from_slice(&buf[..n]); s.last_heard = std::time::Instant::now(); } Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break, Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue, Err(_) => { s.dead = true; break; } } }
            self.drain(vm, id);
        }
        for s in self.sessions.values_mut() { if !s.outbuf.is_empty() { match s.sock.write(&s.outbuf) { Ok(n) => { s.outbuf.drain(..n); } Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {} Err(_) => s.dead = true } } }
        let idle = self.idle_drop; for (i, s) in self.sessions.iter_mut() { if !s.dead && s.last_heard.elapsed() > idle { s.dead = true; self.log.push(format!("session {i}: hung up, nothing heard for {} s", idle.as_secs())); } }   // the original's INACTIVE_GAME (the clients ping every 30 s)
        let dead: Vec<i32> = self.sessions.iter().filter(|(_, s)| s.dead).map(|(i, _)| *i).collect();
        for id in dead { let s = self.sessions.remove(&id).unwrap(); self.hangup_to_kod(vm, &s); }
    }
    fn hangup_to_kod(&mut self, vm: &mut Vm, s: &Session) {   // commcli.c ClientHangupToBlakod: the character's object is told the client quit
        if s.game && s.game_obj >= 0 { let l = vm.cons(mk(T_INT, P::BP_REQ_QUIT), 0); self.run(vm, |vm| { vm.top_level(s.game_obj, RECEIVE_CLIENT_MSG, &vec![(CLIENT_PARM, mk(T_LIST, l))]); }); }
    }
    /// run engine code; a panic is logged and the server goes on
    pub fn run(&mut self, vm: &mut Vm, f: impl FnOnce(&mut Vm)) {
        if let Err(e) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(vm))) { self.log.push(format!("engine panic: {}", e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default())); }
        self.flush(vm);
    }
    /// send what the game code put into vm.outbox (AddPacket/SendPacket)
    pub fn flush(&mut self, vm: &mut Vm) { for (sid, body) in std::mem::take(&mut vm.outbox) { if self.sessions.contains_key(&sid) { self.send_secure(sid, body); } } }

    // ---- framing (com.c) ----
    fn drain(&mut self, vm: &mut Vm, id: i32) {
        loop {
            let Some(s) = self.sessions.get_mut(&id) else { return };
            if s.inbuf.len() < 7 { return; }
            let (len, len2) = (rd16(&s.inbuf, 0), rd16(&s.inbuf, 4));
            if len != len2 { self.log.push(format!("session {id}: corrupt frame, closing")); s.dead = true; return; }
            if s.inbuf.len() < 7 + len { return; }
            let body: Vec<u8> = s.inbuf[7..7 + len].to_vec(); s.inbuf.drain(..7 + len); let game = s.game;
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| if game { self.game(vm, id, &body) } else { self.synched(vm, id, &body) }));
            if let Err(e) = r { self.log.push(format!("engine panic: {}", e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default())); }
            self.flush(vm);
        }
    }
    fn send_raw(&mut self, id: i32, body: &[u8]) {
        let Some(s) = self.sessions.get_mut(&id) else { return }; if s.dead { return; }
        let l = body.len() as u16; s.outbuf.extend_from_slice(&l.to_le_bytes()); s.outbuf.extend_from_slice(&[0, 0]); s.outbuf.extend_from_slice(&l.to_le_bytes()); s.outbuf.push(0); s.outbuf.extend_from_slice(body);
    }
    /// commcli.c SecurePacketBufferList + SendClientBufferList
    fn send_secure(&mut self, id: i32, mut body: Vec<u8>) {
        if let Some(s) = self.sessions.get_mut(&id) {
            if s.account.is_some() && !body.is_empty() {
                body[0] ^= (s.secure_token & 0xff) as u8;
                if s.sliding_idx >= 0 { s.secure_token = s.secure_token.wrapping_add((self.redbook[s.sliding_idx as usize] & 0x7f) as i32); s.sliding_idx += 1; if s.sliding_idx as usize >= self.redbook.len() { s.sliding_idx = 0; } }
            }
        }
        self.send_raw(id, &body);
    }
    fn put(&mut self, id: i32, f: impl FnOnce(&mut W)) { let mut w = W(vec![]); f(&mut w); self.send_secure(id, w.0); }

    // ---- accounts and users (account.c, user.c) ----
    fn add_dynamic_resource(&mut self, vm: &mut Vm, text: String) -> i32 { let id = self.next_dynamic_rsc; self.next_dynamic_rsc += 1; vm.resources.insert(id, text); id }
    fn create_user(&mut self, vm: &mut Vm, account: i32) { self.create_user_of(vm, account, USER_CLASS); }
    fn create_user_of(&mut self, vm: &mut Vm, account: i32, class: i32) {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let name = format!("User{account}{}{}", (nanos / 1_000_000_000) % 100000, nanos % 1000); let rid = self.add_dynamic_resource(vm, name);
        let named = vec![(SYSTEM_PARM, mk(T_OBJECT, Net::system_obj(vm))), (NAME_PARM, mk(T_RESOURCE, rid))];
        let obj = vm.create_object(class, &named); self.users.push(User { account, obj });
    }
    pub fn create_account(&mut self, vm: &mut Vm, name: &str, password: &str) -> i32 {
        let id = self.next_account; self.next_account += 1; self.accounts.insert(name.to_lowercase(), Account { id, name: name.to_string(), password: password.to_string(), kind: 0 });
        for _ in 0..10 { self.create_user(vm, id); } self.log.push(format!("created account {id} ({name})")); id
    }

    // ---- synched mode: login and menu (synched.c) ----
    fn synched(&mut self, vm: &mut Vm, id: i32, m: &[u8]) {
        if m.is_empty() { return; }
        let cmd = m[0] as i32; let has_account = self.sessions.get(&id).map_or(false, |s| s.account.is_some());
        if cmd != P::AP_LOGIN && !has_account { return; }
        match cmd {
            P::AP_LOGIN => {
                if m.len() < 39 { return; }
                let mut i = 1 + 2 + 4 * 5 + 4; i += 12;   // version, 5 ints of OS/RAM/CPU, 2 shorts of screen size, displays, bandwidth, reserved
                let rd = |i: &mut usize| -> Option<Vec<u8>> { if *i + 2 > m.len() { return None; } let l = rd16(m, *i); if *i + 2 + l > m.len() { return None; } let b = m[*i + 2..*i + 2 + l].to_vec(); *i += 2 + l; Some(b) };
                let (Some(name), Some(pass)) = (rd(&mut i), rd(&mut i)) else { return };
                if i + 2 > m.len() { return; } let sl = m[i] as usize; let secret = if i + 2 + sl <= m.len() { latin1(&m[i + 2..i + 2 + sl]) } else { String::new() };
                let (name, pass) = (latin1(&name), latin1(&pass));
                if secret != self.secret { self.log.push(format!("{name}: wrong client secret")); if let Some(s) = self.sessions.get_mut(&id) { s.dead = true; } return; }
                self.accept_login(vm, id, &name, &pass);
            }
            P::AP_REQ_GAME => self.goto_game(vm, id),
            P::AP_REQ_MENU => self.do_menu(vm, id),
            P::AP_PING => {}
            _ => self.log.push(format!("session {id}: unknown synched packet {cmd}")),
        }
    }
    fn accept_login(&mut self, vm: &mut Vm, id: i32, name: &str, pass: &str) {
        let key = name.to_lowercase();
        if self.closed && !self.accounts.contains_key(&key) { let s = self.sessions.get_mut(&id).unwrap(); s.failed += 1; let many = s.failed >= 5; if many { s.dead = true; } self.send_raw(id, &[if many { P::AP_TOOMANYLOGINS } else { P::AP_LOGINFAILED } as u8]); return; }   // closed server: no account is made by logging in
        let aid = match self.accounts.get(&key) { Some(a) => a.id, None => self.create_account(vm, name, pass) };   // synched.c: an unknown name creates the account and its character slots
        let a = &self.accounts[&key];
        if a.password != pass {
            let s = self.sessions.get_mut(&id).unwrap(); s.failed += 1; let many = s.failed >= 5; if many { s.dead = true; }
            self.send_raw(id, &[if many { P::AP_TOOMANYLOGINS } else { P::AP_LOGINFAILED } as u8]); return;
        }
        let kind = a.kind;
        for (oid, o) in self.sessions.iter_mut() { if *oid != id && o.account == Some(aid) { o.dead = true; } }   // one session per account
        self.sessions.get_mut(&id).unwrap().account = Some(aid);
        self.send_secure(id, vec![P::AP_LOGINOK as u8, kind]); self.do_menu(vm, id);
    }
    fn do_menu(&mut self, vm: &mut Vm, id: i32) {
        let now_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        let (r1, r2, r3, r4) = (vm.rng.rand(), vm.rng.rand(), vm.rng.rand(), vm.rng.rand());   // synched.c SynchedSendMenuChoice draws the C server's rand() too (in this order)
        let _ = r2; let seeds = [((now_ms / 1000) * 2) as i32, (now_ms & 0x7fff_ffff) as i32, r1, r2.wrapping_mul(r3), r4.wrapping_add((now_ms & 0x7fff_ffff) as i32)];
        // JS evaluates rand() for slot 2, then two for slot 3, then one for slot 4: the same draw order as above (r1; r2, r3; r4)
        self.sessions.get_mut(&id).unwrap().seeds = seeds;
        self.put(id, |w| { w.u8(P::AP_GETCHOICE); for x in seeds { w.i32(x); } });
        self.put(id, |w| { w.u8(P::AP_CREDITS); w.i32(20); });
    }
    fn goto_game(&mut self, vm: &mut Vm, id: i32) {
        let aid = self.sessions[&id].account.unwrap();
        if !self.users.iter().any(|u| u.account == aid) { self.send_secure(id, vec![P::AP_NOCHARACTERS as u8]); return; }
        self.send_secure(id, vec![P::AP_GAME as u8]); { let s = self.sessions.get_mut(&id).unwrap(); s.game = true; s.game_obj = -1; }   // game.c GameInit
        vm.top_level(Net::system_obj(vm), SYSTEM_ENTER_GAME_MSG, &vec![(SESSION_ID_PARM, mk(T_SESSION, id))]);
    }

    // ---- game mode (game.c) ----
    fn game(&mut self, vm: &mut Vm, id: i32, m: &[u8]) {
        vm.session_last_msg.insert(id, vm.now_ms);
        if m.is_empty() { return; }
        match m[0] as i32 {
            P::BP_REQ_QUIT => { let s = self.sessions.get(&id).unwrap(); let (game, obj) = (s.game, s.game_obj); if game && obj >= 0 { let l = vm.cons(mk(T_INT, P::BP_REQ_QUIT), 0); vm.top_level(obj, RECEIVE_CLIENT_MSG, &vec![(CLIENT_PARM, mk(T_LIST, l))]); } let s = self.sessions.get_mut(&id).unwrap(); s.game = false; s.game_obj = -1; s.secure_token = 0; s.sliding_idx = -1; }   // game.c: GameClientExit, back to the menu
            P::BP_PING => { let token = self.sessions[&id].seeds[0] & 0xff; let rb = self.redbook_id; self.put(id, |w| { w.u8(P::BP_ECHO_PING); w.u8((token ^ 0xed) & 0xff); w.i32(rb); }); let s = self.sessions.get_mut(&id).unwrap(); s.secure_token = token; s.sliding_idx = 0; }
            P::BP_USE_CHARACTER => { if m.len() >= 5 { self.use_character(vm, id, (rd32(m, 1) << 4) >> 4); } }
            P::BP_SEND_CHARACTERS => self.send_characters(vm, id),
            P::BP_CHANGE_PASSWORD => self.change_password(vm, id, m),
            P::BP_ADMIN => {   // game.c: a line for the admin interface, from admin accounts only
                let aid = self.sessions[&id].account; if !self.accounts.values().any(|a| Some(a.id) == aid && a.kind == ACCOUNT_ADMIN) { self.log.push(format!("session {id}: admin command from a normal account")); return; }
                if m.len() < 3 || 3 + rd16(m, 1) > m.len() { return; } self.admin_lines.push((id, latin1(&m[3..3 + rd16(m, 1)])));
            }
            _ => self.client_to_kod(vm, id, m),
        }
    }
    fn change_password(&mut self, vm: &mut Vm, id: i32, m: &[u8]) {
        let mut i = 1; let mut rd = || -> Option<String> { if i + 2 > m.len() { return None; } let l = rd16(m, i); if i + 2 + l > m.len() { return None; } let t = latin1(&m[i + 2..i + 2 + l]); i += 2 + l; Some(t) };
        let (Some(old), Some(new)) = (rd(), rd()) else { return };
        let aid = self.sessions[&id].account; let mut ok = false;
        if let Some(a) = self.accounts.values_mut().find(|a| Some(a.id) == aid) { if a.password == old && !new.is_empty() { a.password = new; ok = true; } }
        if ok { vm.save_requested = true; }
        self.send_secure(id, vec![if ok { P::BP_PASSWORD_OK } else { P::BP_PASSWORD_NOT_OK } as u8]);
    }
    /// the admin interface's answer to a BP_ADMIN line
    pub fn send_admin_text(&mut self, id: i32, text: &str) { let cut: String = text.chars().take(30000).collect(); self.put(id, |w| { w.u8(P::BP_ADMIN); w.str(&cut); }); }
    fn name_of(vm: &mut Vm, obj: i32) -> String { let r = vm.top_level(obj, USER_NAME_MSG, &vec![]); if tag(r) == T_RESOURCE { vm.resources.get(&data(r)).cloned().unwrap_or_default() } else { String::new() } }
    fn send_characters(&mut self, vm: &mut Vm, id: i32) {
        let aid = self.sessions[&id].account.unwrap();
        let mine: Vec<i32> = self.users.iter().filter(|u| u.account == aid).map(|u| u.obj).collect();
        let rows: Vec<(i32, String, i32)> = mine.iter().map(|&o| (o, Net::name_of(vm, o), data(vm.top_level(o, IS_FIRST_TIME_MSG, &vec![])))).collect();
        self.put(id, |w| {
            w.u8(P::BP_CHARACTERS); w.u16(rows.len() as i32);
            for (o, n, f) in &rows { w.i32(*o); w.str(n); w.u8(*f); }
            w.str("Welcome to Meridian 59 Prime."); w.u8(2); w.str(""); w.str(""); w.str(""); w.str("");   // message of the day, then the two (empty) ads
        });
    }
    fn use_character(&mut self, vm: &mut Vm, id: i32, obj: i32) {
        let s = &self.sessions[&id]; if s.game_obj >= 0 { return; } let aid = s.account.unwrap();
        if !self.users.iter().any(|u| u.obj == obj && u.account == aid) { self.log.push(format!("session {id}: no character {obj}")); self.sessions.get_mut(&id).unwrap().dead = true; return; }
        let first = data(vm.top_level(obj, IS_FIRST_TIME_MSG, &vec![]));
        if first == 2 { self.send_characters(vm, id); return; }   // Prime: a character of the other class-system mode: show the list again
        if first != 0 { self.log.push(format!("session {id}: character {obj} is not created yet")); self.sessions.get_mut(&id).unwrap().dead = true; return; }
        self.sessions.get_mut(&id).unwrap().game_obj = obj;
        vm.top_level(obj, USER_ENTER_GAME_MSG, &vec![(SESSION_ID_PARM, mk(T_SESSION, id))]);
    }

    // ---- client command -> Kod message ReceiveClient (parsecli.c ParseClientSendBlakod) ----
    fn client_to_kod(&mut self, vm: &mut Vm, id: i32, m: &[u8]) {
        let (mut table, mut target, mut off, mut table_type) = (P::CLIENT, self.sessions[&id].game_obj, 0usize, 0);
        let find = |t: P::Table, c: i32| t.iter().find(|e| e.0 == c);
        let mut cmd = m[off] as i32; off += 1; let mut ent = find(table, cmd);
        if let Some(e) = ent { match e.2.first().map(|p| p.1) {
            Some("SYSTEM_TABLE_PARM") => { table = P::SYSTEM; target = Net::system_obj(vm); if off >= m.len() { return; } cmd = m[off] as i32; off += 1; ent = find(table, cmd); }
            Some("USERCOMMAND_TABLE_PARM") => { table = P::USERCOMMAND; if off >= m.len() { return; } cmd = m[off] as i32; off += 1; ent = find(table, cmd); table_type = 1; }
            _ => {} } }
        let Some(ent) = ent else { self.log.push(format!("session {id}: invalid command {cmd}")); return };
        if target < 0 { return; }
        let mut items: Vec<i32> = vec![mk(T_INT, cmd)]; let (mut number_stuff, mut have_number) = (0i32, false);
        for &(len, ty) in ent.2 {
            let len = len as usize;
            if off + len > m.len() { self.log.push(format!("session {id}: command {} too short", ent.1)); return; }
            let tg = tag_of_type(ty);
            if len == 0 {   // a string: 2 bytes length
                if off + 2 > m.len() { return; } let l = rd16(m, off); if off + 2 + l > m.len() { return; } let text = latin1(&m[off + 2..off + 2 + l]); off += 2 + l;
                if ty == "TAG_STRING" { vm.strings.push(text); items.push(mk(T_STRING, vm.strings.len() as i32 - 1)); } else { vm.temp_string = text; items.push(mk(T_TEMP_STRING, 0)); }
            } else if len == 1 { let v = m[off] as i8 as i32; off += 1; if tg == T_OBJECT && vm.obj(v).is_none() { return; } items.push(mk(tg, v)); }
            else if len == 2 && ty.starts_with("LIST_") {
                let mut n = rd16(m, off); off += 2; let mut list = 0;
                if ty == "LIST_OBJ_PARM" {   // object lists end up in reverse order, as in C; items may carry a number
                    let mut nums = number_stuff;
                    for _ in 0..n { if off + 4 > m.len() { break; } let raw = rd32(m, off); off += 4; let oid = (raw << 4) >> 4; if vm.obj(oid).is_none() { return; }
                        list = mk(T_LIST, vm.cons(mk(T_OBJECT, oid), list));
                        if (raw as u32) >> 28 == 1 { if off + 4 > m.len() { return; } nums = mk(T_LIST, vm.cons(mk(T_INT, rd32(m, off)), nums)); off += 4; have_number = true; } }
                    number_stuff = nums;
                } else {   // resource and integer lists come out forwards
                    if off + n * 4 > m.len() { n = (m.len() - off) / 4; }
                    let t = if ty == "LIST_RSC_PARM" { T_RESOURCE } else { T_INT };
                    for k in 0..n { list = mk(T_LIST, vm.cons(mk(t, (rd32(m, off + (n - k - 1) * 4) << 4) >> 4), list)); }
                    off += n * 4;
                }
                items.push(list);
            } else if len == 2 { let v = i16::from_le_bytes([m[off], m[off + 1]]) as i32; off += 2; items.push(mk(tg, v)); }
            else {   // 4 bytes: a tagged int; tag 1 means a number follows
                let raw = rd32(m, off); off += 4; let oid = (raw << 4) >> 4;
                if tg == T_OBJECT && vm.obj(oid).is_none() { return; }
                items.push(mk(tg, oid));
                if (raw as u32) >> 28 == 1 { if off + 4 > m.len() { return; } have_number = true; number_stuff = mk(T_INT, rd32(m, off)); off += 4; }
            }
        }
        let mut list = 0; for &it in items.iter().rev() { list = mk(T_LIST, vm.cons(it, list)); }
        let mut named = vec![(CLIENT_PARM, list), (SESSION_ID_PARM, mk(T_SESSION, id)), (TYPE_PARM, mk(T_INT, table_type))];
        if have_number { named.push((NUMBER_STUFF_PARM, number_stuff)); }
        vm.top_level(target, RECEIVE_CLIENT_MSG, &named);
    }
}

// what the save keeps of this layer: accounts, which user objects are theirs, the id counters (port of Net.snapshot/restore)
impl crate::save::Extra for Net {
    fn write(&self, w: &mut crate::save::Wr) {
        use crate::save::w_i32 as i;
        i(w, self.next_account); i(w, self.next_dynamic_rsc);
        let mut a: Vec<&Account> = self.accounts.values().collect(); a.sort_by_key(|a| a.id);
        i(w, a.len() as i32); for x in a { i(w, x.id); w.str(&x.name); w.str(&x.password); i(w, x.kind as i32); }
        i(w, self.users.len() as i32); for u in &self.users { i(w, u.account); i(w, u.obj); }
    }
    fn read(&mut self, r: &mut crate::save::Rd) -> Result<(), String> {
        self.next_account = r.i32_()?; self.next_dynamic_rsc = r.i32_()?;
        self.accounts.clear(); for _ in 0..r.i32_()? { let (id, name, password, kind) = (r.i32_()?, r.str()?, r.str()?, r.i32_()? as u8); self.accounts.insert(name.to_lowercase(), Account { id, name, password, kind }); }
        self.users = (0..r.i32_()?).map(|_| Ok(User { account: r.i32_()?, obj: r.i32_()? })).collect::<Result<_, String>>()?; Ok(())
    }
}

// ---- administration of accounts and sessions (adminfn.c subset; the object commands live in admin.rs) ----
impl Net {
    fn find_account(&self, name: &str) -> Option<&Account> { self.accounts.get(&name.to_lowercase()) }
    /// sets the account's type, hangs up whoever plays on it and answers with its character objects
    pub fn set_admin(&mut self, name: &str, on: bool) -> Option<Vec<i32>> {
        let a = self.accounts.get_mut(&name.to_lowercase())?; a.kind = if on { ACCOUNT_ADMIN } else { 0 }; let id = a.id;
        for s in self.sessions.values_mut() { if s.account == Some(id) { s.dead = true; } }
        Some(self.users.iter().filter(|u| u.account == id).map(|u| u.obj).collect())
    }
    /// returns None when the line is not an account/session command
    pub fn admin_command(&mut self, vm: &mut Vm, w: &[&str]) -> Option<Vec<String>> {
        let a: Vec<String> = w.iter().map(|x| x.to_lowercase()).collect(); let s = |i: usize| a.get(i).map(String::as_str).unwrap_or("");
        match (s(0), s(1)) {
            ("who", _) | ("show", "sessions") => {
                let mut ids: Vec<&i32> = self.sessions.keys().collect(); ids.sort();
                let mut out = vec![format!("{:>5} {:<8} {:<20} {}", "Sess", "State", "Account", "Character")];
                for id in ids { let x = &self.sessions[id]; let acc = x.account.and_then(|aid| self.accounts.values().find(|a| a.id == aid)).map_or("-".to_string(), |a| a.name.clone());
                    out.push(format!("{:>5} {:<8} {:<20} {}", id, if x.game { "game" } else { "synched" }, acc, if x.game_obj >= 0 { x.game_obj.to_string() } else { "-".into() })); }
                out.push(format!("{} sessions", self.sessions.len())); Some(out)
            }
            ("show", "accounts") => {
                let mut v: Vec<&Account> = self.accounts.values().collect(); v.sort_by_key(|a| a.id);
                let mut out = vec![format!("{:>5} {:<20} {:<6} {}", "Id", "Name", "Type", "Characters")];
                for x in v { out.push(format!("{:>5} {:<20} {:<6} {}", x.id, x.name, x.kind, self.users.iter().filter(|u| u.account == x.id).count())); }
                Some(out)
            }
            ("show", "account") if a.len() > 2 => Some(match self.find_account(w[2]) {
                None => vec![format!("Cannot find account {}.", w[2])],
                Some(x) => { let mut out = vec![format!("account {} {} type {}", x.id, x.name, x.kind)]; for u in self.users.iter().filter(|u| u.account == x.id) { out.push(format!("  character object {}", u.obj)); } out }
            }),
            ("show", "users") => { let mut out = vec![format!("{:>7} {}", "Object", "Account")]; for u in &self.users { out.push(format!("{:>7} {}", u.obj, self.accounts.values().find(|a| a.id == u.account).map_or("?".into(), |a| a.name.clone()))); } Some(out) }
            ("show", "status") => Some(vec![format!("objects {} (deleted {}), list nodes {} (free {}), strings {}, tables {}, timers {}, sessions {}, accounts {}, users {}, game time {} s, instructions {}",
                vm.objects.len(), vm.objects.iter().filter(|o| o.deleted).count(), vm.lists.len(), vm.free_nodes.len(), vm.strings.len(), vm.tables.len(), vm.timer_count(), self.sessions.len(), self.accounts.len(), self.users.len(), vm.now_ms / 1000, vm.statements)]),
            ("show", "cost") => { let mut out = vm.cost_lines(15); out.push("(top-level calls by worst time; only calls over 20 ms are logged as SLOW-CALL)".into()); Some(out) }
            ("show", "time") => Some(vec![format!("game time {} s since the world began", vm.now_ms / 1000)]),
            ("show", "timers") => { let mut out = vec![format!("{} timers", vm.timer_count())]; out.extend(vm.timer_lines(20)); Some(out) }
            ("create", "account") if a.len() > 3 => { if self.find_account(w[2]).is_some() { return Some(vec![format!("Account {} already exists.", w[2])]); } let id = self.create_account(vm, w[2], w[3]); Some(vec![format!("Created ACCOUNT {id}.")]) }
            ("set", "account") if s(2) == "password" && a.len() > 4 => Some(match self.accounts.get_mut(&a[3]) { Some(x) => { x.password = w[4].to_string(); vec!["Password set.".into()] } None => vec![format!("Cannot find account {}.", w[3])] }),
            ("delete", "account") if a.len() > 2 => Some(match self.accounts.remove(&a[2]) { Some(x) => { self.users.retain(|u| u.account != x.id); for sx in self.sessions.values_mut() { if sx.account == Some(x.id) { sx.dead = true; } } vec![format!("Deleted account {}.", x.name)] } None => vec![format!("Cannot find account {}.", w[2])] }),
            ("hangup", "account") if a.len() > 2 => { let id = self.find_account(w[2]).map(|x| x.id); let mut n = 0; for sx in self.sessions.values_mut() { if id.is_some() && sx.account == id { sx.dead = true; n += 1; } } Some(vec![format!("Hung up {n} sessions.")]) }
            ("hangup", "all") | ("kickoff", "all") => { let n = self.sessions.len(); for sx in self.sessions.values_mut() { sx.dead = true; } Some(vec![format!("Hung up {n} sessions.")]) }
            ("terminate", m) if m == "save" || m == "nosave" => { vm.terminate = Some(m == "save"); Some(vec![format!("Terminating{}.", if m == "save" { " (saving first)" } else { " without saving" })]) }
            _ => None,
        }
    }
}
