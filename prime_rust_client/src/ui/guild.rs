// The guild windows (web client GuildDialogs.tsx, original merintr guild*.c): the guild's own window with Members, Alliances, Invite, Guildmaster and Shield (the last three
// only when our rank allows them), and the guild creator's two: Create New Guild and Rent Guild Hall. State is in guild.rs. Opened from the menu or by typing `guild`.
use super::*;
use crate::{guild as G, wire::{Look, Object}};
const GOLD: u32 = 0xffffd060; const ONLINE: u32 = 0xffff6050;
const W: i32 = 660; const H: i32 = 460; const ROW: i32 = 20;
/// guild.h MAX_GUILD_NAME, MAX_RANK_LENGTH; guildmem.c MAX_RANK4; guildshi.c colours
const MAX_NAME: usize = 30; const MAX_RANK: usize = 20; const MAX_RANK4: usize = 2; const COLORS: i32 = 11;
#[derive(Clone, Copy, PartialEq)] enum Tab { Members, Alliances, Invite, Master, Shield }
/// what a yes in the question box does
#[derive(Clone, PartialEq)] pub(super) enum Ask { Exile(u32), Abdicate(u32), Leave, Disband, Abandon, War(u32) }
#[derive(Clone, PartialEq)] pub(super) enum Btn { Close, Tab(usize), Row(usize, u32), Rank(u32), Vote(u32), Ask(Ask), Answer(bool), Guild(u8), Invite(u32), Field(usize), Step(usize, i32), Claim, Secret, Found, Rent }
/// the lists that scroll
const MEMBERS: usize = 0; const ALLIES: usize = 1; const OTHERS: usize = 2; const ENEMIES: usize = 3; const PEOPLE: usize = 4; const HALLS: usize = 5;
#[derive(Default)] pub(super) struct Panel {
    tab: usize, picked: [Option<u32>; 6], scroll: [i32; 6], boxes: Vec<([i32; 4], usize)>, ask: Option<(String, Ask)>,
    /// typing: 0 = none; 1 = guild name, 2..=6 men's ranks, 7..=11 women's ranks (lowest first), 12 = the hall password
    pub(super) focus: usize, fields: Vec<String>, secret: bool, message: String, design: [u8; 3], shown: Option<[u8; 3]>, creating: bool, renting: bool,
}
const PASSWORD: usize = 12;
fn defaults() -> Vec<String> {
    ["", "", "Initiate", "Member", "Lord", "Hero", "Guildmaster", "Initiate", "Member", "Lady", "Heroine", "Guildmistress", ""].map(String::from).to_vec()
}
fn tabs(flags: u32) -> Vec<(Tab, &'static str)> {
    let mut t = vec![(Tab::Members, "Members"), (Tab::Alliances, "Alliances")];
    if flags & G::CAN_INVITE != 0 { t.push((Tab::Invite, "Invite")); }
    if flags & G::CAN_DISBAND != 0 { t.extend([(Tab::Master, "Guildmaster"), (Tab::Shield, "Shield")]); }
    t
}
impl Ui {
    pub(super) fn guild_open(&mut self, g: &mut Game) -> Result<(), String> { self.menu = false; g.conn.send(&G::plain(G::REQ_INFO)) }
    fn guild_button(&mut self, fb: &mut Fb, b: [i32; 4], label: &str, hit: Btn, on: bool) {
        Self::frame(fb, b, SLOT); if on { self.hits.push((b, Hit::Guild(hit))); }
        let t = gfx::fit(label, b[2] - 4); fb.text(b[0] + (b[2] - gfx::width(t)) / 2, b[1] + (b[3] - 8) / 2, t, if on { TEXT } else { DIM });
    }
    fn guild_list(&mut self, fb: &mut Fb, b: [i32; 4], which: usize, items: &[(u32, String, u32)]) {
        Self::frame(fb, b, SLOT); self.guild.boxes.push((b, which));
        let fit = ((b[3] - 4) / ROW).max(1) as usize;
        let top = self.guild.scroll[which].clamp(0, items.len().saturating_sub(fit) as i32); self.guild.scroll[which] = top;
        for (i, (id, label, color)) in items.iter().skip(top as usize).take(fit).enumerate() {
            let r = [b[0] + 2, b[1] + 2 + i as i32 * ROW, b[2] - 4, ROW];
            if self.guild.picked[which] == Some(*id) { fb.rect(r[0], r[1], r[2], r[3], PICKED); }
            self.hits.push((r, Hit::Guild(Btn::Row(which, *id))));
            fb.text(r[0] + 6, r[1] + 6, gfx::fit(label, r[2] - 12), *color);
        }
    }
    fn guild_field(&mut self, fb: &mut Fb, r: [i32; 4], n: usize) {
        let on = self.guild.focus == n;
        Self::frame(fb, r, if on { PICKED } else { SLOT }); self.hits.push((r, Hit::Guild(Btn::Field(n))));
        let s = format!("{}{}", self.guild.fields[n], if on { "_" } else { "" }); fb.text(r[0] + 7, r[1] + (r[3] - 8) / 2, gfx::tail(&s, r[2] - 14), TEXT);
    }
    fn guild_frame(&mut self, fb: &mut Fb, sw: i32, sh: i32, title: &str) -> [i32; 4] {
        let b = [(sw - W) / 2, ((sh - H) / 2).max(0), W, H];
        Self::frame(fb, b, PANEL); self.hits.push((b, Hit::Panel));
        fb.title(b[0] + 12, b[1] + 10, title, GOLD);
        fb.text(b[0] + W - 16, b[1] + 12, "x", DIM); self.hits.push(([b[0] + W - 30, b[1], 30, 30], Hit::Guild(Btn::Close)));
        b
    }
    fn guild_shield(&mut self, fb: &mut Fb, g: &Game, d: [u8; 3], b: [i32; 4]) {
        Self::frame(fb, b, SLOT);
        let Some(&icon) = (d[2] as usize).checked_sub(1).and_then(|i| g.guild.patterns.get(i)) else { return };
        let look = Look { translation: 0x87 + COLORS as u32 * d[0] as u32 + d[1] as u32, ..Default::default() };
        let o = Object { id: 0, amount: None, icon, name: 0, flags: 0, drawing: Default::default(), minimap: Default::default(), name_color: Default::default(), move_on: Default::default(), light: Default::default(), look };
        self.picture(fb, g, icon, Some(&o), [b[0] + 4, b[1] + 4, b[2] - 8, b[3] - 8]);
    }
    pub(super) fn guild_window(&mut self, fb: &mut Fb, g: &mut Game, sw: i32, sh: i32) -> Result<(), String> {
        self.guild.boxes.clear();
        if self.guild.fields.is_empty() { self.guild.fields = defaults(); }
        if g.guild.fresh {
            g.guild.fresh = false;
            let tab = self.guild.tab;
            self.guild = Panel { tab, fields: defaults(), design: [0, 1, 1], ..Default::default() };
            if let Some(i) = &g.guild.info { self.guild.fields[PASSWORD] = i.password.clone().unwrap_or_default(); }
            for uc in [G::REQ_SHIELDS, G::REQ_SHIELD, G::REQ_LIST] { g.conn.send(&G::plain(uc))?; }
            g.conn.send(&[crate::proto_gen::BP_SEND_PLAYERS as u8])?;
        }
        if g.guild.create.is_some() != self.guild.creating {
            self.guild.creating = g.guild.create.is_some();
            if self.guild.creating { (self.guild.fields, self.guild.focus, self.guild.secret, self.guild.message) = (defaults(), 1, false, String::new()); } else { self.guild.focus = 0; }
        }
        if g.guild.halls.is_some() != self.guild.renting {
            self.guild.renting = g.guild.halls.is_some();
            (self.guild.focus, self.guild.message, self.guild.picked[HALLS]) = (if self.guild.renting { PASSWORD } else { 0 }, String::new(), None);
            if self.guild.renting { self.guild.fields[PASSWORD].clear(); }
        }
        if g.guild.create.is_some() { self.guild_create(fb, g, sw, sh); }
        else if g.guild.halls.is_some() { self.guild_halls(fb, g, sw, sh); }
        else if let Some(info) = g.guild.info.clone() {
            let [x, y, w, h] = self.guild_frame(fb, sw, sh, &info.name);
            let t = tabs(info.flags); self.guild.tab = self.guild.tab.min(t.len() - 1);
            let tw = (w - 16) / t.len() as i32;
            for (i, (_, label)) in t.iter().enumerate() {
                let r = [x + 8 + i as i32 * tw, y + 36, tw - 2, 26];
                Self::frame(fb, r, if i == self.guild.tab { PICKED } else { SLOT }); self.hits.push((r, Hit::Guild(Btn::Tab(i))));
                fb.text(r[0] + (r[2] - gfx::width(label)) / 2, r[1] + 9, label, TEXT);
            }
            let p = [x + 16, y + 76, w - 32, h - 76 - 48];
            match t[self.guild.tab].0 {
                Tab::Members => self.guild_members(fb, g, &info, p),
                Tab::Alliances => self.guild_alliances(fb, g, &info, p),
                Tab::Invite => self.guild_invite(fb, g, p),
                Tab::Master => self.guild_master(fb, &info, p),
                Tab::Shield => self.guild_shields(fb, g, p),
            }
            self.guild_button(fb, [x + w - 108, y + h - 38, 100, 28], "Done", Btn::Close, true);
        }
        if let Some((text, _)) = self.guild.ask.clone() {
            // nothing under the question takes clicks
            self.hits.push(([0, 0, sw, sh], Hit::Panel));
            let b = [(sw - 420) / 2, (sh - 140) / 2, 420, 140];
            Self::frame(fb, b, PANEL);
            for (i, l) in gfx::wrap(&text, b[2] - 32).iter().enumerate() { fb.text(b[0] + 16, b[1] + 22 + i as i32 * 16, l, TEXT); }
            self.guild_button(fb, [b[0] + 95, b[1] + 98, 110, 28], "Yes", Btn::Answer(true), true);
            self.guild_button(fb, [b[0] + 215, b[1] + 98, 110, 28], "No", Btn::Answer(false), true);
        }
        Ok(())
    }
    fn guild_members(&mut self, fb: &mut Fb, g: &Game, info: &G::Info, [x, y, w, h]: [i32; 4]) {
        fb.text(x, y, "Members (red = logged on)", DIM);
        let mut items: Vec<(u32, String, u32)> = info.members.iter().map(|m| (m.id, m.name.clone(), if g.players.iter().any(|p| p.0 == m.id) { ONLINE } else { TEXT })).collect();
        items.sort_by_key(|m| m.1.to_lowercase());
        self.guild_list(fb, [x, y + 16, 230, h - 16], MEMBERS, &items);
        let m = info.members.iter().find(|m| Some(m.id) == self.guild.picked[MEMBERS]);
        let mine = info.members.iter().find(|m| m.id == g.me).map_or(0, |m| m.rank);
        let cx = x + 250; let cw = w - 250; let f = info.flags;
        let name_of = |id: u32| info.members.iter().find(|m| m.id == id).map_or("nobody".to_string(), |m| m.name.clone());
        fb.text(cx, y, "Currently supporting for guildmaster:", DIM); fb.text(cx, y + 18, &name_of(info.vote), TEXT);
        if let Some(d) = g.guild.shield.as_ref().filter(|s| s.id == info.id) { self.guild_shield(fb, g, d.design, [x + w - 76, y + h - 76, 76, 76]); }
        if let Some(m) = m {
            let ranks = if m.male { &info.male } else { &info.female };
            let rank = ranks.get((m.rank as usize).wrapping_sub(1)).cloned().unwrap_or_default();
            fb.text(cx, y + 52, gfx::fit(&format!("{}, {rank}", m.name), cw), GOLD);
            let below = m.id != g.me && m.rank < mine;
            let mut yy = y + 76;
            if f & G::CAN_SET_RANK != 0 && below {
                fb.text(cx, yy, "Set rank:", DIM); yy += 16;
                // only ranks under our own
                for r in (1..mine).rev() {
                    let b = [cx, yy, 190, 24];
                    Self::frame(fb, b, if r == m.rank { PICKED } else { SLOT }); self.hits.push((b, Hit::Guild(Btn::Rank(r))));
                    fb.text(b[0] + 10, b[1] + 8, gfx::fit(ranks.get(r as usize - 1).map_or("", |s| s), 170), TEXT);
                    yy += 26;
                }
                yy += 8;
            }
            for (show, label, hit) in [(f & G::CAN_EXILE != 0 && below, "Exile", Btn::Ask(Ask::Exile(m.id))), (f & G::CAN_VOTE != 0, "Support for guildmaster", Btn::Vote(m.id)), (f & G::CAN_ABDICATE != 0 && m.id != g.me, "Abdicate to them", Btn::Ask(Ask::Abdicate(m.id)))] {
                if !show { continue; }
                self.guild_button(fb, [cx, yy, 190, 26], label, hit, true); yy += 30;
            }
        } else { fb.text(cx, y + 52, "Pick a member.", DIM); }
        if f & G::CAN_RENOUNCE != 0 { self.guild_button(fb, [cx, y + h - 28, 150, 28], "Leave guild", Btn::Ask(Ask::Leave), true); }
        if !self.guild.message.is_empty() { fb.text(cx, y + h - 46, gfx::fit(&self.guild.message, cw), ONLINE); }
    }
    fn guild_alliances(&mut self, fb: &mut Fb, g: &Game, info: &G::Info, [x, y, w, h]: [i32; 4]) {
        let l = &g.guild.list;
        let mut all: Vec<(u32, String)> = l.guilds.iter().filter(|x| x.0 != info.id).cloned().collect();
        all.sort_by_key(|x| x.1.to_lowercase());
        let of = |f: &dyn Fn(u32) -> bool| all.iter().filter(|x| f(x.0)).map(|x| (x.0, x.1.clone(), TEXT)).collect::<Vec<_>>();
        let cols = [(ALLIES, "Allies", of(&|i| l.allies.contains(&i))), (OTHERS, "Unaligned", of(&|i| !l.allies.contains(&i) && !l.enemies.contains(&i))), (ENEMIES, "Enemies", of(&|i| l.enemies.contains(&i)))];
        let cw = (w - 24) / 3;
        for (i, (which, label, items)) in cols.iter().enumerate() {
            let cx = x + i as i32 * (cw + 12);
            fb.text(cx, y, label, DIM);
            self.guild_list(fb, [cx, y + 16, cw, h - 116], *which, items);
            let f = info.flags; let has = |k: usize| self.guild.picked[k].map_or(false, |p| cols.iter().any(|c| c.0 == k && c.2.iter().any(|x| x.0 == p)));
            let buttons: Vec<(&str, u8, bool)> = match *which {
                ALLIES => vec![("End alliance", G::END_ALLIANCE, f & G::CAN_UNALLY != 0)],
                ENEMIES => vec![("Make peace", G::END_ENEMY, f & G::CAN_UNENEMY != 0)],
                _ => vec![("Make ally", G::MAKE_ALLIANCE, f & G::CAN_ALLY != 0), ("Declare enemy", G::MAKE_ENEMY, f & G::CAN_ENEMY != 0)],
            };
            let ok = has(*which);
            for (j, (text, uc, may)) in buttons.into_iter().enumerate() {
                if may { self.guild_button(fb, [cx, y + h - 94 + j as i32 * 30, cw, 26], text, Btn::Guild(uc), ok); }
            }
        }
        let chosen = [ALLIES, OTHERS, ENEMIES].iter().find_map(|k| self.guild.picked[*k]);
        if let Some((id, name)) = chosen.and_then(|c| all.iter().find(|x| x.0 == c)) {
            let how = if l.other_allies.contains(id) { "consider you an ally" } else if l.other_enemies.contains(id) { "consider you an enemy" } else { "do not consider you an ally or an enemy" };
            fb.text(x, y + h - 12, gfx::fit(&format!("The {name} {how}."), w - 110), TEXT);
        }
    }
    fn guild_invite(&mut self, fb: &mut Fb, g: &Game, [x, y, w, h]: [i32; 4]) {
        fb.text(x, y, "You can only invite people in the same room as you,", DIM);
        fb.text(x, y + 16, "and you may only have one invitation outstanding at a time.", DIM);
        let mut items: Vec<(u32, String, u32)> = g.things.values().filter(|t| t.info.flags & PLAYER != 0 && t.info.id != g.me && t.info.drawing as u32 != 5).map(|t| (t.info.id, g.name(t.info.name), TEXT)).collect();
        items.sort_by_key(|m| m.1.to_lowercase());
        self.guild_list(fb, [x, y + 42, 280, h - 42], PEOPLE, &items);
        if items.is_empty() { fb.text(x + 8, y + 54, "Nobody else is here.", DIM); }
        let p = self.guild.picked[PEOPLE].filter(|p| items.iter().any(|i| i.0 == *p));
        self.guild_button(fb, [x + w - 160, y + 42, 160, 28], "Invite", Btn::Invite(p.unwrap_or(0)), p.is_some());
    }
    fn guild_master(&mut self, fb: &mut Fb, info: &G::Info, [x, y, w, _]: [i32; 4]) {
        fb.text(x, y, "Guild hall", GOLD);
        if info.password.is_none() { fb.text(x, y + 26, "Your guild does not have a guild hall.", DIM); }
        else {
            fb.text(x, y + 26, "The guild password protects certain areas of your hall. It is saved when you press Done.", DIM);
            self.guild_field(fb, [x, y + 46, 260, 28], PASSWORD);
        }
        if info.flags & G::CAN_ABANDON != 0 { self.guild_button(fb, [x, y + 92, 200, 28], "Abandon guild hall", Btn::Ask(Ask::Abandon), true); }
        fb.rect(x, y + 146, w, 1, EDGE);
        self.guild_button(fb, [x, y + 170, 200, 28], "Disband guild", Btn::Ask(Ask::Disband), true);
    }
    fn guild_shields(&mut self, fb: &mut Fb, g: &Game, [x, y, w, h]: [i32; 4]) {
        // GuildGotShield: each answer from the server shows its design
        let answer = g.guild.shield.as_ref().map(|s| s.design);
        if answer != self.guild.shown { self.guild.shown = answer; if let Some(d) = answer.filter(|d| d[2] > 0) { self.guild.design = d; } }
        let d = self.guild.design;
        self.guild_shield(fb, g, d, [x, y, 260, h]);
        let cx = x + 284;
        fb.text(cx, y + 8, "Choose two colours and a pattern:", DIM);
        for (i, label) in ["Colour 1", "Colour 2", "Pattern"].into_iter().enumerate() {
            let yy = y + 40 + i as i32 * 38;
            fb.text(cx, yy + 10, label, TEXT);
            self.guild_button(fb, [cx + 110, yy, 40, 28], "<", Btn::Step(i, -1), true);
            self.guild_button(fb, [cx + 156, yy, 40, 28], ">", Btn::Step(i, 1), true);
        }
        let text = match &g.guild.shield {
            _ if !G::legal(d) => "Design is not available.".to_string(),
            Some(s) if s.design == d && s.id != 0 => format!("Design has been claimed by {}.", s.name),
            _ => String::new(),
        };
        for (i, l) in gfx::wrap(&text, w - 284).iter().enumerate() { fb.text(cx, y + 172 + i as i32 * 16, l, TEXT); }
        self.guild_button(fb, [cx, y + 230, 200, 28], "Claim for my guild", Btn::Claim, !g.guild.own_shield && G::legal(d));
    }
    fn guild_create(&mut self, fb: &mut Fb, g: &Game, sw: i32, sh: i32) {
        let Some((cost, secret_cost)) = g.guild.create else { return };
        let [x, y, w, h] = self.guild_frame(fb, sw, sh, "Create New Guild");
        fb.text(x + 16, y + 53, "Guild name", DIM);
        self.guild_field(fb, [x + 110, y + 42, 300, 28], 1);
        fb.text(x + 16, y + 84, "\"The\" is added for you: \"Slashers\" becomes \"The Slashers\".", DIM);
        fb.text(x + 16, y + 118, "Rank names", GOLD);
        fb.text(x + 120, y + 138, "Men", DIM); fb.text(x + 376, y + 138, "Women", DIM);
        for row in 0..5 {
            let yy = y + 156 + row as i32 * 34; let rank = 4 - row;
            fb.text(x + 16, yy + 10, ["Highest", "", "", "", "Lowest"][row], DIM);
            self.guild_field(fb, [x + 120, yy, 240, 28], 2 + rank);
            self.guild_field(fb, [x + 376, yy, 240, 28], 7 + rank);
        }
        let r = [x + 16, y + 336, 22, 22];
        Self::frame(fb, r, if self.guild.secret { PICKED } else { SLOT }); self.hits.push(([r[0], r[1], w - 32, 22], Hit::Guild(Btn::Secret)));
        if self.guild.secret { fb.text(r[0] + 7, r[1] + 7, "x", TEXT); }
        fb.text(x + 48, r[1] + 7, "Secret guild (other guilds cannot tell who is a member)", TEXT);
        fb.text(x + 16, y + 378, &format!("Cost of creating the guild: {} shillings", if self.guild.secret { secret_cost } else { cost }), TEXT);
        fb.text(x + 16, y + 398, gfx::fit(&self.guild.message, w - 32), ONLINE);
        self.guild_button(fb, [x + w - 216, y + h - 38, 100, 28], "Create", Btn::Found, true);
        self.guild_button(fb, [x + w - 108, y + h - 38, 100, 28], "Cancel", Btn::Close, true);
    }
    fn guild_halls(&mut self, fb: &mut Fb, g: &Game, sw: i32, sh: i32) {
        let Some(halls) = g.guild.halls.clone() else { return };
        let [x, y, w, h] = self.guild_frame(fb, sw, sh, "Rent Guild Hall");
        fb.text(x + 16, y + 42, "Choose a hall for your guild:", DIM);
        let mut items: Vec<(u32, String, u32)> = halls.iter().map(|l| (l.id, format!("{}   (price {}, rent {})", g.name(l.name), l.cost, l.rent), TEXT)).collect();
        items.sort_by_key(|m| m.1.to_lowercase());
        self.guild_list(fb, [x + 16, y + 60, w - 32, 264], HALLS, &items);
        fb.text(x + 16, y + 342, "The guild password protects certain areas of your guild hall.", DIM);
        fb.text(x + 16, y + 371, "Guild password", DIM);
        self.guild_field(fb, [x + 140, y + 360, 260, 28], PASSWORD);
        fb.text(x + 16, y + h - 28, gfx::fit(&self.guild.message, w - 250), ONLINE);
        self.guild_button(fb, [x + w - 216, y + h - 38, 100, 28], "Rent", Btn::Rent, self.guild.picked[HALLS].is_some());
        self.guild_button(fb, [x + w - 108, y + h - 38, 100, 28], "Cancel", Btn::Close, true);
    }
    fn guild_close(&mut self, g: &mut Game) -> Result<(), String> {
        if g.guild.create.take().is_some() || g.guild.halls.take().is_some() { self.guild.focus = 0; return Ok(()); }
        // a changed hall password goes to the server as the window closes
        if let Some(old) = g.guild.info.as_ref().and_then(|i| i.password.clone()) {
            let new = &self.guild.fields[PASSWORD];
            if !new.is_empty() && !new.eq_ignore_ascii_case(&old) { g.conn.send(&G::password(new))?; }
        }
        g.guild.close(); (self.guild.focus, self.guild.ask) = (0, None); Ok(())
    }
    pub(super) fn guild_click(&mut self, b: Btn, g: &mut Game) -> Result<(), String> {
        self.guild.message.clear();
        match b {
            Btn::Close => self.guild_close(g)?,
            Btn::Tab(i) => (self.guild.tab, self.guild.focus) = (i, 0),
            Btn::Row(which, id) => {
                if (ALLIES..=ENEMIES).contains(&which) { for k in ALLIES..=ENEMIES { self.guild.picked[k] = None; } }
                self.guild.picked[which] = Some(id);
            }
            Btn::Rank(rank) => {
                let (Some(info), Some(id)) = (g.guild.info.as_mut(), self.guild.picked[MEMBERS]) else { return Ok(()) };
                let fours = info.members.iter().filter(|m| m.rank == 4).count();
                let Some(m) = info.members.iter_mut().find(|m| m.id == id && m.rank != rank) else { return Ok(()) };
                if rank == 4 && fours >= MAX_RANK4 { self.guild.message = format!("Only {MAX_RANK4} members can hold that rank."); return Ok(()); }
                m.rank = rank; g.conn.send(&G::set_rank(id, rank))?;
            }
            Btn::Vote(id) => { g.conn.send(&G::about(G::VOTE, id))?; if let Some(i) = g.guild.info.as_mut() { i.vote = id; } }
            Btn::Invite(id) => g.conn.send(&G::about(G::INVITE, id))?,
            Btn::Guild(uc) => {
                let which = match uc { G::END_ALLIANCE => ALLIES, G::END_ENEMY => ENEMIES, _ => OTHERS };
                let Some(id) = self.guild.picked[which] else { return Ok(()) };
                if uc == G::MAKE_ENEMY {
                    let name = g.guild.list.guilds.iter().find(|x| x.0 == id).map_or(String::new(), |x| x.1.clone());
                    self.guild.ask = Some((format!("Declare the {name} your enemy?"), Ask::War(id)));
                } else {
                    g.conn.send(&G::about(uc, id))?; g.conn.send(&G::plain(G::REQ_LIST))?; self.guild.picked[which] = None;
                }
            }
            Btn::Ask(a) => {
                let name = |id: u32| g.guild.info.as_ref().and_then(|i| i.members.iter().find(|m| m.id == id)).map_or(String::new(), |m| m.name.clone());
                let text = match &a {
                    Ask::Exile(id) => format!("Are you sure you want to exile {}?", name(*id)),
                    Ask::Abdicate(id) => format!("Are you sure you want to abdicate as guildmaster to {}?", name(*id)),
                    Ask::Leave => "Are you sure you want to leave the guild?".into(),
                    Ask::Disband => "Are you sure you want to disband the guild?".into(),
                    Ask::Abandon => "Are you sure you want to abandon your guild hall?".into(),
                    Ask::War(_) => String::new(),
                };
                self.guild.ask = Some((text, a));
            }
            Btn::Answer(yes) => {
                let Some((_, a)) = self.guild.ask.take() else { return Ok(()) };
                if !yes { return Ok(()); }
                match a {
                    Ask::Exile(id) => { g.conn.send(&G::about(G::EXILE, id))?; if let Some(i) = g.guild.info.as_mut() { i.members.retain(|m| m.id != id); } self.guild.picked[MEMBERS] = None; }
                    Ask::War(id) => { g.conn.send(&G::about(G::MAKE_ENEMY, id))?; g.conn.send(&G::plain(G::REQ_LIST))?; self.guild.picked[OTHERS] = None; }
                    Ask::Abdicate(id) => { g.conn.send(&G::about(G::ABDICATE, id))?; self.guild_close(g)?; }
                    Ask::Leave => { g.conn.send(&G::plain(G::RENOUNCE))?; self.guild_close(g)?; }
                    Ask::Disband => { g.conn.send(&G::plain(G::DISBAND))?; g.guild.close(); self.guild.focus = 0; }
                    Ask::Abandon => { g.conn.send(&G::plain(G::ABANDON_HALL))?; g.guild.close(); self.guild.focus = 0; }
                }
            }
            Btn::Field(n) => self.guild.focus = n,
            Btn::Step(part, by) => {
                let n = if part == 2 { g.guild.patterns.len().max(1) as i32 } else { COLORS };
                let base = if part == 2 { 1 } else { 0 };
                let d = &mut self.guild.design;
                d[part] = ((d[part] as i32 - base + by).rem_euclid(n) + base) as u8;
                let d = *d; g.conn.send(&G::shield(d, false))?;
            }
            Btn::Claim => { let d = self.guild.design; g.conn.send(&G::shield(d, true))?; g.conn.send(&G::shield(d, false))?; }
            Btn::Secret => self.guild.secret = !self.guild.secret,
            Btn::Found => {
                let f = &self.guild.fields; let name = f[1].trim();
                if name.is_empty() { self.guild.message = "You must specify a guild name.".into(); return Ok(()); }
                g.conn.send(&G::found(name, &f[2..7], &f[7..12], self.guild.secret))?; self.guild_close(g)?;
            }
            Btn::Rent => {
                let Some(id) = self.guild.picked[HALLS] else { return Ok(()) };
                if self.guild.fields[PASSWORD].is_empty() { self.guild.message = "You must specify a guild password.".into(); return Ok(()); }
                g.conn.send(&G::rent(id, &self.guild.fields[PASSWORD]))?; self.guild_close(g)?;
            }
        }
        Ok(())
    }
    pub(super) fn guild_typed(&mut self, c: char) {
        let n = self.guild.focus;
        if n == 0 || self.guild.ask.is_some() || c.is_control() || (c as u32) > 126 { return; }
        let max = if (2..PASSWORD).contains(&n) { MAX_RANK } else { MAX_NAME };
        if self.guild.fields[n].len() < max { self.guild.fields[n].push(c); }
    }
    /// true = the key was for a guild window
    pub(super) fn guild_key(&mut self, k: K, g: &mut Game) -> Result<bool, String> {
        if g.guild.info.is_none() && g.guild.create.is_none() && g.guild.halls.is_none() { return Ok(false); }
        if k == K::Escape { if self.guild.ask.take().is_none() { self.guild_close(g)?; } return Ok(true); }
        let n = self.guild.focus;
        if n == 0 { return Ok(false); }
        match k {
            K::Backspace => { self.guild.fields[n].pop(); }
            K::Tab if g.guild.create.is_some() => self.guild.focus = n % 11 + 1,
            K::Enter | K::KpEnter => if g.guild.create.is_some() { self.guild_click(Btn::Found, g)? } else if g.guild.halls.is_some() { self.guild_click(Btn::Rent, g)? } else { self.guild.focus = 0 },
            _ => {}
        }
        Ok(true)
    }
    pub(super) fn guild_wheel(&mut self, y: f32) -> bool {
        let (px, py) = self.hud.pointer();
        let Some(which) = self.guild.boxes.iter().find(|(b, _)| (b[0]..b[0] + b[2]).contains(&(px as i32)) && (b[1]..b[1] + b[3]).contains(&(py as i32))).map(|b| b.1) else { return false };
        self.guild.scroll[which] = (self.guild.scroll[which] - y.signum() as i32).max(0); true
    }
}
