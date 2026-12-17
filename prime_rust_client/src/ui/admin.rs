// The admin tools (web client AdminConsole.tsx + PrimeAdminTabs.tsx), for characters of an admin account: a command line with the server's answers over seven tabs.
// Server commands go as BP_ADMIN, DM commands as a say of kind SAY_DM, the item/creature/character tools as UC_SHARDS lines "padmin ..." (primeadmin.kod).
use super::*;
use crate::{friends::command as shards, proto_gen as P};
const GOLD: u32 = 0xffffd060;
const W: i32 = 700; const H: i32 = 600; const ROW: i32 = 18;
const TABS: [&str; 7] = ["Travel", "Players", "Self", "World", "Items", "Creatures", "Character"];
const CITIES: [(&str, u32); 10] = [("Tos", 50), ("Barloque", 102), ("Marion", 200), ("Cor Noth", 150), ("Raza", 300), ("Jasper", 350), ("Ko'catan", 2000), ("Castle Victoria", 38), ("Brax", 828), ("Underworld", 1)];
const PROVING_GROUNDS: u32 = 4300;
const SAY_DM: u8 = 9;
const SCHOOLS: [&str; 8] = ["", "Shal'ille", "Qor", "Kraanan", "Faren", "Riija", "Jala", "Crafting"];
const CLASSES: [&str; 6] = ["no class", "Warrior", "Monk", "Paladin", "Elementalist", "Priest"];
// the text fields
const CMD: usize = 0; const FIND: usize = 1; const MONSTER: usize = 2; const PLACE: usize = 3; const MESSAGE: usize = 4; const COUNT: usize = 5; const GOLD_N: usize = 6; const HP: usize = 7; const PERCENT: usize = 8;
#[derive(Clone, PartialEq)] pub(super) enum Btn { Close, Clear, Tab(usize), Field(usize), Room(u32), Go, City(u32), User(u32), Row(usize), Line(String), Dm(String), DmField(&'static str, usize), ClearBag, Pad(String), ForUser(u8), Give(bool), Gold(bool), Spawn, Disguise, SetHp, ShowAll, SetAbility, RemoveAbility }
pub(super) struct Panel { pub(super) open: bool, tab: usize, focus: Option<usize>, fields: [String; 9], history: Vec<String>, at: Option<usize>, out_scroll: i32, scroll: i32, user: Option<u32>, room: Option<u32>, row: Option<usize>, status: String, confirm: bool, all: bool, rooms: Option<Vec<(u32, String, String)>>, asked: (usize, Option<String>) }
impl Default for Panel {
    fn default() -> Panel {
        let mut fields: [String; 9] = Default::default();
        for (i, v) in [(COUNT, "1"), (GOLD_N, "5000"), (HP, "100"), (PERCENT, "1")] { fields[i] = v.into(); }
        Panel { open: false, tab: 0, focus: Some(CMD), fields, history: vec![], at: None, out_scroll: 0, scroll: 0, user: None, room: None, row: None, status: String::new(), confirm: false, all: false, rooms: None, asked: (usize::MAX, None) }
    }
}
/// rooms.json: [{"rid":1,"name":"...","roo":"..."},...]
fn rooms(assets: &str) -> Vec<(u32, String, String)> {
    let json = std::fs::read_to_string(format!("{assets}/rooms.json")).unwrap_or_default();
    json.split("\"rid\":").skip(1).filter_map(|p| {
        let w: Vec<&str> = p.split('"').collect();
        Some((w.first()?.trim_end_matches(',').parse().ok()?, w.get(3)?.to_string(), w.get(7)?.to_string()))
    }).collect()
}
impl Ui {
    pub(super) fn admin_open(&mut self) { (self.admin.open, self.admin.focus, self.admin.asked, self.menu) = (true, Some(CMD), (usize::MAX, None), false); }
    pub(super) fn admin_wants_keys(&self) -> bool { self.admin.open && self.admin.focus.is_some() }
    fn admin_button_at(&mut self, fb: &mut Fb, b: [i32; 4], label: &str, hit: Btn, on: bool) {
        Self::frame(fb, b, SLOT); if on { self.hits.push((b, Hit::Admin(hit))); }
        let t = gfx::fit(label, b[2] - 4); fb.text(b[0] + (b[2] - gfx::width(t)) / 2, b[1] + (b[3] - 8) / 2, t, if on { TEXT } else { DIM });
    }
    fn admin_field(&mut self, fb: &mut Fb, b: [i32; 4], f: usize, hint: &str) {
        Self::frame(fb, b, if self.admin.focus == Some(f) { PICKED } else { SLOT }); self.hits.push((b, Hit::Admin(Btn::Field(f))));
        let v = &self.admin.fields[f];
        if v.is_empty() && self.admin.focus != Some(f) { fb.text(b[0] + 7, b[1] + (b[3] - 8) / 2, gfx::fit(hint, b[2] - 14), DIM); return; }
        let s = format!("{v}{}", if self.admin.focus == Some(f) { "_" } else { "" }); fb.text(b[0] + 7, b[1] + (b[3] - 8) / 2, gfx::tail(&s, b[2] - 14), TEXT);
    }
    fn admin_list(&mut self, fb: &mut Fb, b: [i32; 4], rows: &[(String, Btn, bool)]) {
        Self::frame(fb, b, SLOT);
        let fit = ((b[3] - 4) / ROW).max(1) as usize;
        self.admin.scroll = self.admin.scroll.clamp(0, rows.len().saturating_sub(fit) as i32);
        for (i, (label, hit, picked)) in rows.iter().skip(self.admin.scroll as usize).take(fit).enumerate() {
            let r = [b[0] + 2, b[1] + 2 + i as i32 * ROW, b[2] - 4, ROW];
            if *picked { fb.rect(r[0], r[1], r[2], r[3], PICKED); }
            fb.text(r[0] + 6, r[1] + 5, gfx::fit(label, r[2] - 12), TEXT); self.hits.push((r, Hit::Admin(hit.clone())));
        }
    }
    /// the player the Items and Character tabs act on, when it is not us
    fn admin_other(&self, g: &Game) -> Option<String> { let id = self.admin.user.filter(|id| *id != g.me)?; g.players.iter().find(|p| p.0 == id).map(|p| p.1.clone()) }
    pub(super) fn admin_window(&mut self, fb: &mut Fb, g: &mut Game, sw: i32, sh: i32) {
        if !self.admin.open { return; }
        let h = H.min(sh - 4); let b = [(sw - W) / 2, ((sh - h) / 2).max(0), W, h]; let [x, y, w, _] = b;
        Self::frame(fb, b, PANEL); self.hits.push((b, Hit::Panel));
        fb.title(x + 12, y + 10, "Admin tools", GOLD);
        fb.text(x + w - 16, y + 12, "x", DIM); self.hits.push(([x + w - 30, y, 30, 30], Hit::Admin(Btn::Close)));
        let out = [x + 8, y + 32, w - 16, 140];
        Self::frame(fb, out, SLOT);
        let lines: Vec<String> = g.admin_text.lines().flat_map(|l| if l.is_empty() { vec![String::new()] } else { gfx::wrap(l, out[2] - 20) }).collect();
        let fit = ((out[3] - 8) / 14) as usize;
        self.admin.out_scroll = self.admin.out_scroll.clamp(0, lines.len().saturating_sub(fit) as i32);
        let first = lines.len().saturating_sub(fit + self.admin.out_scroll as usize);
        for (i, l) in lines.iter().skip(first).take(fit).enumerate() { fb.text(out[0] + 10, out[1] + 6 + i as i32 * 14, l, TEXT); }
        self.admin_field(fb, [x + 8, y + 178, w - 16, 26], CMD, "A server command, or dm and a DM command. Enter sends it");
        let tw = (w - 16) / 7;
        for (i, t) in TABS.iter().enumerate() {
            let r = [x + 8 + i as i32 * tw, y + 210, tw - 2, 24];
            Self::frame(fb, r, if i == self.admin.tab { PICKED } else { SLOT }); self.hits.push((r, Hit::Admin(Btn::Tab(i))));
            fb.text(r[0] + (r[2] - gfx::width(t)) / 2, r[1] + 8, t, TEXT);
        }
        let top = y + 242; let bottom = y + h - 36; let me = g.me;
        let other = self.admin_other(g);
        // the lists are asked for once, the character again whenever the tab or the player picked changes
        let ask = (self.admin.tab, other.clone());
        if self.admin.asked != ask {
            self.admin.asked = ask;
            let to = other.as_ref().map_or(String::new(), |n| format!(" to {n}"));
            let lines = match self.admin.tab {
                4 if g.group.admin.items.is_empty() => vec!["padmin list items".to_string()],
                5 if g.group.admin.monsters.is_empty() => vec!["padmin list monsters".to_string()],
                6 => { let mut v = vec![format!("padmin char{to}")]; if g.group.admin.abilities.is_empty() { v.push("padmin list abilities".into()); } v }
                _ => vec![],
            };
            for l in lines { if let Err(e) = shards(&mut g.conn, &l) { eprintln!("admin: {e}"); } }
        }
        let find = self.admin.fields[FIND].trim().to_lowercase();
        match self.admin.tab {
            0 => {
                for (i, (name, rid)) in CITIES.iter().enumerate() { self.admin_button_at(fb, [x + 8 + (i as i32 % 5) * 137, top + (i as i32 / 5) * 28, 133, 25], name, Btn::City(*rid), true); }
                self.admin_field(fb, [x + 8, top + 60, 290, 26], FIND, "Find a room: name or number");
                self.admin_button_at(fb, [x + 302, top + 60, 110, 26], "Go there", Btn::Go, true);
                self.admin_button_at(fb, [x + 416, top + 60, 130, 26], "Where am I?", Btn::Dm("get roo".into()), true);
                self.admin_button_at(fb, [x + 550, top + 60, 142, 26], "Proving Grounds", Btn::City(PROVING_GROUNDS), true);
                let assets = self.assets.clone();
                let all = self.admin.rooms.get_or_insert_with(|| rooms(&assets));
                let rows: Vec<_> = all.iter().filter(|r| find.is_empty() || r.1.to_lowercase().contains(&find) || r.2.contains(&find) || r.0.to_string().starts_with(&find))
                    .map(|r| (format!("{}   {}   ({})", r.0, r.1, r.2), Btn::Room(r.0), self.admin.room == Some(r.0))).collect();
                self.admin_list(fb, [x + 8, top + 92, w - 16, bottom - top - 92], &rows);
            }
            1 => {
                let mut ps = g.players.clone(); ps.sort_by_key(|p| p.1.to_lowercase());
                let rows: Vec<_> = ps.iter().map(|p| (if p.0 == me { format!("{} (you)", p.1) } else { p.1.clone() }, Btn::User(p.0), self.admin.user == Some(p.0))).collect();
                self.admin_list(fb, [x + 8, top, 290, bottom - top], &rows);
                for (i, (label, tip)) in [("Show", "Everything about their character"), ("Go to", "Teleport to them"), ("Bring here", "Teleport them to you"), ("Rescue", "Send them somewhere safe")].into_iter().enumerate() {
                    let yy = top + i as i32 * 56;
                    self.admin_button_at(fb, [x + 312, yy, 160, 28], label, Btn::ForUser(i as u8), self.admin.user.is_some());
                    fb.text(x + 312, yy + 36, tip, DIM);
                }
            }
            2 | 3 => {
                let dm = |l: &'static str, c: &str| (l, Btn::Dm(c.to_string()));
                let weather = |how: &str| ["rain", "snow", "sand", "fireworks", "clear"].iter().zip(["Rain", "Snow", "Sandstorm", "Fireworks", "Clear"]).map(|(c, l)| (l, Btn::Pad(format!("padmin weather {c} {how}")))).collect::<Vec<_>>();
                let rows: Vec<(&str, Option<(usize, &str)>, Vec<(&str, Btn)>)> = if self.admin.tab == 2 { vec![
                    ("Powers", None, vec![dm("Immortal", "immortal"), dm("Mortal", "mortal"), dm("Boost stats", "boost stats"), dm("Get spells", "get spells"), dm("Get skills", "get skills"), dm("Clear abilities", "clear abilities")]),
                    ("Seen", None, vec![dm("Hidden", "hidden"), dm("Invisible", "blank"), dm("Plain", "plain"), dm("Stealth on", "stealth on"), dm("Stealth off", "stealth off"), dm("Anonymous", "anonymous")]),
                    ("Karma", None, vec![dm("Good", "good"), dm("Neutral", "neutral"), dm("Evil", "evil"), dm("Appeals on", "appeal on"), dm("Appeals off", "appeal off")]),
                    ("Items", None, vec![dm("Weapons", "get weapons"), dm("Armor", "get armor"), dm("Reagents", "get reagents"), dm("Potions", "get potions"), dm("Scrolls", "get scrolls"), (if self.admin.confirm { "Really clear?" } else { "Clear inventory" }, Btn::ClearBag)]),
                ] } else { vec![
                    ("Time", None, vec![dm("Morning", "morning"), dm("Afternoon", "afternoon"), dm("Evening", "evening"), dm("Night", "night"), dm("Real time", "restore time")]),
                    ("Weather here", None, weather("here")),
                    ("Weather all", None, weather("all")),
                    ("Monsters", Some((MONSTER, "A monster: giant rat")), vec![("Make", Btn::DmField("monster", MONSTER)), dm("Call one", "call monster"), dm("Rumble", "rumble")]),
                    ("Place", Some((PLACE, "Scenery or a light: brazier")), vec![("Place", Btn::DmField("place", PLACE)), dm("Lights?", "help lights"), dm("Scenery?", "help scenery"), dm("Event sign", "event sign")]),
                    ("Message", Some((MESSAGE, "A message")), vec![("To everyone", Btn::DmField("systemmessage", MESSAGE)), ("To this room", Btn::DmField("lemote", MESSAGE))]),
                    ("Server", None, [("Who", "who"), ("Status", "show status"), ("Clock", "show time"), ("Save game", "save game")].iter().map(|(l, c)| (*l, Btn::Line(c.to_string()))).chain([dm("DM help", "help")]).collect()),
                ] };
                let (left, bw) = (x + 104, 114);
                let mut yy = top;
                for (label, field, buttons) in rows {
                    fb.text(x + 10, yy + 9, label, DIM);
                    if let Some((f, hint)) = field { self.admin_field(fb, [left, yy, 5 * (bw + 3) - 3, 25], f, hint); yy += 28; }
                    for (i, (text, hit)) in buttons.iter().enumerate() {
                        if i == 5 { yy += 28; }
                        self.admin_button_at(fb, [left + (i as i32 % 5) * (bw + 3), yy, bw, 25], text, hit.clone(), true);
                    }
                    yy += 35;
                }
            }
            4 | 5 => {
                let items = self.admin.tab == 4;
                let names = if items { &g.group.admin.items } else { &g.group.admin.monsters };
                let mut shown: Vec<(usize, &String)> = names.iter().enumerate().filter(|n| find.is_empty() || n.1.to_lowercase().contains(&find)).collect();
                shown.sort_by_key(|n| n.1.to_lowercase());
                let rows: Vec<_> = shown.iter().map(|(i, n)| (n.to_string(), Btn::Row(*i), self.admin.row == Some(*i))).collect();
                self.admin_field(fb, [x + 8, top, 290, 26], FIND, "Find");
                let what = if items { "items" } else { "creatures" };
                fb.text(x + 310, top + 9, &if names.is_empty() { format!("Asking the server for the {what}...") } else { format!("{} of {} {what}", rows.len(), names.len()) }, DIM);
                self.admin_list(fb, [x + 8, top + 32, w - 16, bottom - top - 32 - 68], &rows);
                let (by, picked) = (bottom - 62, self.admin.row.is_some());
                if items {
                    let to = other.as_ref().map_or("Give to the picked player".to_string(), |n| format!("Give to {n}"));
                    self.admin_button_at(fb, [x + 8, by, 130, 26], "Give to me", Btn::Give(false), picked);
                    self.admin_button_at(fb, [x + 142, by, 250, 26], &to, Btn::Give(true), picked && other.is_some());
                    fb.text(x + 10, by + 39, "Shillings:", DIM); self.admin_field(fb, [x + 90, by + 30, 110, 26], GOLD_N, "");
                    self.admin_button_at(fb, [x + 204, by + 30, 90, 26], "To me", Btn::Gold(false), true);
                    self.admin_button_at(fb, [x + 298, by + 30, 250, 26], &other.as_ref().map_or("To the picked player".to_string(), |n| format!("To {n}")), Btn::Gold(true), other.is_some());
                } else {
                    fb.text(x + 10, by + 9, "How many:", DIM); self.admin_field(fb, [x + 90, by, 60, 26], COUNT, "");
                    self.admin_button_at(fb, [x + 154, by, 140, 26], "Spawn here", Btn::Spawn, picked);
                    self.admin_button_at(fb, [x + 298, by, 140, 26], "Disguise as", Btn::Disguise, picked);
                    fb.text(x + 10, by + 39, "Up to 20 at a time. Plain on the Self tab undoes a disguise.", DIM);
                }
            }
            _ => {
                let a = &g.group.admin;
                let who = match &a.chr { Some(c) => format!("{}{}, {}: base health {}, health now {}", c.name, if c.id == me { " (you)" } else { "" }, CLASSES.get(c.class as usize).copied().unwrap_or("?"), c.base_hp, c.hp), None => "Asking the server...".into() };
                let known = |k: u8, n: u16| a.known.iter().any(|x| x.kind == k && x.num == n);
                let matches = |name: &str| find.is_empty() || name.to_lowercase().contains(&find);
                let mut list: Vec<(String, usize)> = if self.admin.all {
                    let mut v: Vec<_> = a.abilities.iter().enumerate().filter(|p| matches(&p.1.name)).collect();
                    v.sort_by_key(|p| (p.1.school, p.1.level, p.1.name.to_lowercase()));
                    v.into_iter().map(|(_, b)| (format!("{}  ({}){}", b.name, if b.kind == 1 { "skill".to_string() } else { format!("{} {}", SCHOOLS.get(b.school as usize).copied().unwrap_or(""), b.level) }, if known(b.kind, b.num) { "  - known" } else { "" }), (b.kind as usize) << 16 | b.num as usize)).collect()
                } else {
                    let mut v: Vec<_> = a.known.iter().filter(|b| matches(&b.name)).collect();
                    v.sort_by_key(|b| b.name.to_lowercase());
                    v.into_iter().map(|b| (format!("{}  {}%", b.name, b.percent), (b.kind as usize) << 16 | b.num as usize)).collect()
                };
                let rows: Vec<_> = list.drain(..).map(|(label, key)| (label, Btn::Row(key), self.admin.row == Some(key))).collect();
                fb.text(x + 10, top + 4, gfx::fit(&who, w - 20), TEXT);
                fb.text(x + 10, top + 33, "Base health:", DIM); self.admin_field(fb, [x + 110, top + 24, 80, 26], HP, "");
                self.admin_button_at(fb, [x + 194, top + 24, 70, 26], "Set", Btn::SetHp, true);
                self.admin_button_at(fb, [x + 268, top + 24, 230, 26], if self.admin.all { "Showing every ability" } else { "Showing what they know" }, Btn::ShowAll, true);
                self.admin_field(fb, [x + 8, top + 56, 290, 26], FIND, "Find");
                fb.text(x + 310, top + 65, &other.as_ref().map_or("For yourself (pick someone on the Players tab)".to_string(), |n| format!("For {n}")), DIM);
                self.admin_list(fb, [x + 8, top + 88, w - 16, bottom - top - 88 - 34], &rows);
                let by = bottom - 28;
                fb.text(x + 10, by + 9, "Percent:", DIM); self.admin_field(fb, [x + 90, by, 60, 26], PERCENT, "");
                self.admin_button_at(fb, [x + 154, by, 140, 26], if self.admin.all { "Add / set" } else { "Set" }, Btn::SetAbility, self.admin.row.is_some());
                self.admin_button_at(fb, [x + 298, by, 140, 26], "Remove", Btn::RemoveAbility, self.admin.row.is_some());
            }
        }
        let status = if self.admin.status.is_empty() { "Everything here changes the live world at once." } else { &self.admin.status };
        fb.text(x + 10, y + h - 20, gfx::fit(status, w - 130), DIM);
        self.admin_button_at(fb, [x + w - 108, y + h - 30, 100, 24], "Clear", Btn::Clear, true);
    }
    /// a server command, remembered for the arrow keys; its answer comes back as BP_ADMIN
    fn admin_line(&mut self, g: &mut Game, line: &str) -> Result<(), String> {
        g.admin_text.push_str(&format!("> {line}\n"));
        let mut m = vec![P::BP_ADMIN as u8]; crate::net::put_str(&mut m, line); g.conn.send(&m)
    }
    fn admin_remember(&mut self, line: &str) { self.admin.history.retain(|l| l != line); self.admin.history.insert(0, line.to_string()); self.admin.history.truncate(50); self.admin.at = None; }
    pub(super) fn admin_click(&mut self, b: Btn, g: &mut Game) -> Result<(), String> {
        let confirm = std::mem::take(&mut self.admin.confirm);
        self.admin.status.clear();
        let me = g.me; let other = self.admin_other(g); let to = other.as_ref().map_or(String::new(), |n| format!(" to {n}"));
        let number = |s: &str| s.trim().parse::<u32>().ok();
        let row = self.admin.row;
        match b {
            Btn::Close => self.admin.open = false,
            Btn::Clear => g.admin_text.clear(),
            Btn::Tab(t) => { let a = &mut self.admin; (a.tab, a.scroll, a.row, a.focus) = (t, 0, None, None); a.fields[FIND].clear(); }
            Btn::Field(f) => self.admin.focus = Some(f),
            Btn::Room(r) => self.admin.room = Some(r),
            Btn::User(id) => { self.admin.user = Some(id); self.admin.row = None; }
            Btn::Row(i) => self.admin.row = Some(i),
            Btn::City(r) => self.admin_line(g, &format!("send object {me} teleportto rid int {r}"))?,
            Btn::Go => match self.admin.room.or_else(|| number(&self.admin.fields[FIND])).filter(|r| *r > 0) {
                Some(r) => self.admin_line(g, &format!("send object {me} teleportto rid int {r}"))?,
                None => self.admin.status = "Pick a room, or type its number.".into(),
            },
            Btn::Line(l) => self.admin_line(g, &l)?,
            Btn::Dm(c) => g.say_as(SAY_DM, &c)?,
            Btn::DmField(c, f) => {
                let v = self.admin.fields[f].trim().to_string();
                if v.is_empty() { self.admin.status = "Type something first.".into(); }
                else { g.say_as(SAY_DM, &format!("{c} {v}"))?; if f == MESSAGE { self.admin.fields[f].clear(); } }
            }
            Btn::ClearBag => if confirm { g.say_as(SAY_DM, "clear inventory")?; } else { self.admin.confirm = true; },
            Btn::Pad(l) => shards(&mut g.conn, &l)?,
            Btn::ForUser(what) => if let Some(id) = self.admin.user {
                self.admin_line(g, &match what { 0 => format!("show object {id}"), 1 => format!("send object {me} admingotoobject what object {id}"), 2 => format!("send object {id} admingotoobject what object {me}"), _ => format!("send object {id} admingotosafety") })?
            },
            Btn::Give(them) => if let Some(i) = row { shards(&mut g.conn, &format!("padmin give item {i}{}", if them { to.as_str() } else { "" }))?; },
            Btn::Gold(them) => match number(&self.admin.fields[GOLD_N]).filter(|n| *n > 0) {
                Some(n) => shards(&mut g.conn, &format!("padmin give gold {n}{}", if them { to.as_str() } else { "" }))?,
                None => self.admin.status = "Type an amount of shillings.".into(),
            },
            Btn::Spawn => if let Some(i) = row { let n = number(&self.admin.fields[COUNT]).unwrap_or(1).clamp(1, 20); shards(&mut g.conn, &format!("padmin spawn {i} {n}"))?; },
            Btn::Disguise => if let Some(name) = row.and_then(|i| g.group.admin.monsters.get(i)).cloned() { g.say_as(SAY_DM, &format!("disguise {name}"))?; },
            Btn::SetHp => match number(&self.admin.fields[HP]).filter(|n| *n >= 20) {
                Some(n) => shards(&mut g.conn, &format!("padmin hp {n}{to}"))?,
                None => self.admin.status = "Base health: 20 or more.".into(),
            },
            Btn::ShowAll => { let a = &mut self.admin; (a.all, a.row, a.scroll) = (!a.all, None, 0); }
            Btn::SetAbility => match (row, number(&self.admin.fields[PERCENT]).filter(|p| (1..=99).contains(p))) {
                (Some(k), Some(p)) => shards(&mut g.conn, &format!("padmin ability set {} {} {p}{to}", k >> 16, k & 0xffff))?,
                _ => self.admin.status = "Percent: 1 to 99.".into(),
            },
            Btn::RemoveAbility => if let Some(k) = row { shards(&mut g.conn, &format!("padmin ability remove {} {}{to}", k >> 16, k & 0xffff))?; },
        }
        Ok(())
    }
    pub(super) fn admin_typed(&mut self, c: char) {
        let Some(f) = self.admin.focus.filter(|_| self.admin.open) else { return };
        if c.is_control() || (c as u32) > 255 || self.admin.fields[f].len() >= 200 { return; }
        self.admin.fields[f].push(c);
        if f == FIND { (self.admin.row, self.admin.room, self.admin.scroll) = (None, None, 0); }
    }
    /// true = the key was for the admin window
    pub(super) fn admin_key(&mut self, k: K, g: &mut Game) -> Result<bool, String> {
        if !self.admin.open { return Ok(false); }
        if k == K::Escape { self.admin.open = false; return Ok(true); }
        let Some(f) = self.admin.focus else { return Ok(false) };
        match k {
            K::Backspace => { self.admin.fields[f].pop(); if f == FIND { (self.admin.row, self.admin.room) = (None, None); } }
            K::Up | K::Down if f == CMD => {
                let n = self.admin.history.len();
                self.admin.at = match (k, self.admin.at) { (K::Up, None) if n > 0 => Some(0), (K::Up, Some(i)) => Some((i + 1).min(n - 1)), (K::Down, Some(i)) if i > 0 => Some(i - 1), _ => None };
                self.admin.fields[CMD] = self.admin.at.map_or(String::new(), |i| self.admin.history[i].clone());
            }
            K::Enter | K::KpEnter => match f {
                CMD => {
                    let line = std::mem::take(&mut self.admin.fields[CMD]).trim().to_string();
                    if line.is_empty() { return Ok(true); }
                    self.admin_remember(&line); self.admin.out_scroll = 0;
                    match line.to_lowercase().as_str() {
                        "quit" => self.admin.open = false,
                        "clear" => g.admin_text.clear(),
                        l if l.starts_with("dm ") => g.say_as(SAY_DM, line[3..].trim())?,
                        _ => self.admin_line(g, &line)?,
                    }
                }
                FIND if self.admin.tab == 0 => self.admin_click(Btn::Go, g)?,
                MONSTER => self.admin_click(Btn::DmField("monster", MONSTER), g)?,
                PLACE => self.admin_click(Btn::DmField("place", PLACE), g)?,
                MESSAGE => self.admin_click(Btn::DmField("systemmessage", MESSAGE), g)?,
                _ => {}
            },
            _ => {}
        }
        Ok(true)
    }
    pub(super) fn admin_wheel(&mut self, y: f32) -> bool {
        if !self.admin.open { return false; }
        let (_, py) = self.hud.pointer();
        // the answers sit above the command line; everything below it is the tab's list
        if py < ((640 - H).max(0)) / 2 + 180 { self.admin.out_scroll = (self.admin.out_scroll + y.signum() as i32).max(0); } else { self.admin.scroll = (self.admin.scroll - 3 * y.signum() as i32).max(0); }
        true
    }
}
