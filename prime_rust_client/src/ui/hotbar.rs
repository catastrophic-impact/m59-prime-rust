// Quick slots (web client: quickSlots.ts, cooldowns.ts, ui/QuickSlots.tsx, GameView.tsx activateSlot): ten spells, items or skills along the bottom, keys 1-9 and 0, and with Second Hotbar on ten more above them on the numpad.
// A click or the key uses a slot; an empty slot or a right click opens the picker; drop a spell, skill or bag item on a slot to fill it, another slot to swap.
// A slot remembers a name, not an object id. Kept per server and character in quickslots.txt next to the binary.
use super::*;
const N: usize = 20; const ROW: usize = 10; const SIZE: i32 = 44; const GAP: i32 = 4;
const APPLYABLE: u32 = 0x1000;
/// how long a cast has to show it went ahead (our mana dropping) before its cooldown is taken back
const CONFIRM: Duration = Duration::from_secs(2);
const COMMAND: &str = "Companions attack";
/// activeSkills.ts: the skills the player uses, with the server's number
const ACTIVE_SKILLS: &[(&str, u32)] = &[("shield slam", 407)];

#[derive(Clone, Copy, PartialEq)] pub(super) enum Kind { Spell, Item, Skill, Command, Attack }
const KINDS: [(Kind, &str); 5] = [(Kind::Attack, "attack"), (Kind::Spell, "spell"), (Kind::Item, "item"), (Kind::Skill, "skill"), (Kind::Command, "command")];
#[derive(Clone)] pub(super) struct Slot { kind: Kind, res: u32, icon: u32, name: String }
struct Cooldown { start: Instant, length: Duration, unconfirmed: Option<(i32, Instant)> }
struct Slots([Option<Slot>; N]);
impl Default for Slots { fn default() -> Slots { Slots(std::array::from_fn(|_| None)) } }
impl std::ops::Deref for Slots { type Target = [Option<Slot>; N]; fn deref(&self) -> &Self::Target { &self.0 } }
impl std::ops::DerefMut for Slots { fn deref_mut(&mut self) -> &mut Self::Target { &mut self.0 } }
#[derive(Default)] pub(super) struct Hotbar {
    owner: String, slots: Slots, pub(super) picker: Option<usize>, scroll: i32, choices: Vec<Option<Slot>>,
    times: Option<HashMap<String, (f64, i32)>>, cooldown: Option<Cooldown>,
}
fn file() -> Option<std::path::PathBuf> { Some(std::env::current_exe().ok()?.parent()?.join("quickslots.txt")) }
fn mana(g: &Game) -> Option<i32> {
    g.stats.get(&1)?.iter().find(|s| s.num == 2).and_then(|s| match s.value { StatValue::Bar { value, .. } => Some(value), _ => None })
}
/// spelltimes.json: {"spell name": {"postCast": seconds, "mana": n, ...}}
fn spell_times(json: &str) -> HashMap<String, (f64, i32)> {
    let number = |s: &str, key: &str| s.split_once(key).and_then(|(_, t)| t.split(|c: char| c == ',' || c == '}').next()?.trim().parse::<f64>().ok());
    let parts: Vec<&str> = json.split("\":{\"postCast\"").collect();
    parts.windows(2).filter_map(|w| Some((w[0].rsplit('"').next()?.to_string(), (number(w[1], ":")?, number(w[1], "\"mana\":")? as i32)))).collect()
}
impl Ui {
    /// loads the character's slots once we know who we are, and lets the cooldown run out
    pub(super) fn hotbar_tick(&mut self, g: &mut Game) -> Result<(), String> {
        let name = g.me_info.as_ref().map_or(String::new(), |o| g.name(o.name));
        if !name.is_empty() {
            let owner = format!("{}\t{}", g.conn.s.peer_addr().map_or(String::new(), |a| a.to_string()), name.to_lowercase());
            if owner != self.bar.owner {
                self.bar.slots = Default::default();
                let text = file().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
                for l in text.lines().filter_map(|l| l.strip_prefix(owner.as_str())?.strip_prefix('\t')) {
                    let f: Vec<&str> = l.splitn(5, '\t').collect();
                    let [i, kind, res, icon, name] = f[..] else { continue };
                    let (Ok(i), Some(k), Ok(res), Ok(icon)) = (i.parse::<usize>(), KINDS.iter().find(|k| k.1 == kind), res.parse(), icon.parse()) else { continue };
                    if i < N { self.bar.slots[i] = Some(Slot { kind: k.0, res, icon, name: name.into() }); }
                }
                self.bar.owner = owner;
                g.request_stats(4)?;
            }
        }
        if let Some(c) = self.bar.cooldown.as_mut() {
            if let (Some((was, _)), Some(now)) = (c.unconfirmed, mana(g)) { if now < was { c.unconfirmed = None; } }
            let over = match c.unconfirmed { Some((_, deadline)) => Instant::now() >= deadline, None => c.start.elapsed() >= c.length };
            if over { self.bar.cooldown = None; }
        }
        Ok(())
    }
    fn hotbar_save(&self, g: &mut Game) {
        let Some(f) = file().filter(|_| !self.bar.owner.is_empty()) else { return };
        let owner = &self.bar.owner;
        let mut text: String = std::fs::read_to_string(&f).unwrap_or_default().lines().filter(|l| !l.strip_prefix(owner.as_str()).map_or(false, |r| r.starts_with('\t'))).map(|l| format!("{l}\n")).collect();
        for (i, s) in self.bar.slots.iter().enumerate() {
            let Some(s) = s else { continue };
            text += &format!("{owner}\t{i}\t{}\t{}\t{}\t{}\n", KINDS.iter().find(|k| k.0 == s.kind).unwrap().1, s.res, s.icon, s.name);
        }
        if let Err(e) = std::fs::write(&f, text) { g.say_line(format!("Your quick slots could not be saved: {e}")); }
    }
    /// a cast we are sending: starts the cooldown unless one is running
    pub(super) fn cast_sent(&mut self, g: &Game, spell: u32) {
        if self.bar.cooldown.is_some() { return; }
        let assets = &self.assets;
        let times = self.bar.times.get_or_insert_with(|| spell_times(&std::fs::read_to_string(format!("{assets}/spelltimes.json")).unwrap_or_default()));
        let Some(&(secs, cost)) = g.spells.iter().find(|s| s.object.id == spell).and_then(|s| times.get(&g.name(s.object.name).to_lowercase())) else { return };
        if secs <= 0.0 { return; }
        let now = Instant::now();
        self.bar.cooldown = Some(Cooldown { start: now, length: Duration::from_secs_f64(secs), unconfirmed: mana(g).filter(|_| cost > 0).map(|m| (m, now + CONFIRM)) });
    }
    fn slot_for(g: &Game, kind: Kind, id: u32) -> Option<Slot> {
        let object = |o: &Object| Slot { kind, res: o.name, icon: o.icon, name: g.name(o.name) };
        match kind {
            Kind::Spell => g.spells.iter().find(|s| s.object.id == id).map(|s| object(&s.object)),
            Kind::Item => g.inventory.iter().find(|o| o.id == id).map(object),
            Kind::Skill => g.stats.get(&4)?.iter().find_map(|s| match s.value { StatValue::List { id: i, icon, .. } if i == id => Some(Slot { kind, res: s.name, icon, name: g.name(s.name) }), _ => None }),
            Kind::Command | Kind::Attack => None,
        }
    }
    /// something let go over slot `i`
    pub(super) fn hotbar_drop(&mut self, g: &mut Game, i: usize, from: drag::From) {
        match from {
            drag::From::Slot(a) => self.bar.slots.swap(a, i),
            drag::From::View(_) => return,
            drag::From::Bag(id) | drag::From::Spell(id) | drag::From::Skill(id) => {
                let kind = match from { drag::From::Spell(_) => Kind::Spell, drag::From::Skill(_) => Kind::Skill, _ => Kind::Item };
                let Some(s) = Self::slot_for(g, kind, id) else { return };
                self.bar.slots[i] = Some(s);
            }
        }
        self.hotbar_save(g);
    }
    /// what is being dragged, to draw under the pointer
    pub(super) fn drag_icon(&self, g: &Game, from: drag::From) -> Option<u32> {
        match from {
            drag::From::Slot(i) => self.bar.slots[i].as_ref().map(|s| s.icon),
            drag::From::Spell(id) => Self::slot_for(g, Kind::Spell, id).map(|s| s.icon),
            drag::From::Skill(id) => Self::slot_for(g, Kind::Skill, id).map(|s| s.icon),
            _ => None,
        }
    }
    fn same(g: &Game, s: &Slot, res: u32) -> bool { s.res == res || g.name(res).eq_ignore_ascii_case(&s.name) }
    /// the carried item a slot names: one in use first, so the slot puts a wielded weapon away again
    fn slot_item<'a>(g: &'a Game, s: &Slot) -> Option<&'a Object> {
        let mut m = g.inventory.iter().filter(|o| Self::same(g, s, o.name));
        let first = m.next()?;
        Some(std::iter::once(first).chain(m).find(|o| g.in_use.contains(&o.id)).unwrap_or(first))
    }
    pub(super) fn verb(&mut self, g: &mut Game, line: String) -> Result<(), String> {
        match self.target { Some(t) => g.shards_object(t, &line), None => { self.select = Some(Select::Verb(line)); Ok(()) } }
    }
    pub(super) fn hotbar_use(&mut self, g: &mut Game, i: usize) -> Result<(), String> {
        let Some(s) = self.bar.slots[i].clone() else { self.open_picker(i); return Ok(()) };
        match s.kind {
            Kind::Spell => match g.spells.iter().find(|x| Self::same(g, &s, x.object.name)).map(|x| x.object.id) {
                Some(id) => return self.cast(g, id),
                None => g.say_line(format!("You don't know the spell {}.", s.name)),
            },
            Kind::Command => return self.verb(g, "attack".into()),
            Kind::Attack => match self.target.filter(|t| *t != g.me) {
                Some(t) => return g.attack(t),
                None => g.say_line("Select a target first: click an enemy, or press ] for the nearest.".into()),
            },
            Kind::Skill => {
                let known = g.stats.get(&4).map_or(true, |l| l.iter().any(|x| Self::same(g, &s, x.name)));
                match ACTIVE_SKILLS.iter().find(|a| a.0.eq_ignore_ascii_case(&s.name)) {
                    _ if !known => g.say_line(format!("You don't know the skill {}.", s.name)),
                    Some(a) => return self.verb(g, format!("skill {}", a.1)),
                    None => g.say_line(format!("{} works by itself: there is nothing to use.", s.name)),
                }
            }
            Kind::Item => match Self::slot_item(g, &s).map(|o| (o.id, o.flags)) {
                Some((id, f)) if f & APPLYABLE != 0 => self.select = Some(Select::Apply(id)),
                Some((id, _)) => return g.use_item(id),
                None => g.say_line(format!("You aren't carrying {}.", s.name)),
            },
        }
        Ok(())
    }
    pub(super) fn open_picker(&mut self, i: usize) { (self.bar.picker, self.bar.scroll) = (Some(i), 0); }
    pub(super) fn picked(&mut self, g: &mut Game, choice: Option<usize>) {
        let Some(i) = self.bar.picker.take() else { return };
        // the last choice is "Clear slot"; None is Cancel
        if let Some(s) = choice.and_then(|c| self.bar.choices.get(c).cloned()) { self.bar.slots[i] = s; self.hotbar_save(g); }
    }
    pub(super) fn picker_wheel(&mut self, y: f32) -> bool {
        if self.bar.picker.is_none() { return false; }
        self.bar.scroll = (self.bar.scroll - y.signum() as i32).max(0); true
    }
    /// darkens a box; with `done` (0..1) only what a clock hand from the top has not swept yet
    fn shade(fb: &mut Fb, b: [i32; 4], done: f32) {
        for y in b[1].max(0)..(b[1] + b[3]).min(fb.h as i32) { for x in b[0].max(0)..(b[0] + b[2]).min(fb.w as i32) {
            let a = ((x - b[0] - b[2] / 2) as f32).atan2((b[1] + b[3] / 2 - y) as f32).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
            if a >= done { let p = &mut fb.px[y as usize * fb.w + x as usize]; *p = 0xff00_0000 | (*p >> 2 & 0x3f3f3f); }
        } }
    }
    pub(super) fn hotbar_draw(&mut self, fb: &mut Fb, g: &Game, sw: i32, sh: i32) {
        let x0 = (sw - (ROW as i32 * (SIZE + GAP) - GAP)) / 2;
        for i in 0..if crate::settings::on("secondHotbar") { N } else { ROW } {
            let b = [x0 + (i % ROW) as i32 * (SIZE + GAP), sh - SIZE - 4 - (i / ROW) as i32 * (SIZE + GAP), SIZE, SIZE];
            let key = format!("{}{}", if i < ROW { "" } else { "N" }, (i + 1) % 10);
            self.hits.push((b, Hit::Slot(i)));
            let inner = [b[0] + 4, b[1] + 4, SIZE - 8, SIZE - 8];
            let Some(s) = self.bar.slots[i].clone() else { Self::frame(fb, b, SLOT); fb.text(b[0] + 3, b[1] + 3, &key, DIM); continue };
            let (object, available, count, worn) = match s.kind {
                Kind::Item => match Self::slot_item(g, &s) {
                    Some(o) => (Some(o.clone()), true, g.inventory.iter().filter(|x| x.name == o.name).count(), g.in_use.contains(&o.id)),
                    None => (None, false, 0, false),
                },
                Kind::Spell => { let o = g.spells.iter().find(|x| Self::same(g, &s, x.object.name)).map(|x| x.object.clone()); let known = o.is_some(); (o, known, 0, false) }
                Kind::Skill => (None, g.stats.get(&4).map_or(true, |l| l.iter().any(|x| Self::same(g, &s, x.name))), 0, false),
                Kind::Command | Kind::Attack => (None, true, 0, false),
            };
            Self::frame(fb, b, if worn { WORN } else { SLOT });
            if s.kind == Kind::Attack { fb.text(b[0] + 10, b[1] + 18, "Atk", 0xffff6050); }
            else if s.kind == Kind::Command { fb.text(b[0] + 10, b[1] + 18, "Pet", 0xffff6050); }
            else { self.picture(fb, g, object.as_ref().map_or(s.icon, |o| o.icon), object.as_ref(), inner); }
            if !available { Self::shade(fb, inner, 0.0); }
            if let (Kind::Spell, true, Some(c)) = (s.kind, available, &self.bar.cooldown) {
                let (gone, all) = (c.start.elapsed().as_secs_f32(), c.length.as_secs_f32());
                if gone < all {
                    Self::shade(fb, inner, gone / all);
                    let t = ((all - gone).ceil() as i32).to_string();
                    fb.text(b[0] + (SIZE - crate::gfx::width(&t)) / 2, b[1] + 18, &t, TEXT);
                }
            }
            fb.text(b[0] + 3, b[1] + 3, &key, TEXT);
            if count > 1 { let t = count.to_string(); fb.text(b[0] + SIZE - crate::gfx::width(&t) - 2, b[1] + SIZE - 10, &t, TEXT); }
        }
    }
    pub(super) fn picker_draw(&mut self, fb: &mut Fb, g: &Game, sw: i32, sh: i32) {
        let Some(slot) = self.bar.picker else { return };
        let mut choices = vec![Slot { kind: Kind::Attack, res: 0, icon: 0, name: "Attack".into() }, Slot { kind: Kind::Command, res: 0, icon: 0, name: COMMAND.into() }];
        // the skills the player uses (the others work by themselves)
        for s in g.stats.get(&4).into_iter().flatten() {
            if let StatValue::List { icon, .. } = s.value { let name = g.name(s.name); if ACTIVE_SKILLS.iter().any(|a| a.0.eq_ignore_ascii_case(&name)) { choices.push(Slot { kind: Kind::Skill, res: s.name, icon, name }); } }
        }
        let mut spells: Vec<Slot> = g.spells.iter().filter_map(|s| Self::slot_for(g, Kind::Spell, s.object.id)).collect();
        spells.sort_by_key(|s| s.name.to_lowercase());
        choices.append(&mut spells);
        let fit = ((sh - 190) / 30).clamp(1, 12); let shown = (choices.len() as i32).min(fit);
        self.bar.scroll = self.bar.scroll.min(choices.len() as i32 - shown);
        let (w, h) = (330, shown * 30 + 84); let b = [(sw - w) / 2, (sh - h) / 2 - 20, w, h];
        Self::frame(fb, b, PANEL); self.hits.push((b, Hit::Panel));
        fb.title(b[0] + 12, b[1] + 14, &format!("Quick Slot {}", slot + 1), 0xffffd060);
        for (row, (n, c)) in choices.iter().enumerate().skip(self.bar.scroll as usize).take(shown as usize).enumerate() {
            let r = [b[0] + 10, b[1] + 38 + row as i32 * 30, w - 20, 28];
            let chosen = self.bar.slots[slot].as_ref().map_or(false, |s| s.kind == c.kind && s.res == c.res);
            Self::frame(fb, r, if chosen { PICKED } else { SLOT }); self.hits.push((r, Hit::Choice(n)));
            if c.icon != 0 { self.picture(fb, g, c.icon, None, [r[0] + 3, r[1] + 2, 24, 24]); }
            fb.text(r[0] + 34, r[1] + 10, crate::gfx::fit(&c.name, w - 58), TEXT);
        }
        self.bar.choices = choices.into_iter().map(Some).collect();
        let mut buttons = vec![("Cancel", Hit::CancelPick)];
        if self.bar.slots[slot].is_some() { self.bar.choices.push(None); buttons.insert(0, ("Clear slot", Hit::Choice(self.bar.choices.len() - 1))); }
        for (k, (label, hit)) in buttons.into_iter().enumerate() {
            let r = [b[0] + 10 + k as i32 * 130, b[1] + h - 36, 120, 26];
            Self::frame(fb, r, SLOT); self.hits.push((r, hit));
            fb.text(r[0] + (120 - crate::gfx::width(label)) / 2, r[1] + 9, label, TEXT);
        }
    }
}
