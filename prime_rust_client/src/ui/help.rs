// Help (the web menu's Help and About): what every key does as it is bound now, and the chat commands.
use super::*;
use crate::{gfx, settings};
const GOLD: u32 = 0xffffd060;
const COMMANDS: &[&str] = &["tell NAME TEXT    yell    broadcast    emote    tellguild    who    mail    guild", "rest    stand    wave    point    dance    happy    sad    neutral    wry", "buy    offer    put    deposit    withdraw    balance    arena    quit",
    "newgroup NAME    addgroup NAME PLAYER    delgroup NAME    group    alias WORD COMMAND"];
impl Ui {
    pub(super) fn help_draw(&mut self, fb: &mut Fb, sw: i32, sh: i32) {
        let Some(tab) = self.help else { return };
        let (w, h) = (880.min(sw - 8), 540.min(sh - 8)); let b = [(sw - w) / 2, (sh - h) / 2, w, h]; let [x, y, _, _] = b;
        Self::frame(fb, b, PANEL); self.hits.push((b, Hit::Panel));
        fb.title(x + (w - gfx::title_width("Help")) / 2, y + 12, "Help", GOLD);
        let tabs = settings::TABS.iter().map(|t| t.0).chain(["Chat", "About"]).collect::<Vec<_>>();
        let tw = (w - 24) / tabs.len() as i32;
        for (i, t) in tabs.iter().enumerate() {
            let r = [x + 12 + i as i32 * tw, y + 36, tw - 2, 24];
            Self::frame(fb, r, if i == tab { PICKED } else { SLOT }); self.hits.push((r, Hit::Help(Some(i))));
            let s = gfx::fit(t, r[2] - 6); fb.text(r[0] + (r[2] - gfx::width(s)) / 2, r[1] + 8, s, TEXT);
        }
        let (px, py) = (x + 28, y + 82);
        let mut lines: Vec<String> = vec![];
        if let Some(t) = settings::TABS.get(tab) {
            let s = settings::get();
            for (i, a) in t.1.iter().enumerate() {
                let keys = s.keys(a.0).iter().map(|k| settings::label(k)).collect::<Vec<_>>().join(", ");
                let (cx, ry) = (px + i as i32 / 15 * (w / 2 - 14), py + i as i32 % 15 * 25);
                fb.text(cx, ry, a.1, DIM); fb.text(cx + 150, ry, gfx::fit(if keys.is_empty() { "-" } else { &keys }, w / 2 - 190), TEXT);
            }
            fb.text(px, y + h - 30, "Keys are changed in Configuration.", DIM);
        } else if tab == settings::TABS.len() {
            lines.push("Press Enter, type, press Enter again: you say it aloud. These words first make it a command:".into()); lines.push(String::new());
            lines.extend(COMMANDS.iter().map(|c| c.to_string()));
        } else {
            lines.extend(["Meridian 59 Prime", "", "Meridian 59 was made by Andrew and Chris Kirmse and released by The 3DO Company in 1996.", "Prime is built on Server 104 and Meridian Shards."].map(String::from));
        }
        let mut ly = py;
        for l in lines { let wrapped = if l.is_empty() { vec![l] } else { gfx::wrap(&l, w - 56) }; for l in wrapped { fb.text(px, ly, &l, TEXT); ly += 20; } }
        let r = [x + w - 122, y + h - 42, 100, 28];
        Self::frame(fb, r, SLOT); fb.text(r[0] + (100 - gfx::width("Close")) / 2, r[1] + 10, "Close", TEXT); self.hits.push((r, Hit::Help(None)));
    }
}
