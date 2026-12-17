// The Friends tab of the character window (web client FriendsPanel.tsx): friends with where they are, requests both ways, finding players, the options; and the
// notice over the view when someone asks to be our friend.
use super::*;
const ONLINE: u32 = 0xff78f096; const GOLD: u32 = 0xffffd060;
#[derive(Clone, PartialEq)] pub(super) enum Btn { Pick(String), Locate(String), Marker(String), Remove(String), Follow(String), Unfollow, StopFollower(String), Accept(String), Decline(String), Cancel(String), Field, Search, Add(String), Flag(u32), Bars, Open }
#[derive(Default)] pub(super) struct Panel { picked: Option<String>, query: String, pub(super) typing: bool, status: String, rooms: Option<HashMap<u32, String>> }
/// rooms.json: [{"rid":1,"name":"The Underworld","roo":"uworld.roo"}, ...]
fn room_names(json: &str) -> HashMap<u32, String> {
    json.split("\"rid\":").skip(1).filter_map(|p| Some((p.split(',').next()?.trim().parse().ok()?, p.split("\"name\":\"").nth(1)?.split('"').next()?.to_string()))).collect()
}
fn player_names(g: &Game) -> Vec<String> { g.things.values().filter(|t| t.info.flags & PLAYER != 0).map(|t| g.name(t.info.name)).collect() }
impl Ui {
    fn where_is(&mut self, g: &mut Game, name: &str, online: bool, seen: Option<String>, here: &[String]) -> String {
        if !online { return seen.map_or("offline".into(), |s| format!("offline, seen {s} ago")); }
        if here.iter().any(|n| n.eq_ignore_ascii_case(name)) { return "here".into(); }
        if !g.friends.prefs(name).locate { return "online".into(); }
        let assets = &self.assets;
        let rooms = self.friends.rooms.get_or_insert_with(|| room_names(&std::fs::read_to_string(format!("{assets}/rooms.json")).unwrap_or_default()));
        match g.friends.locations.get(&name.to_lowercase()) {
            Some(Some(rid)) => rooms.get(rid).map_or("online".into(), |r| r.clone()),
            Some(None) => "online, not sharing where".into(),
            None => "online".into(),
        }
    }
    fn friend_button(&mut self, fb: &mut Fb, b: [i32; 4], label: &str, hit: Btn, lit: bool) {
        Self::frame(fb, b, if lit { PICKED } else { SLOT }); self.hits.push((b, Hit::Friend(hit)));
        let t = gfx::fit(label, b[2] - 6);
        fb.text(b[0] + (b[2] - gfx::width(t)) / 2, b[1] + (b[3] - 8) / 2, t, TEXT);
    }
    pub(super) fn friends_tab(&mut self, fb: &mut Fb, g: &mut Game, b: [i32; 4]) {
        let [x, top, w, h] = b;
        let here = player_names(g);
        let found: Vec<String> = g.friends.found.clone().unwrap_or_default();
        let requests: Vec<(String, bool)> = g.friends.incoming.iter().map(|n| (n.clone(), true)).chain(g.friends.outgoing.iter().map(|n| (n.clone(), false))).take(4).collect();
        let shown = found.len().min(4) as i32;
        // from the bottom up: options, finding, requests; the friends get what is left
        let options = top + h - 76;
        let find = options - 56 - shown * 26;
        let asks = find - if requests.is_empty() { 0 } else { 22 + requests.len() as i32 * 26 };
        fb.title(x + 2, top + 6, "Friends", GOLD);
        let fit = ((asks - top - 56) / 24).max(1) as usize;
        let list: Vec<(String, bool, Option<String>)> = g.friends.list.iter().map(|f| (f.name.clone(), f.online, f.seen())).collect();
        if list.is_empty() { fb.text(x + 4, top + 30, if g.friends.ready { "No friends yet: find someone below." } else { "Asking the server for your friends..." }, DIM); }
        let picked = self.friends.picked.clone().filter(|p| list.iter().any(|f| f.0 == *p)).or_else(|| list.first().map(|f| f.0.clone()));
        self.scroll = self.scroll.min(list.len().saturating_sub(fit) as i32);
        for (i, (name, online, seen)) in list.iter().skip(self.scroll as usize).take(fit).enumerate() {
            let r = [x, top + 22 + i as i32 * 24, w, 22];
            Self::frame(fb, r, if picked.as_ref() == Some(name) { PICKED } else { SLOT }); self.hits.push((r, Hit::Friend(Btn::Pick(name.clone()))));
            let n = gfx::fit(name, 130);
            fb.text(r[0] + 7, r[1] + 7, n, if *online { ONLINE } else { DIM });
            let at = self.where_is(g, name, *online, seen.clone(), &here);
            fb.text(r[0] + 15 + gfx::width(n), r[1] + 7, gfx::fit(&at, w - 24 - gfx::width(n)), DIM);
        }
        if let Some(name) = picked {
            let p = g.friends.prefs(&name);
            let (y, bw) = (asks - 30, (w - 12) / 4);
            self.friend_button(fb, [x, y, bw, 24], "Locate", Btn::Locate(name.clone()), p.locate);
            self.friend_button(fb, [x + bw + 4, y, bw, 24], "Map marker", Btn::Marker(name.clone()), p.marker);
            let following = g.friends.following.as_ref().map_or(false, |f| f.eq_ignore_ascii_case(&name));
            self.friend_button(fb, [x + 2 * bw + 8, y, bw, 24], if following { "Unfollow" } else { "Follow" }, if following { Btn::Unfollow } else { Btn::Follow(name.clone()) }, following);
            self.friend_button(fb, [x + 3 * bw + 12, y, bw, 24], "Remove", Btn::Remove(name), false);
        }
        if !requests.is_empty() {
            fb.title(x + 2, asks + 6, "Requests", GOLD);
            for (i, (name, incoming)) in requests.into_iter().enumerate() {
                let y = asks + 22 + i as i32 * 26;
                let text = if incoming { format!("{name} asks you") } else { format!("You asked {name}") };
                fb.text(x + 4, y + 8, gfx::fit(&text, w - if incoming { 164 } else { 84 }), TEXT);
                if incoming {
                    self.friend_button(fb, [x + w - 156, y, 76, 24], "Accept", Btn::Accept(name.clone()), false);
                    self.friend_button(fb, [x + w - 76, y, 76, 24], "Decline", Btn::Decline(name), false);
                } else { self.friend_button(fb, [x + w - 76, y, 76, 24], "Cancel", Btn::Cancel(name), false); }
            }
        }
        fb.title(x + 2, find + 6, "Find players", GOLD);
        let f = [x, find + 22, w - 84, 26];
        Self::frame(fb, f, SLOT); self.hits.push((f, Hit::Friend(Btn::Field)));
        if self.friends.query.is_empty() && !self.friends.typing { fb.text(f[0] + 7, f[1] + 9, if self.friends.status.is_empty() { "A name" } else { &self.friends.status }, DIM); }
        else { let s = format!("{}{}", self.friends.query, if self.friends.typing { "_" } else { "" }); fb.text(f[0] + 7, f[1] + 9, gfx::tail(&s, f[2] - 14), TEXT); }
        self.friend_button(fb, [x + w - 80, find + 22, 80, 26], "Search", Btn::Search, false);
        for (i, name) in found.into_iter().take(4).enumerate() {
            let y = find + 52 + i as i32 * 26;
            fb.text(x + 4, y + 8, gfx::fit(&name, w - 90), TEXT);
            if g.friends.is(&name) { fb.text(x + w - 62, y + 8, "friend", DIM); }
            else if g.friends.outgoing.iter().any(|n| n.eq_ignore_ascii_case(&name)) { fb.text(x + w - 62, y + 8, "asked", DIM); }
            else { self.friend_button(fb, [x + w - 80, y, 80, 24], "Add", Btn::Add(name), false); }
        }
        fb.title(x + 2, options + 6, "Options", GOLD);
        let (flags, bars, bw) = (g.friends.flags, g.friends.bars(), (w - 4) / 2);
        use crate::friends::{HIDE_LOCATION, HIDE_SEARCH, REFUSE_FOLLOW};
        for (i, (label, hit, on)) in [("Share my location", Btn::Flag(HIDE_LOCATION), flags & HIDE_LOCATION == 0), ("Health bars over friends", Btn::Bars, bars),
            ("Show me in search", Btn::Flag(HIDE_SEARCH), flags & HIDE_SEARCH == 0), ("Refuse followers", Btn::Flag(REFUSE_FOLLOW), flags & REFUSE_FOLLOW != 0)].into_iter().enumerate() {
            self.friend_button(fb, [x + i as i32 % 2 * (bw + 4), options + 22 + i as i32 / 2 * 27, bw, 24], label, hit, on);
        }
    }
    pub(super) fn friend_click(&mut self, b: Btn, g: &mut Game) -> Result<(), String> {
        self.friends.typing = b == Btn::Field;
        let line = match b {
            Btn::Pick(n) => { self.friends.picked = Some(n); return Ok(()); }
            Btn::Locate(n) => { let mut p = g.friends.prefs(&n); p.locate = !p.locate; g.friends.set_prefs(&n, p); return Ok(()); }
            Btn::Marker(n) => { let mut p = g.friends.prefs(&n); p.marker = !p.marker; g.friends.set_prefs(&n, p); return Ok(()); }
            Btn::Bars => { g.friends.toggle_bars(); return Ok(()); }
            Btn::Field => return Ok(()),
            Btn::Open => { (self.open, self.tab, self.scroll) = (true, FRIENDS_TAB, 0); return Ok(()); }
            Btn::Search => return self.friend_search(g),
            Btn::Unfollow => return g.unfollow("you chose to"),
            Btn::Follow(n) => {
                if !player_names(g).iter().any(|p| p.eq_ignore_ascii_case(&n)) { g.say_line(format!("{n} isn't here: you can only start following someone in your room.")); return Ok(()); }
                if g.friends.followers.iter().any(|p| p.eq_ignore_ascii_case(&n)) { g.say_line(format!("{n} is following you: you can't follow them back.")); return Ok(()); }
                format!("friend follow {n}")
            }
            Btn::StopFollower(n) => format!("friend stopfollower {n}"),
            Btn::Remove(n) => format!("friend remove {n}"),
            Btn::Accept(n) => format!("friend accept {n}"),
            Btn::Decline(n) => format!("friend decline {n}"),
            Btn::Cancel(n) => format!("friend cancel {n}"),
            Btn::Add(n) => format!("friend request {n}"),
            Btn::Flag(bit) => { g.friends.flags ^= bit; format!("friend options {}", g.friends.flags) }
        };
        crate::friends::command(&mut g.conn, &line)
    }
    fn friend_search(&mut self, g: &mut Game) -> Result<(), String> {
        let q = self.friends.query.trim().to_string();
        if q.chars().count() < 2 { self.friends.query.clear(); self.friends.status = "Type at least two letters".into(); self.friends.typing = false; return Ok(()); }
        self.friends.status.clear(); g.friends.found = None;
        crate::friends::command(&mut g.conn, &format!("friend search {q}"))
    }
    pub(super) fn friend_typed(&mut self, c: char) {
        if self.friends.typing && !c.is_control() && c.is_ascii() && self.friends.query.len() < 30 { self.friends.query.push(c); }
    }
    /// true = the key was for the search field
    pub(super) fn friend_key(&mut self, k: K, g: &mut Game) -> Result<bool, String> {
        if !self.friends.typing { return Ok(false); }
        match k {
            K::Escape => self.friends.typing = false,
            K::Backspace => { self.friends.query.pop(); }
            K::Enter | K::KpEnter => { self.friend_search(g)?; self.friends.typing = false; }
            _ => {}
        }
        Ok(true)
    }
    /// our health to the friends in the room (the server sends them the true figure)
    pub(super) fn friend_tick(&mut self, g: &mut Game) -> Result<(), String> {
        if !self.open || self.tab != FRIENDS_TAB { self.friends.typing = false; }
        if g.friends.list.is_empty() { return Ok(()); }
        let Some((v, max)) = g.stats.get(&1).and_then(|l| l.iter().find_map(|s| match s.value { StatValue::Bar { value, current_max, .. } if s.num == 1 && current_max > 0 => Some((value, current_max)), _ => None })) else { return Ok(()) };
        let here = player_names(g).iter().filter(|n| g.friends.is(n)).count();
        if g.friends.health_due((v.max(0) * 100 / max).min(100) as u8, here) { crate::friends::command(&mut g.conn, "friend hp")?; }
        Ok(())
    }
    pub(super) fn friend_notices(&mut self, fb: &mut Fb, g: &Game, sw: i32) {
        let mut lines: Vec<(String, &str, Btn)> = g.friends.followers.iter().map(|n| (format!("{n} is following you"), "Stop them", Btn::StopFollower(n.clone()))).collect();
        if let Some(n) = &g.friends.following { lines.push((format!("Following {n}"), "Stop", Btn::Unfollow)); }
        lines.extend(g.friends.incoming.iter().map(|n| (format!("{n} wants to be your friend"), "Friends...", Btn::Open)));
        for (i, (text, label, hit)) in lines.into_iter().take(3).enumerate() {
            let w = gfx::width(&text) + 116; let b = [(sw - w) / 2, 96 + i as i32 * 32, w, 28];
            Self::frame(fb, b, PANEL); self.hits.push((b, Hit::Panel));
            fb.text(b[0] + 12, b[1] + 10, &text, ONLINE);
            self.friend_button(fb, [b[0] + w - 92, b[1] + 3, 88, 22], label, hit, false);
        }
    }
    /// on the full map: where the friends we locate are, when not in this room
    pub(super) fn friend_map_hints(&mut self, fb: &mut Fb, g: &mut Game) {
        let here = player_names(g);
        let online: Vec<String> = g.friends.list.iter().filter(|f| f.online).map(|f| f.name.clone()).collect();
        let mut y = fb.h as i32 / 2 - 40;
        for name in online {
            if !g.friends.prefs(&name).locate || !matches!(g.friends.locations.get(&name.to_lowercase()), Some(Some(_))) || here.iter().any(|n| n.eq_ignore_ascii_case(&name)) { continue; }
            let text = format!("{name}: {}", self.where_is(g, &name, true, None, &here));
            let w = gfx::width(&text) + 16; let x = fb.w as i32 - w - 34;
            fb.rect(x, y, w, 22, 0xc0100e0a); fb.text(x + 8, y + 7, &text, ONLINE);
            y += 26;
        }
    }
}
