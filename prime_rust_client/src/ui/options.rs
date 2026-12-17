// Preferences and Configuration (web client ui/OptionsDialogs.tsx). Each choice applies as it is made; OK keeps it, Cancel or Esc puts back what was there
// when the window opened. While a key field waits, the next key or mouse button becomes the binding (Esc cancels; a modifier alone counts when let go).
use super::*;
use crate::settings::{self, Settings};
const GOLD: u32 = 0xffffd060; const OFF: u32 = 0xff5e574c;

#[derive(Clone, PartialEq)] pub(super) enum Btn { Ok, Cancel, Defaults, Original, Tab(usize), Flag(&'static str), Audio(bool), Slide(&'static str, i32, i32), Halo(i32), Server(i32), Bind(&'static str, usize), Unbind(&'static str, usize), Page, Field(Field), Auto(usize), Define, Alias(String), Forget(String), Group(super::chatgroups::Act) }
#[derive(Clone, Copy, PartialEq)] pub(super) enum Field { Hot(usize), Word, Command, NewGroup, Member, Message, Minutes }
pub(super) struct Window { config: bool, tab: usize, before: Settings, audio: (bool, bool), flags: Option<i32>, listen: Option<(&'static str, usize)>, modifier: Option<K>, slide: Option<(&'static str, i32, i32, [i32; 4])>, field: Option<Field>, word: String, command: String, scroll: usize, pub(super) groups: super::chatgroups::State }
const CONFIG_TABS: [&str; 11] = ["Options", "Movement", "Communication", "Interaction", "Targeting", "Map", "Interface", "Mouse", "Hotkeys", "Aliases", "Groups"];
const HOTKEYS_TAB: usize = 8; const ALIASES_TAB: usize = 9; const GROUPS_TAB: usize = 10;
/// include/proto.h CF_*: the options the server keeps
const SERVER: [(i32, &str); 7] = [(1, "Can attack innocent players"), (2, "Receive temporary angel on death"), (4, "Join building groups"), (8, "Autoloot stackable items from kills"),
    (16, "Autocombine spell items"), (32, "Stash things into the right bag automatically"), (64, "Display spellpower for spells cast")];

