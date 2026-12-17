// The HUD and the character window, after the web client's modern interface (ModernHud.tsx, CharacterWindow.tsx, Sidebar.tsx): bars top left, the target top centre,
// I = the window with Inventory (paper doll + bag), Stats, Spells, Skills. Drawn into the text overlay; every clickable thing notes its box while it is drawn.
use crate::{formats::{bgf, palette}, game::Game, gfx::{self, Fb}, render::{sprites::{self, Part}, xlat::Xlats}, wire::{Object, StatValue}};
use miniquad::KeyCode as K;
use std::{collections::HashMap, time::{Duration, Instant}};

const PANEL: u32 = 0xe8221f1c; const EDGE: u32 = 0xff6b6055; const SLOT: u32 = 0xff15130f; const TEXT: u32 = 0xffe6dccb; const DIM: u32 = 0xff8d8374;
const BAR: u32 = 0xff2f8f2f; const BAR_LIMIT: u32 = 0xff1c4a1c; const BAR_LOW: u32 = 0xffd01818; const WORN: u32 = 0xff6e5a12; const PICKED: u32 = 0xff3c5a7a;
mod chat; mod chatgroups; mod mapnotes; mod help;
mod drag;
mod admin; mod describe; mod password; mod arena; mod chess; mod friends; mod group; mod guild; mod mail; mod news; mod pets; mod quests;
mod hotbar;
mod hud;
mod trade;
mod service;
mod options;
const PLAYER: u32 = 0x4; const ATTACKABLE: u32 = 0x8; const GETTABLE: u32 = 0x10; const CONTAINER: u32 = 0x20; const ACTIVATABLE: u32 = 0x800;
/// gameuser.c: how near a thing must be to pick up or use, and the time between two attacks
const CLOSE: f64 = 5.0 * 1024.0; const ATTACK_DELAY: Duration = Duration::from_millis(250);
const TABS: [&str; 8] = ["Inventory", "Stats", "Spells", "Skills", "Quests", "Friends", "Pets", "Companion"];
const QUESTS_TAB: usize = 4; const COMPANION_TAB: usize = 7;
const PETS_TAB: usize = 6;
const FRIENDS_TAB: usize = 5;
const TAB_GROUP: [u8; 8] = [2, 2, 3, 4, 2, 2, 2, 2];   // the stat group each tab asks for (Inventory shows weight and bulk from Stats)
const DOLL: [[(&str, &str, usize); 5]; 2] = [
    [("Head", "head", 0), ("Neck", "neck", 0), ("Shirt", "shirt", 0), ("Body", "body", 0), ("Legs", "legs", 0)],
    [("Hand", "hands", 0), ("Ring", "finger", 0), ("Ring", "finger", 1), ("Off", "shield", 0), ("Weapon", "weapon", 0)]];
const CELL: i32 = 42; const COLS: i32 = 11; const W: i32 = COLS * CELL + 20;

