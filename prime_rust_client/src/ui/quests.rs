// Quests (web client QuestsPanel.tsx, QuestDialog.tsx, QuestBox.tsx): the Quests tab of the character window, the window an NPC's quests open in (also a quest's
// details from the tab or the box), and the tracker box under the minimap. The box is dragged by its title (a double click puts it back) and sized by its bottom left corner.
use super::*;
use crate::quests as Q;
const GOLD: u32 = 0xffffd060; const READY: u32 = 0xff78f096; const BRONZE: u32 = 0xffd68a42;
/// as the server's reach and a little: past it, the NPC's window closes
const REACH: f64 = 5.0 * 1024.0;
#[derive(Clone, PartialEq)] pub(super) enum Btn { Pick(i64), Track(u32), Abandon(u32), Keep, Suggest, Open(u32), Row(u32), Accept(u32), HandIn(u32), View(u32), Back, Service, Close, BoxMove, BoxSize, BoxRow(u32), Body }
#[derive(Clone, Copy, PartialEq)] enum View { List, Quest(u32), After(u32, u32) }
struct Talk { npc: u32, offers: Vec<Q::Offered>, view: View, picked: u32, sent: Vec<u32>, from: (f64, f64), service: bool }
enum Win { Talk(Talk), Info(u32) }
#[derive(Clone, Copy)] enum Grab { Move(i32, i32), Size(i32, i32) }
#[derive(Default)] pub(super) struct Panel { picked: Option<i64>, confirm: Option<u32>, win: Option<Win>, scroll: i32,
    place: Option<Option<super::hud::Place>>, grab: Option<Grab>, title_click: Option<Instant> }
