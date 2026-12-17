// The character creator (web client CharacterCreator.tsx, ClassPage.tsx, startCity.ts, ui/AppearanceEditor.tsx; original module/char): three tabs, Name, Appearance and Class.
// The class fixes stats and first abilities, so there are no stat, spell or skill pages (the old pages are for a server with classes off, not ported). The face is drawn
// from the server's parts (BP_CHARINFO), as the barber's is. OK sends BP_NEW_CHARINFO; the server answers CHARINFO_OK or CHARINFO_NOT_OK.
use super::*;
use crate::wire::{CharInfo, Look, Object, Overlay};

/// ClassPage.tsx CLASSES: the class travels as a pseudo skill 1000 + its number (kod primeclasses.kod NewCharClass); the server fixes the real stats
const CLASS_BASE: i32 = 1000;
const CLASSES: [(&str, &str); 4] = [
    ("Warrior", "Front-line fighter and shield defender.\n\nStarts with Slash, Glow and Block. Trained by the priestess of Kraanan: Fencing, Second Wind, Dodge, Hammer Wielding, Super Strength, Parry, Axe Wielding, Bless, Magic Shield, Scimitar Wielding, Free Action, Disarm, Armor of Gort, Resist Magic, Deflect, Anti-Magic Aura.\n\nWarriors build the most threat with every attack. Any weapon or armor can be used, but only trained weapons do full damage."),
    ("Monk", "Unarmed fighter and healer: fists, touch spells and quick feet.\n\nStarts with Punch, Minor Heal and Mana Focus. Trained: Holy Touch, Brawling, Dodge, Bless, Hospice, Block, Holy Blaze, Dazzle, Magic Shield, Night Vision, Major Heal, Rescue, Purify, Truce, Purge.\n\nMonks excel at hand-to-hand combat: their fists are a real weapon. They may use any weapon or armor, but only trained weapons do full damage."),
    ("Paladin", "A tank that heals: less armor than a warrior, less damage than a warrior, less healing than a monk.\n\nStarts with Slash, Minor Heal and Block. Trained: Fencing, Spiritual Sword, Dodge, Bless, Hospice, Forces of Light, Hammer Wielding, Spiritual Hammer, Magic Shield, Super Strength, Glow, Parry, Purify, Major Heal, Armor of Gort.\n\nPaladins may use any weapon or armor; swords and hammers are their trained weapons."),
    ("Elementalist", "A caster of fire, ice and mana. Faren is the god of the elementalist.\n\nStarts with Touch of Flame, Minor Heal and Mana Focus. Trained by the priestess of Faren: Illuminate, Icy Fingers, Dodge, Fireball, Ice Shard, Mana Shield, Winds, Mystic Touch, Magic Shield, Ice Nova, Firewall, Explosive Frost.\n\nIce Shard can slow what it hits and Ice Nova freezes everything around you. Elementalists rely almost entirely on magic."),
];
/// startCity.ts: where "Skip the tutorial" starts, as the server's start command names them
const CITIES: [(&str, &str); 5] = [("marion", "Marion"), ("jasper", "Jasper"), ("cornoth", "Cor Noth"), ("barloque", "Barloque"), ("tos", "Tos")];
const TABS: [&str; 3] = ["Name", "Appearance", "Class"];
const W: i32 = 720; const H: i32 = 480; const MAX_NAME: usize = 30; const MAX_DESC: usize = 1000;
#[derive(Clone, PartialEq)] pub enum Btn { Tab(usize), Prev, Next, Field(u8), Skip, City(i32), Step(usize, i32), Class(usize), Make, Cancel }
/// where each choice stands in the server's lists; the beard is 0 for none, else one more than its place
#[derive(Clone, Default)] struct Face { gender: usize, hair: usize, eyes: usize, nose: usize, mouth: usize, beard: usize, hair_colour: usize, skin: usize }
pub struct Creator {
    pub(super) acc: Account, slot: i32, info: Option<CharInfo>, tab: usize, name: String, desc: String, field: u8, skip: bool, city: usize, face: Face, class: usize,
    /// the name sent, while we wait for the server to say yes or no
    waiting: Option<String>,
}
fn random(n: usize) -> usize {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEED: AtomicU64 = AtomicU64::new(0);
    let mut s = SEED.load(Ordering::Relaxed); if s == 0 { s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64) | 1; }
    s ^= s << 13; s ^= s >> 7; s ^= s << 17; SEED.store(s, Ordering::Relaxed);
    if n == 0 { 0 } else { (s % n as u64) as usize }
}
/// charname.c legal_chars (the Latin-1 letters at the end are accented letters) and VerifyCharName: trimmed, 3 to 30
fn legal_name(name: &str) -> Option<String> {
    let n = name.trim_matches(' ');
    let ok = (3..=30).contains(&n.chars().count()) && n.chars().all(|c| c.is_ascii_alphanumeric() || "_ '!@$^&*()+=:[]{};/?|<>".contains(c) || ('\u{c0}'..='\u{ff}').contains(&c));
    ok.then(|| n.to_string())
}
impl Face {
    /// how many choices each row has, for this gender
    fn counts(&self, c: &CharInfo) -> [usize; 8] { let p = &c.parts[self.gender]; [2, p.hair.len(), c.hair_colours.len(), p.eyes.len(), p.noses.len(), p.mouths.len(), p.beards.len() + 1, c.skins.len()] }
    fn slot(&mut self, row: usize) -> &mut usize { match row { 0 => &mut self.gender, 1 => &mut self.hair, 2 => &mut self.hair_colour, 3 => &mut self.eyes, 4 => &mut self.nose, 5 => &mut self.mouth, 6 => &mut self.beard, _ => &mut self.skin } }
    /// CharRecomputeFace: keep every place in range, as the other gender has its own lists
    fn fit(&mut self, c: &CharInfo) { let n = self.counts(c); for r in 1..8 { let k = n[r].max(1); *self.slot(r) %= k; } }
    fn random(c: &CharInfo) -> Face { let mut f = Face { gender: random(2), ..Default::default() }; let n = f.counts(c); for r in 1..8 { if r != 6 { *f.slot(r) = random(n[r]); } } f }
    /// the picture's parts as charface.c puts them: hotspots eyes 11, mouth 12 (facial hair too), hair 13, nose 14
    fn picture(&self, c: &CharInfo) -> Object {
        let p = &c.parts[self.gender]; let at = |l: &[u32], i: usize| l.get(i).copied();
        let (skin, hair) = (at(&c.skins, self.skin).unwrap_or(0), at(&c.hair_colours, self.hair_colour).unwrap_or(0));
        let part = |icon: Option<u32>, hotspot: u32, translation: u32| icon.map(|icon| Overlay { icon, hotspot, translation, anim: Default::default() });
        let beard = if self.beard > 0 { at(&p.beards, self.beard - 1) } else { None };
        let overlays = [part(at(&p.mouths, self.mouth), 12, skin), part(at(&p.eyes, self.eyes), 11, skin), part(at(&p.noses, self.nose), 14, skin), part(beard, 12, hair), part(at(&p.hair, self.hair), 13, hair)].into_iter().flatten().collect();
        Object { id: 0, amount: None, icon: p.head, name: 0, flags: 0, drawing: 0, minimap: 0, name_color: 0, move_on: 0, light: Default::default(), look: Look { translation: skin, anim: Default::default(), overlays } }
    }
}
impl Shell {
    pub(super) fn open_creator(&mut self, mut a: Account) {
        let slot = a.chars.get(a.sel).map_or(0, |c| c.0);
        if let Err(e) = a.conn.send(&[P::BP_SYSTEM as u8, P::BP_SEND_CHARINFO as u8]) { return self.fail_back(e); }
        self.step = Step::Create(Box::new(Creator { acc: a, slot, info: None, tab: 0, name: String::new(), desc: String::new(), field: 0, skip: false, city: 0, face: Face::default(), class: 0, waiting: None }));
    }
    /// the server's answers: what the creator offers, then yes or no to the new character
    pub(super) fn tick_creator(&mut self) {
        let Step::Create(c) = &mut self.step else { return };
        let mut done = None;
        loop {
            match c.acc.conn.recv(Duration::from_millis(1)) {
                Ok(Some(b)) => match b.first().map(|&x| x as i32) {
                    Some(P::BP_CHARINFO) => if let Ok(i) = crate::wire::char_info(&mut crate::wire::R::new(&b)) { c.face = Face::random(&i); c.info = Some(i); },
                    Some(P::BP_CHARINFO_OK) => done = Some(Ok(true)),
                    Some(P::BP_CHARINFO_NOT_OK) => done = Some(Ok(false)),
                    _ => {}
                },
                Ok(None) => break,
                Err(e) => { done = Some(Err(e)); break; }
            }
        }
        match done {
            Some(Err(e)) => self.fail_back(e),
            Some(Ok(false)) => { c.waiting = None; c.tab = 0; self.error = Some("That name can't be used. Try another.".into()); }
            Some(Ok(true)) => {
                let Step::Create(mut c) = std::mem::replace(&mut self.step, Step::Closed) else { return };
                let name = c.waiting.take().unwrap_or_default();
                if c.skip { self.city = Some(CITIES[c.city].0.to_string()); }
                match c.acc.conn.characters() { Ok((chars, _)) => self.enter(c.acc.conn, chars, &name), Err(e) => self.fail_back(e) }
            }
            None => {}
        }
    }
    /// charmake.c VerifySettings, then BP_NEW_CHARINFO
    fn make(&mut self) {
        let Step::Create(c) = &mut self.step else { return };
        let Some(info) = &c.info else { return };
        let Some(name) = legal_name(&c.name) else { c.tab = 0; c.field = 0; self.error = Some("Your name must be at least 3 characters long,\nand must consist of legal characters.".into()); return };
        let (f, p) = (&c.face, &info.parts[c.face.gender]);
        let at = |l: &[u32], i: usize| l.get(i).copied().unwrap_or(0);
        let mut w = vec![P::BP_SYSTEM as u8, P::BP_NEW_CHARINFO as u8]; w.extend_from_slice(&c.slot.to_le_bytes());
        net::put_str(&mut w, &name); net::put_str(&mut w, &c.desc.replace('\n', "\r\n")); w.push(if f.gender == 0 { 1 } else { 2 });
        let mut parts = vec![p.head, at(&p.hair, f.hair), at(&p.eyes, f.eyes), at(&p.noses, f.nose), at(&p.mouths, f.mouth)];
        if f.beard > 0 { parts.push(at(&p.beards, f.beard - 1)); }
        w.extend_from_slice(&(parts.len() as u16).to_le_bytes()); for v in parts { w.extend_from_slice(&(v as i32).to_le_bytes()); }
        w.push(at(&info.hair_colours, f.hair_colour) as u8); w.push(at(&info.skins, f.skin) as u8);
        w.extend_from_slice(&6u16.to_le_bytes()); for _ in 0..6 { w.extend_from_slice(&35i32.to_le_bytes()); }   // a valid placeholder: the class fixes the stats
        w.extend_from_slice(&0u16.to_le_bytes()); w.extend_from_slice(&1u16.to_le_bytes()); w.extend_from_slice(&(CLASS_BASE + c.class as i32 + 1).to_le_bytes());
        match c.acc.conn.send(&w) { Ok(()) => c.waiting = Some(name), Err(e) => self.fail_back(e) }
    }
    pub(super) fn creator_click(&mut self, b: Btn) {
        let Step::Create(c) = &mut self.step else { return };
        if c.waiting.is_some() { return; }
        match b {
            Btn::Tab(t) => c.tab = t,
            Btn::Prev => c.tab = c.tab.saturating_sub(1),
            Btn::Next => c.tab = (c.tab + 1).min(TABS.len() - 1),
            Btn::Field(f) => c.field = f,
            Btn::Skip => c.skip = !c.skip,
            Btn::City(d) => c.city = (c.city as i32 + d).rem_euclid(CITIES.len() as i32) as usize,
            Btn::Step(row, d) => if let Some(i) = &c.info {
                let n = c.face.counts(i)[row].max(1) as i32; let v = c.face.slot(row); *v = (*v as i32 + d).rem_euclid(n) as usize;
                if row == 0 { c.face.fit(i); }
            },
            Btn::Class(i) => c.class = i,
            Btn::Make => self.make(),
            Btn::Cancel => self.back_out(),
        }
    }
    pub(super) fn creator_key(&mut self, k: K) {
        let Step::Create(c) = &mut self.step else { return };
        if c.waiting.is_some() { return; }
        let enter = matches!(k, K::Enter | K::KpEnter);
        match k {
            K::Escape => self.back_out(),
            K::Tab if c.tab == 0 => c.field = 1 - c.field,
            K::Backspace if c.tab == 0 => { if c.field == 0 { c.name.pop(); } else { c.desc.pop(); } }
            _ if enter && c.tab == 0 && c.field == 1 => if c.desc.len() < MAX_DESC { c.desc.push('\n'); },
            _ if enter && c.tab < TABS.len() - 1 => c.tab += 1,
            _ if enter => self.make(),
            _ => {}
        }
    }
    pub(super) fn creator_typed(&mut self, ch: char) {
        let Step::Create(c) = &mut self.step else { return };
        if c.tab != 0 || c.waiting.is_some() || ch.is_control() || (ch as u32) > 255 { return; }
        if c.field == 0 { if c.name.len() < MAX_NAME { c.name.push(ch); } } else if c.desc.len() < MAX_DESC { c.desc.push(ch); }
    }
    fn cr_button(&mut self, b: [i32; 4], label: &str, hit: Btn, lit: bool, on: bool) {
        Self::frame(&mut self.fb, b, if lit { 0xff3c5a7a } else { SLOT }); Self::centred(&mut self.fb, b, label, if on { GOLD } else { DIM });
        if on { self.hits.push((b, Hit::Create(hit))); }
    }
    pub(super) fn draw_creator(&mut self, sw: i32, sh: i32) {
        let Step::Create(c) = &self.step else { return };
        let (tab, field, skip, city, class, waiting, face) = (c.tab, c.field, c.skip, c.city, c.class, c.waiting.is_some(), c.face.clone());
        let (name, desc) = (c.name.clone(), c.desc.clone());
        let looks = c.info.as_ref().map(|i| (face.counts(i), face.picture(i)));
        let b = [(sw - W) / 2, (sh - H) / 2, W, H]; let (x, y) = (b[0], b[1]);
        Self::frame(&mut self.fb, b, PANEL); self.hits.push((b, Hit::Panel));
        Self::heading(&mut self.fb, [x, y + 8, W, 16], "Customize your character");
        for (i, t) in TABS.iter().enumerate() { self.cr_button([x + 24 + i as i32 * 150, y + 40, 142, 30], t, Btn::Tab(i), i == tab, true); }
        match tab {
            0 => {
                Self::paragraph(&mut self.fb, x + 24, y + 86, W - 48, "Choose your character's name. It must be from 3 to 30 letters long. You may use upper- or lowercase letters, numbers, spaces, or these symbols: !@$^&*+=:()[]{}<>;/?|");
                let r = [x + 24, y + 140, 320, 28]; Self::frame(&mut self.fb, r, if field == 0 { 0xff3c5a7a } else { SLOT }); self.hits.push((r, Hit::Create(Btn::Field(0))));
                let s = format!("{name}{}", if field == 0 { "_" } else { "" }); self.fb.text(r[0] + 6, r[1] + 10, gfx::tail(&s, r[2] - 12), TEXT);
                self.fb.text(x + 24, y + 184, "Describe your character (others see this when they look at you):", DIM);
                let r = [x + 24, y + 204, W - 48, 100]; Self::frame(&mut self.fb, r, if field == 1 { 0xff3c5a7a } else { SLOT }); self.hits.push((r, Hit::Create(Btn::Field(1))));
                let lines = gfx::wrap(&format!("{desc}{}", if field == 1 { "_" } else { "" }), r[2] - 20); let fit = 6;
                for (i, l) in lines.iter().skip(lines.len().saturating_sub(fit)).enumerate() { self.fb.text(r[0] + 10, r[1] + 8 + i as i32 * 15, l, TEXT); }
                self.cr_button([x + 24, y + 324, 26, 26], if skip { "x" } else { "" }, Btn::Skip, false, true);
                self.fb.text(x + 60, y + 333, "Skip the tutorial, start in", TEXT);
                self.cr_button([x + 270, y + 324, 26, 26], "<", Btn::City(-1), false, skip);
                Self::centred(&mut self.fb, [x + 300, y + 324, 110, 26], CITIES[city].1, if skip { TEXT } else { DIM });
                self.cr_button([x + 414, y + 324, 26, 26], ">", Btn::City(1), false, skip);
                Self::paragraph(&mut self.fb, x + 24, y + 360, W - 48, "Begin with 30 health, leather armor, a small round shield and 1,000 shillings, as a citizen of the city you choose, instead of starting out in Raza.");
            }
            1 => {
                let p = [x + 24, y + 90, 250, 250]; Self::frame(&mut self.fb, p, SLOT);
                match &looks {
                    None => self.fb.text(x + 60, y + 200, "Asking for the faces to choose from...", DIM),
                    Some((counts, o)) => {
                        if self.faces.is_none() { self.faces = crate::ui::Ui::new(&self.assets).ok(); }
                        if let Some(u) = self.faces.as_mut() { u.picture_of(&mut self.fb, &self.rsc, o.icon, Some(o), true, [p[0] + 6, p[1] + 6, 238, 238]); }
                        let rows = [("Gender", 0), ("Skin", 7), ("Hair", 1), ("Hair colour", 2), ("Eyes", 3), ("Nose", 4), ("Mouth", 5), ("Beard", 6)];
                        for (n, (label, i)) in rows.into_iter().enumerate() {
                            let ry = y + 90 + n as i32 * 36; let cur = { let mut f = face.clone(); *f.slot(i) };
                            let value = match i { 0 => (if cur == 0 { "Male" } else { "Female" }).to_string(), 6 if cur == 0 => "None".into(), _ => format!("{} / {}", cur + 1, counts[i].max(1)) };
                            self.fb.text(x + 306, ry + 9, label, TEXT);
                            let on = counts[i] > 1;
                            self.cr_button([x + 440, ry, 28, 28], "<", Btn::Step(i, -1), false, on);
                            Self::centred(&mut self.fb, [x + 472, ry, 130, 28], &value, TEXT);
                            self.cr_button([x + 606, ry, 28, 28], ">", Btn::Step(i, 1), false, on);
                        }
                    }
                }
            }
            _ => {
                Self::paragraph(&mut self.fb, x + 24, y + 86, W - 48, "Choose your class. Your first abilities come with it, and a class cannot be changed later.");
                for (i, cl) in CLASSES.iter().enumerate() { self.cr_button([x + 24, y + 130 + i as i32 * 44, 170, 38], cl.0, Btn::Class(i), i == class, true); }
                for (i, l) in gfx::wrap(CLASSES[class].1, W - 250).iter().take(19).enumerate() { self.fb.text(x + 220, y + 130 + i as i32 * 15, l, TEXT); }
            }
        }
        let by = y + H - 44;
        self.cr_button([x + 24, by, 110, 30], "Cancel", Btn::Cancel, false, !waiting);
        self.cr_button([x + W - 400, by, 110, 30], "Prev", Btn::Prev, false, tab > 0 && !waiting);
        self.cr_button([x + W - 280, by, 110, 30], "Next", Btn::Next, false, tab < TABS.len() - 1 && !waiting);
        self.cr_button([x + W - 150, by, 126, 30], if waiting { "Making..." } else { "Create" }, Btn::Make, false, looks.is_some() && !waiting);
    }
}