#[derive(Clone, PartialEq)] enum Hit { Panel, Bag, Doll, Close, CloseWho, Tab(usize), Item(u32), Worn(u32), Spell(u32), Cast(u32), Skill(u32), Me, ClearTarget, Trade(trade::Btn), Menu, LogOff, Music, Sound, Font(usize), Look(usize), Quit(bool), Slot(usize), Choice(usize), CancelPick, Chat, ChatMove, ChatSize, Map, Enchant(u32, bool), Rest, Friend(friends::Btn), Pet(pets::Btn), Group(group::Btn), Quest(quests::Btn), Mail(mail::Btn), News(news::Btn), GuildMenu, Guild(guild::Btn), Chess(chess::Btn), Arena(arena::Btn), Zoom(i32), Service(service::Btn), Npc(u32, trade::Act), Opt(options::Btn), Options(bool), Emote(usize), Note(mapnotes::Btn), Help(Option<usize>), WhoMenu, AdminMenu, Admin(admin::Btn), PasswordMenu, Password(password::Btn), Describe(describe::Btn), Switch }
enum Select { Cast(u32), Apply(u32), Verb(String) }
struct Icon { w: i32, h: i32, px: Vec<u32> }
pub struct Ui {
    assets: String, pal: palette::Palette, xl: Xlats, bgfs: HashMap<u32, Option<bgf::Bgf>>, icons: HashMap<String, Option<Icon>>, slots: HashMap<String, String>,
    help: Option<usize>, notes: mapnotes::Notes, open: bool, map: bool, tab: usize, focus: bool, reveal: bool, bag: Vec<u32>, selected: Option<u32>, scroll: i32, hits: Vec<([i32; 4], Hit)>, last_click: Option<(Instant, Hit)>,
    service: Option<service::Open>, trade: trade::Trade, view_click: Option<(Instant, u32)>, last_attack: Option<Instant>, attack_said: Option<Instant>,
    target: Option<u32>, select: Option<Select>, amount: Option<(u32, u32, String)>, examining: bool,
    emotes: bool, hidden: bool, note: Option<(Instant, String)>, menu: bool, quit_ask: bool, pub quit: bool, pub log_off: bool, pub switch: bool, pub new_password: Option<String>, admin: admin::Panel, password: Option<password::Dialog>, describe: Option<describe::Edit>, active: Instant, who: bool, drag: Option<drag::Drag>, friends: friends::Panel, pets: pets::Panel, group: group::Panel, quest: quests::Panel, mail: mail::Panel, news: news::Panel, guild: guild::Panel, chess: chess::Panel, arena: arena::Panel, bar: hotbar::Hotbar, hud: hud::Hud, options: Option<options::Window>,
}
impl Ui {
    pub fn new(assets: &str) -> Result<Ui, String> {
        let pal = palette::parse(&std::fs::read(format!("{assets}/palette.bin")).map_err(|e| format!("{assets}/palette.bin: {e}"))?)?;
        // itemslots.json: a flat {"picture.bgf": "slot"} object
        let json = std::fs::read_to_string(format!("{assets}/itemslots.json")).unwrap_or_default();
        let words: Vec<&str> = json.split('"').skip(1).step_by(2).collect();
        let slots = words.chunks_exact(2).map(|p| (p[0].to_string(), p[1].to_string())).collect();
        Ok(Ui { xl: Xlats::new(&pal.rgb, std::fs::read(format!("{assets}/lightpal.bin")).ok()), assets: assets.into(), pal, bgfs: HashMap::new(), icons: HashMap::new(), slots,
            help: None, notes: Default::default(), open: false, map: false, tab: 0, focus: false, reveal: false, bag: vec![], selected: None, scroll: 0, hits: vec![], last_click: None, service: None, trade: Default::default(), view_click: None, last_attack: None, attack_said: None, target: None, select: None, amount: None, examining: false, emotes: false, hidden: false, note: None, menu: false, quit_ask: false, quit: false, log_off: false, switch: false, new_password: None, describe: None, admin: Default::default(), password: None, active: Instant::now(), who: false, drag: None, friends: Default::default(), pets: Default::default(), group: Default::default(), quest: Default::default(), mail: Default::default(), news: Default::default(), guild: Default::default(), chess: Default::default(), arena: Default::default(), bar: Default::default(), hud: hud::Hud::new(), options: None })
    }
    pub fn target(&self) -> Option<u32> { self.target }
    /// a line over the view for a moment
    pub fn note(&mut self, text: String) { self.note = Some((Instant::now(), text)); }
    pub fn hidden(&self) -> bool { self.hidden }
    pub fn map_open(&self) -> bool { self.map }
    /// the line being typed, for the chat box
    pub fn set_typing(&mut self, t: Option<&str>) { self.hud.typing = t.map(String::from); }
    pub fn wants_keys(&self) -> bool { self.quit_ask || self.options.is_some() || self.password.is_some() || self.describe.is_some() || self.admin_wants_keys() || self.note_editing() || self.friends.typing || self.mail_wants_keys() || self.news.posting || self.guild.focus != 0 || self.pets.typing || self.amount.is_some() || self.trade_wants_keys() }
    pub fn pointer(&self) -> (f32, f32) { let p = self.hud.pointer(); (p.0 as f32, p.1 as f32) }
    /// a left click on the view belongs to a window or a waiting choice, whatever the button is bound to
    /// a key or a click: the logout timer starts over (logoff.c UserDidSomething)
    pub fn stir(&mut self) { self.active = Instant::now(); }
    pub fn click_is_ours(&self) -> bool { self.options.is_some() || self.password.is_some() || self.note_editing() || self.quit_ask || self.menu || self.examining || self.select.is_some() || self.bar.picker.is_some() || crate::settings::get().keys("selectTarget").iter().any(|k| k == "Mouse0") }
    fn hit(&self, x: f32, y: f32) -> Option<Hit> { self.hits.iter().rev().find(|(b, _)| (b[0]..b[0] + b[2]).contains(&(x as i32)) && (b[1]..b[1] + b[3]).contains(&(y as i32))).map(|h| h.1.clone()) }
    pub fn covers(&self, x: f32, y: f32) -> bool { self.hit(x, y).is_some() }
    fn pick(g: &Game, x: f32, y: f32, picks: &[(u32, [f32; 4], f32)]) -> Option<u32> {
        picks.iter().filter(|(id, b, _)| g.things.contains_key(id) && x >= b[0] && x <= b[2] && y >= b[1] && y <= b[3]).min_by(|a, b| (crate::critters::is(a.0), a.2).partial_cmp(&(crate::critters::is(b.0), b.2)).unwrap()).map(|p| p.0)
    }
    fn cast(&mut self, g: &mut Game, spell: u32) -> Result<(), String> {
        if g.resting { g.say_line("You can't cast spells while you're resting.".into()); return Ok(()); }
        if g.fx.paralyzed { g.say_line("You can't lift your hands to cast the spell!".into()); return Ok(()); }
        let targets = g.spells.iter().find(|s| s.object.id == spell).map_or(0, |s| s.targets);
        if targets == 0 { self.cast_sent(g, spell); return g.cast(spell, None); }
        if let Some(t) = self.target { self.cast_sent(g, spell); return g.cast(spell, Some(t)); }
        self.select = Some(Select::Cast(spell)); Ok(())
    }
    fn chosen(&mut self, g: &mut Game, id: u32) -> Result<(), String> {
        match self.select.take() { Some(Select::Cast(_)) if g.resting => { g.say_line("You can't cast spells while you're resting.".into()); Ok(()) }, Some(Select::Cast(s)) => { self.cast_sent(g, s); g.cast(s, Some(id)) }, Some(Select::Apply(i)) => g.apply(i, id), Some(Select::Verb(line)) => g.shards_object(id, &line), None => Ok(()) }
    }
    pub fn click(&mut self, x: f32, y: f32, g: &mut Game, picks: &[(u32, [f32; 4], f32)]) -> Result<(), String> {
        if self.note_editing() { if let Some(Hit::Note(b)) = self.hit(x, y) { self.notes_button(b, g); } return Ok(()); }
        if self.quit_ask { if let Some(Hit::Quit(yes)) = self.hit(x, y) { (self.quit_ask, self.quit) = (false, yes); } return Ok(()); }
        if self.options.is_some() { return self.options_click(x, y, g); }
        if self.password.is_some() { if let Some(Hit::Password(b)) = self.hit(x, y) { self.password_click(b, g)?; } return Ok(()); }
        if self.describe.is_some() { if let Some(Hit::Describe(b)) = self.hit(x, y) { self.describe_click(b, g)?; } return Ok(()); }
        if self.menu && !matches!(self.hit(x, y), Some(Hit::Menu | Hit::Help(_) | Hit::WhoMenu | Hit::AdminMenu | Hit::PasswordMenu | Hit::Switch | Hit::Mail(mail::Btn::Open) | Hit::Options(_) | Hit::LogOff | Hit::Music | Hit::Sound | Hit::Font(_) | Hit::Look(_))) { self.menu = false; return Ok(()); }
        if self.examining {
            g.examined = None; self.examining = false;
            if let Some(Hit::Npc(id, a)) = self.hit(x, y) { self.npc_act(g, id, a)?; }
            return Ok(());
        }
        if !matches!(self.hit(x, y), Some(Hit::Friend(_))) { self.friends.typing = false; }
        if !matches!(self.hit(x, y), Some(Hit::Pet(_))) { self.pets.typing = false; }
        if self.bar.picker.is_some() {
            match self.hit(x, y) { Some(Hit::Choice(c)) => self.picked(g, Some(c)), Some(Hit::Panel) => {}, _ => self.picked(g, None) }
            return Ok(());
        }
        let Some(h) = self.hit(x, y) else {
            if self.select.is_none() && self.press_view(x, y, g, picks) { return Ok(()); }
            return self.select_at(x, y, g, picks);
        };
        if self.select.is_some() {
            match h { Hit::Item(id) | Hit::Worn(id) => return self.chosen(g, id), Hit::Me => { let me = g.me; return self.chosen(g, me); } _ => {} }
        }
        let from = match h { Hit::Item(id) | Hit::Worn(id) => Some(drag::From::Bag(id)), Hit::Spell(id) => Some(drag::From::Spell(id)), Hit::Skill(id) => Some(drag::From::Skill(id)), Hit::Slot(i) => Some(drag::From::Slot(i)), _ => None };
        if let Some(f) = from { self.drag = Some(drag::Drag::new(f, x, y)); }
        let double = matches!(&self.last_click, Some((t, l)) if *l == h && t.elapsed() < Duration::from_millis(400));
        self.last_click = if double { None } else { Some((Instant::now(), h.clone())) };
        match h {
            Hit::Close => (self.open, self.focus) = (false, false),
            Hit::CloseWho => self.who = false,
            Hit::Tab(t) => { (self.tab, self.scroll) = (t, 0); g.request_stats(TAB_GROUP[t])?; }
            Hit::Item(id) => {
                self.selected = Some(id);
                if double { if g.inventory.iter().any(|o| o.id == id && o.flags & 0x1000 != 0) { self.select = Some(Select::Apply(id)); } else { g.use_item(id)?; } }
            }
            Hit::Worn(id) => if double { g.use_item(id)? },
            Hit::Spell(id) => { self.selected = Some(id); if double { self.cast(g, id)?; } }
            Hit::Cast(id) => self.cast(g, id)?,
            Hit::Skill(id) => { self.selected = Some(id); if double { g.examine(id)?; } }
            Hit::Me => self.target = Some(g.me),
            Hit::Note(_) => {}
            Hit::Help(t) => (self.help, self.menu) = (t, false),
            Hit::WhoMenu => { (self.who, self.menu) = (true, false); g.conn.send(&[crate::proto_gen::BP_SEND_PLAYERS as u8])?; }
            Hit::ClearTarget => self.target = None,
            Hit::Trade(b) => self.trade_click(b, g)?,
            Hit::Service(b) => self.service_click(b, g)?,
            Hit::Npc(..) | Hit::Opt(_) => {}
            Hit::Options(config) => self.open_options(g, config)?,
            Hit::Mail(b) => self.mail_click(b, g)?,
            Hit::News(b) => self.news_click(b, g)?,
            Hit::GuildMenu => self.guild_open(g)?,
            Hit::Guild(b) => self.guild_click(b, g)?,
            Hit::Chess(b) => self.chess_click(b, g)?,
            Hit::Arena(b) => self.arena_click(b, g)?,
            Hit::Menu => self.menu = !self.menu,
            Hit::Emote(i) => self.emote(i, g)?,
            Hit::LogOff => (self.menu, self.log_off) = (false, true),
            Hit::Switch => (self.menu, self.switch) = (false, true),
            Hit::AdminMenu => self.admin_open(),
            Hit::Admin(b) => self.admin_click(b, g)?,
            Hit::PasswordMenu => self.password_open(),
            Hit::Password(_) | Hit::Describe(_) => {}
            Hit::Music => { let (m, s) = crate::audio::switches(); crate::audio::switch(!m, s); }
            Hit::Sound => { let (m, s) = crate::audio::switches(); crate::audio::switch(m, !s); }
            Hit::Font(i) => gfx::set_style(i),
            Hit::Look(i) => gfx::set_look(i),
            Hit::Panel | Hit::Bag | Hit::Doll | Hit::Quit(_) | Hit::Slot(_) | Hit::Choice(_) | Hit::CancelPick | Hit::Chat => {}
            Hit::Map => self.map = !self.map,
            Hit::Friend(b) => self.friend_click(b, g)?,
            Hit::Pet(b) => self.pet_click(b, g)?,
            Hit::Group(b) => self.group_click(b, g)?,
            Hit::Quest(b) => self.quest_click(b, x, y, double, g)?,
            Hit::Rest => { let on = !g.resting; g.rest(on)? }
            // a double click ends one of ours (Sidebar.tsx cancelEnchantment)
            Hit::Enchant(id, ours) => if double && ours { g.shards_object(id, "uncast")? },
            Hit::ChatMove => self.grab_chat(x, y, false),
            Hit::ChatSize => self.grab_chat(x, y, true),
            Hit::Zoom(d) => self.zoom_map(d),
        }
        Ok(())
    }
    fn set_target(&mut self, g: &mut Game, t: Option<u32>) -> Result<(), String> {
        let new = t != self.target; self.target = t;
        if let Some(id) = t.filter(|id| new && *id != g.me && !g.group.has(*id) && crate::settings::on("attackOnTarget")) {
            if !g.resting && !g.fx.paralyzed && g.things.get(&id).map_or(false, |o| o.info.flags & ATTACKABLE != 0 && o.info.flags & PLAYER == 0) { g.attack(id)?; }
        }
        Ok(())
    }
    /// in the view: pick a target, for the waiting spell or to keep
    fn select_at(&mut self, x: f32, y: f32, g: &mut Game, picks: &[(u32, [f32; 4], f32)]) -> Result<(), String> {
        let Some(id) = Self::pick(g, x, y, picks) else { return Ok(()) };
        if crate::critters::is(id) { if self.select.is_none() { g.squish(id); } return Ok(()); }
        if self.select.is_some() { return self.chosen(g, id); }
        self.set_target(g, Some(id))?;
        // a double click works a lever or opens a chest; NPCs are dealt with from their description (right click)
        let double = matches!(self.view_click, Some((t, l)) if l == id && t.elapsed() < Duration::from_millis(400));
        self.view_click = if double { None } else { Some((Instant::now(), id)) };
        if double {
            let near = |f: &dyn Fn(&crate::game::Thing) -> bool| g.things.get(&id).map_or(false, |t| f(t) && t.info.flags & PLAYER == 0 && (t.x - g.x).hypot(t.y - g.y) <= CLOSE);
            let usable = near(&|t| t.info.flags & ACTIVATABLE != 0 && t.info.flags & CONTAINER == 0 && !trade::is_npc(&t.info));
            let inside = near(&|t| t.info.flags & CONTAINER != 0);
            if inside { g.look_inside(id)?; } else if usable { g.activate(id)?; }
        }
        Ok(())
    }
    /// the things on screen with one of these flags, nearest first (gameScene.ts visibleObjects)
    fn visible(g: &Game, picks: &[(u32, [f32; 4], f32)], flag: u32) -> Vec<Object> {
        let d = |t: &crate::game::Thing| (t.x - g.x).hypot(t.y - g.y);
        let mut v: Vec<_> = picks.iter().filter_map(|p| g.things.get(&p.0)).filter(|t| t.info.flags & flag != 0).collect();
        v.sort_by(|a, b| d(a).total_cmp(&d(b)));
        v.into_iter().map(|t| t.info.clone()).collect()
    }
    /// called while the attack key is held
    pub fn attack(&mut self, g: &mut Game, picks: &[(u32, [f32; 4], f32)]) -> Result<(), String> {
        if g.resting || g.fx.paralyzed || self.last_attack.map_or(false, |t| t.elapsed() < ATTACK_DELAY) { return Ok(()); }
        self.last_attack = Some(Instant::now());
        match self.target.filter(|t| *t != g.me) {
            Some(t) if picks.iter().any(|p| p.0 == t) => g.attack(t)?,
            None if g.squish_ahead() => {}
            // said once, not on every repeat while the key is held
            t => if self.attack_said.map_or(true, |at| at.elapsed() >= Duration::from_secs(3)) {
                self.attack_said = Some(Instant::now());
                g.say_line(if t.is_some() { "You can't see your selected target." } else { "Select a target first: click an enemy, or press ] for the nearest." }.into());
            },
        }
        Ok(())
    }
    pub fn right_click(&mut self, x: f32, y: f32, g: &mut Game, picks: &[(u32, [f32; 4], f32)]) -> Result<(), String> {
        if self.examining { g.examined = None; self.examining = false; return Ok(()); }
        if self.note_editing() || self.notes_click(x, y, g) { return Ok(()); }
        match self.hit(x, y) {
            Some(Hit::Item(id) | Hit::Worn(id) | Hit::Spell(id) | Hit::Cast(id) | Hit::Skill(id) | Hit::Enchant(id, _)) => { self.selected = Some(id); g.examine(id) }
            Some(Hit::Me) => g.examine(g.me),
            Some(Hit::Slot(i)) => { self.open_picker(i); Ok(()) }
            Some(_) => Ok(()),
            None => match Self::pick(g, x, y, picks) { Some(id) => g.examine(id), None => Ok(()) },
        }
    }
    pub fn wheel(&mut self, y: f32, g: &Game) { if y != 0.0 && (self.options_wheel(y) || self.guild_wheel(y) || self.admin_wheel(y) || self.quest_wheel(y) || self.picker_wheel(y) || self.service_wheel(y) || self.mail_wheel(y, g) || self.news_wheel(y, g) || self.trade_wheel(y, g) || self.chat_wheel(y)) { return; } if self.open && y != 0.0 { self.scroll = (self.scroll - y.signum() as i32).max(0); } }
    pub fn typed(&mut self, c: char) { self.describe_typed(c); self.password_typed(c); self.admin_typed(c); self.options_typed(c); self.notes_typed(c); self.trade_typed(c); self.mail_typed(c); self.news_typed(c); self.guild_typed(c); self.friend_typed(c); self.pet_typed(c); if let Some((_, _, s)) = self.amount.as_mut() { if c.is_ascii_digit() && s.len() < 9 { s.push(c); } } }
    /// keys that belong to whatever is open, before the bindings; true = the key was ours
    pub fn key(&mut self, k: K, down: &std::collections::HashSet<K>, g: &mut Game) -> Result<bool, String> {
        if self.quit_ask {
            match k { K::Escape => self.quit_ask = false, K::Enter | K::KpEnter => (self.quit_ask, self.quit) = (false, true), _ => {} }
            return Ok(true);
        }
        if self.options_key(k, down, g)? || self.notes_key(k, g) { return Ok(true); }
        if let Some((id, max, s)) = self.amount.as_mut() {
            match k {
                K::Escape => self.amount = None,
                K::Backspace => { s.pop(); }
                K::Enter | K::KpEnter => { let (id, n) = (*id, s.parse::<u32>().unwrap_or(*max).min(*max)); self.amount = None; if n > 0 { g.drop_item(id, Some(n))?; } }
                _ => {}
            }
            return Ok(true);
        }
        if self.describe_key(k, g)? || self.password_key(k, g)? || self.admin_key(k, g)? { return Ok(true); }
        if self.guild_key(k, g)? || self.mail_key(k, g)? || self.news_key(k, g) || self.arena_key(k) || self.chess_key(k, g) { return Ok(true); }
        if self.quest_key(k) || self.group_key(k) || self.friend_key(k, g)? { return Ok(true); }
        if self.pet_key(k, g)? { return Ok(true); }
        if self.trade_key(k, g)? { return Ok(true); }
        if self.bar.picker.is_some() && k == K::Escape { self.bar.picker = None; return Ok(true); }
        match k {
            K::Escape if self.menu => self.menu = false,
            K::Escape if self.help.is_some() => self.help = None,
            K::Escape if self.emotes => self.emotes = false,
            K::Escape if self.examining => { g.examined = None; self.examining = false; }
            K::Escape if self.select.is_some() => self.select = None,
            K::Escape if self.service.is_some() => self.service = None,
            K::Escape if self.who => self.who = false,
            K::Escape if self.open => self.open = false,
            K::Escape if self.map => self.map = false,
            K::Escape if self.target.is_some() && crate::settings::get().keys("targetClear").iter().any(|b| b == "Escape") => self.target = None,
            K::P if self.open && self.tab == 0 => self.open_put(g),
            K::Delete if self.open && self.tab == 0 => if let Some(o) = self.selected.and_then(|id| g.inventory.iter().find(|o| o.id == id)) {
                match o.amount { Some(n) if n > 1 => self.amount = Some((o.id, n, String::new())), a => { let id = o.id; g.drop_item(id, a)?; } }
            },
            // nothing left to close
            K::Escape => self.quit_ask = true,
            _ => return Ok(false),
        }
        Ok(true)
    }
    /// GameView.tsx focusInterface: the inventory, with the keys on its cursor
    pub fn focus_bag(&mut self, g: &mut Game) -> Result<(), String> { self.open_tab(g, 0, false)?; (self.focus, self.hidden) = (true, false); Ok(()) }
    fn bag_focused(&self) -> bool { self.focus && self.open && self.tab == 0 }
    /// Sidebar.tsx inventory keys: the key is the inventory's, so it does not walk or do what it is bound to
    pub fn bag_owns(&self, k: K) -> bool {
        self.bag_focused() && !self.wants_keys() && !self.menu && matches!(k, K::Tab | K::Escape | K::Up | K::Down | K::Left | K::Right | K::PageUp | K::PageDown | K::Home | K::End
            | K::Kp1 | K::Kp2 | K::Kp3 | K::Kp4 | K::Kp6 | K::Kp7 | K::Kp8 | K::Kp9 | K::Space | K::R | K::U | K::L)
    }
    /// inventry.c inventory_key_table; true = on to the chat line
    pub fn bag_key(&mut self, k: K, shift: bool, repeat: bool, g: &mut Game) -> Result<bool, String> {
        let step = match k {
            K::Up | K::Kp8 => -COLS, K::Down | K::Kp2 => COLS, K::Left | K::Kp4 => -1, K::Right | K::Kp6 => 1,
            K::PageUp | K::Kp9 => 1 - COLS, K::Home | K::Kp7 => -1 - COLS, K::PageDown | K::Kp3 => COLS + 1, K::End | K::Kp1 => COLS - 1, _ => 0,
        };
        let at = self.bag.iter().position(|id| Some(*id) == self.selected);
        if step != 0 && !self.bag.is_empty() {
            let i = at.map_or(0, |i| (i as i32 + step).clamp(0, self.bag.len() as i32 - 1));
            self.selected = Some(self.bag[i as usize]);
            self.scroll = self.scroll.min(i / COLS);   // the drawing brings a row below into view
            self.reveal = true;
        }
        if repeat || step != 0 { return Ok(false); }
        let o = at.and_then(|i| g.inventory.iter().find(|o| o.id == self.bag[i])).map(|o| (o.id, o.flags));
        match k {
            K::Tab => { self.focus = false; return Ok(!shift); }
            K::Escape => self.focus = false,
            K::L => if let Some((id, _)) = o { g.examine(id)?; },
            K::Space | K::R | K::U => match o { Some((id, f)) if f & 0x1000 != 0 => self.select = Some(Select::Apply(id)), Some((id, _)) => g.use_item(id)?, None => {} },
            _ => {}
        }
        Ok(false)
    }
    fn open_tab(&mut self, g: &mut Game, tab: usize, toggle: bool) -> Result<(), String> {
        self.focus = false;
        if toggle { self.open = false; return Ok(()); }
        (self.open, self.tab, self.scroll) = (true, tab, 0); g.request_stats(TAB_GROUP[tab])
    }
    /// one bound action (settings.rs), pressed with the pointer at x, y
    pub fn action(&mut self, a: &str, x: f32, y: f32, g: &mut Game, picks: &[(u32, [f32; 4], f32)]) -> Result<(), String> {
        if let Some(n) = a.strip_prefix("quickSlot").and_then(|n| n.parse::<usize>().ok()) { return if n <= 10 || crate::settings::on("secondHotbar") { self.hotbar_use(g, n - 1) } else { Ok(()) }; }
        match a {
            "interact" => {
                let near: Vec<Object> = Self::visible(g, picks, GETTABLE).into_iter().filter(|o| g.things.get(&o.id).map_or(false, |t| (t.x - g.x).hypot(t.y - g.y) <= CLOSE)).collect();
                match near.len() { 0 => {}, 1 => g.pick_up(near[0].id)?, _ => self.open_get(near) }
            }
            "targetNext" | "targetPrevious" => {
                let l = Self::visible(g, picks, ATTACKABLE); let n = l.len();
                let i = l.iter().position(|o| Some(o.id) == self.target);
                let t = if n == 0 { None } else if a == "targetPrevious" { Some(l[i.map_or(n - 1, |i| (i + n - 1) % n)].id) } else { Some(l[i.map_or(0, |i| (i + 1) % n)].id) };
                self.set_target(g, t)?;
            }
            "targetClear" => self.target = None,
            "quickEmotes" => self.emotes = !self.emotes && !self.hidden,
            "hideInterface" => {
                (self.hidden, self.emotes) = (!self.hidden, false);
                let key = crate::settings::get().keys("hideInterface").first().map_or("Hide Interface".to_string(), |k| crate::settings::label(k));
                self.note(if self.hidden { format!("Interface hidden ({key} shows it)") } else { "Interface shown".to_string() });
            }
            "targetSelf" => self.target = Some(g.me),
            "selectTarget" => if !self.covers(x, y) { self.select_at(x, y, g, picks)?; },
            "examine" => self.right_click(x, y, g, picks)?,
            "lookAt" => match self.target.or_else(|| Self::pick(g, x, y, picks)) { Some(id) => g.examine(id)?, None => g.say_line("Point at or target something to look at.".into()) },
            "offer" | "buy" | "deposit" | "withdraw" | "who" | "map" => self.entered(a, g)?,
            "mapZoomIn" => self.zoom_map(1),
            "mapZoomOut" => self.zoom_map(-1),
            "inventory" => { let t = self.tab; self.open_tab(g, t, self.open)?; }
            "friends" => self.open_tab(g, FRIENDS_TAB, self.open && self.tab == FRIENDS_TAB)?,
            "pets" => self.open_tab(g, PETS_TAB, self.open && self.tab == PETS_TAB)?,
            "companion" => self.open_tab(g, COMPANION_TAB, self.open && self.tab == COMPANION_TAB)?,
            "settings" => self.open_options(g, false)?,
            "configuration" => self.open_options(g, true)?,
            _ => {}
        }
        Ok(())
    }