impl Ui {
    pub fn open_options(&mut self, g: &mut Game, config: bool) -> Result<(), String> {
        if self.options.is_some() { return Ok(()); }
        self.menu = false; g.prefs = None;
        if !config { g.conn.send(&[crate::proto_gen::BP_USERCOMMAND as u8, crate::proto_gen::UC_REQ_PREFERENCES as u8])?; }
        self.options = Some(Window { config, tab: 0, before: settings::get().clone(), audio: crate::audio::switches(), flags: None, listen: None, modifier: None, slide: None, field: None, word: String::new(), command: String::new(), scroll: 0, groups: Default::default() });
        Ok(())
    }
    /// the typed commands "alias" and "cmdalias" alone
    pub(super) fn open_aliases(&mut self, g: &mut Game, words: bool) -> Result<(), String> {
        self.open_options(g, true)?;
        if let Some(w) = self.options.as_mut() { w.tab = if words { ALIASES_TAB } else { HOTKEYS_TAB }; }
        Ok(())
    }
    /// the typed command "group"
    pub(super) fn open_groups(&mut self, g: &mut Game) -> Result<(), String> {
        self.open_options(g, true)?;
        if let Some(w) = self.options.as_mut() { w.tab = GROUPS_TAB; }
        g.conn.send(&[crate::proto_gen::BP_SEND_PLAYERS as u8])
    }
    fn define(w: &mut Window) {
        if w.word.is_empty() || w.command.trim().is_empty() { return; }
        settings::get().aliases.insert(w.word.to_lowercase(), w.command.split_whitespace().collect::<Vec<_>>().join(" "));
        (w.word, w.command, w.field) = (String::new(), String::new(), Some(Field::Word));
    }
    pub(super) fn options_typed(&mut self, c: char) {
        let Some(w) = self.options.as_mut() else { return };
        if c.is_control() { return; }
        let mut s = settings::get();
        if w.field == Some(Field::Minutes) {
            if let Some(d) = c.to_digit(10) { let v = s.num("logoutMinutes") * 10 + d as i32; if v <= 99999 { s.set("logoutMinutes", v); } }
            return;
        }
        let (text, most) = match w.field {
            Some(Field::Hot(i)) => (&mut s.hotkeys[i].0, 200),
            Some(Field::Word) if !c.is_whitespace() && c != '=' => (&mut w.word, 30),
            Some(Field::Command) => (&mut w.command, 200),
            Some(Field::NewGroup) if !c.is_whitespace() => (&mut w.groups.new, 10),
            Some(Field::Member) => (&mut w.groups.name, 40),
            Some(Field::Message) => (&mut w.groups.message, 500),
            _ => return,
        };
        if text.chars().count() < most { text.push(c); }
    }
    pub(super) fn options_wheel(&mut self, y: f32) -> bool {
        let px = self.hud.pointer().0; let sw = self.hud.screen().0;
        let Some(w) = self.options.as_mut() else { return false };
        if w.tab == GROUPS_TAB { let ww = 820.min(sw - 8); w.groups.wheel(y, ((px - (sw - ww) / 2 - 30) * 3 / (ww - 60)).clamp(0, 2) as usize); }
        let rows = match w.tab { ALIASES_TAB => settings::get().aliases.len(), t @ 1..=6 => settings::TABS[t - 1].1.len().saturating_sub(14), _ => 0 };
        w.scroll = if y > 0.0 { w.scroll.saturating_sub(1) } else { (w.scroll + 1).min(rows.saturating_sub(1)) };
        true
    }
    fn send_prefs(g: &mut Game, flags: i32) -> Result<(), String> {
        g.prefs = Some(flags);
        let mut m = vec![crate::proto_gen::BP_USERCOMMAND as u8, crate::proto_gen::UC_SEND_PREFERENCES as u8]; m.extend_from_slice(&flags.to_le_bytes()); g.conn.send(&m)
    }
    fn close_options(&mut self, g: &mut Game, keep: bool) -> Result<(), String> {
        let Some(w) = self.options.take() else { return Ok(()) };
        if !keep {
            *settings::get() = w.before;
            crate::audio::switch(w.audio.0, w.audio.1);
            if let (Some(was), Some(now)) = (w.flags, g.prefs) { if was != now { Self::send_prefs(g, was)?; } }
        }
        settings::save(); Ok(())
    }
    pub(super) fn options_click(&mut self, x: f32, y: f32, g: &mut Game) -> Result<(), String> {
        let hit = self.hit(x, y);
        let Some(w) = self.options.as_mut() else { return Ok(()) };
        let Some(Hit::Opt(b)) = hit else { return Ok(()) };
        match b {
            Btn::Ok => return self.close_options(g, true),
            Btn::Cancel => return self.close_options(g, false),
            Btn::Defaults => settings::get().default_keys(),
            Btn::Original => settings::get().original_keys(),
            Btn::Tab(t) => { (w.tab, w.field, w.listen, w.scroll) = (t, None, None, 0); if t == GROUPS_TAB { g.conn.send(&[crate::proto_gen::BP_SEND_PLAYERS as u8])?; } }
            Btn::Group(a) => w.groups.click(a, g)?,
            Btn::Field(f) => w.field = Some(f),
            Btn::Auto(i) => { let mut s = settings::get(); s.hotkeys[i].1 = !s.hotkeys[i].1; }
            Btn::Define => Self::define(w),
            Btn::Alias(a) => { w.command = settings::get().aliases.get(&a).cloned().unwrap_or_default(); (w.word, w.field) = (a, Some(Field::Command)); }
            Btn::Forget(a) => { settings::get().aliases.remove(&a); }
            Btn::Flag(n) => { let mut s = settings::get(); let v = !s.on(n); s.set(n, v as i32); }
            Btn::Audio(music) => { let (m, s) = crate::audio::switches(); crate::audio::switch(m != music, s == music); }
            Btn::Halo(c) => settings::get().set("haloColor", c),
            Btn::Server(f) => if let Some(now) = g.prefs { Self::send_prefs(g, now ^ f)?; },
            Btn::Bind(a, i) => (w.listen, w.modifier) = (Some((a, i)), None),
            Btn::Unbind(a, i) => { settings::get().keys_mut(a).remove(i); }
            Btn::Slide(n, min, max) => {
                let track = self.hits.iter().find(|h| h.1 == Hit::Opt(Btn::Slide(n, min, max))).map(|h| h.0);
                if let Some(t) = track { w.slide = Some((n, min, max, t)); Self::slide_to(n, min, max, t, x); }
            }
            Btn::Page => {}
        }
        Ok(())
    }
    fn slide_to(n: &str, min: i32, max: i32, t: [i32; 4], x: f32) {
        let f = ((x - t[0] as f32 - 6.0) / (t[2] - 12) as f32).clamp(0.0, 1.0);
        settings::get().set(n, min + (f * (max - min) as f32).round() as i32);
    }
    pub(super) fn options_moved(&mut self, x: f32) {
        if let Some((n, min, max, t)) = self.options.as_ref().and_then(|w| w.slide) { Self::slide_to(n, min, max, t, x); }
    }
    pub(super) fn options_release(&mut self) -> bool {
        let Some(w) = self.options.as_mut() else { return false };
        w.slide = None; true
    }
    fn bind(&mut self, code: String) {
        let Some(w) = self.options.as_mut() else { return };
        let Some((a, i)) = w.listen.take() else { return };
        w.modifier = None;
        let mut s = settings::get(); let k = s.keys_mut(a);
        if i < k.len() { k[i] = code; } else if !k.contains(&code) { k.push(code); }
    }
    /// a mouse button went down while a key field may be waiting; true = it was taken as the binding
    pub fn options_mouse(&mut self, b: miniquad::MouseButton, down: &std::collections::HashSet<K>) -> bool {
        if !self.options.as_ref().map_or(false, |w| w.listen.is_some()) { return false; }
        let (alt, ctrl) = settings::mods(down);
        if let Some(c) = settings::mouse_code(b) { self.bind(settings::with_mods(c, alt, ctrl)); }
        true
    }
    pub(super) fn options_key(&mut self, k: K, down: &std::collections::HashSet<K>, g: &mut Game) -> Result<bool, String> {
        let Some(w) = self.options.as_mut() else { return Ok(false) };
        let (alt, ctrl) = settings::mods(down);
        if w.listen.is_some() {
            if settings::is_modifier(k) { w.modifier = Some(k); }
            else if k == K::Escape && !alt && !ctrl { w.listen = None; }
            else if k != K::Unknown { self.bind(settings::with_mods(&settings::key_code(k), alt, ctrl)); }
        } else if let Some(f) = w.field {
            match k {
                K::Escape => w.field = None,
                K::Tab => w.field = Some(match f { Field::Word => Field::Command, Field::Command => Field::Word, Field::Hot(i) => Field::Hot((i + 1) % 12), Field::NewGroup => Field::Member, Field::Member => Field::Message, Field::Message => Field::NewGroup, Field::Minutes => Field::Minutes }),
                K::Enter | K::KpEnter => match f { Field::Hot(_) => w.field = None, Field::Minutes => w.field = None, Field::Word | Field::Command => Self::define(w), f => w.groups.enter(f, g)? },
                K::Backspace => { match f { Field::Hot(i) => { settings::get().hotkeys[i].0.pop(); } Field::Word => { w.word.pop(); } Field::Command => { w.command.pop(); } Field::NewGroup => { w.groups.new.pop(); } Field::Member => { w.groups.name.pop(); } Field::Message => { w.groups.message.pop(); } Field::Minutes => { let mut s = settings::get(); let v = s.num("logoutMinutes") / 10; s.set("logoutMinutes", v); } } }
                _ => {}
            }
        } else {
            match k { K::Escape => self.close_options(g, false)?, K::Enter | K::KpEnter => self.close_options(g, true)?, _ => {} }
        }
        Ok(true)
    }
    pub fn options_key_up(&mut self, k: K) {
        if self.options.as_ref().map_or(false, |w| w.listen.is_some() && w.modifier == Some(k)) { self.bind(settings::key_code(k)); }
    }

