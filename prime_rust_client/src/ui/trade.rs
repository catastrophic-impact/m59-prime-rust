// Shops, the bank vault, depositing and the offer exchange: a port of the web client's Dialogs.tsx (TradeDialog, GiveDialog, OfferDialog) and what opens them in GameView.tsx.
use super::{Ui, CLOSE, CONTAINER, EDGE, PANEL, PICKED, SLOT, TEXT, DIM};
use crate::{game::Game, gfx::Fb, wire::Object};
use miniquad::KeyCode as K;
use std::{collections::HashMap, time::{Duration, Instant}};

const PLAYER: u32 = 0x4; const ATTACKABLE: u32 = 0x8; const OFFERABLE: u32 = 0x200; const BUYABLE: u32 = 0x400;
const MM_BUYS: u32 = 0x0100_0000; const NPC: u32 = 0x2000;
#[derive(Clone, Copy, PartialEq)] pub(super) enum Act { Buy, Sell, Deposit, Use, Quests, Inside, Chess }
/// someone we deal with through the description window (a lever or a chest is not)
pub(super) fn is_npc(o: &Object) -> bool { o.flags & (NPC | BUYABLE | OFFERABLE) != 0 || o.minimap & (super::service::MM_SERVICE | crate::quests::NPC_BITS) != 0 }
const W: i32 = 380; const ROW: i32 = 34;

#[derive(Clone, PartialEq)] enum Kind { Buy(u32), Withdraw(u32), Offer(u32), Deposit(u32), Counter, Get, Take, Put, PutWhere(Vec<(u32, Option<u32>)>) }
#[derive(Clone, PartialEq)] pub(super) enum Btn { Row(u32), Amount(u32), Ok, Sell(u32), Cancel, Accept, SetItems, Nothing }
struct Pick { kind: Kind, title: String, wares: Vec<(Object, u32)>, chosen: Vec<(Object, u32)>, editing: Option<(u32, String)>,
    /// for a buyer: until then we wait for its list of what it takes
    asking: Option<Instant> }
#[derive(Default)] pub(super) struct Trade {
    pick: Option<Pick>, scroll: i32, answered: bool,
    /// a trader asked for our vault; if no list comes back by then, ask what they sell
    asked: Option<(u32, Instant)>,
    /// an offer went out; if nobody took it by then, say so
    offered: Option<(String, Instant)>,
}