fn file() -> Option<std::path::PathBuf> { Some(std::env::current_exe().ok()?.parent()?.join("questbox.txt")) }
type Lines = Vec<(String, u32)>;
fn para(out: &mut Lines, text: &str, w: i32, color: u32) {
    if text.is_empty() { return; }
    if !out.is_empty() { out.push((String::new(), color)); }
    out.extend(gfx::wrap(text, w).into_iter().map(|l| (l, color)));
}
/// QuestDialog.tsx Objectives: the steps from `from`, with where each is done
fn objectives(out: &mut Lines, q: &Q::Quest, from: usize, at: Option<&Q::Active>, w: i32) {
    for (i, s) in q.steps.iter().enumerate().skip(from) {
        let n = i as u32 + 1;
        let (count, color) = match at { Some(a) if n < a.step => (s.count, DIM), Some(a) if n == a.step => (a.count, READY), _ => (0, TEXT) };
        let mut t = format!("- {}", s.line(count));
        let rooms = if s.rooms.is_empty() && s.spoken() { &s.turnin.rooms } else { &s.rooms };
        if !rooms.is_empty() { t += &format!(" ({})", rooms.iter().map(|r| r.1.as_str()).collect::<Vec<_>>().join(" or ")); }
        if !s.auto && !s.spoken() && s.turnin.name != q.giver.name { t += &format!(", then to {}", s.turnin.name); }
        let extra = s.rewards.line(); if !extra.is_empty() { t += &format!(" +{extra}"); }
        out.extend(gfx::wrap(&t, w).into_iter().map(|l| (l, color)));
    }
}
impl Ui {
    fn quest_button(&mut self, fb: &mut Fb, b: [i32; 4], label: &str, hit: Btn, lit: bool, on: bool) {
        Self::frame(fb, b, if lit { PICKED } else { SLOT }); if on { self.hits.push((b, Hit::Quest(hit))); }
        let t = gfx::fit(label, b[2] - 4);
        fb.text(b[0] + (b[2] - gfx::width(t)) / 2, b[1] + (b[3] - 8) / 2, t, if on || lit { TEXT } else { DIM });
    }
    pub(super) fn quests_tab(&mut self, fb: &mut Fb, g: &Game, b: [i32; 4]) {
        let [x, top, w, h] = b; let qs = &g.quests;
        fb.title(x + 2, top + 6, "Going", GOLD);
        let mut rows: Vec<(i64, String, u32)> = qs.active.iter().map(|a| (a.id as i64, qs.name(a.id), if qs.tracked(a.id) { GOLD } else { TEXT })).collect();
        rows.extend(qs.signets.iter().map(|s| (-(s.id as i64), Q::SIGNET_NAME.to_string(), BRONZE)));
        let picked = self.quest.picked.filter(|p| rows.iter().any(|r| r.0 == *p)).or_else(|| rows.first().map(|r| r.0));
        let mut y = top + 24;
        if rows.is_empty() { for l in gfx::wrap("None. Look for a gold \"!\" over people in town.", w - 8) { fb.text(x + 4, y + 4, &l, DIM); y += 15; } y += 10; }
        let fit = (h / 3 / 24).max(3) as usize;
        self.scroll = self.scroll.min(rows.len().saturating_sub(fit) as i32);
        for (id, name, color) in rows.iter().skip(self.scroll as usize).take(fit) {
            let r = [x, y, w, 22];
            Self::frame(fb, r, if picked == Some(*id) { PICKED } else { SLOT }); self.hits.push((r, Hit::Quest(Btn::Pick(*id))));
            fb.text(x + 7, y + 7, gfx::fit(name, w - 14), *color);
            y += 24;
        }
        let mut lines: Lines = vec![];
        let bottom = top + h - 30;
        if let Some(a) = picked.and_then(|p| qs.active.iter().find(|a| a.id as i64 == p)) {
            match qs.quest(a.id) {
                None => para(&mut lines, "This quest isn't in your game data.", w - 8, DIM),
                Some(q) => {
                    for (i, s) in q.steps.iter().enumerate().take(a.step as usize) {
                        let now = i as u32 + 1 == a.step;
                        let mut t = format!("- {}", s.line(if now { a.count } else { s.count }));
                        if now && !s.auto && s.counted(a.count) { t += &format!(" (return to {})", s.turnin.name); }
                        let rooms = if s.spoken() { &s.turnin.rooms } else { &s.rooms };
                        if now && !rooms.is_empty() { t += &format!(" ({})", rooms.iter().map(|r| r.1.as_str()).collect::<Vec<_>>().join(" or ")); }
                        lines.extend(gfx::wrap(&t, w - 8).into_iter().map(|l| (l, if now { TEXT } else { DIM })));
                    }
                    if let Some(t) = qs.time_left(a) { lines.push((format!("Time left: {t}"), GOLD)); }
                }
            }
            for (l, c) in lines.drain(..).take(7) { fb.text(x + 4, y + 6, &l, c); y += 15; }
            y += 12;
            let bw = (w - 8) / 3;
            if self.quest.confirm == Some(a.id) {
                fb.text(x + 4, y + 4, "Abandon it? You can take it on again from the start.", TEXT);
                self.quest_button(fb, [x, y + 22, bw, 24], "Yes, abandon", Btn::Abandon(a.id), false, true);
                self.quest_button(fb, [x + bw + 4, y + 22, bw, 24], "Keep it", Btn::Keep, false, true);
                y += 54;
            } else {
                let on = qs.tracked(a.id);
                self.quest_button(fb, [x, y, bw, 24], if on { "Tracked" } else { "Track" }, Btn::Track(a.id), on, true);
                self.quest_button(fb, [x + bw + 4, y, bw, 24], "Details...", Btn::Open(a.id), false, true);
                self.quest_button(fb, [x + 2 * bw + 8, y, bw, 24], "Abandon", Btn::Abandon(a.id), false, true);
                y += 32;
            }
        } else if let Some(s) = picked.and_then(|p| qs.signets.iter().find(|s| -(s.id as i64) == p)) {
            para(&mut lines, &s.objective(), w - 8, TEXT);
            para(&mut lines, "The ring bears their family crest. Give it to them for a reward.", w - 8, DIM);
            for (l, c) in lines.drain(..) { fb.text(x + 4, y + 6, &l, c); y += 15; }
            y += 12;
        }
        let suggest = crate::settings::on("questSuggestions");
        fb.title(x + 2, y + 8, if suggest { "Suggested for you" } else { "Done" }, GOLD);
        y += 30;
        let health = g.stats.get(&1).and_then(|l| l.iter().find_map(|s| match s.value { StatValue::Bar { current_max, .. } if s.num == 1 => Some(current_max.max(0) as u32), _ => None }));
        if suggest {
            let list = health.map_or(vec![], |hp| qs.suggested(hp));
            if list.is_empty() { fb.text(x + 4, y, "Nothing for your health just now.", DIM); }
            for q in list {
                if y + 32 > bottom { break; }
                fb.text(x + 4, y, gfx::fit(&q.name, w - 8), TEXT);
                let at = q.giver.rooms.first().map_or(String::new(), |r| format!(", {}", r.1));
                fb.text(x + 14, y + 15, gfx::fit(&format!("{}{at}; {}", q.giver.name, q.band()), w - 18), DIM);
                y += 34;
            }
        } else {
            let mut done: Vec<String> = qs.done.iter().map(|d| if d.1 > 1 { format!("{} x{}", qs.name(d.0), d.1) } else { qs.name(d.0) }).collect();
            done.sort();
            if done.is_empty() { fb.text(x + 4, y, "None yet.", DIM); }
            for t in done { if y + 15 > bottom { break; } fb.text(x + 4, y, gfx::fit(&t, w - 8), DIM); y += 15; }
        }
        self.quest_button(fb, [x, top + h - 26, 160, 24], if suggest { "Hide suggestions" } else { "Show suggestions" }, Btn::Suggest, suggest, true);
    }
    pub(super) fn quest_tick(&mut self, g: &mut Game) {
        if let Some((npc, offers)) = g.quests.offers.take() {
            let view = if offers.len() == 1 { View::Quest(offers[0].id) } else { View::List };
            self.quest.win = Some(Win::Talk(Talk { npc, picked: offers[0].id, offers, view, sent: vec![], from: (g.x, g.y), service: false }));
            (self.quest.scroll, g.examined) = (0, None);
        }
        if let Some(Win::Talk(t)) = &self.quest.win { if (g.x - t.from.0).hypot(g.y - t.from.1) > REACH || !g.things.contains_key(&t.npc) { self.quest.win = None; } }
    }
    /// a tailor or barber with quests: their own window waits behind the quests
    pub(super) fn quest_covers_service(&self, npc: u32) -> bool { matches!(&self.quest.win, Some(Win::Talk(t)) if t.npc == npc && !t.service) }
    pub(super) fn quest_window(&mut self, fb: &mut Fb, g: &Game, sw: i32, sh: i32) {
        let Some(win) = &self.quest.win else { return };
        let qs = &g.quests;
        let w = 460.min(sw - 20); let tw = w - 36;
        let mut lines: Lines = vec![]; let mut buttons: Vec<(String, Btn)> = vec![];
        let mut list: Vec<(u32, String, Option<(String, Btn, bool)>, bool)> = vec![];
        let title;
        let service = self.service.as_ref().map_or(false, |_| matches!(win, Win::Talk(t) if !t.service));
        match win {
            Win::Info(id) => {
                let (q, a) = (qs.quest(*id), qs.active(*id));
                title = q.map_or("Quest".to_string(), |q| q.name.clone());
                match q {
                    None => para(&mut lines, "This quest isn't in your game data.", tw, DIM),
                    Some(q) => {
                        let done = qs.done.iter().find(|d| d.0 == *id).filter(|_| a.is_none()).map_or(String::new(), |d| if d.1 > 1 { format!(", done {} times", d.1) } else { ", done".into() });
                        para(&mut lines, &format!("{}{}{done}", q.band(), if q.repeats { ", can be done again" } else { "" }), tw, DIM);
                        let at = q.giver.rooms.iter().map(|r| r.1.as_str()).collect::<Vec<_>>().join(" or ");
                        para(&mut lines, &format!("Given by {}{}{at}", q.giver.name, if at.is_empty() { "" } else { ", " }), tw, DIM);
                        para(&mut lines, &q.offer, tw, TEXT);
                        if let Some(s) = a.and_then(|a| q.steps.get((a.step as usize).wrapping_sub(1))) { para(&mut lines, &s.brief, tw, TEXT); }
                        para(&mut lines, if a.is_some() { "Progress" } else { "Objectives" }, tw, GOLD);
                        objectives(&mut lines, q, 0, a, tw);
                        if let Some(t) = a.and_then(|a| qs.time_left(a)) { para(&mut lines, &format!("Time left: {t}"), tw, GOLD); }
                        para(&mut lines, &format!("Reward: {}", q.reward()), tw, READY);
                    }
                }
                if a.is_some() {
                    buttons.push((if qs.tracked(*id) { "Tracked" } else { "Track" }.into(), Btn::Track(*id)));
                    buttons.push((if self.quest.confirm == Some(*id) { "Really abandon?" } else { "Abandon" }.into(), Btn::Abandon(*id)));
                }
                buttons.push(("Close".into(), Btn::Close));
            }
            Win::Talk(t) => {
                let npc = g.things.get(&t.npc).map_or("Quests".to_string(), |o| g.name(o.info.name));
                let back = t.offers.len() > 1;
                match t.view {
                    View::List => {
                        title = npc;
                        for o in &t.offers {
                            let sent = t.sent.contains(&o.id);
                            let step = qs.active(o.id).map(|a| a.step);
                            // what has changed since the list came: the server sends no new one
                            let (state, finished) = match o.state {
                                Q::OFFER if step.is_some() => (Q::PENDING, false),
                                Q::READY if sent && step.is_none() => (Q::PENDING, true),
                                Q::READY if sent && step.map_or(false, |s| s > o.step) => (Q::PENDING, false),
                                s => (s, false),
                            };
                            let name = match state {
                                _ if finished => format!("{} (done)", qs.name(o.id)),
                                Q::OFFER => format!("!  {}", qs.name(o.id)),
                                Q::SOON => format!("{} (requires {} health)", qs.name(o.id), qs.quest(o.id).map_or(0, |q| q.min)),
                                _ => format!("?  {}", qs.name(o.id)),
                            };
                            let act = match state {
                                Q::OFFER => Some(("Accept".to_string(), Btn::Accept(o.id), !sent)),
                                Q::READY => Some((if o.step as usize >= qs.quest(o.id).map_or(0, |q| q.steps.len()) { "Complete" } else { "Hand in" }.to_string(), Btn::HandIn(o.id), !sent)),
                                _ => None,
                            };
                            list.push((o.id, name, act, state == Q::PENDING || state == Q::SOON));
                        }
                        buttons.push(("Open".into(), Btn::View(t.picked)));
                    }
                    View::After(id, step) => {
                        let q = qs.quest(id);
                        title = qs.name(id);
                        if let Some(q) = q {
                            match q.steps.get(step as usize) {
                                None => { para(&mut lines, &q.complete, tw, TEXT); para(&mut lines, &format!("Reward: {}", q.reward()), tw, READY); }
                                Some(next) => {
                                    let said = [next.brief.as_str(), q.progress.as_str(), "There's more to do."].into_iter().find(|s| !s.is_empty()).unwrap();
                                    para(&mut lines, said, tw, TEXT); para(&mut lines, "Next", tw, GOLD); objectives(&mut lines, q, step as usize, None, tw);
                                }
                            }
                        }
                    }
                    View::Quest(id) => match qs.quest(id) {
                        None => { title = npc; para(&mut lines, "This quest isn't in your game data.", tw, DIM); }
                        Some(q) => {
                            title = q.name.clone();
                            let o = t.offers.iter().find(|o| o.id == id);
                            let a = qs.active(id);
                            let state = match o.map_or(Q::OFFER, |o| o.state) { Q::OFFER if a.is_some() => Q::PENDING, s => s };
                            let step = a.map(|a| a.step).or(o.map(|o| o.step)).unwrap_or(1);
                            let last = step as usize >= q.steps.len();
                            let limit = if q.limit_minutes > 0 { format!(", {} to do it", Q::clock(q.limit_minutes as u64 * 60)) } else { String::new() };
                            para(&mut lines, &format!("{}{limit}{}", q.band(), if q.repeats { ", can be done again" } else { "" }), tw, DIM);
                            let brief = q.steps.get((step as usize).wrapping_sub(1)).map_or("", |s| s.brief.as_str());
                            let story = match state {
                                Q::OFFER | Q::SOON => q.offer.as_str(),
                                Q::READY => if last { "Is it done?" } else { "You're back." },
                                _ => [q.progress.as_str(), brief, "Come back when it's done."].into_iter().find(|s| !s.is_empty()).unwrap(),
                            };
                            para(&mut lines, story, tw, TEXT);
                            if state == Q::SOON { para(&mut lines, &format!("Come back when you have {} health.", q.min), tw, DIM); }
                            let fresh = state == Q::OFFER || state == Q::SOON;
                            para(&mut lines, if fresh { "Objectives" } else { "Progress" }, tw, GOLD);
                            objectives(&mut lines, q, 0, a, tw);
                            if fresh || (state == Q::READY && last) { para(&mut lines, &format!("Reward: {}", q.reward()), tw, READY); }
                            if state == Q::OFFER { buttons.push(("Accept".into(), Btn::Accept(id))); }
                            if state == Q::READY { buttons.push((if last { "Complete" } else { "Hand in" }.into(), Btn::HandIn(id))); }
                        }
                    },
                }
                if back && matches!(t.view, View::Quest(_)) { buttons.push(("Back".into(), Btn::Back)); }
                if service { buttons.push(("Their work".into(), Btn::Service)); }
                let close = match t.view { View::After(..) => "OK", View::Quest(id) if t.offers.iter().any(|o| o.id == id && o.state == Q::OFFER) && qs.active(id).is_none() => "Decline", _ => "Close" };
                buttons.push((close.into(), Btn::Close));
            }
        }
        let room = sh - 120;
        let body = if list.is_empty() { (lines.len() as i32 * 15 + 12).min(room) } else { (list.len() as i32 * 32 + 8).min(room) };
        let h = body + 84; let b = [(sw - w) / 2, (sh - h) / 2, w, h];
        Self::frame(fb, b, PANEL); self.hits.push((b, Hit::Quest(Btn::Body)));
        fb.title(b[0] + (w - gfx::title_width(gfx::fit_title(&title, w - 24))) / 2, b[1] + 12, gfx::fit_title(&title, w - 24), GOLD);
        let picked = match &self.quest.win { Some(Win::Talk(t)) => t.picked, _ => 0 };
        if list.is_empty() {
            let fit = (body - 12) / 15;
            self.quest.scroll = self.quest.scroll.min((lines.len() as i32 - fit).max(0));
            for (i, (l, c)) in lines.iter().skip(self.quest.scroll as usize).take(fit as usize).enumerate() { fb.text(b[0] + 18, b[1] + 40 + i as i32 * 15, l, *c); }
            if lines.len() as i32 > fit { fb.text(b[0] + w - 16, b[1] + 36 + body - 12, "v", DIM); }
        } else {
            let fit = ((body - 8) / 32) as usize;
            self.quest.scroll = self.quest.scroll.min(list.len().saturating_sub(fit) as i32);
            for (i, (id, name, act, later)) in list.into_iter().skip(self.quest.scroll as usize).take(fit).enumerate() {
                let r = [b[0] + 12, b[1] + 38 + i as i32 * 32, w - 24, 29];
                Self::frame(fb, r, if id == picked { PICKED } else { SLOT }); self.hits.push((r, Hit::Quest(Btn::Row(id))));
                fb.text(r[0] + 10, r[1] + 11, gfx::fit(&name, r[2] - if act.is_some() { 116 } else { 20 }), if later { DIM } else { TEXT });
                if let Some((label, hit, on)) = act { self.quest_button(fb, [r[0] + r[2] - 98, r[1] + 3, 94, 23], &label, hit, false, on); }
            }
        }
        let n = buttons.len() as i32; let bw = ((w - 24 - (n - 1) * 8) / n).min(130);
        let mut x = b[0] + (w - n * bw - (n - 1) * 8) / 2;
        for (label, hit) in buttons { self.quest_button(fb, [x, b[1] + h - 38, bw, 26], &label, hit, false, true); x += bw + 8; }
    }
    /// QuestBox.tsx: the quests going, the tracked ones first, each with what to do now
    pub(super) fn quest_box(&mut self, fb: &mut Fb, g: &Game, sw: i32, sh: i32) {
        let qs = &g.quests;
        if qs.active.is_empty() && qs.signets.is_empty() { return; }
        let place = *self.quest.place.get_or_insert_with(|| file().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| super::hud::place_of(&t.split_whitespace().filter_map(|n| n.parse().ok()).collect::<Vec<i32>>())));
        let [x, y, w, tall] = place.map_or([sw - 260, 232, 250, 0], |p| p.on(sw, sh));
        let w = w.clamp(160, sw.max(160)); let (x, y) = (x.clamp(80 - w, sw - 80), y.clamp(0, sh - 30));
        let mut rows: Vec<(Option<u32>, Lines)> = vec![];
        for tracked in [true, false] {
            for a in qs.active.iter().filter(|a| qs.tracked(a.id) == tracked) {
                let name = match qs.time_left(a) { Some(t) => format!("{}  {t}", qs.name(a.id)), None => qs.name(a.id) };
                let mut l: Lines = gfx::wrap(&name, w - 16).into_iter().map(|s| (s, if tracked { GOLD } else { TEXT })).collect();
                if let Some(s) = qs.quest(a.id).and_then(|q| q.steps.get((a.step as usize).wrapping_sub(1))) {
                    let ready = !s.auto && s.counted(a.count);
                    let t = if ready { format!("Return to {}", s.turnin.name) } else { s.line(a.count) };
                    l.extend(gfx::wrap(&t, w - 24).into_iter().map(|s| (format!("  {s}"), if ready { READY } else { DIM })));
                }
                rows.push((Some(a.id), l));
            }
        }
        for s in &qs.signets {
            let mut l: Lines = vec![(Q::SIGNET_NAME.to_string(), BRONZE)];
            l.extend(gfx::wrap(&s.objective(), w - 24).into_iter().map(|s| (format!("  {s}"), DIM)));
            rows.push((None, l));
        }
        let wanted = 24 + rows.iter().map(|r| r.1.len() as i32 * 15 + 5).sum::<i32>() + 4;
        let h = if tall > 0 { tall.max(60) } else { wanted }.min(sh - y - 10);
        let b = [x, y, w, h];
        let (px, py) = self.hud.pointer();
        let hover = self.quest.grab.is_some() || (x..x + w).contains(&px) && (y..y + h).contains(&py);
        fb.rect(x, y, w, h, if hover { 0xc0100e0a } else { 0x70100e0a });
        if hover { for r in [[x, y, w, 1], [x, y + h - 1, w, 1], [x, y, 1, h], [x + w - 1, y, 1, h], [x, y + 20, w, 1]] { fb.rect(r[0], r[1], r[2], r[3], gfx::edge()); } }
        fb.text(x + 8, y + 6, "Quests", GOLD);
        self.hits.push((b, Hit::Panel)); self.hits.push(([x, y, w, 20], Hit::Quest(Btn::BoxMove)));
        let mut ry = y + 26;
        for (id, lines) in rows {
            let top = ry - 2;
            for (l, c) in lines { if ry + 12 > y + h { break; } fb.text(x + 8, ry, &l, c); ry += 15; }
            if let Some(id) = id { if ry > top + 2 { self.hits.push(([x, top, w, ry - top], Hit::Quest(Btn::BoxRow(id)))); } }
            ry += 5;
        }
        if hover {
            for i in 0..3 { for j in 0..=i { fb.rect(x + 3 + j * 4, y + h - 13 + i * 4, 2, 2, GOLD); } }
            self.hits.push(([x, y + h - 16, 16, 16], Hit::Quest(Btn::BoxSize)));
        }
    }
    pub(super) fn quest_moved(&mut self, x: f32, y: f32) {
        let (x, y) = (x as i32, y as i32);
        let (Some(grab), Some(Some(b))) = (self.quest.grab, self.quest.place.as_mut()) else { return };
        let b = &mut b.b;
        match grab {
            Grab::Move(dx, dy) => (b[0], b[1]) = (x - dx, y - dy),
            Grab::Size(right, dy) => { let w = (right - x).max(160); (b[0], b[2], b[3]) = (right - w, w, (y + dy - b[1]).max(60)); }
        }
    }
    /// true = the box was being moved or sized
    pub(super) fn quest_release(&mut self) -> bool {
        if self.quest.grab.take().is_none() { return false; }
        if let (Some(f), Some(Some(b))) = (file(), self.quest.place) { if let Err(e) = std::fs::write(&f, b.text()) { eprintln!("{}: {e}", f.display()); } }
        true
    }
    pub(super) fn quest_click(&mut self, b: Btn, x: f32, y: f32, double: bool, g: &mut Game) -> Result<(), String> {
        let confirm = self.quest.confirm.take();
        let line = match b {
            Btn::Body => { self.quest.confirm = confirm; return Ok(()); }
            Btn::Keep => return Ok(()),
            Btn::Pick(id) => { self.quest.picked = Some(id); if double && id > 0 { self.quest_info(id as u32); } return Ok(()); }
            Btn::Open(id) => { self.quest_info(id); return Ok(()); }
            Btn::BoxRow(id) => { if double { self.quest_info(id); } return Ok(()); }
            Btn::Track(id) => { let on = !g.quests.tracked(id); g.quests.set_tracked(id, on); return Ok(()); }
            Btn::Suggest => { let on = !crate::settings::on("questSuggestions"); crate::settings::get().set("questSuggestions", on as i32); crate::settings::save(); return Ok(()); }
            Btn::Abandon(id) => {
                if confirm != Some(id) { self.quest.confirm = Some(id); return Ok(()); }
                if matches!(self.quest.win, Some(Win::Info(i)) if i == id) { self.quest.win = None; }
                format!("quest abandon {id}")
            }
            Btn::Close => { self.quest.win = None; return Ok(()); }
            Btn::BoxMove | Btn::BoxSize => {
                let size = b == Btn::BoxSize;
                let now = Instant::now();
                if !size && self.quest.title_click.replace(now).map_or(false, |t| now - t < Duration::from_millis(400)) {
                    (self.quest.place, self.quest.title_click) = (Some(None), None);
                    if let Some(f) = file() { let _ = std::fs::remove_file(f); }
                    return Ok(());
                }
                let Some((r, _)) = self.hits.iter().find(|h| h.1 == Hit::Quest(Btn::BoxMove)).cloned() else { return Ok(()) };
                let h = self.quest.place.flatten().map_or(0, |p| p.b[3]);
                let h = if size && h == 0 { y as i32 - r[1] + 4 } else { h };
                let (x, y) = (x as i32, y as i32);
                self.quest.place = Some(Some(super::hud::Place { b: [r[0], r[1], r[2], h], screen: self.hud.screen() }));
                self.quest.grab = Some(if size { Grab::Size(r[0] + r[2], r[1] + h - y) } else { Grab::Move(x - r[0], y - r[1]) });
                return Ok(());
            }
            other => {
                let Some(Win::Talk(t)) = self.quest.win.as_mut() else { return Ok(()) };
                match other {
                    Btn::Row(id) => { t.picked = id; if double { (t.view, self.quest.scroll) = (View::Quest(id), 0); } return Ok(()); }
                    Btn::View(id) => { (t.view, self.quest.scroll) = (View::Quest(id), 0); return Ok(()); }
                    Btn::Back => { (t.view, self.quest.scroll) = (View::List, 0); return Ok(()); }
                    Btn::Service => { t.service = true; self.quest.win = None; return Ok(()); }
                    Btn::Accept(id) => { if t.view == View::List { t.sent.push(id); } else { self.quest.win = None; } format!("quest accept {id}") }
                    Btn::HandIn(id) => {
                        if t.view == View::List { t.sent.push(id); } else {
                            let step = g.quests.active(id).map(|a| a.step).or(t.offers.iter().find(|o| o.id == id).map(|o| o.step)).unwrap_or(1);
                            (t.view, self.quest.scroll) = (View::After(id, step), 0);
                        }
                        format!("quest turnin {id}")
                    }
                    _ => return Ok(()),
                }
            }
        };
        crate::friends::command(&mut g.conn, &line)
    }
    fn quest_info(&mut self, id: u32) { (self.quest.win, self.quest.scroll) = (Some(Win::Info(id)), 0); }
    pub(super) fn quest_wheel(&mut self, y: f32) -> bool {
        if self.quest.win.is_none() { return false; }
        self.quest.scroll = (self.quest.scroll - y.signum() as i32).max(0); true
    }
    /// true = the key was for the quest window
    pub(super) fn quest_key(&mut self, k: K) -> bool {
        if self.quest.win.is_none() || k != K::Escape { return false; }
        self.quest.win = None; true
    }
}
