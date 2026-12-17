// Meridian 59 Prime launcher: starts and stops the server (several worlds, one at a time), opens the game once the server runs, and holds the admin options.
// Usage: launcher --dir SERVER_DIR --client CLIENT_BINARY --assets DIR [--port 5960] [--admin-port 9999]   (launcher.sh fills these in). Runs on miniquad like the client.
#[path = "../../gfx.rs"] #[allow(dead_code)]
mod gfx;
mod rules; mod server;
use gfx::Fb;
use miniquad as mq;
use mq::KeyCode as K;
use server::{Job, News};
use std::{collections::HashMap, path::PathBuf, sync::mpsc, time::{Duration, Instant}};

#[derive(Clone, Copy, PartialEq)] pub enum Tab { Worlds, Rules, Accounts, Characters, Bots, Console, Log }
const TABS: [(Tab, &str); 7] = [(Tab::Worlds, "Worlds"), (Tab::Rules, "Rules"), (Tab::Accounts, "Accounts"), (Tab::Characters, "Characters"), (Tab::Bots, "Bots"), (Tab::Console, "Console"), (Tab::Log, "Log")];
const BG: u32 = 0xff14120f; const PANEL: u32 = 0xff221f1c; const EDGE: u32 = 0xff6b6055; const SLOT: u32 = 0xff15130f; const TEXT: u32 = 0xffe6dccb; const DIM: u32 = 0xff8d8374; const GOLD: u32 = 0xfffedf01;
const PICKED: u32 = 0xff3c5a7a; const GREEN: u32 = 0xff3fae3f; const RED: u32 = 0xffd04030;
#[derive(Clone)] enum Hit { Tab(Tab), Play, Do(&'static str), World(String), Field(&'static str), Toggle(&'static str, i64), Edit(&'static str, i64), Pick(usize), Close(u8) }

