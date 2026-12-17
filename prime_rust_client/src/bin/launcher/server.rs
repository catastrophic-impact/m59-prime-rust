// Everything that talks to the server: its admin port, starting and stopping it, and the worlds. Runs on a worker thread so the window never waits.
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};
use std::collections::HashMap;

pub const MAIN: &str = "Main";
pub enum Job { Start(String), Stop, Restart, Save, NewWorld(String), Load(super::Tab), Admin(String, super::Tab), Console(String) }
pub enum News {
    Status { running: bool, world: String, worlds: Vec<String>, busy: Option<String> },
    Message(String), Rules(HashMap<String, i64>), Accounts(Vec<(String, String, bool)>), Characters(Vec<(i32, String, String)>), Bots(Vec<[String; 3]>), Console(Vec<String>),
}
/// the Worlds tab switch (file `network` in the run folder): on = the server listens on every network interface
pub fn network_open(dir: &Path) -> bool { std::fs::read_to_string(dir.join("network")).map_or(false, |s| s.trim() == "on") }
pub struct Server { pub dir: PathBuf, pub port: u16, pub admin: u16, conn: Option<TcpStream>, n: u64, prime: Option<i32>, rooms: HashMap<i32, String>, names: HashMap<i32, String>, tx: Sender<News> }
impl Server {
    pub fn new(dir: PathBuf, port: u16, admin: u16, tx: Sender<News>) -> Server { Server { dir, port, admin, conn: None, n: 0, prime: None, rooms: HashMap::new(), names: HashMap::new(), tx } }
    fn ask(&mut self, cmd: &str) -> Result<Vec<String>, String> {
        if self.conn.is_none() {
            let s = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], self.admin)), Duration::from_millis(500)).map_err(|e| e.to_string())?;
            s.set_read_timeout(Some(Duration::from_millis(100))).ok(); self.conn = Some(s);
        }
        self.n += 1;
        // a command that always answers with one known line marks the end of the reply
        let mark = format!("LAUNCHEREND{}", self.n); let end = format!("Cannot find account {mark}.");
        let s = self.conn.as_mut().unwrap();
        let r = (|| {
            s.write_all(format!("{cmd}\rshow account {mark}\r").as_bytes()).map_err(|e| e.to_string())?;
            let (mut got, t0, mut buf) = (String::new(), Instant::now(), [0u8; 16384]);
            loop {
                match s.read(&mut buf) {
                    Ok(0) => return Err("the server closed the connection".to_string()),
                    Ok(n) => { got.extend(buf[..n].iter().map(|&c| c as char)); if let Some(p) = got.find(&end) { return Ok(got[..p].lines().map(String::from).collect()); } }
                    Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => if t0.elapsed() > Duration::from_secs(20) { return Err("the server did not answer".into()) },
                    Err(e) => return Err(e.to_string()),
                }
            }
        })();
        if r.is_err() { self.conn = None; }
        r
    }
    fn up(&mut self) -> bool { self.ask("show time").is_ok() }
    fn worlds_dir(&self) -> PathBuf { self.dir.join("worlds") }
    fn save_of(&self, world: &str) -> PathBuf { if world == MAIN { self.dir.join("save/world.save") } else { self.worlds_dir().join(world).join("world.save") } }
    fn worlds(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(self.worlds_dir()).into_iter().flatten().filter_map(|e| e.ok()).filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        v.sort_by_key(|n| n.to_lowercase()); v.insert(0, MAIN.into()); v
    }
    /// the world that runs, or ran last
    fn world(&self) -> String { std::fs::read_to_string(self.dir.join("world_name")).ok().map(|s| s.trim().to_string()).filter(|w| self.worlds().contains(w)).unwrap_or(MAIN.into()) }
    fn status(&mut self, busy: Option<String>) -> bool {
        let running = self.up();
        let _ = self.tx.send(News::Status { running, world: self.world(), worlds: self.worlds(), busy }); running
    }
    fn say(&self, s: impl Into<String>) { let _ = self.tx.send(News::Message(s.into())); }
    fn stop(&mut self) -> Result<(), String> {
        if !self.up() { return Ok(()); }
        self.status(Some("Saving and stopping...".into()));
        let _ = self.ask("terminate save");
        self.conn = None; self.prime = None; self.rooms.clear(); self.names.clear();
        for _ in 0..120 {
            std::thread::sleep(Duration::from_millis(500));
            if TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], self.admin)), Duration::from_millis(300)).is_err() { self.conn = None; return Ok(()); }
        }
        Err("The server is still running after a minute. Look at the Log tab.".into())
    }
    fn start(&mut self, world: &str) -> Result<(), String> {
        if self.up() { if self.world() == world { return Ok(()); } self.stop()?; }
        let save = self.save_of(world);
        std::fs::create_dir_all(save.parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
        std::fs::write(self.dir.join("world_name"), world).map_err(|e| e.to_string())?;
        self.status(Some(format!("Starting {world}...")));
        let log = std::fs::File::create(self.dir.join("server.log")).map_err(|e| e.to_string())?;
        let err = log.try_clone().map_err(|e| e.to_string())?;
        // setsid: the server is its own session and keeps running without the launcher
        let ok = std::process::Command::new("setsid").args(["-f", "./prime_rust", "serve", "--data", "data.txt", "--kodbase", "kodbase.txt", "--rsc", "rsc", "--rooms", "rooms", "--pathcache", "pathgrids", "--lua", "scripts", "--save"]).arg(&save)
            .args(["--closed", "--bind", if network_open(&self.dir) { "0.0.0.0" } else { "127.0.0.1" }]).args(["--port", &self.port.to_string(), "--admin-port", &self.admin.to_string()]).current_dir(&self.dir).stdin(std::process::Stdio::null()).stdout(log).stderr(err).status().map_err(|e| e.to_string())?;
        if !ok.success() { return Err("The server program could not be started.".into()); }
        for _ in 0..180 {
            std::thread::sleep(Duration::from_millis(500));
            if self.up() { return Ok(()); }
        }
        Err("The server did not come up in 90 seconds. Look at the Log tab.".into())
    }
    fn prime(&mut self) -> Result<i32, String> {
        if let Some(p) = self.prime { return Ok(p); }
        let out = self.ask("send object 0 GetPrime")?;
        let p = out.iter().find_map(|l| l.strip_prefix(": OBJECT ")?.trim().parse().ok()).ok_or("this world has no Prime rules")?;
        self.prime = Some(p); Ok(p)
    }
    /// the text a message answers with
    fn text(&mut self, obj: i32, msg: &str) -> Result<Option<String>, String> {
        Ok(self.ask(&format!("send object {obj} {msg}"))?.iter().find_map(|l| Some(l.split_once("== \"")?.1.trim_end_matches('"').to_string())))
    }
    fn prop(lines: &[String], name: &str) -> Option<i64> {
        lines.iter().find_map(|l| { let (k, v) = l.split_once('=')?; if !k.trim_start_matches(':').trim().eq_ignore_ascii_case(name) { return None; } v.trim().strip_prefix("INT ")?.parse().ok() })
    }
    fn load(&mut self, tab: super::Tab) -> Result<(), String> {
        use super::Tab as T;
        let news = match tab {
            T::Rules => {
                let p = self.prime()?; let out = self.ask(&format!("show object {p}"))?;
                News::Rules(super::rules::GROUPS.iter().flat_map(|g| g.1.iter()).filter_map(|r| Some((r.0.to_string(), Self::prop(&out, r.0)?))).collect())
            }
            T::Accounts => News::Accounts(self.ask("show accounts")?.iter().filter_map(|l| {
                let w: Vec<&str> = l.split_whitespace().collect();
                if w.len() < 4 || w[0].parse::<i32>().is_err() { return None; }
                Some((w[1..w.len() - 2].join(" "), w[w.len() - 1].to_string(), w[w.len() - 2] == "1"))
            }).collect()),
            T::Characters => {
                let mut v = vec![];
                for l in self.ask("show users")? {
                    let w: Vec<&str> = l.split_whitespace().collect();
                    let (Some(Ok(o)), Some(acc)) = (w.first().map(|x| x.parse::<i32>()), w.get(1)) else { continue };
                    let first = self.ask(&format!("send object {o} IsFirstTime"))?.iter().any(|l| l.trim() == ": INT 1" || l.trim() == ": INT 3");
                    if first { continue; }
                    if let Some(n) = self.text(o, "GetTrueName")? { v.push((o, n, acc.to_string())); }
                }
                v.sort_by_key(|c| c.1.to_lowercase()); News::Characters(v)
            }
            T::Bots => {
                let ids: Vec<i32> = self.ask("show instances PlayerBot")?.iter().filter(|l| l.contains("OBJECT") && !l.contains("instances")).flat_map(|l| l.split("OBJECT").skip(1).filter_map(|x| x.trim().parse().ok()).collect::<Vec<i32>>()).collect();
                let doing = ["", "Idle", "Relaxing", "Walking", "Errand", "Talking", "Traveling", "Reading globe", "Leaving town", "Relaxing at inn", "Shopping", "Hunting", "In the underworld"];
                let mut v = vec![];
                for o in ids {
                    let out = self.ask(&format!("show object {o}"))?;
                    let name = match self.names.get(&o) { Some(n) => n.clone(), None => { let n = self.text(o, "GetTrueName")?.unwrap_or(format!("Bot {o}")); self.names.insert(o, n.clone()); n } };
                    let rid = Self::prop(&out, "piNavRid").unwrap_or(0) as i32;
                    if rid != 0 && !self.rooms.contains_key(&rid) {
                        let room = self.ask(&format!("send object 0 FindRoomByNum num int {rid}"))?.iter().find_map(|l| l.strip_prefix(": OBJECT ")?.trim().parse::<i32>().ok());
                        let n = match room { Some(r) => self.text(r, "GetName")?, None => None };
                        self.rooms.insert(rid, n.unwrap_or(format!("room {rid}")));
                    }
                    let d = Self::prop(&out, "piDoing").unwrap_or(0) as usize;
                    v.push([name, doing.get(d).copied().unwrap_or("").to_string(), self.rooms.get(&rid).cloned().unwrap_or_default()]);
                }
                v.sort_by_key(|b| b[0].to_lowercase()); News::Bots(v)
            }
            _ => return Ok(()),
        };
        let _ = self.tx.send(news); Ok(())
    }
    fn job(&mut self, j: Job) -> Result<(), String> {
        match j {
            Job::Start(w) => { self.start(&w)?; self.say(format!("{w} is running.")); }
            Job::Stop => { self.stop()?; self.say("Saved and stopped."); }
            Job::Restart => { let w = self.world(); self.stop()?; self.start(&w)?; self.say(format!("{w} was restarted.")); }
            Job::Save => { self.ask("save game")?; self.say("Saved."); }
            Job::NewWorld(n) => {
                if n.is_empty() || !n.chars().all(|c| c.is_ascii_alphanumeric() || " -_".contains(c)) { return Err("A world name can have letters, numbers, spaces, - and _.".into()); }
                if self.worlds().iter().any(|w| w.eq_ignore_ascii_case(&n)) { return Err("There is already a world with that name.".into()); }
                std::fs::create_dir_all(self.worlds_dir().join(&n)).map_err(|e| e.to_string())?; self.say(format!("World {n} created. Press Start next to it."));
            }
            Job::Load(t) => self.load(t)?,
            Job::Admin(cmd, t) => {
                // {prime} = the object that holds the Prime rules
                let cmd = if cmd.contains("{prime}") { cmd.replace("{prime}", &self.prime()?.to_string()) } else { cmd };
                let out = self.ask(&cmd)?;
                if let Some(bad) = out.iter().find(|l| l.starts_with("Cannot") || l.starts_with("Unknown") || l.starts_with("Invalid") || l.contains("already exists")) { return Err(bad.clone()); }
                self.say("Done."); self.load(t)?;
            }
            Job::Console(cmd) => { let mut out = self.ask(&cmd)?; out.insert(0, format!("> {cmd}")); let _ = self.tx.send(News::Console(out)); }
        }
        Ok(())
    }
    pub fn run(mut self, rx: Receiver<Job>) {
        loop {
            match rx.recv_timeout(Duration::from_secs(1)) {
                Ok(j) => { if let Err(e) = self.job(j) { self.say(e); } self.status(None); }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => { if !self.status(None) { self.prime = None; } }
                Err(_) => return,
            }
        }
    }
}