impl Ui {
    fn nearest(g: &Game, flag: u32) -> Option<u32> {
        let d = |t: &crate::game::Thing| (t.x - g.x).hypot(t.y - g.y);
        g.things.values().filter(|t| t.info.flags & flag != 0 && t.info.flags & PLAYER == 0).min_by(|a, b| d(a).total_cmp(&d(b))).map(|t| t.info.id)
    }
    fn thing_name(g: &Game, id: u32) -> String { g.things.get(&id).map_or(String::new(), |t| g.name(t.info.name)) }
    fn open_pick(&mut self, kind: Kind, title: String, wares: Vec<(Object, u32)>, asking: Option<Instant>) {
        self.trade.pick = Some(Pick { kind, title, wares, chosen: vec![], editing: None, asking }); self.trade.scroll = 0;
    }
    fn open_offer(&mut self, g: &mut Game, id: u32) -> Result<(), String> {
        g.sellable = None;
        let buyer = g.things.get(&id).map_or(false, |t| t.info.minimap & MM_BUYS != 0 && t.info.flags & PLAYER == 0);
        if buyer { g.shards_object(id, "sell list")?; }
        self.open_pick(Kind::Offer(id), format!("Offer to {}", Self::thing_name(g, id)), vec![], buyer.then(|| Instant::now() + Duration::from_millis(1500)));
        Ok(())
    }
    pub(super) fn open_get(&mut self, items: Vec<Object>) { self.open_pick(Kind::Get, "Get".into(), items.into_iter().map(|o| (o, 0)).collect(), None); }
    /// gameuser.c UserPut: with a chest or bag close by, choose what goes in (then which one, if there are several)
    pub(super) fn open_put(&mut self, g: &mut Game) {
        if Self::boxes(g).is_empty() { g.say_line("There's nothing here to put things in.".into()); } else { self.open_pick(Kind::Put, "Put".into(), vec![], None); }
    }
    fn boxes(g: &Game) -> Vec<Object> { g.things.values().filter(|t| t.info.flags & CONTAINER != 0 && (t.x - g.x).hypot(t.y - g.y) <= CLOSE).map(|t| t.info.clone()).collect() }
    pub(super) fn open_deposit(&mut self, g: &Game, id: u32) { self.open_pick(Kind::Deposit(id), format!("Deposit with {}", Self::thing_name(g, id)), vec![], None); }
    /// the buttons under an examined NPC, as in the original's description window: what they do for us
    pub(super) fn npc_acts(g: &Game, id: u32) -> Vec<(&'static str, Act)> {
        // a bag we carry, or a chest within reach
        let holds = |o: &Object| o.flags & CONTAINER != 0 && o.flags & PLAYER == 0;
        if g.inventory.iter().any(|o| o.id == id && holds(o)) || g.things.get(&id).map_or(false, |t| holds(&t.info) && (t.x - g.x).hypot(t.y - g.y) <= CLOSE) { return vec![("Inside", Act::Inside)]; }
        let Some(t) = g.things.get(&id).filter(|t| t.info.flags & PLAYER == 0 && is_npc(&t.info)) else { return vec![] };
        let (f, m) = (t.info.flags, t.info.minimap);
        let service = m & super::service::MM_SERVICE != 0;
        let mut v = vec![];
        if f & BUYABLE != 0 { v.push(("Buy", Act::Buy)); if m & MM_BUYS != 0 { v.push(("Sell", Act::Sell)); } }
        else if f & (OFFERABLE | ATTACKABLE) == OFFERABLE && !service { v.push(("Deposit", Act::Deposit)); }
        // talking to someone with a quest marker is activating them
        let quests = m & crate::quests::NPC_BITS != 0 && !service;
        if (service || quests || f & super::ACTIVATABLE != 0) && (t.x - g.x).hypot(t.y - g.y) <= CLOSE { v.push(if quests { ("Quests", Act::Quests) } else { ("Use", Act::Use) }); }
        if crate::chess::ai::innkeeper(&g.name(t.info.name)).is_some() { v.push(("Play chess", Act::Chess)); }
        v
    }
    pub(super) fn npc_act(&mut self, g: &mut Game, id: u32, a: Act) -> Result<(), String> {
        match a {
            // vault keepers and shopkeepers look the same: ask to withdraw first, to buy if no list comes
            Act::Buy => { g.trade = None; g.withdrawal(id)?; self.trade.asked = Some((id, Instant::now() + Duration::from_millis(600))); }
            Act::Sell => self.open_offer(g, id)?,
            Act::Deposit => self.open_deposit(g, id),
            Act::Use | Act::Quests => g.activate(id)?,
            Act::Inside => g.look_inside(id)?,
            Act::Chess => {
                let Some(them) = g.things.get(&id).map(|t| g.name(t.info.name)) else { return Ok(()) };
                let Some(level) = crate::chess::ai::innkeeper(&them) else { return Ok(()) };
                let me = g.me_info.as_ref().map(|o| g.name(o.name)).unwrap_or_default();
                g.examined = None; g.chess.against(id, level, &me, &them);
            }
        }
        Ok(())
    }
    /// a chat line that is a trading command; true = it was one, do not say it
    pub fn command(&mut self, line: &str, g: &mut Game) -> Result<bool, String> {
        let mut words = line.split_whitespace();
        let (Some(word), arg, None) = (words.next(), words.next(), words.next()) else { return Ok(false) };
        let amount = arg.and_then(|a| a.parse::<i32>().ok()).filter(|n| *n > 0);
        match (word.to_lowercase().as_str(), arg.is_some(), amount) {
            ("buy", false, _) => match Self::nearest(g, BUYABLE) { Some(id) => g.buy_list(id)?, None => g.say_line("There's nobody here to buy from.".into()) },
            ("offer", false, _) => {
                let t = self.target.filter(|t| g.things.get(t).map_or(false, |t| t.info.flags & (OFFERABLE | PLAYER) != 0));
                match t.or_else(|| Self::nearest(g, OFFERABLE)) { Some(id) => self.open_offer(g, id)?, None => g.say_line("There's nobody here to offer things to.".into()) }
            }
            ("put", false, _) => self.open_put(g),
            ("balance", false, _) => g.bank(37, None)?,
            ("deposit", true, Some(n)) => g.bank(35, Some(n))?,
            ("withdraw", true, Some(n)) => g.bank(36, Some(n))?,
            ("deposit", false, _) => match Self::nearest(g, OFFERABLE) { Some(id) => self.open_deposit(g, id), None => g.say_line("There's no banker here.".into()) },
            ("withdraw", false, _) => match Self::nearest(g, BUYABLE) { Some(id) => g.withdrawal(id)?, None => g.say_line("There's no banker here.".into()) },
            _ => return Ok(false),
        }
        Ok(true)
    }
    /// once a frame: windows the server opened, and the two waits
    pub fn tick(&mut self, g: &mut Game) -> Result<(), String> {
        let idle = crate::settings::num("logoutMinutes") as u64 * 60;
        if crate::settings::on("logoutTimer") && idle > 0 && self.active.elapsed().as_secs() >= idle { self.log_off = true; }
        self.quest_tick(g);
        self.service_tick(g)?;
        self.hotbar_tick(g)?; if !self.open || self.tab != super::PETS_TAB { self.pets.typing = false; }
        self.friend_tick(g)?;
        if let Some((id, items)) = g.contents.take() {
            if items.is_empty() { let name = Self::thing_name(g, id); g.say_line(format!("The {name} is empty.")); } else { self.open_pick(Kind::Take, "Get".into(), items.into_iter().map(|o| (o, 0)).collect(), None); }
        }
        if let Some(l) = g.trade.take() {
            self.trade.asked = None;
            let name = g.name(l.seller.name);
            if l.buying { self.open_pick(Kind::Buy(l.seller.id), format!("Buy from {name}"), l.items, None); } else { self.open_pick(Kind::Withdraw(l.seller.id), format!("Withdraw from {name}"), l.items, None); }
        }
        if let Some((id, t)) = self.trade.asked { if Instant::now() >= t { self.trade.asked = None; g.buy_list(id)?; } }
        if g.offer.is_some() { self.trade.offered = None; } else { self.trade.answered = false; }
        if let Some((name, t)) = &self.trade.offered { if Instant::now() >= *t { g.say_line(format!("{name} didn't take that.")); self.trade.offered = None; } }
        if let Some(p) = self.trade.pick.as_mut() {
            if p.asking.map_or(false, |t| Instant::now() >= t || matches!(&g.sellable, Some((npc, _)) if p.kind == Kind::Offer(*npc))) { p.asking = None; }
        }
        Ok(())
    }
    pub(super) fn trade_wants_keys(&self) -> bool { self.trade.pick.as_ref().map_or(false, |p| p.editing.is_some()) }
    pub(super) fn trade_typed(&mut self, c: char) {
        if let Some((_, s)) = self.trade.pick.as_mut().and_then(|p| p.editing.as_mut()) { if c.is_ascii_digit() && s.len() < 9 { s.push(c); } }
    }
    pub(super) fn trade_wheel(&mut self, y: f32, g: &Game) -> bool {
        if self.trade.pick.is_none() && g.offer.is_none() { return false; }
        self.trade.scroll = (self.trade.scroll - y.signum() as i32).max(0); true
    }
    fn finish_edit(p: &mut Pick) {
        let Some((id, s)) = p.editing.take() else { return };
        if let (Some(c), Ok(n)) = (p.chosen.iter_mut().find(|c| c.0.id == id), s.parse::<u32>()) { c.1 = n.max(1); }
    }
    pub(super) fn trade_key(&mut self, k: K, g: &mut Game) -> Result<bool, String> {
        if let Some(p) = self.trade.pick.as_mut() {
            if p.editing.is_some() {
                match k {
                    K::Escape => p.editing = None,
                    K::Backspace => { p.editing.as_mut().unwrap().1.pop(); }
                    K::Enter | K::KpEnter => Self::finish_edit(p),
                    _ => {}
                }
                return Ok(true);
            }
            if k == K::Escape { self.trade.pick = None; return Ok(true); }
        } else if g.offer.is_some() && k == K::Escape { g.cancel_offer()?; return Ok(true); }
        Ok(false)
    }
    fn items(&self, g: &Game, p: &Pick) -> Vec<(Object, Option<u32>)> {
        match p.kind {
            Kind::Buy(_) => p.wares.iter().map(|(o, c)| (o.clone(), Some(*c))).collect(),
            Kind::Withdraw(_) | Kind::Get | Kind::Take | Kind::PutWhere(_) => p.wares.iter().map(|(o, _)| (o.clone(), None)).collect(),
            _ => {
                let prices: Option<&HashMap<u32, u32>> = match (&p.kind, &g.sellable) { (Kind::Offer(id), Some((npc, m))) if id == npc => Some(m), _ => None };
                if p.asking.is_some() { return vec![]; }
                g.inventory.iter().filter(|o| !g.in_use.contains(&o.id) && prices.map_or(true, |m| m.contains_key(&o.id)))
                    .map(|o| (o.clone(), prices.and_then(|m| m.get(&o.id).copied()).filter(|c| *c > 0))).collect()
            }
        }
    }
    pub(super) fn trade_click(&mut self, b: Btn, g: &mut Game) -> Result<(), String> {
        if let Some(p) = self.trade.pick.as_mut() { Self::finish_edit(p); }
        match b {
            Btn::Row(id) => {
                let Some(p) = self.trade.pick.as_ref() else { return Ok(()) };
                let Some((o, _)) = self.items(g, p).into_iter().find(|(o, _)| o.id == id) else { return Ok(()) };
                if matches!(self.trade.pick.as_ref().unwrap().kind, Kind::PutWhere(_)) { self.trade.pick.as_mut().unwrap().chosen.clear(); }
                let c = &mut self.trade.pick.as_mut().unwrap().chosen;
                match c.iter().position(|x| x.0.id == id) { Some(i) => { c.remove(i); } None => { let n = o.amount.map_or(1, |n| n.max(1)); c.push((o, n)); } }
            }
            Btn::Amount(id) => if let Some(p) = self.trade.pick.as_mut() { p.editing = Some((id, String::new())); },
            Btn::Ok => {
                if self.trade.pick.as_ref().map_or(true, |p| p.chosen.is_empty()) { return Ok(()); }
                let p = self.trade.pick.take().unwrap();
                let list: Vec<(u32, Option<u32>)> = p.chosen.iter().map(|(o, n)| (o.id, o.amount.map(|_| *n))).collect();
                match p.kind {
                    Kind::Buy(id) => g.buy_items(id, &list)?,
                    Kind::Withdraw(id) => g.withdraw_items(id, &list)?,
                    Kind::Deposit(id) => g.deposit_items(id, &list)?,
                    Kind::Offer(id) => { g.offer_items(id, &list)?; self.trade.offered = Some((Self::thing_name(g, id), Instant::now() + Duration::from_millis(1200))); }
                    Kind::Get => for (id, _) in &list { g.pick_up(*id)?; },
                    Kind::Take => for &(id, n) in &list { g.take_out(id, n)?; },
                    Kind::Put => match Self::boxes(g).as_slice() {
                        [] => g.say_line("There's nothing here to put things in.".into()),
                        [b] => for &(id, n) in &list { g.put(id, n, b.id)?; },
                        many => self.open_pick(Kind::PutWhere(list), "Put into".into(), many.iter().map(|o| (o.clone(), 0)).collect(), None),
                    },
                    Kind::PutWhere(items) => for &(id, n) in &items { g.put(id, n, list[0].0)?; },
                    Kind::Counter => { g.counteroffer(&list)?; self.trade.answered = true; }
                }
            }
            Btn::Sell(id) => self.open_offer(g, id)?,
            Btn::Cancel => if self.trade.pick.take().is_none() { g.cancel_offer()?; },
            Btn::Accept => g.accept_offer()?,
            Btn::SetItems => self.open_pick(Kind::Counter, "Offer items".into(), vec![], None),
            Btn::Nothing => { g.counteroffer(&[])?; self.trade.answered = true; }
        }
        Ok(())
    }
    fn button(&mut self, fb: &mut Fb, x: i32, y: i32, label: &str, b: Btn, on: bool) -> i32 {
        let r = [x, y, crate::gfx::width(label) + 24, 26];
        Self::frame(fb, r, if on { EDGE } else { SLOT }); fb.text(x + 12, y + 9, label, if on { TEXT } else { DIM });
        if on { self.hits.push((r, super::Hit::Trade(b))); }
        x + r[2] + 8
    }
    fn label(g: &Game, o: &Object) -> String { match o.amount { Some(n) if n > 0 => format!("{n} {}", g.name(o.name)), _ => g.name(o.name) } }
    pub(super) fn trade_draw(&mut self, fb: &mut Fb, g: &Game, sw: i32, sh: i32) {
        if self.trade.pick.is_some() { self.draw_pick(fb, g, sw, sh); } else if g.offer.is_some() { self.draw_offer(fb, g, sw, sh); }
    }
    fn draw_pick(&mut self, fb: &mut Fb, g: &Game, sw: i32, sh: i32) {
        let p = self.trade.pick.as_ref().unwrap();
        let items = self.items(g, p);
        let (kind, title, chosen, asking) = (p.kind.clone(), p.title.clone(), p.chosen.clone(), p.asking.is_some());
        let editing = p.editing.clone();
        let fit = ((sh - 200) / ROW).clamp(1, 10); let rows = (items.len() as i32).clamp(1, fit);
        let b = [(sw - W) / 2, (sh - rows * ROW - 110) / 2, W, rows * ROW + 110];
        Self::frame(fb, b, PANEL); self.hits.push((b, super::Hit::Panel));
        fb.title(b[0] + 12, b[1] + 12, crate::gfx::fit_title(&title, W - 24), 0xffffd060);
        self.trade.scroll = self.trade.scroll.min((items.len() as i32 - fit).max(0));
        if items.is_empty() { fb.text(b[0] + 14, b[1] + 46, if asking { "Asking what they buy..." } else { "Nothing." }, DIM); }
        for (i, (o, cost)) in items.iter().skip(self.trade.scroll as usize).take(fit as usize).enumerate() {
            let r = [b[0] + 10, b[1] + 34 + i as i32 * ROW, W - 20, ROW - 2];
            let sel = chosen.iter().find(|c| c.0.id == o.id);
            Self::frame(fb, r, if sel.is_some() { PICKED } else { SLOT }); self.hits.push((r, super::Hit::Trade(Btn::Row(o.id))));
            self.picture(fb, g, o.icon, Some(o), [r[0] + 3, r[1] + 2, 28, 28]);
            let right = if o.amount.is_some() && sel.is_some() && kind != Kind::Get { 96 } else { 6 } + if cost.is_some() { 56 } else { 0 };
            fb.text(r[0] + 38, r[1] + 12, crate::gfx::fit(&Self::label(g, o), r[2] - 38 - right), TEXT);
            let mut x = r[0] + r[2] - 6;
            if let Some(c) = cost { let s = c.to_string(); x -= crate::gfx::width(&s); fb.text(x, r[1] + 12, &s, 0xffffd060); x = r[0] + r[2] - 62; }
            if let (Some(_), Some((_, n)), false) = (o.amount, sel, kind == Kind::Get) {
                let f = [x - 88, r[1] + 5, 84, 22];
                let text = match &editing { Some((id, s)) if *id == o.id => format!("{s}_"), _ => n.to_string() };
                Self::frame(fb, f, SLOT); fb.text(f[0] + 6, f[1] + 7, &text, TEXT); self.hits.push((f, super::Hit::Trade(Btn::Amount(o.id))));
            }
        }
        let y = b[1] + b[3] - 66;
        if let Kind::Buy(_) = kind {
            let total: u64 = chosen.iter().map(|(o, n)| p_cost(&items, o.id) * if o.amount.is_some() { *n as u64 } else { 1 }).sum();
            fb.text(b[0] + 14, y + 8, &format!("Total cost: {total} shillings"), TEXT);
        }
        let ok = match kind { Kind::Buy(_) => "Buy", Kind::Withdraw(_) => "Withdraw", Kind::Offer(_) => "Offer", Kind::Deposit(_) => "Deposit", Kind::Counter => "OK", Kind::Get | Kind::Take => "Get", Kind::Put | Kind::PutWhere(_) => "Put" };
        let mut x = self.button(fb, b[0] + 12, y + 28, ok, Btn::Ok, !chosen.is_empty());
        if let Kind::Buy(id) = kind { if g.things.get(&id).map_or(false, |t| t.info.minimap & MM_BUYS != 0) { x = self.button(fb, x, y + 28, "Sell", Btn::Sell(id), true); } }
        self.button(fb, x, y + 28, "Cancel", Btn::Cancel, true);
    }
    fn draw_offer(&mut self, fb: &mut Fb, g: &Game, sw: i32, sh: i32) {
        let Some(of) = &g.offer else { return };
        let (mine, theirs, from) = (of.mine.clone(), of.theirs.clone(), of.from.clone());
        let fit = ((sh - 260) / (2 * ROW)).clamp(1, 6);
        let b = [(sw - W) / 2, (sh - 2 * fit * ROW - 160) / 2, W, 2 * fit * ROW + 160];
        Self::frame(fb, b, PANEL); self.hits.push((b, super::Hit::Panel));
        let title = from.as_ref().map_or("Your offer".to_string(), |o| format!("Offer from {}", g.name(o.name)));
        fb.title(b[0] + 12, b[1] + 12, &title, 0xffffd060);
        let parts = if from.is_some() { [("Receive", theirs.clone()), ("Send", Some(mine))] } else { [("You give", Some(mine)), ("In return", theirs.clone())] };
        let mut y = b[1] + 34;
        for (head, list) in parts {
            fb.text(b[0] + 12, y + 4, head, DIM); y += 18;
            match list {
                None => fb.text(b[0] + 20, y + 10, "Waiting for an answer...", DIM),
                Some(l) if l.is_empty() => fb.text(b[0] + 20, y + 10, "Nothing.", DIM),
                Some(l) => {
                    let skip = (self.trade.scroll as usize).min(l.len().saturating_sub(fit as usize));
                    for (i, o) in l.iter().skip(skip).take(fit as usize).enumerate() {
                        let r = [b[0] + 10, y + i as i32 * ROW, W - 20, ROW - 2];
                        Self::frame(fb, r, SLOT);
                        self.picture(fb, g, o.icon, Some(o), [r[0] + 3, r[1] + 2, 28, 28]);
                        fb.text(r[0] + 38, r[1] + 12, crate::gfx::fit(&Self::label(g, o), W - 64), TEXT);
                    }
                }
            }
            y += fit * ROW + 8;
        }
        let y = b[1] + b[3] - 38;
        let x = if from.is_some() {
            if self.trade.answered { fb.text(b[0] + 12, y - 16, "Waiting for response...", DIM); }
            let x = self.button(fb, b[0] + 12, y, "Set items...", Btn::SetItems, !self.trade.answered);
            self.button(fb, x, y, "Offer nothing", Btn::Nothing, !self.trade.answered)
        } else { self.button(fb, b[0] + 12, y, "Accept", Btn::Accept, theirs.is_some()) };
        self.button(fb, x, y, "Cancel", Btn::Cancel, true);
    }
}
fn p_cost(items: &[(Object, Option<u32>)], id: u32) -> u64 { items.iter().find(|i| i.0.id == id).and_then(|i| i.1).unwrap_or(0) as u64 }