struct App {
    ctx: Box<dyn mq::RenderingBackend>, jobs: mpsc::Sender<Job>, news: mpsc::Receiver<News>, client: String, assets: String, dir: PathBuf, port: u16,
    running: bool, known: bool, world: String, worlds: Vec<String>, busy: Option<String>, message: String,
    tab: Tab, scroll: i32, fields: HashMap<&'static str, String>, focus: Option<&'static str>, editing: Option<&'static str>, picked: Option<usize>, delete_armed: bool,
    rules: HashMap<String, i64>, accounts: Vec<(String, String, bool)>, characters: Vec<(i32, String, String)>, bots: Vec<[String; 3]>, console: Vec<String>, log: Vec<String>,
    closing: bool, quit_after_stop: bool, leave: bool, refreshed: Instant,
    hits: Vec<([i32; 4], Hit)>, fb: Fb, quad: Option<(mq::Pipeline, mq::Bindings, usize, usize)>,
}
impl App {
    fn send(&mut self, j: Job) { let _ = self.jobs.send(j); }
    fn job(&mut self, what: &str, j: Job) {
        if self.busy.is_some() { return; }
        self.busy = Some(what.into()); self.message.clear(); self.send(j);
    }
    fn field(&self, k: &str) -> String { self.fields.get(k).cloned().unwrap_or_default() }
    fn open_tab(&mut self, t: Tab) {
        (self.tab, self.scroll, self.focus, self.editing, self.picked, self.delete_armed) = (t, 0, None, None, None, false);
        self.refreshed = Instant::now();
        if self.running { self.send(Job::Load(t)); }
    }
    fn admin(&mut self, cmd: String) { let t = self.tab; self.send(Job::Admin(cmd, t)); }
    fn act(&mut self, what: &'static str) {
        let word = |s: &str| !s.is_empty() && !s.contains(char::is_whitespace);
        let number = |s: &str| s.parse::<u32>().is_ok();
        let armed = std::mem::replace(&mut self.delete_armed, false);
        match what {
            "stop" => self.job("Saving and stopping...", Job::Stop),
            "restart" => self.job("Restarting...", Job::Restart),
            "save" => self.job("Saving...", Job::Save),
            "start" => { let w = self.world.clone(); self.job("Starting...", Job::Start(w)) }
            "network" => { let on = server::network_open(&self.dir); let _ = std::fs::write(self.dir.join("network"), if on { "off" } else { "on" });
                self.message = if self.running { "Takes effect the next time the server starts (Restart).".into() } else { String::new() }; }
            "new world" => { let n = self.field("world").trim().to_string(); self.send(Job::NewWorld(n)); self.fields.remove("world"); }
            "create account" => {
                let (n, p) = (self.field("name"), self.field("pass"));
                if !word(&n) || !word(&p) { self.message = "Type a name and a password, without spaces.".into(); return; }
                self.admin(format!("create account {n} {p}")); self.fields.clear();
            }
            "set password" | "delete account" => {
                let Some(n) = self.picked.and_then(|i| self.accounts.get(i)).map(|a| a.0.clone()) else { self.message = "Click an account first.".into(); return };
                if what == "set password" {
                    let p = self.field("newpass");
                    if !word(&p) { self.message = "Type the new password, without spaces.".into(); return; }
                    self.admin(format!("set account password {n} {p}")); self.fields.clear();
                } else if armed { self.picked = None; self.admin(format!("delete account {n}")); }
                else { self.delete_armed = true; self.message = format!("This deletes {n} and its characters for good. Press Delete again to confirm."); }
            }
            "admin" => {
                let Some((n, on)) = self.picked.and_then(|i| self.accounts.get(i)).map(|a| (a.0.clone(), !a.2)) else { self.message = "Click an account first.".into(); return };
                self.admin(format!("set account admin {n} {}", if on { "on" } else { "off" }));
            }
            "shillings" | "health" | "class level" => {
                let Some(o) = self.picked.and_then(|i| self.characters.get(i)).map(|c| c.0) else { self.message = "Click a character first.".into(); return };
                let v = self.field(what);
                if !number(&v) { self.message = "Type a whole number first.".into(); return; }
                self.admin(match what {
                    "shillings" => format!("send object {{prime}} AdminGiveGold oTarget object {o} iAmount int {v}"),
                    "health" => format!("send object {{prime}} AdminSetHealth oTarget object {o} iHealth int {v}"),
                    _ => format!("send object {{prime}} AdminGiveClassLevel oTarget object {o} iLevel int {v} iPercent int 70"),
                });
            }
            "command" => { let c = self.field("command"); if !c.trim().is_empty() { self.send(Job::Console(c)); self.fields.remove("command"); } }
            _ => {}
        }
    }
    fn play(&mut self) {
        // the game is its own program; it outlives the launcher
        let r = std::process::Command::new("setsid").arg("-f").arg(&self.client).args(["--window", "--addr", &format!("127.0.0.1:{}", self.port), "--assets", &self.assets, "--rsc"]).arg(self.dir.join("rsc")).arg("--rooms").arg(self.dir.join("rooms")).status();
        self.message = match r { Ok(s) if s.success() => "The game is opening.".into(), _ => "The game could not be started.".into() };
    }
    fn click(&mut self, x: f32, y: f32) {
        let Some(h) = self.hits.iter().rev().find(|(b, _)| (b[0]..b[0] + b[2]).contains(&(x as i32)) && (b[1]..b[1] + b[3]).contains(&(y as i32))).map(|h| h.1.clone()) else { self.focus = None; return };
        match h {
            Hit::Tab(t) => self.open_tab(t),
            Hit::Play => self.play(),
            Hit::Do(w) => self.act(w),
            Hit::World(w) => self.job(&format!("Starting {w}..."), Job::Start(w.clone())),
            Hit::Field(f) => self.focus = Some(f),
            Hit::Toggle(p, v) => self.admin(format!("set object {{prime}} property {p} int {}", (v == 0) as i32)),
            Hit::Edit(p, v) => { self.editing = Some(p); self.focus = Some("rule"); self.fields.insert("rule", v.to_string()); }
            Hit::Pick(i) => { self.picked = Some(i); self.delete_armed = false; }
            Hit::Close(0) => { self.closing = false; self.quit_after_stop = true; self.job("Saving and stopping...", Job::Stop); }
            Hit::Close(1) => { self.leave = true; mq::window::order_quit(); }
            Hit::Close(_) => self.closing = false,
        }
    }
    fn tick(&mut self) {
        while let Ok(n) = self.news.try_recv() {
            match n {
                News::Status { running, world, worlds, busy } => {
                    let came_up = running && !self.running;
                    (self.running, self.world, self.worlds, self.busy, self.known) = (running, world, worlds, busy, true);
                    if came_up { self.send(Job::Load(self.tab)); }
                    if !running { self.rules.clear(); self.accounts.clear(); self.characters.clear(); self.bots.clear();
                        if self.quit_after_stop && self.busy.is_none() { self.leave = true; mq::window::order_quit(); } }
                }
                News::Message(m) => self.message = m,
                News::Rules(r) => self.rules = r,
                News::Accounts(a) => self.accounts = a,
                News::Characters(c) => self.characters = c,
                News::Bots(b) => self.bots = b,
                News::Console(mut l) => { self.console.append(&mut l); let n = self.console.len().saturating_sub(500); self.console.drain(..n); }
            }
        }
        if self.refreshed.elapsed() > Duration::from_secs(if self.tab == Tab::Log { 2 } else { 10 }) {
            self.refreshed = Instant::now();
            if self.running && self.busy.is_none() && matches!(self.tab, Tab::Bots | Tab::Accounts | Tab::Characters) { self.send(Job::Load(self.tab)); }
        }
        if self.tab == Tab::Log { if let Ok(b) = std::fs::read(self.dir.join("server.log")) { self.log = String::from_utf8_lossy(&b[b.len().saturating_sub(40000)..]).lines().map(String::from).collect(); } }
    }
    fn frame(fb: &mut Fb, b: [i32; 4], fill: u32) { fb.rect(b[0], b[1], b[2], b[3], EDGE); fb.rect(b[0] + 1, b[1] + 1, b[2] - 2, b[3] - 2, fill); }
    fn centred(fb: &mut Fb, b: [i32; 4], s: &str, c: u32) { fb.text(b[0] + (b[2] - gfx::width(s)) / 2, b[1] + (b[3] - 8) / 2, s, c); }
    fn fit(s: &str, px: i32) -> String { gfx::fit(s, px).to_string() }
    fn button(&mut self, b: [i32; 4], label: &str, hit: Hit, on: bool, color: u32) {
        Self::frame(&mut self.fb, b, SLOT); Self::centred(&mut self.fb, b, label, if on { color } else { DIM });
        if on { self.hits.push((b, hit)); }
    }
    fn input(&mut self, b: [i32; 4], key: &'static str, hint: &str, secret: bool) {
        Self::frame(&mut self.fb, b, SLOT);
        let v = self.field(key); let v = if secret { "*".repeat(v.len()) } else { v };
        let focus = self.focus == Some(key);
        if v.is_empty() && !focus { self.fb.text(b[0] + 8, b[1] + (b[3] - 8) / 2, &Self::fit(hint, b[2] - 12), DIM); }
        else { let s = format!("{v}{}", if focus { "_" } else { "" }); self.fb.text(b[0] + 8, b[1] + (b[3] - 8) / 2, gfx::tail(&s, b[2] - 16), TEXT); }
        self.hits.push((b, Hit::Field(key)));
    }
    fn paint(&mut self, sw: i32, sh: i32) {
        self.fb.px.fill(BG); self.hits.clear();
        // the server, always on top
        let idle = self.known && self.busy.is_none();
        Self::frame(&mut self.fb, [10, 10, sw - 20, 92], PANEL);
        self.fb.title(26, 26, "Meridian 59 Prime", GOLD);
        let (dot, status) = match (&self.busy, self.known, self.running) {
            (Some(b), _, _) => (GOLD, b.clone()), (_, false, _) => (DIM, "Looking for the server...".into()),
            (_, _, true) => (GREEN, format!("Running: {}", self.world)), _ => (RED, "Server is stopped".into()),
        };
        self.fb.rect(26, 56, 12, 12, dot); self.fb.text(48, 58, &status, TEXT);
        self.fb.text(26, 82, &Self::fit(&self.message.clone(), sw - 52), DIM);
        let x = sw - 20;
        self.button([x - 150, 22, 136, 48], "Play", Hit::Play, idle && self.running, GREEN);
        if self.running {
            self.button([x - 262, 30, 100, 32], "Stop", Hit::Do("stop"), idle, TEXT);
            self.button([x - 374, 30, 100, 32], "Restart", Hit::Do("restart"), idle, TEXT);
            self.button([x - 486, 30, 100, 32], "Save", Hit::Do("save"), idle, TEXT);
        } else { self.button([x - 312, 30, 150, 32], "Start server", Hit::Do("start"), idle, TEXT); }
        let tw = (sw - 20) / TABS.len() as i32;
        for (i, (t, name)) in TABS.iter().enumerate() {
            let b = [10 + i as i32 * tw, 110, tw - 2, 30];
            Self::frame(&mut self.fb, b, if *t == self.tab { PICKED } else { SLOT }); Self::centred(&mut self.fb, b, name, if *t == self.tab { TEXT } else { DIM });
            self.hits.push((b, Hit::Tab(*t)));
        }
        let b = [10, 146, sw - 20, sh - 156];
        Self::frame(&mut self.fb, b, PANEL);
        let (x, y, w, h) = (b[0] + 16, b[1] + 16, b[2] - 32, b[3] - 32);
        let needs = !self.running && !matches!(self.tab, Tab::Worlds | Tab::Log);
        if needs { self.fb.text(x, y, "Start the server to see this.", DIM); }
        else { match self.tab {
            Tab::Worlds => {
                self.fb.text(x, y, "Each world has its own characters and progress. One runs at a time;", DIM);
                self.fb.text(x, y + 14, "starting another one saves and stops the current one first.", DIM);
                let fit = ((h - 100) / 40).max(1);
                self.scroll = self.scroll.min((self.worlds.len() as i32 - fit).max(0));
                for (row, name) in self.worlds.clone().into_iter().skip(self.scroll as usize).take(fit as usize).enumerate() {
                    let r = [x, y + 42 + row as i32 * 40, w, 36];
                    let on = self.running && name == self.world;
                    Self::frame(&mut self.fb, r, if on { PICKED } else { SLOT });
                    self.fb.text(r[0] + 14, r[1] + 14, &name, TEXT);
                    if on { self.fb.text(r[0] + r[2] - 110, r[1] + 14, "running", GREEN); }
                    else { let l = if self.running { "Switch to" } else { "Start" }; self.button([r[0] + r[2] - 126, r[1] + 4, 120, 28], l, Hit::World(name), idle, TEXT); }
                }
                let open = server::network_open(&self.dir);
                self.fb.text(x, y + h - 64, &format!("Other players on your network or the Internet can join (port {}): ", self.port), TEXT);
                self.button([x + w - 150, y + h - 72, 150, 28], if open { "On" } else { "Off" }, Hit::Do("network"), idle, if open { GREEN } else { TEXT });
                self.input([x, y + h - 32, 320, 32], "world", "Name of a new world", false);
                self.button([x + 332, y + h - 32, 150, 32], "Create world", Hit::Do("new world"), idle, TEXT);
            }
            Tab::Rules => {
                self.fb.text(x, y, "Changes work at once. Press Save to keep them.", DIM);
                enum Row { Head(&'static str), Rule(&'static rules::Rule) }
                let rows: Vec<Row> = rules::GROUPS.iter().flat_map(|g| std::iter::once(Row::Head(g.0)).chain(g.1.iter().map(Row::Rule))).collect();
                let fit = ((h - 26) / 28).max(1);
                self.scroll = self.scroll.min((rows.len() as i32 - fit).max(0));
                for (i, row) in rows.iter().skip(self.scroll as usize).take(fit as usize).enumerate() {
                    let ry = y + 26 + i as i32 * 28;
                    match row {
                        Row::Head(t) => self.fb.text(x, ry + 12, t, GOLD),
                        Row::Rule(r) => {
                            self.fb.text(x + 16, ry + 10, &Self::fit(r.1, w - 140), TEXT);
                            let c = [x + w - 110, ry + 2, 110, 24];
                            match self.rules.get(r.0).copied() {
                                None => self.fb.text(c[0] + 50, ry + 10, "-", DIM),
                                Some(_) if self.editing == Some(r.0) => self.input(c, "rule", "", false),
                                Some(v) if r.2 => self.button(c, if v != 0 { "On" } else { "Off" }, Hit::Toggle(r.0, v), true, if v != 0 { GREEN } else { DIM }),
                                Some(v) => self.button(c, &v.to_string(), Hit::Edit(r.0, v), true, TEXT),
                            }
                        }
                    }
                }
            }
            Tab::Accounts => {
                let fit = ((h - 100) / 28).max(1);
                self.scroll = self.scroll.min((self.accounts.len() as i32 - fit).max(0));
                if self.accounts.is_empty() { self.fb.text(x, y, "No accounts yet. Logging in with a new name makes one.", DIM); }
                for (row, (i, a)) in self.accounts.clone().into_iter().enumerate().skip(self.scroll as usize).take(fit as usize).enumerate() {
                    let r = [x, y + row as i32 * 28, w, 26];
                    Self::frame(&mut self.fb, r, if self.picked == Some(i) { PICKED } else { SLOT });
                    self.fb.text(r[0] + 10, r[1] + 9, &a.0, TEXT); self.fb.text(r[0] + 300, r[1] + 9, &format!("{} character slots", a.1), DIM);
                    if a.2 { self.fb.text(r[0] + 470, r[1] + 9, "Admin", GOLD); }
                    self.hits.push((r, Hit::Pick(i)));
                }
                let yy = y + h - 76;
                let admin = self.picked.and_then(|i| self.accounts.get(i)).map_or(false, |a| a.2);
                self.button([x + 444, yy, 150, 32], if admin { "Remove admin" } else { "Make admin" }, Hit::Do("admin"), self.picked.is_some(), TEXT);
                self.input([x, yy, 270, 32], "newpass", "New password for the selected account", true);
                self.button([x + 282, yy, 150, 32], "Set password", Hit::Do("set password"), self.picked.is_some(), TEXT);
                self.button([x + w - 170, yy, 170, 32], "Delete account", Hit::Do("delete account"), self.picked.is_some(), RED);
                self.input([x, yy + 44, 270, 32], "name", "New account name", false);
                self.input([x + 282, yy + 44, 270, 32], "pass", "Password", true);
                self.button([x + w - 170, yy + 44, 170, 32], "Create account", Hit::Do("create account"), true, TEXT);
            }
            Tab::Characters => {
                let fit = ((h - 140) / 28).max(1);
                self.scroll = self.scroll.min((self.characters.len() as i32 - fit).max(0));
                if self.characters.is_empty() { self.fb.text(x, y, "No characters yet.", DIM); }
                for (row, (i, c)) in self.characters.clone().into_iter().enumerate().skip(self.scroll as usize).take(fit as usize).enumerate() {
                    let r = [x, y + row as i32 * 28, w, 26];
                    Self::frame(&mut self.fb, r, if self.picked == Some(i) { PICKED } else { SLOT });
                    self.fb.text(r[0] + 10, r[1] + 9, &c.1, TEXT); self.fb.text(r[0] + 300, r[1] + 9, &format!("account {}", c.2), DIM);
                    self.hits.push((r, Hit::Pick(i)));
                }
                for (n, (key, hint, label)) in [("shillings", "How many shillings", "Give shillings"), ("health", "Max health", "Set health"), ("class level", "Class level 1-6", "Give class level")].into_iter().enumerate() {
                    let yy = y + h - 120 + n as i32 * 44;
                    self.input([x, yy, 270, 32], key, hint, false);
                    self.button([x + 282, yy, 190, 32], label, Hit::Do(key), self.picked.is_some(), TEXT);
                }
            }
            Tab::Bots => {
                let fit = ((h - 26) / 20).max(1);
                self.scroll = self.scroll.min((self.bots.len() as i32 - fit).max(0));
                if self.bots.is_empty() { self.fb.text(x, y, "No bots right now.", DIM); }
                else {
                    self.fb.text(x, y, "Name", GOLD); self.fb.text(x + 210, y, "Doing", GOLD); self.fb.text(x + 420, y, "Where", GOLD);
                    for (row, b) in self.bots.iter().skip(self.scroll as usize).take(fit as usize).enumerate() {
                        let ry = y + 26 + row as i32 * 20;
                        self.fb.text(x, ry, &Self::fit(&b[0], 200), TEXT); self.fb.text(x + 210, ry, &b[1], DIM); self.fb.text(x + 420, ry, &Self::fit(&b[2], w - 420), DIM);
                    }
                }
            }
            Tab::Console => {
                let fit = ((h - 46) / 15).max(1) as usize;
                self.scroll = self.scroll.min(self.console.len().saturating_sub(fit) as i32);
                let end = self.console.len() - self.scroll as usize;
                for (row, l) in self.console[end.saturating_sub(fit)..end].iter().enumerate() { self.fb.text(x, y + row as i32 * 15, &Self::fit(l, w), TEXT); }
                self.input([x, y + h - 32, w - 112, 32], "command", "Admin command, for example: who", false);
                self.button([x + w - 100, y + h - 32, 100, 32], "Send", Hit::Do("command"), idle, TEXT);
            }
            Tab::Log => {
                let fit = (h / 15).max(1) as usize;
                self.scroll = self.scroll.min(self.log.len().saturating_sub(fit) as i32);
                let end = self.log.len() - self.scroll as usize;
                if self.log.is_empty() { self.fb.text(x, y, "Nothing in the server log yet.", DIM); }
                for (row, l) in self.log[end.saturating_sub(fit)..end].iter().enumerate() { self.fb.text(x, y + row as i32 * 15, &Self::fit(l, w), DIM); }
            }
        } }
        if self.closing {
            self.hits.clear();
            let b = [(sw - 440) / 2, (sh - 230) / 2, 440, 230];
            Self::frame(&mut self.fb, b, SLOT);
            Self::centred(&mut self.fb, [b[0], b[1] + 30, b[2], 16], "The server is still running.", TEXT);
            for (i, label) in ["Save, stop the server and close", "Close, leave the server running", "Cancel"].into_iter().enumerate() {
                self.button([b[0] + 50, b[1] + 72 + i as i32 * 48, 340, 36], label, Hit::Close(i as u8), true, TEXT);
            }
        }
    }
}
impl mq::EventHandler for App {
    fn update(&mut self) { self.tick(); std::thread::sleep(Duration::from_millis(15)); }
    fn draw(&mut self) {
        let (w, h) = mq::window::screen_size(); let (w, h) = (w as usize, h as usize);
        if w == 0 || h == 0 { return; }
        if (self.fb.w, self.fb.h) != (w, h) { self.fb = Fb::new(w, h); }
        self.paint(w as i32, h as i32);
        let rgba: Vec<u8> = self.fb.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]).collect();
        let ctx = &mut *self.ctx;
        if !matches!(&self.quad, Some((_, _, a, b)) if (*a, *b) == (w, h)) {
            let shader = ctx.new_shader(mq::ShaderSource::Glsl { vertex: "#version 120\nattribute vec2 pos; varying vec2 vUv;\nvoid main() { vUv = vec2(pos.x, 1.0 - pos.y); gl_Position = vec4(pos * 2.0 - 1.0, 0.0, 1.0); }", fragment: "#version 120\nuniform sampler2D tex; varying vec2 vUv;\nvoid main() { gl_FragColor = texture2D(tex, vUv); }" },
                mq::ShaderMeta { images: vec!["tex".into()], uniforms: mq::UniformBlockLayout { uniforms: vec![] } }).unwrap_or_else(|e| { eprintln!("{e}"); std::process::exit(1) });
            let pipe = ctx.new_pipeline(&[mq::BufferLayout::default()], &[mq::VertexAttribute::new("pos", mq::VertexFormat::Float2)], shader, Default::default());
            if let Some((_, b, _, _)) = self.quad.take() { ctx.delete_texture(b.images[0]); ctx.delete_buffer(b.vertex_buffers[0]); ctx.delete_buffer(b.index_buffer); }
            let quad: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
            let tex = ctx.new_texture_from_data_and_format(&rgba, mq::TextureParams { width: w as u32, height: h as u32, min_filter: mq::FilterMode::Nearest, mag_filter: mq::FilterMode::Nearest, ..Default::default() });
            let bind = mq::Bindings { vertex_buffers: vec![ctx.new_buffer(mq::BufferType::VertexBuffer, mq::BufferUsage::Immutable, mq::BufferSource::slice(&quad))], index_buffer: ctx.new_buffer(mq::BufferType::IndexBuffer, mq::BufferUsage::Immutable, mq::BufferSource::slice(&[0u32, 1, 2, 0, 2, 3])), images: vec![tex] };
            self.quad = Some((pipe, bind, w, h));
        }
        let (pipe, bind, _, _) = self.quad.as_ref().unwrap();
        ctx.texture_update(bind.images[0], &rgba);
        ctx.begin_default_pass(mq::PassAction::clear_color(0.0, 0.0, 0.0, 1.0));
        ctx.apply_pipeline(pipe); ctx.apply_bindings(bind); ctx.draw(0, 6, 1);
        ctx.end_render_pass(); ctx.commit_frame();
    }
    fn mouse_button_down_event(&mut self, b: mq::MouseButton, x: f32, y: f32) { if b == mq::MouseButton::Left { self.click(x, y); } }
    fn mouse_wheel_event(&mut self, _: f32, y: f32) {
        if y == 0.0 { return; }
        // the console and the log are read from the bottom
        let up = if matches!(self.tab, Tab::Console | Tab::Log) { 3 } else { -1 };
        self.scroll = (self.scroll + y.signum() as i32 * up).max(0);
    }
    fn char_event(&mut self, c: char, _: mq::KeyMods, _: bool) {
        let Some(f) = self.focus else { return };
        if c.is_control() || !c.is_ascii() { return; }
        let v = self.fields.entry(f).or_default(); if v.len() < 200 { v.push(c); }
    }
    fn key_down_event(&mut self, k: K, _: mq::KeyMods, repeat: bool) {
        match k {
            K::Backspace => { if let Some(f) = self.focus { self.fields.entry(f).or_default().pop(); } }
            K::Escape if !repeat => { self.focus = None; self.editing = None; self.closing = false; }
            K::Enter | K::KpEnter if !repeat => match self.focus {
                Some("rule") => {
                    let v = self.field("rule");
                    if let (Some(p), Ok(n)) = (self.editing, v.parse::<i32>()) { self.admin(format!("set object {{prime}} property {p} int {n}")); (self.editing, self.focus) = (None, None); }
                    else { self.message = "Type a whole number.".into(); }
                }
                Some("command") => self.act("command"),
                Some("world") => self.act("new world"),
                _ => {}
            },
            _ => {}
        }
    }
    fn quit_requested_event(&mut self) {
        if !self.leave && (self.running || self.busy.is_some()) { mq::window::cancel_quit(); self.closing = self.busy.is_none(); }
    }
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let arg = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).cloned();
    let dir = PathBuf::from(arg("--dir").unwrap_or(".".into()));
    let (client, assets) = (arg("--client").unwrap_or("prime_rust_client".into()), arg("--assets").unwrap_or("assets".into()));
    let port: u16 = arg("--port").and_then(|p| p.parse().ok()).unwrap_or(5960);
    let admin: u16 = arg("--admin-port").and_then(|p| p.parse().ok()).unwrap_or(9999);
    gfx::init(&assets);
    let mut conf = mq::conf::Conf { window_title: "Meridian 59 Prime launcher".into(), window_width: 960, window_height: 640, ..Default::default() };
    conf.platform.linux_backend = mq::conf::LinuxBackend::X11WithWaylandFallback;
    mq::start(conf, move || {
        let ((jobs, job_rx), (news_tx, news)) = (mpsc::channel(), mpsc::channel());
        let s = server::Server::new(dir.clone(), port, admin, news_tx);
        std::thread::spawn(move || s.run(job_rx));
        Box::new(App { ctx: mq::window::new_rendering_backend(), jobs, news, client, assets, dir, port, running: false, known: false, world: server::MAIN.into(), worlds: vec![], busy: None, message: String::new(),
            tab: Tab::Worlds, scroll: 0, fields: HashMap::new(), focus: None, editing: None, picked: None, delete_armed: false,
            rules: HashMap::new(), accounts: vec![], characters: vec![], bots: vec![], console: vec![], log: vec![],
            closing: false, quit_after_stop: false, leave: false, refreshed: Instant::now(), hits: vec![], fb: Fb::new(960, 640), quad: None })
    });
}