    fn bgf(&mut self, rsc: &HashMap<i32, String>, res: u32) {
        let assets = &self.assets;
        self.bgfs.entry(res).or_insert_with(|| std::fs::read(format!("{assets}/{}", rsc.get(&(res as i32)).cloned().unwrap_or_default().to_lowercase())).ok().and_then(|d| bgf::parse(&d).ok()));
    }
    /// draws an object's picture (with its overlays) as large as fits in the box, centred
    fn picture(&mut self, fb: &mut Fb, g: &Game, icon: u32, o: Option<&Object>, b: [i32; 4]) { self.picture_of(fb, &g.rsc, icon, o, false, b) }
    /// `rsc` names the pictures (the creator draws faces before there is a game)
    pub fn picture_of(&mut self, fb: &mut Fb, rsc: &HashMap<i32, String>, icon: u32, o: Option<&Object>, face: bool, b: [i32; 4]) {
        let mut key = format!("{icon}{}", if face { "face" } else { "" });
        self.bgf(rsc, icon);
        if let Some(o) = o {
            key += &format!(":{}:{}", o.look.anim.group, o.look.translation);
            for l in &o.look.overlays { self.bgf(rsc, l.icon); key += &format!("|{}:{}:{}:{}", l.icon, l.anim.group, l.translation, l.hotspot); }
        }
        if !self.icons.contains_key(&key) {
            let made = self.bgfs.get(&icon).and_then(|b| b.as_ref()).and_then(|base| {
                let parts: Vec<Part> = o.map_or(vec![], |o| o.look.overlays.iter().filter(|l| !face || (1..=20).contains(&(l.hotspot as i32).abs())).filter_map(|l| Some(Part { bgf: self.bgfs.get(&l.icon)?.as_ref()?, group: l.anim.group, translation: l.translation, hotspot: l.hotspot as i32 })).collect());
                let c = sprites::composite_of(!face, &Part { bgf: base, group: if face { 0 } else { o.map_or(0, |o| o.look.anim.group) }, translation: o.map_or(0, |o| o.look.translation), hotspot: 0 }, &parts, 0, 0, false, &self.xl)?;
                let px = c.pixels.iter().map(|&i| if i == bgf::TRANSPARENT_INDEX { 0 } else { let k = i as usize * 3; 0xff00_0000 | (self.pal.rgb[k] as u32) << 16 | (self.pal.rgb[k + 1] as u32) << 8 | self.pal.rgb[k + 2] as u32 }).collect();
                Some(Icon { w: c.width as i32, h: c.height as i32, px })
            });
            if self.icons.len() > 1024 { self.icons.clear(); }
            self.icons.insert(key.clone(), made);
        }
        let Some(Some(i)) = self.icons.get(&key) else { return };
        if i.w <= 0 || i.h <= 0 { return; }
        let k = (b[2] as f32 / i.w as f32).min(b[3] as f32 / i.h as f32);
        let (w, h) = ((i.w as f32 * k) as i32, (i.h as f32 * k) as i32);
        for y in 0..h { for x in 0..w {
            let p = i.px[((y as f32 / k) as i32 * i.w + (x as f32 / k) as i32) as usize];
            if p != 0 { fb.dot(b[0] + (b[2] - w) / 2 + x, b[1] + (b[3] - h) / 2 + y, p); }
        } }
    }
    fn frame(fb: &mut Fb, b: [i32; 4], fill: u32) { fb.frame(b, fill) }
    fn bar(fb: &mut Fb, b: [i32; 4], (value, min, max, current_max): (i32, i32, i32, i32), main: Option<u32>) {
        let top = if matches!(main, Some(1 | 2)) { current_max } else { max };
        let pct = |v: i32| if top == min { b[2] - 2 } else { ((v - min) as i64 * (b[2] - 2) as i64 / (top - min) as i64).clamp(0, (b[2] - 2) as i64) as i32 };
        Self::frame(fb, b, SLOT);
        let v = pct(value);
        if main != Some(4) && pct(current_max) > v { fb.rect(b[0] + 1 + v, b[1] + 1, pct(current_max) - v, b[3] - 2, BAR_LIMIT); }
        fb.rect(b[0] + 1, b[1] + 1, v, b[3] - 2, if main == Some(3) && value < 10 { BAR_LOW } else { BAR });
        let s = if main == Some(4) { format!("{value} XP / {max}") } else { value.to_string() };
        fb.text(b[0] + (b[2] - gfx::width(&s)) / 2, b[1] + (b[3] - 8) / 2, &s, TEXT);
    }
    pub fn draw(&mut self, fb: &mut Fb, g: &mut Game) {
        self.hits.clear();
        let (sw, sh) = (fb.w as i32, fb.h as i32);
        self.note.take_if(|n| n.0.elapsed() > Duration::from_millis(2500));
        if let Some((_, s)) = &self.note {
            let x = (sw - gfx::width(s)) / 2;
            fb.rect(x - 8, 64, gfx::width(s) + 16, 22, PANEL); fb.text(x, 71, s, TEXT);
        }
        // hidden, for screenshots: only the chat line while typing, and what needs an answer
        if self.hidden {
            if self.hud.typing.is_some() { self.chat_draw(fb, g); }
            self.options_draw(fb, g, sw, sh);
            if self.quit_ask { self.quit_draw(fb, sw, sh); }
            return;
        }
        if self.map { self.full_map(fb, g); self.friend_map_hints(fb, g); }
        self.chat_draw(fb, g);
        self.minimap(fb, g, sw);
        self.unit_frame(fb, g);
        self.enchantments(fb, g, sw);
        self.friend_notices(fb, g, sw);
        self.group_window(fb, g);
        // the target, top centre
        if self.target.map_or(false, |t| t != g.me && !g.things.contains_key(&t)) { self.target = None; }
        if let Some(o) = self.target.and_then(|t| if t == g.me { g.me_info.clone() } else { g.things.get(&t).map(|t| t.info.clone()) }) {
            let name = g.name(o.name); let w = (gfx::width(&name) + 78).max(140); let x = ((sw - w) / 2).max(276);
            let attackable = o.flags & 0x8 != 0 && o.id != g.me;
            Self::frame(fb, [x, 18, w, 40], PANEL); self.hits.push(([x, 18, w, 40], Hit::Panel));
            self.picture(fb, g, o.icon, Some(&o), [x + 4, 20, 36, 36]);
            fb.text(x + 46, 34, &name, if attackable { 0xffff6050 } else { TEXT });
            fb.text(x + w - 16, 34, "x", DIM); self.hits.push(([x + w - 24, 18, 24, 40], Hit::ClearTarget));
        }
        self.hotbar_draw(fb, g, sw, sh);
        self.quest_box(fb, g, sw, sh);
        if self.open { self.window(fb, g, sw, sh); }
        // the menu button, top right (TitleBar.tsx)
        let b = [sw - 30, 0, 26, 17];
        Self::frame(fb, b, if self.menu { PICKED } else { PANEL }); self.hits.push((b, Hit::Menu));
        for i in 0..3 { fb.rect(b[0] + 7, 4 + i * 4, 12, 2, TEXT); }
        if self.menu {
            let (m, s) = crate::audio::switches();
            let on = |b: bool| if b { "on" } else { "off" };
            let mut rows = vec![(format!("Music: {}", on(m)), Hit::Music), (format!("Sound: {}", on(s)), Hit::Sound)];
            rows.extend(gfx::STYLES.iter().enumerate().map(|(i, f)| (format!("Font: {f}"), Hit::Font(i))));
            rows.extend(gfx::LOOKS.iter().enumerate().map(|(i, l)| (format!("Windows: {l}"), Hit::Look(i))));
            rows.push(("Mail".to_string(), Hit::Mail(mail::Btn::Open)));
            rows.push(("Guild".to_string(), Hit::GuildMenu));
            rows.push(("Preferences".to_string(), Hit::Options(false)));
            rows.push(("Configuration".to_string(), Hit::Options(true)));
            rows.push(("Who is logged on".to_string(), Hit::WhoMenu));
            rows.push(("Help".to_string(), Hit::Help(Some(0))));
            if g.conn.admin { rows.push(("Admin tools".to_string(), Hit::AdminMenu)); }
            rows.push(("Change password".to_string(), Hit::PasswordMenu));
            rows.push(("Switch character".to_string(), Hit::Switch));
            rows.push(("Log off".to_string(), Hit::LogOff));
            for (i, (label, hit)) in rows.into_iter().enumerate() {
                let b = [sw - 194, 19 + i as i32 * 28, 190, 28];
                Self::frame(fb, b, if hit == Hit::Font(gfx::style()) || hit == Hit::Look(gfx::look()) { PICKED } else { PANEL }); self.hits.push((b, hit));
                fb.text(b[0] + 12, b[1] + 10, &label, TEXT);
            }
        }
        if self.who { self.who_draw(fb, g, sw, sh); }
        if self.emotes { self.emotes_draw(fb, sw); }
        if self.select.is_some() {
            let s = "Click a target (Esc cancels)"; let x = (sw - gfx::width(s)) / 2;
            fb.rect(x - 6, 64, gfx::width(s) + 12, 20, PANEL); fb.text(x, 70, s, 0xffffd060);
        }
        if let Some((_, max, s)) = &self.amount {
            let b = [(sw - 280) / 2, sh / 2 - 40, 280, 66];
            Self::frame(fb, b, PANEL);
            fb.text(b[0] + 12, b[1] + 14, &format!("Drop how many? (1-{max})"), TEXT);
            fb.text(b[0] + 12, b[1] + 40, &format!("{s}_   Enter = drop"), TEXT);
        }
        self.trade_draw(fb, g, sw, sh);
        if !self.service_npc().map_or(false, |n| self.quest_covers_service(n)) { self.service_draw(fb, g, sw, sh); }
        self.quest_window(fb, g, sw, sh);
        if let Err(e) = self.news_tick(g) { eprintln!("news: {e}"); }
        self.news_window(fb, g, sw, sh);
        if let Err(e) = self.guild_window(fb, g, sw, sh) { eprintln!("guild: {e}"); }
        if g.arena.entered(&g.room_file) { if let Err(e) = crate::friends::command(&mut g.conn, "arena status") { eprintln!("arena: {e}"); } }
        self.chess_tick(g); self.chess_window(fb, g, sw, sh);
        self.arena_swords(fb, g, sw);
        self.arena_window(fb, g, sw, sh);
        self.mail_tick(g); self.mail_window(fb, g, sw, sh);
        self.looks_draw(fb, g, sw, sh);
        self.examining = g.examined.is_some();
        if g.examined.is_none() { self.describe = None; }
        if g.examined.as_ref().map_or(false, |e| e.editable && e.object.id == g.me) { self.describe_window(fb, g, sw, sh); }
        else if let Some(e) = &g.examined {
            let (object, text) = (e.object.clone(), e.text.clone());
            let w = 440.min(sw - 20);
            let mut lines = gfx::wrap(&text, w - 28);
            let acts = Self::npc_acts(g, object.id); let foot = if acts.is_empty() { 0 } else { 38 };
            lines.truncate(((sh - 170 - foot) / 15).max(1) as usize);
            let h = 130 + lines.len() as i32 * 15 + foot; let b = [(sw - w) / 2, (sh - h) / 2, w, h];
            Self::frame(fb, b, PANEL); self.hits.push((b, Hit::Panel));
            let name = g.name(object.name);
            fb.title(b[0] + (w - gfx::title_width(&name)) / 2, b[1] + 10, &name, 0xffffd060);
            self.picture(fb, g, object.icon, Some(&object), [b[0] + w / 2 - 45, b[1] + 26, 90, 90]);
            for (i, l) in lines.iter().enumerate() { fb.text(b[0] + 14, b[1] + 124 + i as i32 * 15, l, TEXT); }
            let mut x = b[0] + 14;
            for (label, a) in acts {
                let r = [x, b[1] + h - 36, gfx::width(label) + 32, 26];
                Self::frame(fb, r, EDGE); fb.text(x + 16, r[1] + 9, label, TEXT); self.hits.push((r, Hit::Npc(object.id, a)));
                x += r[2] + 8;
            }
        }
        self.admin_window(fb, g, sw, sh);
        self.password_window(fb, g, sw, sh);
        self.picker_draw(fb, g, sw, sh);
        self.drag_draw(fb, g);
        self.help_draw(fb, sw, sh);
        self.notes_window(fb, sw, sh);
        self.options_draw(fb, g, sw, sh);
        if self.quit_ask { self.quit_draw(fb, sw, sh); }
    }
    fn quit_draw(&mut self, fb: &mut Fb, sw: i32, sh: i32) {
            let b = [(sw - 370) / 2, sh / 2 - 50, 370, 92];
            Self::frame(fb, b, PANEL); self.hits.push((b, Hit::Panel));
            let s = "Log off and quit Meridian 59 Prime?";
            fb.text(b[0] + (b[2] - gfx::width(s)) / 2, b[1] + 20, s, TEXT);
            for (i, (label, yes)) in [("Yes", true), ("No", false)].into_iter().enumerate() {
                let r = [b[0] + 85 + i as i32 * 110, b[1] + 48, 90, 28];
                Self::frame(fb, r, SLOT); self.hits.push((r, Hit::Quit(yes)));
                fb.text(r[0] + (90 - gfx::width(label)) / 2, r[1] + 10, label, TEXT);
            }
    }
    fn window(&mut self, fb: &mut Fb, g: &mut Game, sw: i32, sh: i32) {
        let (x, y) = (sw - W - 10, 18); let h = (sh - y - 118).max(300);
        Self::frame(fb, [x, y, W, h], PANEL); self.hits.push(([x, y, W, h], Hit::Panel));
        let title = g.me_info.as_ref().map_or(String::new(), |o| g.name(o.name));
        fb.title(x + 12, y + 9, &title, 0xffffd060);
        fb.text(x + W - 20, y + 9, "x", DIM); self.hits.push(([x + W - 30, y, 30, 26], Hit::Close));
        let spare = (W - 20 - TABS.iter().map(|t| gfx::width(t)).sum::<i32>()) / TABS.len() as i32;
        let mut tx = x + 10;
        for (i, t) in TABS.iter().enumerate() {
            let b = [tx, y + 26, gfx::width(t) + spare - 2, 22]; tx += b[2] + 2;
            Self::frame(fb, b, if i == self.tab { PICKED } else { SLOT }); self.hits.push((b, Hit::Tab(i)));
            fb.text(b[0] + (b[2] - gfx::width(t)) / 2, b[1] + 7, t, if i == self.tab { TEXT } else { DIM });
        }
        let body = [x + 10, y + 54, W - 20, h - 62];
        match self.tab { 0 => self.inventory(fb, g, body), 1 => self.stats(fb, g, body), QUESTS_TAB => self.quests_tab(fb, g, body), FRIENDS_TAB => self.friends_tab(fb, g, body), PETS_TAB => self.pets_tab(fb, g, body), COMPANION_TAB => self.companion_tab(fb, g, body), t => self.list(fb, g, body, t == 2) }
    }
    fn inventory(&mut self, fb: &mut Fb, g: &Game, b: [i32; 4]) {
        // the paper doll: what is in use, each on the box its picture belongs to (equipment.ts); what fits nowhere stays in the bag
        let mut placed: Vec<u32> = vec![];
        let size = 38;
        for (col, boxes) in DOLL.iter().enumerate() {
            for (row, &(label, slot, nth)) in boxes.iter().enumerate() {
                let r = [b[0] + col as i32 * (b[2] / 2 + 22), b[1] + row as i32 * (size + 3), size, size];
                let o = g.inventory.iter().filter(|o| g.in_use.contains(&o.id) && self.slots.get(&g.name(o.icon).to_lowercase()).map(String::as_str) == Some(slot)).nth(nth).cloned();
                Self::frame(fb, r, SLOT); self.hits.push((r, Hit::Doll));
                match o {
                    Some(o) => { self.picture(fb, g, o.icon, Some(&o), [r[0] + 2, r[1] + 2, size - 4, size - 4]); self.hits.push((r, Hit::Worn(o.id))); placed.push(o.id); }
                    None => { fb.text(r[0] + 2, r[1] + 15, gfx::fit(label, size - 3), DIM); }
                }
            }
        }
        let doll_h = 5 * (size + 3);
        let figure = [b[0] + size + 4, b[1], b[2] / 2 + 22 - size - 8, doll_h - 4];
        if let Some(me) = g.me_info.clone() { self.picture(fb, g, me.icon, Some(&me), figure); self.hits.push((figure, Hit::Doll)); }
        let ix = b[0] + b[2] / 2 + 22 + size + 6; let iw = b[0] + b[2] - ix;
        for (i, num) in [9, 10].into_iter().enumerate() {
            if let Some(StatValue::Bar { value, min, max, current_max }) = g.stats.get(&2).and_then(|l| l.iter().find(|s| s.num == num)).map(|s| &s.value) {
                fb.text(ix, b[1] + i as i32 * 42, ["Weight", "Bulk"][i], DIM);
                Self::bar(fb, [ix, b[1] + i as i32 * 42 + 12, iw, 17], (*value, *min, *max, *current_max), None);
            }
        }
        let top = b[1] + doll_h + 4; let rows = ((b[1] + b[3] - top) / CELL).max(1);
        let bag: Vec<Object> = g.inventory.iter().filter(|o| !placed.contains(&o.id)).cloned().collect();
        self.bag = bag.iter().map(|o| o.id).collect();
        if self.focus && !self.bag.iter().any(|id| Some(*id) == self.selected) { self.selected = self.bag.first().copied(); }
        if std::mem::take(&mut self.reveal) {
            if let Some(i) = self.bag.iter().position(|id| Some(*id) == self.selected) { self.scroll = self.scroll.max(i as i32 / COLS - rows + 1); }
        }
        self.scroll = self.scroll.min(((bag.len() as i32 + COLS - 1) / COLS - rows).max(0));
        self.hits.push(([b[0], top, b[2], b[1] + b[3] - top], Hit::Bag));
        for cell in 0..rows * COLS {
            let r = [b[0] + cell % COLS * CELL, top + cell / COLS * CELL, CELL - 2, CELL - 2];
            let o = bag.get((self.scroll * COLS + cell) as usize);
            Self::frame(fb, r, match o { Some(o) if self.selected == Some(o.id) => PICKED, Some(o) if g.in_use.contains(&o.id) => WORN, _ => SLOT });
            let Some(o) = o else { continue };
            self.picture(fb, g, o.icon, Some(o), [r[0] + 3, r[1] + 3, r[2] - 6, r[3] - 6]);
            if let Some(n) = o.amount.filter(|_| crate::settings::on("inventoryNumbers")) { let s = n.to_string(); fb.text(r[0] + r[2] - gfx::width(&s) - 1, r[1] + r[3] - 9, &s, TEXT); }
            self.hits.push((r, Hit::Item(o.id)));
        }
    }
    /// statRows.ts: training points, the six attributes, then the rest; karma, weight and bulk are not listed
    fn stats(&mut self, fb: &mut Fb, g: &Game, b: [i32; 4]) {
        let mut rows: Vec<&crate::wire::Stat> = g.stats.get(&2).map_or(vec![], |l| l.iter().filter(|s| ![7, 9, 10, 27].contains(&s.num)).collect());
        rows.sort_by_key(|s| (match s.num { 8 => 0, 1..=6 => 1, _ => 2 }, s.num));
        let fit = (b[3] / 24) as usize;
        self.scroll = self.scroll.min((rows.len() as i32 - fit as i32).max(0));
        for (i, s) in rows.iter().skip(self.scroll as usize).take(fit).enumerate() {
            let y = b[1] + i as i32 * 24;
            fb.text(b[0], y + 6, gfx::fit(&g.name(s.name), 172), TEXT);
            match s.value {
                StatValue::Bar { value, min, max, current_max } => Self::bar(fb, [b[0] + 176, y + 1, b[2] - 176, 19], (value, min, max, current_max), None),
                StatValue::Text(res) => fb.text(b[0] + 176, y + 6, &g.name(res), TEXT),
                StatValue::List { .. } => {}
            }
        }
    }
    fn list(&mut self, fb: &mut Fb, g: &Game, b: [i32; 4], spells: bool) {
        let rows: Vec<(String, u32, u32)> = g.stats.get(&if spells { 3 } else { 4 }).map_or(vec![], |l| l.iter().filter_map(|s| match s.value { StatValue::List { id, value, icon } => Some((format!("{} {value}%", g.name(s.name)), id, icon)), _ => None }).collect());
        if rows.is_empty() { fb.text(b[0], b[1] + 8, if spells { "No spells" } else { "No skills" }, DIM); }
        let fit = (b[3] / 34) as usize;
        self.scroll = self.scroll.min((rows.len() as i32 - fit as i32).max(0));
        for (i, (text, id, icon)) in rows.into_iter().skip(self.scroll as usize).take(fit).enumerate() {
            let r = [b[0], b[1] + i as i32 * 34, b[2], 32];
            Self::frame(fb, r, if self.selected == Some(id) { PICKED } else { SLOT });
            self.hits.push((r, if spells { Hit::Spell(id) } else { Hit::Skill(id) }));
            if icon != 0 { self.picture(fb, g, icon, None, [r[0] + 3, r[1] + 2, 28, 28]); }
            fb.text(r[0] + 38, r[1] + 12, gfx::fit(&text, r[2] - 38 - if spells { 56 } else { 4 }), TEXT);
            if spells {
                let c = [r[0] + r[2] - 54, r[1] + 5, 49, 22];
                Self::frame(fb, c, EDGE); fb.text(c[0] + 9, c[1] + 7, "Cast", TEXT); self.hits.push((c, Hit::Cast(id)));
            }
        }
    }
}