    fn check(&mut self, fb: &mut Fb, x: i32, y: i32, w: i32, label: &str, on: bool, b: Option<Btn>) {
        let c = if b.is_some() { TEXT } else { OFF };
        Self::frame(fb, [x, y, 16, 16], SLOT);
        if on { fb.rect(x + 4, y + 4, 8, 8, if b.is_some() { GOLD } else { OFF }); }
        fb.text(x + 24, y + 4, gfx::fit(label, w - 24), c);
        if let Some(b) = b { self.hits.push(([x, y - 2, w, 20], Hit::Opt(b))); }
    }
    fn flag(&mut self, fb: &mut Fb, x: i32, y: i32, w: i32, label: &str, name: &'static str) { self.check(fb, x, y, w, label, settings::on(name), Some(Btn::Flag(name))) }
    fn slider(&mut self, fb: &mut Fb, x: i32, y: i32, w: i32, name: &'static str, min: i32, max: i32) {
        let v = settings::num(name);
        fb.rect(x + 6, y + 7, w - 12, 3, EDGE);
        let at = x + 6 + (v - min) * (w - 12) / (max - min);
        Self::frame(fb, [at - 6, y, 12, 17], PICKED);
        fb.text(x + w + 10, y + 4, &v.to_string(), DIM);
        self.hits.push(([x, y - 3, w, 23], Hit::Opt(Btn::Slide(name, min, max))));
    }
    pub(super) fn field(&mut self, fb: &mut Fb, r: [i32; 4], text: &str, f: Field, on: bool) {
        Self::frame(fb, r, if on { PICKED } else { SLOT });
        let s = format!("{text}{}", if on { "_" } else { "" });
        fb.text(r[0] + 7, r[1] + (r[3] - 8) / 2, gfx::tail(&s, r[2] - 14), TEXT); self.hits.push((r, Hit::Opt(Btn::Field(f))));
    }
    pub(super) fn opt_button(&mut self, fb: &mut Fb, r: [i32; 4], label: &str, fill: u32, b: Btn) {
        Self::frame(fb, r, fill); fb.text(r[0] + (r[2] - gfx::width(label)) / 2, r[1] + (r[3] - 8) / 2, label, TEXT); self.hits.push((r, Hit::Opt(b)));
    }
    pub(super) fn options_draw(&mut self, fb: &mut Fb, g: &Game, sw: i32, sh: i32) {
        let Some(win) = self.options.as_mut() else { return };
        if win.flags.is_none() { win.flags = g.prefs; }
        let (config, tab, listen, field, word, command, scroll) = (win.config, win.tab, win.listen, win.field, win.word.clone(), win.command.clone(), win.scroll);
        // modal: nothing under it can be clicked
        self.hits.clear();
        let (w, h) = (if config { 820 } else { 700 }.min(sw - 8), 520.min(sh - 8));
        let b = [(sw - w) / 2, (sh - h) / 2, w, h]; let [x, y, _, _] = b;
        Self::frame(fb, b, PANEL); self.hits.push((b, Hit::Opt(Btn::Page)));
        let title = if config { "Configuration" } else { "Preferences" };
        fb.title(x + (w - gfx::title_width(title)) / 2, y + 12, title, GOLD);
        if config {
            let mut tx = x + 12;
            let extra = (w - 24 - CONFIG_TABS.iter().map(|t| gfx::width(t)).sum::<i32>()) / CONFIG_TABS.len() as i32;
            for (i, t) in CONFIG_TABS.iter().enumerate() {
                let r = [tx, y + 36, gfx::width(t) + extra - 2, 24];
                self.opt_button(fb, r, t, if i == tab { PICKED } else { SLOT }, Btn::Tab(i));
                tx += r[2] + 2;
            }
            let (px, py) = (x + 30, y + 78);
            match tab {
                0 => {
                    self.flag(fb, px, py, 300, "Quick Chat (typing starts a chat line)", "typeToChat");
                    self.flag(fb, px, py + 28, 300, "Always Run", "alwaysRun");
                    self.flag(fb, px, py + 56, 300, "Attack On Target", "attackOnTarget");
                    self.flag(fb, px, py + 84, 300, "Dynamic Lighting", "dynamicLighting");
                    self.flag(fb, px, py + 140, 300, "Second Hotbar (numpad keys)", "secondHotbar");
                    self.flag(fb, px, py + 112, 190, "Log off when idle for", "logoutTimer");
                    let m = settings::num("logoutMinutes"); let m = if m == 0 { String::new() } else { m.to_string() };
                    self.field(fb, [px + 196, py + 109, 70, 23], &m, Field::Minutes, field == Some(Field::Minutes));
                    fb.text(px + 274, py + 116, "min", TEXT);
                    for (i, (l, key)) in [("Enhanced Lighting", "enhanced"), ("Enhanced Water", "enhancedWater"), ("Weather", "weather"), ("Ground Detail", "groundDetail"), ("Seasons", "seasons")].iter().enumerate() {
                        self.flag(fb, px + 310, py + i as i32 * 28, 260, l, key);
                    }
                    fb.text(px, py + 188, "Not in this client yet", DIM);
                    for (i, l) in ["Health Bars Over Everyone", "Original Command Typing", "Damage Numbers", "Ambient Life"].iter().enumerate() {
                        self.check(fb, px + i as i32 / 4 * 280, py + 212 + i as i32 % 4 * 28, 260, l, false, None);
                    }
                }
                7 => {
                    fb.text(px, py + 4, "Mouselook X Scale", TEXT); self.slider(fb, px + 180, py, 300, "mouseXScale", 1, 30);
                    fb.text(px, py + 44, "Mouselook Y Scale", TEXT); self.slider(fb, px + 180, py + 40, 300, "mouseYScale", 1, 30);
                    self.flag(fb, px, py + 90, 300, "Invert mouselook up/down", "invertMouse");
                }
                HOTKEYS_TAB => {
                    fb.text(px, py, "What each key types", DIM); fb.text(x + w - 150, py, "Send at once", DIM);
                    let keys = settings::get().hotkeys.clone();
                    for (i, (line, enter)) in keys.iter().enumerate() {
                        let ry = py + 20 + i as i32 * 28;
                        fb.text(px, ry + 7, &format!("F{}", i + 1), TEXT);
                        self.field(fb, [px + 40, ry, w - 240, 23], line, Field::Hot(i), field == Some(Field::Hot(i)));
                        self.check(fb, x + w - 110, ry + 4, 20, "", *enter, Some(Btn::Auto(i)));
                    }
                }
                ALIASES_TAB => {
                    fb.text(px, py, "A word that stands for a command. Example: laugh = emote laughs", DIM);
                    fb.text(px, py + 31, "Word", TEXT); self.field(fb, [px + 90, py + 24, 200, 23], &word, Field::Word, field == Some(Field::Word));
                    fb.text(px, py + 61, "Command", TEXT); self.field(fb, [px + 90, py + 54, w - 270, 23], &command, Field::Command, field == Some(Field::Command));
                    self.opt_button(fb, [x + w - 160, py + 54, 120, 23], "Define", SLOT, Btn::Define);
                    let all: Vec<(String, String)> = settings::get().aliases.clone().into_iter().collect();
                    let fit = ((h - 78 - 100 - 50) / 25).max(1) as usize;
                    for (row, (a, c)) in all.iter().skip(scroll.min(all.len().saturating_sub(fit))).take(fit).enumerate() {
                        let r = [px, py + 100 + row as i32 * 25, w - 92, 22];
                        self.opt_button(fb, r, gfx::fit(&format!("{a}  =  {c}"), r[2] - 16), SLOT, Btn::Alias(a.clone()));
                        self.opt_button(fb, [r[0] + r[2] + 4, r[1], 22, 22], "x", SLOT, Btn::Forget(a.clone()));
                    }
                }
                GROUPS_TAB => self.groups_draw(fb, g, b, field),
                t => {
                    let all = settings::TABS[t - 1].1;
                    if all.len() > 15 { fb.text(x + w - 130, y + h - 62, "wheel for more", DIM); }
                    for (row, &(action, label, _)) in all.iter().skip(scroll).take(15).enumerate() {
                        let ry = py + row as i32 * 25;
                        fb.text(px, ry + 7, label, TEXT);
                        let keys = settings::get().keys(action).to_vec();
                        let mut kx = px + 150;
                        for (i, k) in keys.iter().enumerate() {
                            let waiting = listen == Some((action, i));
                            let s = if waiting { "press a key...".to_string() } else { settings::label(k) };
                            let r = [kx, ry, gfx::width(&s) + 22, 22];
                            self.opt_button(fb, r, &s, if waiting { PICKED } else { SLOT }, Btn::Bind(action, i));
                            self.opt_button(fb, [kx + r[2] + 2, ry, 20, 22], "x", SLOT, Btn::Unbind(action, i));
                            kx += r[2] + 32;
                        }
                        let adding = listen == Some((action, keys.len()));
                        let s = if adding { "press a key..." } else { "+" };
                        self.opt_button(fb, [kx, ry, gfx::width(s) + 22, 22], s, if adding { PICKED } else { SLOT }, Btn::Bind(action, keys.len()));
                    }
                }
            }
            self.opt_button(fb, [x + 20, y + h - 42, 160, 28], "Restore Defaults", SLOT, Btn::Defaults);
            self.opt_button(fb, [x + 190, y + h - 42, 140, 28], "Original Keys", SLOT, Btn::Original);
        } else {
            let (l, r) = (x + 28, x + w / 2 + 6); let cw = w / 2 - 34;
            let head = |fb: &mut Fb, hx: i32, hy: i32, s: &str| fb.text(hx, hy, s, GOLD);
            head(fb, l, y + 48, "Targeting");
            head(fb, r, y + 48, "Special effects");
            head(fb, l, y + 184, "Game options (kept on the server)");
            head(fb, l, y + 308, "Audio");
            head(fb, r, y + 308, "Interface");
            let halo = settings::num("haloColor");
            for (i, c) in ["Red Highlight", "Blue Highlight", "Green Highlight"].iter().enumerate() {
                self.check(fb, l, y + 72 + i as i32 * 26, cw, c, halo == i as i32, Some(Btn::Halo(i as i32)));
            }
            self.flag(fb, r, y + 72, cw, "\"Bounce\" as you walk", "bounce");
            self.flag(fb, r, y + 98, cw, "Show targeting light effect", "targetLight");
            self.flag(fb, r, y + 124, cw, "Show amounts for inventory items", "inventoryNumbers");
            self.flag(fb, r, y + 150, cw, "Show your pain when you get hurt", "pain");
            for (i, (label, f)) in [("Critters", "critters"), ("Nature", "nature"), ("Birds, Bats", "flyers")].into_iter().enumerate() { self.flag(fb, r + i as i32 * cw / 3, y + 176, cw / 3, label, f); }
            for (i, (f, label)) in SERVER.iter().enumerate() {
                let at = if i < 4 { (l, y + 208 + i as i32 * 24) } else { (r, y + 208 + (i as i32 - 4) * 24) };
                self.check(fb, at.0, at.1, cw, label, g.prefs.map_or(false, |p| p & f != 0), g.prefs.map(|_| Btn::Server(*f)));
            }
            let (m, s) = crate::audio::switches();
            self.check(fb, l, y + 332, 90, "Music", m, Some(Btn::Audio(true))); self.slider(fb, l + 100, y + 332, cw - 140, "musicVolume", 0, 100);
            self.check(fb, l, y + 362, 90, "Sounds", s, Some(Btn::Audio(false))); self.slider(fb, l + 100, y + 362, cw - 140, "soundVolume", 0, 100);
            self.flag(fb, l, y + 392, cw / 2, "Steady Sounds", "loopSounds"); self.flag(fb, l + cw / 2, y + 392, cw / 2, "Ambient Sounds", "ambientSounds");
            self.check(fb, l, y + 418, cw, "Atmospheric Sounds (not yet)", false, None);
            self.flag(fb, l, y + 444, cw, "Health bars over everyone", "allHealthBars");
            self.flag(fb, l, y + 470, cw, "Damage numbers", "damageNumbers");
            self.flag(fb, r, y + 332, cw, "Add chat timestamps", "chatTimestamps");
            self.flag(fb, r, y + 358, cw, "Show dynamic map", "dynamicMap");
            self.flag(fb, r, y + 384, cw, "Show FPS", "showFps");
            self.flag(fb, r, y + 410, cw, "Filter text profanity", "profanityFilter");
            self.flag(fb, r, y + 476, cw, "Drop the whole message, not just the word", "profanityIgnore");
            self.flag(fb, r, y + 432, cw, "Quest markers", "questMarkers");
            self.flag(fb, r, y + 454, cw, "Show the way to quests on the map", "questWay");
        }
        self.opt_button(fb, [x + w - 232, y + h - 42, 100, 28], "OK", SLOT, Btn::Ok);
        self.opt_button(fb, [x + w - 122, y + h - 42, 100, 28], "Cancel", SLOT, Btn::Cancel);
    }
}
