// Chat groups (web client commands.ts groups, OptionsDialogs.tsx GroupsDialog; groups.c): named lists of players to tell something at once, kept in settings.txt.
// The window is the Groups tab of Configuration.
use super::*;
use super::options::{Btn as O, Field};
use crate::settings::{self, Settings};
use std::collections::BTreeMap;
const GOLD: u32 = 0xffffd060;
type Groups = BTreeMap<String, Vec<String>>;
/// groups.h MAX_NUMGROUPS, MAX_GROUPSIZE, MAX_GROUPNAME
const MAX_GROUPS: usize = 30; const MAX_SIZE: usize = 100; const MAX_NAME: usize = 10;
#[derive(Default)] pub(super) struct State { picked: String, pub new: String, pub name: String, pub message: String, status: String, scroll: [usize; 3] }

/// mermain.c GetPlayerName, repeatedly: each name quoted or one word, separated by spaces or commas
fn names(text: &str) -> Vec<String> {
    let (mut out, mut cur, mut quoted) = (vec![], String::new(), false);
    for c in text.chars() {
        if c == '"' || !quoted && (c == ',' || c.is_whitespace()) {
            if !cur.is_empty() { out.push(std::mem::take(&mut cur)); }
            if c == '"' { quoted = !quoted; }
        } else { cur.push(c); }
    }
    if !cur.is_empty() { out.push(cur); }
    out
}
fn same(a: &str, b: &str) -> bool { a.to_lowercase() == b.to_lowercase() }
/// groups.c FindGroupByName: a whole group name, or the only one starting with `name`
fn find(groups: &Groups, name: &str) -> Result<Option<String>, &'static str> {
    if let Some(g) = groups.keys().find(|g| same(g, name)) { return Ok(Some(g.clone())); }
    let n = name.to_lowercase();
    let hits: Vec<_> = groups.keys().filter(|g| g.to_lowercase().starts_with(&n)).collect();
    match hits.as_slice() { [] => Ok(None), [g] => Ok(Some((*g).clone())), _ => Err("That group name is ambiguous.") }
}
fn ids(members: &[String], players: &[(u32, String)]) -> Vec<u32> { members.iter().filter_map(|m| players.iter().find(|p| same(&p.1, m)).map(|p| p.0)).collect() }
/// command.c CommandTell: a player by their whole name, a group by its whole name, a player by the start of theirs, a group by the start of its
pub(super) fn resolve_tell(args: &str, players: &[(u32, String)], groups: &Groups) -> Result<Option<(Vec<u32>, String)>, &'static str> {
    let args = args.trim();
    let (name, rest) = if let Some(q) = args.strip_prefix('"') {
        q.split_once('"').unwrap_or((q, ""))
    } else {
        // the longest logged-on name the line starts with (names can have spaces)
        let whole = players.iter().filter(|p| args.get(..p.1.len()).map_or(false, |s| s.eq_ignore_ascii_case(&p.1)) && args[p.1.len()..].chars().next().map_or(true, char::is_whitespace)).map(|p| p.1.len()).max();
        args.split_at(whole.unwrap_or_else(|| args.find(char::is_whitespace).unwrap_or(args.len())))
    };
    let text = rest.trim();
    if name.is_empty() || text.is_empty() { return Ok(None); }
    let to_group = |g: &str| { let to = ids(&groups[g], players); if to.is_empty() { Err("No one from that group is currently logged in.") } else { Ok(Some((to, text.to_string()))) } };
    if let Some(p) = players.iter().find(|p| same(&p.1, name)) { return Ok(Some((vec![p.0], text.into()))); }
    if let Some(g) = groups.keys().find(|g| same(g, name)) { return to_group(g); }
    let n = name.to_lowercase();
    let hits: Vec<_> = players.iter().filter(|p| p.1.to_lowercase().starts_with(&n)).collect();
    if let [p] = hits.as_slice() { return Ok(Some((vec![p.0], text.into()))); }
    match find(groups, name)? { Some(g) => to_group(&g), None => Err(if hits.len() > 1 { "That name is ambiguous." } else { "No one with that name is logged on." }) }
}
fn create(s: &mut Settings, name: &str) -> Result<String, &'static str> {
    if s.groups.len() >= MAX_GROUPS { return Err("You can't make more groups; delete some first."); }
    if s.groups.keys().any(|g| same(g, name)) { return Err("There is already a group with that name."); }
    let name: String = name.chars().take(MAX_NAME).collect();
    s.groups.insert(name.clone(), vec![]); Ok(name)
}
fn add(members: &mut Vec<String>, new: &[String]) -> usize {
    let before = members.len();
    for n in new { if members.len() < MAX_SIZE && !members.iter().any(|m| same(m, n)) { members.push(n.clone()); } }
    members.len() - before
}
/// command.c CommandGroupNew, CommandGroupAdd, CommandGroupDelete: what to tell the player
pub(super) fn command(word: &str, args: &str, players: &[(u32, String)]) -> Vec<String> {
    let mut s = settings::get();
    let all = names(args);
    let Some((name, rest)) = all.split_first() else {
        return if s.groups.is_empty() { vec!["You have no groups defined.".into()] } else { vec!["You have these groups defined:".into(), s.groups.keys().cloned().collect::<Vec<_>>().join(", ")] };
    };
    if word == "newgroup" { return vec![create(&mut s, name).map_or_else(String::from, |_| "Group created.".into())]; }
    let g = match find(&s.groups, name) { Ok(Some(g)) => g, Ok(None) => return vec!["There is no group matching that name.".into()], Err(e) => return vec![e.into()] };
    match (word, rest.is_empty()) {
        ("addgroup", true) => vec![format!("Members of the {g} group (* = logged on):"), s.groups[&g].iter().map(|m| if players.iter().any(|p| same(&p.1, m)) { format!("{m}*") } else { m.clone() }).collect::<Vec<_>>().join(", ")],
        ("addgroup", false) => { let m = s.groups.get_mut(&g).unwrap(); let n = add(m, rest); vec![if n == 0 && m.len() >= MAX_SIZE { format!("The {g} group is full.") } else { format!("Added {n} names to group.") }] }
        (_, true) => { s.groups.remove(&g); vec!["Group deleted.".into()] }
        (_, false) => { let m = s.groups.get_mut(&g).unwrap(); let before = m.len(); m.retain(|x| !rest.iter().any(|r| same(r, x))); vec![format!("Removed {} names from group.", before - m.len())] }
    }
}
#[derive(Clone, PartialEq)] pub(super) enum Act { Pick(String), Delete(String), Create, Remove(String), Add(String), Send }
impl State {
    pub(super) fn click(&mut self, a: Act, g: &mut Game) -> Result<(), String> {
        let mut s = settings::get();
        match a {
            Act::Pick(n) => { (self.picked, self.scroll[1], self.status) = (n, 0, String::new()); }
            Act::Delete(n) => { s.groups.remove(&n); }
            Act::Create => if !self.new.trim().is_empty() {
                match create(&mut s, self.new.trim()) { Ok(n) => { (self.picked, self.status) = (n, String::new()); self.new.clear(); } Err(e) => self.status = e.into() }
            },
            Act::Remove(n) => if let Some(m) = s.groups.get_mut(&self.picked) { m.retain(|x| *x != n); },
            Act::Add(n) => match s.groups.get_mut(&self.picked) {
                Some(m) if !n.trim().is_empty() => { add(m, &[n.trim().to_string()]); self.status.clear(); }
                Some(_) => {}
                None => self.status = "Make or pick a group first.".into(),
            },
            Act::Send => if !self.message.trim().is_empty() {
                let to = s.groups.get(&self.picked).map_or(vec![], |m| ids(m, &g.players));
                if to.is_empty() { self.status = "Nobody in that group is logged on.".into(); return Ok(()); }
                g.tell(&to, self.message.trim())?;
                self.status = format!("Told {}.", to.len()); self.message.clear();
            },
        }
        Ok(())
    }
    /// Enter in one of the tab's fields
    pub(super) fn enter(&mut self, f: Field, g: &mut Game) -> Result<(), String> {
        match f {
            Field::NewGroup => self.click(Act::Create, g),
            Field::Member => { let n = std::mem::take(&mut self.name); self.click(Act::Add(n), g) }
            _ => self.click(Act::Send, g),
        }
    }
    /// which of the three lists is under the pointer scrolls
    pub(super) fn wheel(&mut self, y: f32, col: usize) { self.scroll[col] = if y > 0.0 { self.scroll[col].saturating_sub(1) } else { self.scroll[col] + 1 }; }
}
impl Ui {
    pub(super) fn groups_draw(&mut self, fb: &mut Fb, g: &Game, b: [i32; 4], field: Option<Field>) {
        let [x, y, w, h] = b;
        let (px, py, cw) = (x + 30, y + 78, (w - 60 - 2 * 16) / 3);
        let all = settings::get().groups.clone();
        let Some(st) = self.options.as_mut().map(|o| &mut o.groups) else { return };
        if !all.contains_key(&st.picked) { st.picked = all.keys().next().cloned().unwrap_or_default(); }
        let members = all.get(&st.picked).cloned().unwrap_or_default();
        let mut online: Vec<String> = g.players.iter().map(|p| p.1.clone()).collect();
        online.sort_by_key(|n| n.to_lowercase());
        let fit = ((h - 78 - 58 - 118) / 25).max(1) as usize;
        for (i, len) in [all.len(), members.len(), online.len()].into_iter().enumerate() { st.scroll[i] = st.scroll[i].min(len.saturating_sub(fit)); }
        let (picked, new, name, message, status, scroll) = (st.picked.clone(), st.new.clone(), st.name.clone(), st.message.clone(), st.status.clone(), st.scroll);
        let cols = [px, px + cw + 16, px + 2 * (cw + 16)];
        for (i, t) in ["Groups", "Members (* = logged on)", "Logged on (click to add)"].into_iter().enumerate() { fb.text(cols[i], py, gfx::fit(t, cw), DIM); }
        let top = py + 18;
        let row = |i: usize| top + i as i32 * 25;
        for (i, n) in all.keys().skip(scroll[0]).take(fit).enumerate() {
            self.opt_button(fb, [cols[0], row(i), cw - 26, 22], gfx::fit(n, cw - 40), if *n == picked { PICKED } else { SLOT }, O::Group(Act::Pick(n.clone())));
            self.opt_button(fb, [cols[0] + cw - 22, row(i), 22, 22], "x", SLOT, O::Group(Act::Delete(n.clone())));
        }
        for (i, n) in members.iter().skip(scroll[1]).take(fit).enumerate() {
            let label = if online.iter().any(|o| same(o, n)) { format!("{n}*") } else { n.clone() };
            fb.text(cols[1] + 6, row(i) + 7, gfx::fit(&label, cw - 36), TEXT);
            self.opt_button(fb, [cols[1] + cw - 22, row(i), 22, 22], "x", SLOT, O::Group(Act::Remove(n.clone())));
        }
        for (i, n) in online.iter().skip(scroll[2]).take(fit).enumerate() {
            self.opt_button(fb, [cols[2], row(i), cw, 22], gfx::fit(n, cw - 14), SLOT, O::Group(Act::Add(n.clone())));
        }
        let fy = row(fit) + 6;
        self.field(fb, [cols[0], fy, cw - 62, 23], if new.is_empty() && field != Some(Field::NewGroup) { "New group" } else { &new }, Field::NewGroup, field == Some(Field::NewGroup));
        self.opt_button(fb, [cols[0] + cw - 58, fy, 58, 23], "Add", SLOT, O::Group(Act::Create));
        self.field(fb, [cols[1], fy, cw, 23], if name.is_empty() && field != Some(Field::Member) { "Add a name" } else { &name }, Field::Member, field == Some(Field::Member));
        let my = fy + 33;
        self.field(fb, [px, my, w - 60 - 98, 23], if message.is_empty() && field != Some(Field::Message) { "Message to this group" } else { &message }, Field::Message, field == Some(Field::Message));
        self.opt_button(fb, [x + w - 30 - 90, my, 90, 23], "Send", SLOT, O::Group(Act::Send));
        fb.text(x + 342, y + h - 32, gfx::fit(&status, w - 580), GOLD);
    }
}
