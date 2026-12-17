// Chat commands and the who list, after the web client's commands.ts: a line is said aloud unless its first word is exactly a command; a leading / marks a command.
use super::{Ui, Hit, PANEL, TEXT, DIM};
use crate::{game::Game, gfx::Fb};

/// the emotes and moods: command, label, BP_ACTION's number (messages.ts UA)
/// the longest description we send (the character creator allows the same)
const MAX_DESCRIPTION: usize = 1000;
const EMOTES: [(&str, &str, u8); 7] = [("wave", "Wave", 8), ("point", "Point", 9), ("dance", "Dance", 10), ("happy", "Happy", 2), ("sad", "Sad", 3), ("neutral", "Neutral", 1), ("wry", "Wry", 4)];
impl Ui {
    /// a line typed into the chat box
    pub fn entered(&mut self, line: &str, g: &mut Game) -> Result<(), String> { self.run_line(line, g, false) }
    /// F1..F12 (alias.c AliasKey): sent at once, or back as the start of a chat line
    pub fn hotkey(&mut self, n: usize, g: &mut Game) -> Result<Option<String>, String> {
        let (line, enter) = crate::settings::get().hotkeys[n - 1].clone();
        if line.is_empty() { return Ok(None); }
        if !enter { return Ok(Some(line)); }
        // one key press does not close the game: it asks, as Esc does
        if line.trim_start_matches('/').eq_ignore_ascii_case("quit") { self.quit_ask = true; return Ok(None); }
        self.entered(&line, g).map(|_| None)
    }
    fn run_line(&mut self, line: &str, g: &mut Game, in_alias: bool) -> Result<(), String> {
        let slash = line.starts_with('/');
        let body = line.strip_prefix('/').unwrap_or(line).trim();
        let (word, args) = body.split_once(char::is_whitespace).map_or((body, ""), |(w, a)| (w, a.trim()));
        let kind = match word.to_lowercase().as_str() {
            "say" => Some(1), "yell" => Some(2), "broadcast" | "bc" => Some(3), "emote" | "em" => Some(6), "tellguild" | "tguild" => Some(10), _ => None,
        };
        if let Some(k) = kind { return if args.is_empty() { Ok(()) } else { g.say_as(k, args) }; }
        if let Some(e) = EMOTES.iter().find(|e| args.is_empty() && e.0.eq_ignore_ascii_case(word)) { return g.conn.send(&[crate::proto_gen::BP_ACTION as u8, e.2]); }
        match word.to_lowercase().as_str() {
            "tell" | "t" => return match { let r = super::chatgroups::resolve_tell(args, &g.players, &crate::settings::get().groups); r } {
                Ok(Some((to, text))) => g.tell(&to, &text),
                Ok(None) => { g.say_line("Tell whom what? For example: tell Bert hello".into()); Ok(()) }
                Err(e) => { g.say_line(e.into()); Ok(()) }
            },
            "who" if args.is_empty() => { self.who = true; return g.conn.send(&[crate::proto_gen::BP_SEND_PLAYERS as u8]); }
            "ignore" | "unignore" => {
                let name = args.to_lowercase();
                if name.is_empty() { let l = crate::settings::get().ignored.join(", "); g.say_line(if l.is_empty() { "You are ignoring nobody. Use: ignore NAME".into() } else { format!("You are ignoring: {l}") }); return Ok(()); }
                if name == "everyone" || name == "all" { g.say_line("Use: ignore NAME".into()); return Ok(()); }
                let (msg, changed) = { let mut s = crate::settings::get();
                    if word.eq_ignore_ascii_case("ignore") {
                        if s.ignored.contains(&name) { (format!("You already ignore {args}."), false) } else { s.ignored.push(name); (format!("You no longer see what {args} says."), true) }
                    } else if let Some(i) = s.ignored.iter().position(|n| *n == name) { s.ignored.remove(i); (format!("You see what {args} says again."), true) } else { (format!("You were not ignoring {args}."), false) } };
                if changed { crate::settings::save(); }
                g.say_line(msg); return Ok(());
            }
            "describe" | "description" => {
                if args.is_empty() { g.say_line("Describe yourself: describe TEXT  (others see it when they look at you)".into()); return Ok(()); }
                let mut m = vec![crate::proto_gen::BP_CHANGE_DESCRIPTION as u8]; m.extend_from_slice(&(g.me & 0x0fff_ffff).to_le_bytes());
                let t = args.as_bytes(); let t = &t[..t.len().min(MAX_DESCRIPTION)]; m.extend_from_slice(&(t.len() as u16).to_le_bytes()); m.extend_from_slice(t);
                g.conn.send(&m)?; g.say_line("Your description is changed.".into()); return Ok(());
            }
            "mail" if args.is_empty() => return self.mail_show(g),
            "arena" if args.is_empty() => return self.arena_show(g),
            "arena" => return crate::friends::command(&mut g.conn, &format!("arena {args}")),
            "guild" if args.is_empty() => return self.guild_open(g),
            "map" if args.is_empty() => { self.map = !self.map; return Ok(()); }
            "rest" | "stand" if args.is_empty() => return g.rest(word.eq_ignore_ascii_case("rest")),
            "companion" => return crate::friends::command(&mut g.conn, &format!("companion {}", if args.is_empty() { "status" } else { args })),
            "group" if args.is_empty() => return self.open_groups(g),
            w @ ("newgroup" | "ngroup" | "addgroup" | "agroup" | "delgroup" | "dgroup") => {
                let w = match w { "ngroup" => "newgroup", "agroup" => "addgroup", "dgroup" => "delgroup", w => w };
                for l in super::chatgroups::command(w, args, &g.players) { g.say_line(l); }
                crate::settings::save(); return Ok(());
            }
            "alias" | "cmdalias" if args.is_empty() => { self.open_aliases(g, word.eq_ignore_ascii_case("cmdalias"))?; return Ok(()); }
            "alias" | "cmdalias" => { let m = crate::settings::get().define_alias(args); crate::settings::save(); g.say_line(m.into()); return Ok(()); }
            "quit" if args.is_empty() => { self.quit = true; return Ok(()); }
            _ => {}
        }
        if self.command(body, g)? { return Ok(()); }
        // alias.c: an alias can't name another alias
        if !in_alias {
            let found = crate::settings::get().alias(body, slash);
            match found { Ok(Some(l)) => return self.run_line(&l, g, true), Ok(None) => {}, Err(e) => { g.say_line(e.into()); return Ok(()); } }
        }
        if slash { g.say_line("What?".into()); return Ok(()); }
        g.say(line)
    }
    /// the Quick Emotes menu: emotes, a gap, moods
    pub(super) fn emotes_draw(&mut self, fb: &mut Fb, sw: i32) {
        let w = |e: &(&str, &str, u8)| crate::gfx::width(e.1) + 20;
        let total = EMOTES.iter().map(|e| w(e) + 4).sum::<i32>() + 18;
        let b = [(sw - total) / 2, 78, total, 38];
        Self::frame(fb, b, PANEL); self.hits.push((b, Hit::Panel));
        let mut x = b[0] + 7;
        for (i, e) in EMOTES.iter().enumerate() {
            if i == 3 { fb.rect(x + 3, b[1] + 8, 1, 22, super::EDGE); x += 8; }
            let r = [x, b[1] + 6, w(e), 26];
            Self::frame(fb, r, super::SLOT); self.hits.push((r, Hit::Emote(i)));
            fb.text(x + 10, r[1] + 9, e.1, TEXT);
            x += r[2] + 4;
        }
    }
    pub(super) fn emote(&mut self, i: usize, g: &mut Game) -> Result<(), String> {
        self.emotes = false;
        g.conn.send(&[crate::proto_gen::BP_ACTION as u8, EMOTES[i].2])
    }
    pub(super) fn who_draw(&mut self, fb: &mut Fb, g: &Game, sw: i32, sh: i32) {
        let mut names: Vec<&str> = g.players.iter().map(|p| p.1.as_str()).collect();
        names.sort_by_key(|n| n.to_lowercase());
        let fit = ((sh - 200) / 14).max(1) as usize; let shown = names.len().min(fit);
        let b = [(sw - 280) / 2, (sh - shown as i32 * 14 - 64) / 2, 280, shown as i32 * 14 + 64];
        Self::frame(fb, b, PANEL); self.hits.push((b, Hit::Panel));
        fb.title(b[0] + 12, b[1] + 12, "Who is logged on", 0xffffd060);
        fb.text(b[0] + 260, b[1] + 12, "x", DIM); self.hits.push(([b[0] + 250, b[1], 30, 30], Hit::CloseWho));
        for (i, n) in names.iter().take(shown).enumerate() { fb.text(b[0] + 18, b[1] + 38 + i as i32 * 14, n, TEXT); }
        fb.text(b[0] + 12, b[1] + b[3] - 18, &format!("{} logged on", names.len()), DIM);
    }
}
