// The Arena window (web client ArenaDialog.tsx), from the crossed swords by the map or typed "arena": mock bouts against the server's fighters, the watchers' matches of players, and our record.
use super::*;
use crate::arena as A;
const GOLD: u32 = 0xffffd060;
const W: i32 = 560; const H: i32 = 430;
#[derive(Clone, PartialEq)] pub(super) enum Btn { Open, Close, Tab(usize), Line(&'static str) }
#[derive(Default)] pub(super) struct Panel { open: bool, tab: usize }
const KRAANAN_RULES: &str = "A melee: you and three arena fighters, everyone against everyone, matched to your health. Nobody dies in a mock bout: lose, and you wake in the stands with a tenth of your health. Win, and you leave as you came in. Four minutes on the sand.";
const DEATH_RULES: &str = "A duel against one of Johlan Tulca's elites: a gladiator in heavy armour, or a battle mage of Qor, Faren or Riija who will hold, web and blind you. They have about your health, and never less than 100. A mock bout here is still not a death: lose, and you're carried out of the cage. Three minutes.";
impl Ui {
    fn arena_button(&mut self, fb: &mut Fb, b: [i32; 4], label: &str, hit: Btn, lit: bool, on: bool) {
        Self::frame(fb, b, if lit { PICKED } else { SLOT }); if on { self.hits.push((b, Hit::Arena(hit))); }
        let t = gfx::fit(label, b[2] - 4);
        fb.text(b[0] + (b[2] - gfx::width(t)) / 2, b[1] + (b[3] - 8) / 2, t, if on || lit { TEXT } else { DIM });
    }
    /// the crossed swords under the map's name plate, in an arena
    pub(super) fn arena_swords(&mut self, fb: &mut Fb, g: &Game, sw: i32) {
        if !A::in_arena(&g.room_file) { return; }
        let lit = g.arena.status.as_ref().map_or(false, |s| s.state != A::IDLE);
        let b = [sw - 116, 236, 104, 28];
        self.arena_button(fb, b, "     Arena", Btn::Open, lit, true);
        let (x, y) = (b[0] + 10, b[1] + 6);
        for i in 0..16 {
            let c = if i < 11 { 0xffd8d8e0 } else { GOLD };
            fb.rect(x + i, y + i, 2, 2, c); fb.rect(x + 15 - i, y + i, 2, 2, c);
        }
    }
    pub(super) fn arena_show(&mut self, g: &mut Game) -> Result<(), String> {
        self.arena.open = true;
        crate::friends::command(&mut g.conn, "arena status")
    }
    pub(super) fn arena_window(&mut self, fb: &mut Fb, g: &Game, sw: i32, sh: i32) {
        if !self.arena.open { return; }
        let s = g.arena.status.as_ref();
        let here = s.map_or(0, |s| s.arena);
        let b = [(sw - W) / 2, ((sh - H) / 2).max(0), W, H]; let [x, y, w, h] = b;
        Self::frame(fb, b, PANEL); self.hits.push((b, Hit::Panel));
        fb.title(x + 12, y + 10, match here { A::DEATH => "The Arena of Death", A::KRAANAN => "The Arena of Kraanan", _ => "The arenas" }, GOLD);
        fb.text(x + w - 16, y + 12, "x", DIM); self.hits.push(([x + w - 30, y, 30, 30], Hit::Arena(Btn::Close)));
        for (i, t) in ["Mock bouts", "Player battles", "Record"].into_iter().enumerate() {
            self.arena_button(fb, [x + 12 + i as i32 * 138, y + 38, 134, 26], t, Btn::Tab(i), self.arena.tab == i, true);
        }
        let mut ty = y + 82;
        let para = |fb: &mut Fb, ty: &mut i32, t: &str, c: u32| {
            for l in gfx::wrap(t, w - 32) { fb.text(x + 16, *ty, &l, c); *ty += 15; }
            *ty += 10;
        };
        let at_one = s.filter(|s| s.arena != 0);
        match (self.arena.tab, at_one) {
            (0, None) => para(fb, &mut ty, "Mock bouts are fought in the Arena of Kraanan, through the foyer off East Ende in Tos, and in the Arena of Death, in East Ende itself. Go there, and press the crossed swords by your map.", TEXT),
            (0, Some(s)) => {
                para(fb, &mut ty, if s.arena == A::DEATH { DEATH_RULES } else { KRAANAN_RULES }, DIM);
                let mine = matches!(s.state, A::COUNTDOWN | A::FIGHTING | A::ENDING);
                let queued = s.state == A::QUEUED;
                let line = match s.state {
                    A::COUNTDOWN => format!("Your bout begins in {} seconds.", s.seconds_left),
                    A::FIGHTING => format!("Fight! {}:{:02} left.", s.seconds_left / 60, s.seconds_left % 60),
                    A::ENDING => "You are beaten.".into(),
                    A::QUEUED if s.place <= 1 && s.floor == A::IDLE => "You are next: your bout begins shortly.".into(),
                    A::QUEUED => format!("You are waiting: {} in line.", s.place),
                    _ if s.floor != A::IDLE => format!("{} is fighting a bout.", g.things.get(&s.bout_player).map_or("Someone".into(), |t| g.name(t.info.name))),
                    _ => match s.ended { 1 => "You won the bout.", 2 => "You were beaten.", 3 => "You left the bout, and lost it.", 4 => "Time ran out, and the bout went against you.", 5 => "The bout was called off.", _ => "The floor is free." }.into(),
                };
                para(fb, &mut ty, &line, if mine || s.ended == 1 { GOLD } else { TEXT });
                if s.flags & A::PVP_BUSY != 0 && !mine { para(fb, &mut ty, "Players have a match set up here: your bout waits until it's over.", DIM); }
                if s.floor != A::IDLE && !s.opponents.is_empty() {
                    para(fb, &mut ty, if mine { "Your opponents" } else { "On the floor" }, DIM);
                    for o in &s.opponents {
                        fb.text(x + 24, ty + 3, gfx::fit(&format!("{}, {}", o.name, o.kind_name), w - 210), if o.id != 0 { TEXT } else { DIM });
                        let m = [x + w - 176, ty, 156, 16];
                        fb.rect(m[0], m[1], m[2], m[3], 0xff000000);
                        if o.id != 0 { fb.rect(m[0] + 1, m[1] + 1, (154 * o.hp.min(o.max_hp) / o.max_hp.max(1)) as i32, 14, 0xff8a2420); }
                        let t = if o.id != 0 { format!("{}/{}", o.hp, o.max_hp) } else { "beaten".into() };
                        fb.text(m[0] + (156 - gfx::width(&t)) / 2, m[1] + 4, &t, TEXT);
                        ty += 21;
                    }
                }
                let (label, line, on) = if mine { ("Give up the bout", "arena leave", s.state != A::ENDING) } else if queued { ("Leave the line", "arena leave", true) } else { (if s.arena == A::DEATH { "Join a duel" } else { "Join a mock battle" }, "arena join", true) };
                self.arena_button(fb, [x + (w - 200) / 2, y + h - 80, 200, 30], label, Btn::Line(line), false, on);
            }
            (1, None) => para(fb, &mut ty, "Matches of players are fought in the Arena of Kraanan and the Arena of Death, run by their watchers.", TEXT),
            (1, Some(s)) => {
                para(fb, &mut ty, &format!("Fights between players, as the arena's watcher runs them: choose a style, then say Champion to wait in the cage for a challenger. Others Challenge the champion, and the champion Accepts. Renege backs out. {}",
                    if s.arena == A::DEATH { "In the Arena of Death a match of players is a real death: the Underworld, and lost experience, though you keep your things." } else { "In the Arena of Kraanan nobody dies: the loser is put in the stands." }), DIM);
                let free = s.floor == A::IDLE;
                if !free { para(fb, &mut ty, "A mock bout holds the floor. Wait until it's over.", DIM); }
                fb.text(x + 16, ty, "Style", DIM); ty += 18;
                for (i, (label, line)) in [("Traditional", "arena pvp traditional"), ("Last man standing", "arena pvp lastman"), ("Guild vs guild", "arena pvp guild"), ("Battle royale", "arena pvp royale")].into_iter().enumerate() {
                    self.arena_button(fb, [x + 16 + i as i32 % 2 * 266, ty + i as i32 / 2 * 34, 260, 28], label, Btn::Line(line), false, free);
                }
                for (i, (label, line)) in [("Champion", "arena pvp champion"), ("Challenge", "arena pvp challenge"), ("Accept", "arena pvp accept"), ("Renege", "arena pvp renege")].into_iter().enumerate() {
                    self.arena_button(fb, [x + 16 + i as i32 * 134, y + h - 80, 128, 30], label, Btn::Line(line), false, free || i == 3);
                }
            }
            _ => {
                let none = [A::Record::default(); 2];
                let title = s.map_or("", |s| s.title.as_str());
                fb.title(x + 16, ty, if title.is_empty() { "Untested" } else { title }, GOLD); ty += 36;
                para(fb, &mut ty, "Your mock bouts. Matches of players are the watchers' own: their champions and trophies.", DIM);
                let cols = [x + 270, x + 330, x + 395, x + 470];
                for (c, t) in cols.iter().zip(["Won", "Lost", "Streak", "Best"]) { fb.text(*c, ty, t, DIM); }
                for (label, r) in ["Melees, Arena of Kraanan", "Duels, Arena of Death"].into_iter().zip(s.map_or(none, |s| s.records)) {
                    ty += 24; fb.text(x + 16, ty, gfx::fit(label, 248), TEXT);
                    for (c, v) in cols.iter().zip([r.wins, r.losses, r.streak, r.best]) { fb.text(*c, ty, &v.to_string(), TEXT); }
                }
            }
        }
        self.arena_button(fb, [x + w - 112, y + h - 38, 100, 28], "Close", Btn::Close, false, true);
    }
    pub(super) fn arena_click(&mut self, b: Btn, g: &mut Game) -> Result<(), String> {
        match b {
            Btn::Open => return self.arena_show(g),
            Btn::Close => self.arena.open = false,
            Btn::Tab(i) => self.arena.tab = i,
            Btn::Line(l) => return crate::friends::command(&mut g.conn, l),
        }
        Ok(())
    }
    pub(super) fn arena_key(&mut self, k: K) -> bool {
        if !self.arena.open || k != K::Escape { return false; }
        self.arena.open = false; true
    }
}
