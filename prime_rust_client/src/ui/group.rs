// Groups and companions (web client PrimeGroupWindow.tsx, CompanionPanel.tsx, PrimeBots.tsx, CompanionLooksDialog.tsx): the group window under our face, the Companion
// tab of the character window (summoned bots, and the old faction companion when the server has it on), and the window that changes how a companion looks.
use super::*;
use crate::{group as G, wire::{Look, Overlay}};
const GOLD: u32 = 0xffffd060; const HP: u32 = 0xffc03028; const MANA: u32 = 0xff3070d0; const BOND: u32 = 0xffc09020;
/// PrimeBots.tsx CLASSES: the command word, the server's number, the label, what it does
const CLASSES: [(&str, u32, &str, &str); 4] = [
    ("warrior", 4, "Warrior", "Plate and shield; keeps the monsters on itself."),
    ("monk", 5, "Monk", "Fights with its hands; heals, blesses and shields the group, and focuses to get its mana back."),
    ("paladin", 6, "Paladin", "Fights in front with a spirit sword or hammer (each hit returns mana); heals and buffs the group."),
    ("elementalist", 7, "Elementalist", "Casts fire and ice; the group's mana battery (gives mana to players who run low), heals a little.")];
#[derive(Clone, PartialEq)] pub(super) enum Btn { Fold, Row(u32), Accept, Decline, Invite, Leave, Attack, Line(String), Page(bool), Bot(u32), Class(usize), Forever, Keep, Give, Take, Looks(Option<u32>), Step(usize, i32), LooksOk, LooksClose }
/// the appearance window: whose (a bot's id, or the faction companion) and the look so far
struct Looks { bot: Option<u32>, look: G::Look }
#[derive(Default)] pub(super) struct Panel { folded: bool, bots_page: bool, bot: Option<u32>, class: usize, confirm: bool, looks: Option<Looks> }
/// blakston.khd XLAT_TO_*: the clothes colours a palette names
fn colour_name(x: u32) -> &'static str {
    match x { 0 => "Red", 4 => "Orange", 5 => "Green", 6 => "Blue", 7 => "Purple", 8 => "Yellow", 9 => "Gray", 10 => "Sky", 11 => "Dark green", 12 => "Black", _ => "Other" }
}
impl Ui {
    fn group_button(&mut self, fb: &mut Fb, b: [i32; 4], label: &str, hit: Btn, lit: bool, on: bool) {
        Self::frame(fb, b, if lit { PICKED } else { SLOT }); if on { self.hits.push((b, Hit::Group(hit))); }
        let t = gfx::fit(label, b[2] - 4);
        fb.text(b[0] + (b[2] - gfx::width(t)) / 2, b[1] + (b[3] - 8) / 2, t, if on || lit { TEXT } else { DIM });
    }
    fn meter(fb: &mut Fb, b: [i32; 4], value: u32, max: u32, color: u32) {
        fb.rect(b[0], b[1], b[2], b[3], 0xff000000);
        fb.rect(b[0] + 1, b[1] + 1, ((b[2] - 2) as i64 * value.min(max) as i64 / max.max(1) as i64) as i32, b[3] - 2, color);
    }
    pub(super) fn group_window(&mut self, fb: &mut Fb, g: &Game) {
        // on our own the server sends no group at all: a player we target can still be invited
        let first = g.group.state.is_none() && g.group.invite.is_none();
        if first && self.group_invitee(g).is_none() { return; }
        // under our face and bars, and under the rows of enchantments on us
        let bars = g.stats.get(&1).map_or(0, |l| l.iter().filter(|s| matches!(s.value, StatValue::Bar { .. })).count() as i32);
        let y = 6 + (bars * 20 + 6).max(72) + 4 + (g.enchants[0].len() as i32 + 8) / 9 * 29;
        let (x, w) = (6, 204);
        if first {
            let b = [x, y, w, 36];
            Self::frame(fb, b, PANEL); self.hits.push((b, Hit::Panel));
            self.group_button(fb, [x + 6, y + 6, w - 12, 24], "Invite to a group", Btn::Invite, false, true);
            return;
        }
        if let Some(from) = g.group.invite.clone() {
            let b = [x, y, w, 62];
            Self::frame(fb, b, PANEL); self.hits.push((b, Hit::Panel));
            fb.text(x + 8, y + 10, gfx::fit(&format!("{from} invites you to a group."), w - 16), GOLD);
            self.group_button(fb, [x + 6, y + 30, 94, 24], "Accept", Btn::Accept, false, true);
            self.group_button(fb, [x + 104, y + 30, 94, 24], "Decline", Btn::Decline, false, true);
            return;
        }
        let Some(s) = g.group.state.as_ref() else { return };
        let own = s.members.get(1).map_or(false, |m| m.flags & G::COMPANION != 0);
        let rows: Vec<i32> = s.members.iter().map(|m| if m.max_mana > 0 { 36 } else { 29 }).collect();
        let h = if self.group.folded { 24 } else { 24 + rows.iter().sum::<i32>() + 32 + if own { 56 } else { 0 } };
        let b = [x, y, w, h];
        Self::frame(fb, b, PANEL); self.hits.push((b, Hit::Panel));
        fb.text(x + 9, y + 8, if s.in_group { "Group" } else { "Party" }, GOLD);
        fb.text(x + w - 18, y + 8, if self.group.folded { "+" } else { "-" }, DIM);
        self.hits.push(([x, y, w, 24], Hit::Group(Btn::Fold)));
        if self.group.folded { return; }
        let mut ry = y + 24;
        for (m, rh) in s.members.iter().zip(rows) {
            let here = m.flags & G::OFF_ROOM == 0 && (m.id == g.me || g.things.contains_key(&m.id));
            let r = [x + 4, ry, w - 8, rh - 3];
            fb.rect(r[0], r[1], r[2], r[3], if self.target == Some(m.id) { PICKED } else { SLOT });
            if here { self.hits.push((r, Hit::Group(Btn::Row(m.id)))); }
            let inset = if m.flags & G::COMPANION != 0 { 14 } else { 6 };
            let name = format!("{}{}{}", if m.flags & G::LEADER != 0 { "* " } else { "" }, m.name, if m.flags & G::DEAD != 0 { " (fallen)" } else if !here { " (away)" } else { "" });
            fb.text(r[0] + inset, r[1] + 5, gfx::fit(&name, r[2] - inset - 4), if m.flags & G::DEAD != 0 || !here { DIM } else if m.flags & G::COMPANION != 0 { 0xffa8d890 } else { TEXT });
            Self::meter(fb, [r[0] + inset, r[1] + 17, r[2] - inset - 6, 6], m.hp, m.max_hp, HP);
            if m.max_mana > 0 { Self::meter(fb, [r[0] + inset, r[1] + 24, r[2] - inset - 6, 6], m.mana, m.max_mana, MANA); }
            ry += rh;
        }
        let can = self.group_invitee(g).is_some() && (!s.in_group || s.leader);
        if s.in_group {
            self.group_button(fb, [x + 6, ry + 3, 94, 24], "Invite", Btn::Invite, false, can);
            self.group_button(fb, [x + 104, ry + 3, 94, 24], "Leave", Btn::Leave, false, true);
        } else { self.group_button(fb, [x + 6, ry + 3, w - 12, 24], "Invite", Btn::Invite, false, can); }
        if own {
            let stance = g.group.companion.as_ref().map(|c| c.stance);
            for (i, (id, word, label)) in G::STANCES.iter().enumerate() {
                self.group_button(fb, [x + 6 + i as i32 % 2 * 98, ry + 31 + i as i32 / 2 * 27, 62, 24], label, Btn::Line(format!("companion {word}")), stance == Some(*id), true);
            }
            self.group_button(fb, [x + 70, ry + 31, 32, 51], "Atk", Btn::Attack, false, true);
        }
    }
    /// the name of the player we have targeted, to invite
    fn group_invitee(&self, g: &Game) -> Option<String> {
        let t = g.things.get(&self.target?)?;
        (t.info.flags & PLAYER != 0 && !g.group.has(t.info.id)).then(|| g.name(t.info.name))
    }
    pub(super) fn companion_tab(&mut self, fb: &mut Fb, g: &Game, b: [i32; 4]) {
        let [x, mut top, w, _] = b;
        let faction = g.group.companion.is_some();
        if faction {
            let bw = (w - 4) / 2;
            self.group_button(fb, [x, top, bw, 24], "Your companion", Btn::Page(false), !self.group.bots_page, true);
            self.group_button(fb, [x + bw + 4, top, bw, 24], "Companion bots", Btn::Page(true), self.group.bots_page, true);
            top += 32;
        }
        match &g.group.companion {
            Some(c) if !self.group.bots_page => self.faction_page(fb, g, c, x, top, w),
            _ => self.bots_page(fb, g, x, top, w),
        }
    }
    fn bots_page(&mut self, fb: &mut Fb, g: &Game, x: i32, top: i32, w: i32) {
        fb.title(x + 2, top + 6, "Companion bots", GOLD);
        let bots = g.group.bots.as_ref();
        if bots.map_or(false, |b| !b.enabled) { fb.text(x + 4, top + 34, "Companion bots are turned off on this server.", DIM); return; }
        let (list, max, wait) = bots.map_or((&[][..], 4, 0), |b| (&b.list[..], b.max, b.wait()));
        let mut y = top + 28;
        for l in gfx::wrap(&format!("They fight at your side, and vanish when you log off or they fall. {} of {max}.", list.len()), w - 8) { fb.text(x + 4, y, &l, DIM); y += 15; }
        y += 4;
        let picked = list.iter().position(|b| Some(b.id) == self.group.bot).or(if list.is_empty() { None } else { Some(0) });
        for (i, bot) in list.iter().enumerate() {
            let r = [x, y, w, 26];
            Self::frame(fb, r, if picked == Some(i) { PICKED } else { SLOT }); self.hits.push((r, Hit::Group(Btn::Bot(bot.id))));
            let kind = CLASSES.iter().find(|c| c.1 == bot.kind).map_or("bot", |c| c.2);
            let name = format!("{}. {} ({kind}){}", i + 1, bot.name, if bot.away { " away" } else { "" });
            fb.text(x + 7, y + 9, gfx::fit(&name, w - 108), if bot.away { DIM } else { TEXT });
            Self::meter(fb, [x + w - 96, y + 5, 90, 7], bot.hp, bot.max_hp, HP);
            Self::meter(fb, [x + w - 96, y + 14, 90, 7], bot.mana, bot.max_mana, MANA);
            y += 29;
        }
        if let Some((i, bot)) = picked.map(|i| (i, &list[i])) {
            fb.text(x + 4, y + 5, gfx::fit(&format!("{}: health {}/{}, mana {}/{}", bot.name, bot.hp, bot.max_hp, bot.mana, bot.max_mana), w - 8), TEXT);
            y += 22;
            let bw = (w - 12) / 4;
            for (n, (id, word, label)) in G::STANCES.iter().enumerate() {
                self.group_button(fb, [x + n as i32 * (bw + 4), y, bw, 24], label, Btn::Line(format!("bot stance {word} {}", i + 1)), bot.stance == *id, true);
            }
            let bw = (w - 4) / 2;
            self.group_button(fb, [x, y + 28, bw, 24], "Appearance...", Btn::Looks(Some(bot.id)), false, true);
            self.group_button(fb, [x + bw + 4, y + 28, bw, 24], "Dismiss", Btn::Line(format!("bot dismiss {}", i + 1)), false, true);
            y += 58;
        }
        fb.title(x + 2, y + 8, "Summon a bot", GOLD);
        y += 28;
        let bw = (w - 4) / 2;
        for (i, c) in CLASSES.iter().enumerate() {
            self.group_button(fb, [x + i as i32 % 2 * (bw + 4), y + i as i32 / 2 * 27, bw, 24], c.2, Btn::Class(i), self.group.class == i, true);
        }
        y += 60;
        for l in gfx::wrap(CLASSES[self.group.class].3, w - 8) { fb.text(x + 4, y, &l, DIM); y += 15; }
        y += 6;
        let ready = (list.len() as u32) < max && wait == 0;
        self.group_button(fb, [x, y, bw, 26], "Summon Companion", Btn::Line(format!("bot call {}", CLASSES[self.group.class].0)), false, ready);
        if list.len() > 1 { self.group_button(fb, [x + bw + 4, y, bw, 26], "Dismiss all", Btn::Line("bot dismiss all".into()), false, true); }
        if wait > 0 { fb.text(x + 4, y + 36, &format!("You can summon another in {wait} seconds."), DIM); }
    }
    fn faction_page(&mut self, fb: &mut Fb, g: &Game, c: &G::Companion, x: i32, top: i32, w: i32) {
        let active = c.state == G::ACTIVE; let here = active && c.flags & G::LEFT_BEHIND == 0;
        // a class companion has no hall and no leader: it is called
        let called = CLASSES.iter().any(|k| c.kind_name == format!("{} companion", k.0));
        let at_hall = !called && matches!(c.state, G::WAITING | G::RECOVERING);
        fb.title(x + 2, top + 6, "Your companion", GOLD);
        let pic = [x, top + 24, 76, 76];
        Self::frame(fb, pic, SLOT);
        if let Some(o) = g.things.get(&c.id).map(|t| t.info.clone()) { self.picture(fb, g, o.icon, Some(&o), [x + 4, top + 28, 68, 68]); }
        let state = match c.state { G::ACTIVE if here => "With you", G::ACTIVE => "Left behind", G::WAITING => "Waiting", G::FALLEN => "Fallen", G::RECOVERING if c.seconds_left > 0 => "Recovering", G::RECOVERING => "Ready", _ => "" };
        fb.text(x + 88, top + 34, gfx::fit(&c.name, w - 90), TEXT);
        fb.text(x + 88, top + 52, gfx::fit(&c.kind_name, w - 90), DIM);
        let place = if c.room.is_empty() || here { state.to_string() } else { format!("{state}: {}", c.room) };
        fb.text(x + 88, top + 70, gfx::fit(&place, w - 90), if c.state == G::FALLEN { 0xffff6050 } else { 0xff78f096 });
        let mut y = top + 108;
        let bond = if c.next_tier > c.tier_floor { (c.bond.saturating_sub(c.tier_floor), c.next_tier - c.tier_floor) } else { (1, 1) };
        for (label, value, (v, max), color) in [("Health".to_string(), format!("{}/{}", c.hp, c.max_hp), (c.hp, c.max_hp), HP), (format!("Bond {}/5", c.tier), if c.next_tier > 0 { format!("{}/{}", c.bond, c.next_tier) } else { "Full".into() }, bond, BOND)] {
            fb.text(x + 4, y + 3, &label, DIM);
            Self::meter(fb, [x + 74, y, w - 160, 14], v, max, color);
            fb.text(x + w - 80, y + 3, &value, TEXT);
            y += 20;
        }
        let note = if c.flags & G::LEFT_BEHIND != 0 { "It couldn't follow you here, and will rejoin you when it can.".to_string() }
            else if c.state == G::FALLEN { if called { "It has fallen. Call it to bring it back." } else { "It has fallen. Restore Companion (Shal'ille) on its body brings it back; otherwise it recovers at its leader's hall." }.to_string() }
            else if c.state == G::RECOVERING && c.seconds_left > 0 { format!("Recovering at its leader's hall: ready in {} minutes, or {} shillings to fetch it now.", (c.seconds_left + 59) / 60, c.fee) }
            else if at_hall { "Fetch it standing near it, at its leader's hall.".to_string() } else { String::new() };
        for l in gfx::wrap(&note, w - 8).iter().filter(|_| !note.is_empty()) { fb.text(x + 4, y + 4, l, DIM); y += 15; }
        y += 8;
        if active {
            fb.title(x + 2, y + 6, "Stance", GOLD);
            let bw = (w - 12) / 4;
            for (n, (id, word, label)) in G::STANCES.iter().enumerate() {
                self.group_button(fb, [x + n as i32 * (bw + 4), y + 24, bw, 24], label, Btn::Line(format!("companion {word}")), c.stance == *id, true);
            }
            y += 58;
        }
        fb.title(x + 2, y + 6, "Pack", GOLD);
        fb.text(x + 4, y + 30, &if c.pack_count > 0 { format!("{} {}, bulk {} of {}", c.pack_count, if c.pack_count == 1 { "thing" } else { "things" }, c.pack_bulk, c.bulk_max) } else { format!("Empty; it carries as much as you can ({}).", c.bulk_max) }, DIM);
        let bw = (w - 8) / 3;
        self.group_button(fb, [x, y + 46, bw, 24], "Give...", Btn::Give, false, here);
        self.group_button(fb, [x + bw + 4, y + 46, bw, 24], "Take...", Btn::Take, false, here && c.pack_count > 0);
        self.group_button(fb, [x + 2 * bw + 8, y + 46, bw, 24], "Appearance...", Btn::Looks(None), false, true);
        y += 82;
        fb.title(x + 2, y + 6, "Service", GOLD);
        y += 24;
        let mut buttons: Vec<(String, Btn)> = vec![];
        if active { buttons.push(("Dismiss for now".into(), Btn::Line("companion dismiss".into()))); }
        if called && (!active || !here) { buttons.push(("Call".into(), Btn::Line("companion call".into()))); }
        if !called && (at_hall || (active && !here)) { buttons.push((if at_hall { "Fetch" } else { "Call back" }.into(), Btn::Line("companion come".into()))); }
        if c.state == G::RECOVERING && c.seconds_left > 0 { buttons.push((format!("Pay {}", c.fee), Btn::Line("companion pay".into()))); }
        let asking = self.group.confirm || c.flags & G::FOREVER_ARMED != 0;
        if !asking && c.state != G::FALLEN { buttons.push(("Dismiss forever...".into(), Btn::Forever)); }
        let bw = (w - 8) / 3;
        for (i, (label, hit)) in buttons.iter().enumerate() {
            self.group_button(fb, [x + i as i32 % 3 * (bw + 4), y + i as i32 / 3 * 27, bw, 24], label, hit.clone(), false, true);
        }
        y += (buttons.len() as i32 + 2) / 3 * 27;
        if asking {
            for l in gfx::wrap(&format!("Dismiss {} for good? The bond is lost, and its pack must be empty.", c.name), w - 8) { fb.text(x + 4, y + 6, &l, TEXT); y += 15; }
            self.group_button(fb, [x, y + 14, bw, 24], "Yes, for good", Btn::Line("companion dismiss forever confirm".into()), false, true);
            self.group_button(fb, [x + bw + 4, y + 14, bw, 24], "Keep it", Btn::Keep, false, true);
        }
    }
    /// whose look the window shows: name and clothes colours
    fn looks_of(&self, g: &Game, bot: Option<u32>) -> Option<(String, G::Look, Vec<u32>)> {
        match bot {
            Some(id) => g.group.bots.as_ref()?.list.iter().find(|b| b.id == id).map(|b| (b.name.clone(), b.look, b.palette.clone())),
            None => g.group.companion.as_ref().map(|c| (c.name.clone(), c.look, c.palette.clone())),
        }
    }
    /// how many choices each row of the window has
    fn looks_counts(c: &crate::wire::CharInfo, look: &G::Look, colours: usize) -> [usize; 10] {
        let p = &c.parts[(look[0] as usize).min(1)];
        [2, p.hair.len(), p.eyes.len(), p.noses.len(), p.mouths.len(), p.beards.len() + 1, c.hair_colours.len(), c.skins.len(), colours, colours]
    }
    pub(super) fn looks_draw(&mut self, fb: &mut Fb, g: &Game, sw: i32, sh: i32) {
        let Some(Looks { bot, look }) = self.group.looks.as_ref() else { return };
        let (bot, look) = (*bot, *look);
        let Some((name, _, palette)) = self.looks_of(g, bot) else { self.group.looks = None; return };
        let (w, h) = (500, 400); let b = [(sw - w) / 2, (sh - h) / 2, w, h];
        Self::frame(fb, b, PANEL); self.hits.push((b, Hit::Panel));
        fb.title(b[0] + 12, b[1] + 12, gfx::fit_title(&format!("{name}'s appearance"), w - 24), GOLD);
        match &g.charinfo {
            None => fb.text(b[0] + 20, b[1] + 100, "Asking for the faces to choose from...", DIM),
            Some(c) => {
                let p = [b[0] + 14, b[1] + 42, 176, 176];
                Self::frame(fb, p, SLOT);
                let parts = &c.parts[(look[0] as usize).min(1)];
                let at = |l: &[u32], i: u32| l.get(i as usize).copied();
                let (skin, hair) = (at(&c.skins, look[7]).unwrap_or(0), at(&c.hair_colours, look[6]).unwrap_or(0));
                let part = |icon: Option<u32>, hotspot: u32, translation: u32| icon.map(|icon| Overlay { icon, hotspot, translation, anim: Default::default() });
                let beard = if look[5] > 0 { at(&parts.beards, look[5] - 1) } else { None };
                let overlays = [part(at(&parts.mouths, look[4]), 12, skin), part(at(&parts.eyes, look[2]), 11, skin), part(at(&parts.noses, look[3]), 14, skin), part(beard, 12, hair), part(at(&parts.hair, look[1]), 13, hair)].into_iter().flatten().collect();
                if let Some(mut o) = g.me_info.clone() {
                    (o.icon, o.look) = (parts.head, Look { translation: skin, anim: Default::default(), overlays });
                    self.picture_of(fb, &g.rsc, o.icon, Some(&o), true, [p[0] + 6, p[1] + 6, 164, 164]);
                }
                let counts = Self::looks_counts(c, &look, palette.len());
                // the rows in the creator's order, each with its place in the look
                let rows = [("Gender", 0), ("Skin", 7), ("Hair", 1), ("Hair colour", 6), ("Eyes", 2), ("Nose", 3), ("Mouth", 4), ("Beard", 5), ("Shirt", 8), ("Legs", 9)];
                for (n, (label, i)) in rows.into_iter().enumerate() {
                    let y = b[1] + 42 + n as i32 * 31;
                    fb.text(b[0] + 204, y + 9, label, TEXT);
                    let value = match i {
                        0 => if look[0] == 0 { "Male".to_string() } else { "Female".to_string() },
                        5 if look[5] == 0 => "None".to_string(),
                        8 | 9 => palette.get(look[i] as usize).map_or(String::new(), |x| colour_name(*x).to_string()),
                        _ => format!("{} / {}", look[i] as usize % counts[i].max(1) + 1, counts[i]),
                    };
                    let on = counts[i] > 1;
                    self.group_button(fb, [b[0] + 292, y, 26, 26], "<", Btn::Step(i, -1), false, on);
                    fb.text(b[0] + 320 + (134 - gfx::width(&value)) / 2, y + 9, &value, TEXT);
                    self.group_button(fb, [b[0] + 458, y, 26, 26], ">", Btn::Step(i, 1), false, on);
                }
            }
        }
        self.group_button(fb, [b[0] + w - 212, b[1] + h - 38, 96, 26], "OK", Btn::LooksOk, false, g.charinfo.is_some());
        self.group_button(fb, [b[0] + w - 108, b[1] + h - 38, 96, 26], "Cancel", Btn::LooksClose, false, true);
    }
    pub(super) fn group_click(&mut self, b: Btn, g: &mut Game) -> Result<(), String> {
        let line = match b {
            Btn::Fold => { self.group.folded = !self.group.folded; return Ok(()); }
            Btn::Row(id) => { if self.select.is_some() { return self.chosen(g, id); } self.target = Some(id); return Ok(()); }
            Btn::Accept | Btn::Decline => { g.group.invite = None; format!("group {}", if b == Btn::Accept { "accept" } else { "decline" }) }
            Btn::Invite => match self.group_invitee(g) { Some(n) => format!("group invite {n}"), None => return Ok(()) },
            Btn::Leave => "group leave".into(),
            Btn::Attack => return self.verb(g, "attack".into()),
            Btn::Line(l) => { self.group.confirm = false; l }
            Btn::Page(bots) => { self.group.bots_page = bots; return Ok(()); }
            Btn::Bot(id) => { self.group.bot = Some(id); return Ok(()); }
            Btn::Class(i) => { self.group.class = i; return Ok(()); }
            // the first press arms it on the server too
            Btn::Forever => { self.group.confirm = true; "companion dismiss forever".into() }
            Btn::Keep => { self.group.confirm = false; return Ok(()); }
            Btn::Give => { if let Some(id) = g.group.companion.as_ref().map(|c| c.id) { self.open_deposit(g, id); } return Ok(()); }
            Btn::Take => return match g.group.companion.as_ref().map(|c| c.id) { Some(id) => g.withdrawal(id), None => Ok(()) },
            Btn::Looks(bot) => {
                let Some((_, look, _)) = self.looks_of(g, bot) else { return Ok(()) };
                if g.charinfo.is_none() { g.request_charinfo()?; }
                self.group.looks = Some(Looks { bot, look }); return Ok(());
            }
            Btn::Step(i, d) => {
                let Some(bot) = self.group.looks.as_ref().map(|l| l.bot) else { return Ok(()) };
                let colours = self.looks_of(g, bot).map_or(0, |l| l.2.len());
                if let (Some(c), Some(l)) = (&g.charinfo, self.group.looks.as_mut()) {
                    let n = Self::looks_counts(c, &l.look, colours)[i] as i32;
                    if n > 0 { l.look[i] = (l.look[i] as i32 + d).rem_euclid(n) as u32; }
                    // the other gender has its own lists
                    if i == 0 { let counts = Self::looks_counts(c, &l.look, colours); for j in 1..6 { l.look[j] %= counts[j].max(1) as u32; } }
                }
                return Ok(());
            }
            Btn::LooksClose => { self.group.looks = None; return Ok(()); }
            Btn::LooksOk => {
                let Some(l) = self.group.looks.take() else { return Ok(()) };
                let words = l.look.map(|v| v.to_string()).join(" ");
                match l.bot {
                    None => format!("companion look {words}"),
                    // bots are named by their place in the list, which may have changed
                    Some(id) => match g.group.bots.as_ref().and_then(|b| b.list.iter().position(|x| x.id == id)) { Some(n) => format!("bot look {} {words}", n + 1), None => return Ok(()) },
                }
            }
        };
        crate::friends::command(&mut g.conn, &line)
    }
    /// true = the key was for the appearance window
    pub(super) fn group_key(&mut self, k: K) -> bool {
        if self.group.looks.is_none() || k != K::Escape { return false; }
        self.group.looks = None; true
    }
}
