// The window's outer handler: the login screen (web client LoginScreen.tsx + Intro.tsx: the logo over the splash picture, a Log in button, the dialog with the
// names used before), and the game while logged in. Logging off or losing the server comes back here. Started with --user, there is no login screen.
// After the login: Select character (CharacterSelect.tsx); a free slot opens the character creator (login/create.rs).
mod create; mod slides;
use crate::{formats::{bgf, palette}, game::Game, gfx::{self, Fb}, net::{self, Conn}, proto_gen as P, render, App};
use miniquad as mq;
use mq::KeyCode as K;
use std::{collections::HashMap, sync::mpsc, time::{Duration, Instant}};

const PANEL: u32 = 0xf0221f1c; const SLOT: u32 = 0xff15130f; const TEXT: u32 = 0xffe6dccb; const DIM: u32 = 0xff8d8374; const GOLD: u32 = 0xfffedf01;
const MAX_NAMES: usize = 10;
const SPLASH_MUSIC: &str = "main.ogg";
type Chars = Vec<(i32, String, u8)>;
type Opened = Result<(Conn, (Chars, String)), String>;
/// an account's characters on the server, what the list shows of them, and what is chosen
struct Account { conn: Conn, chars: Chars, motd: String, sel: usize, ask: bool }
fn free(flags: u8) -> bool { flags == 1 || flags == 3 }
#[derive(Clone, PartialEq)] enum Hit { Create(create::Btn), Open, Close, Name, Pass, Server, List, Pick(usize), Forget(usize), Ok, Dismiss, Panel, Row(usize), LogOff(bool), Audio, Font, Look }
enum Step { Closed, Form, Connecting(mpsc::Receiver<Opened>), Select(Account), Create(Box<create::Creator>), Entering(Box<Game>, Instant), Playing(Box<App>) }
struct Picture { w: usize, h: usize, rgba: Vec<u8> }
pub struct Shell {
    ctx: Box<dyn mq::RenderingBackend>, assets: String, addr: String, secret: String, rsc: HashMap<i32, String>, rooms: String,
    step: Step, direct: bool, ask_server: bool, server: String, error: Option<String>, name: String, pass: String, last_pass: String, faces: Option<crate::ui::Ui>, city: Option<String>, field: usize, names: Vec<String>, list: bool,
    hits: Vec<([i32; 4], Hit)>, last_row: Option<(Instant, usize)>, splash: Option<Picture>, slides: slides::Slides, logo: Option<Picture>, back: Option<(Fb, usize, usize)>, fb: Fb, quad: Option<(mq::Pipeline, mq::Bindings, usize, usize)>,
}
/// next to the program, never in the home folder
fn names_file() -> Option<std::path::PathBuf> { Some(std::env::current_exe().ok()?.parent()?.join("login_names.txt")) }
fn server_file() -> Option<std::path::PathBuf> { Some(std::env::current_exe().ok()?.parent()?.join("server.txt")) }
/// "host" or "host:port" -> "host:port" (port 5960 when none is given)
fn server_addr(s: &str) -> String { let s = s.trim(); if s.is_empty() { String::new() } else if s.rsplit_once(':').map_or(false, |(_, p)| p.parse::<u16>().is_ok()) { s.into() } else { format!("{s}:5960") } }
fn store(names: &[String]) { if let Some(f) = names_file() { if let Err(e) = std::fs::write(&f, names.join("\n")) { eprintln!("{}: {e}", f.display()); } } }
impl Shell {
    pub fn new(assets: String, mut addr: String, secret: String, rsc: HashMap<i32, String>, rooms: String, started: Option<(Game, Option<String>, f32)>) -> Shell {
        let mut ctx = mq::window::new_rendering_backend();
        let direct = started.is_some();
        crate::profanity::set_assets(&assets);   // the game's first lines can arrive before the window's App exists
        // no --addr: a server running on this computer (the launcher's) is joined without asking; otherwise the form asks for the address
        let (mut ask_server, mut server) = (false, String::new());
        if addr.is_empty() {
            let local = "127.0.0.1:5960";
            let up = std::net::TcpStream::connect_timeout(&local.parse().unwrap(), Duration::from_millis(400)).is_ok();
            if up { addr = local.into(); } else { ask_server = true; server = server_file().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default().trim().to_string(); }
        }
        if started.is_none() { crate::audio::music(SPLASH_MUSIC, 1.0); }
        let step = match started {
            Some((g, shot, pitch)) => { let mut app = App::new(&mut *ctx, &assets, g, shot).unwrap_or_else(|e| fail(&e)); app.view.pitch = pitch; Step::Playing(Box::new(app)) }
            None => Step::Closed,
        };
        let splash = (|| {
            let pal = palette::parse(&std::fs::read(format!("{assets}/palette.bin")).ok()?).ok()?;
            let b = bgf::parse(&std::fs::read(format!("{assets}/xsplash.bgf")).ok()?).ok()?;
            let b = b.bitmaps.first()?;
            Some(Picture { w: b.width as usize, h: b.height as usize, rgba: b.pixels.iter().flat_map(|&i| { let k = i as usize * 3; [pal.rgb[k], pal.rgb[k + 1], pal.rgb[k + 2], 255] }).collect() })
        })();
        let logo = render::sky::pngs(include_bytes!("../prime-logo.png"), 1).ok().and_then(|mut v| v.pop()).map(|(w, h, rgba)| Picture { w: w as usize, h: h as usize, rgba });
        let names: Vec<String> = names_file().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default().lines().filter(|l| !l.is_empty()).take(MAX_NAMES).map(String::from).collect();
        let slides = slides::Slides::new(&assets);
        Shell { ctx, slides, assets, addr, ask_server, server, secret, rsc, rooms, step, direct, error: None, name: names.first().cloned().unwrap_or_default(), pass: String::new(), last_pass: String::new(), faces: None, city: None, field: 0, names, list: false,
            hits: vec![], last_row: None, splash, logo, back: None, fb: Fb::new(1, 1), quad: None }
    }
    fn open_form(&mut self) { self.step = Step::Form; self.field = if self.ask_server && self.server.is_empty() { 2 } else if self.name.is_empty() { 0 } else { 1 }; self.list = false; }
    fn fail_back(&mut self, e: String) { self.error = Some(e); self.pass.clear(); self.open_form(); }
    fn submit(&mut self) {
        match std::mem::replace(&mut self.step, Step::Form) {
            Step::Form if !self.name.trim().is_empty() && !self.pass.is_empty() && (!self.ask_server || !self.server.trim().is_empty()) => {
                let (tx, rx) = mpsc::channel();
                if self.ask_server { self.addr = server_addr(&self.server); if let Some(f) = server_file() { let _ = std::fs::write(f, &self.addr); } }
                let (addr, user, pass, secret, rsc) = (self.addr.clone(), self.name.trim().to_string(), self.pass.clone(), self.secret.clone(), self.rsc.clone());
                std::thread::spawn(move || { let _ = tx.send(Conn::connect(&addr).map_err(|_| "The server can't be reached. Check the address and that the server is running.".to_string()).and_then(|mut c| { let chars = c.open(&user, &pass, &secret, &rsc)?; Ok((c, chars)) })); });
                self.step = Step::Connecting(rx);
            }
            Step::Select(a) => match a.chars.get(a.sel).map(|c| (c.1.clone(), c.2)) {
                Some((name, 0)) => self.enter(a.conn, a.chars, &name),
                Some((_, f)) if free(f) => self.open_creator(a),
                _ => self.step = Step::Select(a),
            },
            s => self.step = s,
        }
    }
    fn enter(&mut self, mut conn: Conn, chars: Vec<(i32, String, u8)>, name: &str) {
        match conn.enter(chars, name) {
            Ok(()) => self.step = Step::Entering(Box::new(Game::new(conn, self.rsc.clone(), self.rooms.clone())), Instant::now()),
            Err(e) => self.fail_back(e),
        }
    }
    fn click(&mut self, x: f32, y: f32) {
        let Some(h) = self.hits.iter().rev().find(|(b, _)| (b[0]..b[0] + b[2]).contains(&(x as i32)) && (b[1]..b[1] + b[3]).contains(&(y as i32))).map(|h| h.1.clone()) else { self.list = false; return };
        let was = std::mem::replace(&mut self.list, false);
        match h {
            Hit::Create(b) => self.creator_click(b),
            Hit::Open => self.open_form(),
            Hit::Close => self.back_out(),
            Hit::Row(i) => {
                let double = matches!(self.last_row, Some((t, l)) if l == i && t.elapsed() < Duration::from_millis(400));
                self.last_row = if double { None } else { Some((Instant::now(), i)) };
                if let Step::Select(a) = &mut self.step { a.sel = i; }
                if double { self.submit(); }
            }
            Hit::LogOff(yes) => if let Step::Select(a) = &mut self.step { a.ask = false; if yes { self.log_off(); } },
            Hit::Name => self.field = 0,
            Hit::Pass => self.field = 1,
            Hit::Server => self.field = 2,
            Hit::List => self.list = !was,
            Hit::Pick(i) => { self.name = self.names[i].clone(); self.field = 1; }
            Hit::Forget(i) => { self.names.remove(i); store(&self.names); self.list = !self.names.is_empty(); }
            Hit::Ok => self.submit(),
            Hit::Dismiss => self.error = None,
            Hit::Audio => { let (m, s) = crate::audio::switches(); crate::audio::switch(!(m || s), !(m || s)); }
            Hit::Font => gfx::set_style((gfx::style() + 1) % gfx::STYLES.len()),
            Hit::Look => gfx::set_look((gfx::look() + 1) % gfx::LOOKS.len()),
            Hit::Panel => {}
        }
    }
    fn log_off(&mut self) {
        if let Step::Select(a) = &mut self.step { let _ = a.conn.send(&[P::BP_REQ_QUIT as u8]); }
        self.step = Step::Closed; self.pass.clear();
    }
    /// Cancel: from naming a character back to the list, from the list ask about logging off, from the login dialog to the picture
    fn back_out(&mut self) {
        self.step = match std::mem::replace(&mut self.step, Step::Closed) {
            Step::Create(c) => Step::Select(c.acc),
            Step::Select(mut a) => { a.ask = !a.ask; Step::Select(a) }
            _ => { self.pass.clear(); Step::Closed }
        };
    }
    fn key(&mut self, k: K) {
        let enter = matches!(k, K::Enter | K::KpEnter);
        if self.error.is_some() { if enter || k == K::Escape { self.error = None; } return; }
        match (&mut self.step, k) {
            (Step::Closed, _) if enter => self.open_form(),
            (Step::Closed, K::Escape) => mq::window::order_quit(),
            (Step::Form, K::Escape) if self.list => self.list = false,
            (Step::Create(..), _) => self.creator_key(k),
            (Step::Form | Step::Select(..), K::Escape) => self.back_out(),
            // the question's default is No
            (Step::Select(a), _) if a.ask => if enter { a.ask = false },
            (Step::Select(a), K::Up) => a.sel = a.sel.saturating_sub(1),
            (Step::Select(a), K::Down) => a.sel = (a.sel + 1).min(a.chars.len().saturating_sub(1)),
            (Step::Select(..), _) if enter => self.submit(),
            (Step::Form, K::Tab) => self.field = (self.field + 1) % if self.ask_server { 3 } else { 2 },
            (Step::Form, K::Backspace) => { match self.field { 0 => self.name.pop(), 1 => self.pass.pop(), _ => self.server.pop() }; }
            (Step::Form, _) if enter => self.submit(),
            _ => {}
        }
    }
    fn typed(&mut self, c: char) {
        if c.is_control() || !c.is_ascii() || self.error.is_some() { return; }
        if matches!(self.step, Step::Create(..)) { return self.creator_typed(c); }
        let t = match self.step { Step::Form if self.field == 0 => &mut self.name, Step::Form if self.field == 1 => &mut self.pass, Step::Form => &mut self.server, _ => return };
        if t.len() < 30 { t.push(c); }
    }
    fn tick(&mut self) {
        if matches!(self.step, Step::Create(..)) { self.tick_creator(); }
        match &mut self.step {
            Step::Connecting(rx) => match rx.try_recv() {
                Ok(Ok((conn, (mut chars, motd)))) => {
                    let name = self.name.trim().to_string();
                    self.names.retain(|n| !n.eq_ignore_ascii_case(&name)); self.names.insert(0, name); self.names.truncate(MAX_NAMES); store(&self.names);
                    // charpick.c: by name, the free slots last in the server's order
                    chars.sort_by_key(|c| (free(c.2), if free(c.2) { String::new() } else { c.1.to_lowercase() }));
                    self.step = Step::Select(Account { conn, chars, motd, sel: 0, ask: false });
                }
                Ok(Err(e)) => self.fail_back(e),
                Err(mpsc::TryRecvError::Disconnected) => self.fail_back("The login stopped unexpectedly.".into()),
                Err(mpsc::TryRecvError::Empty) => {}
            },
            Step::Entering(g, since) => {
                if let Err(e) = g.pump(Duration::from_millis(1)) { self.fail_back(e); }
                else if g.in_room {
                    let Step::Entering(mut g, _) = std::mem::replace(&mut self.step, Step::Closed) else { return };
                    self.last_pass = std::mem::take(&mut self.pass);
                    // the creator's Skip the tutorial: sent once, as the new character first enters
                    if let Some(city) = self.city.take() { let _ = crate::friends::command(&mut g.conn, &format!("start {city}")); }
                    match App::new(&mut *self.ctx, &self.assets, *g, None) { Ok(a) => self.step = Step::Playing(Box::new(a)), Err(e) => fail(&e) }
                } else if since.elapsed() > Duration::from_secs(20) { self.fail_back("The server did not let the character into the world.".into()); }
            }
            Step::Playing(app) => {
                app.update();
                if let Some(p) = app.ui.new_password.take() { self.last_pass = p; }
                if let Some(e) = app.lost.take() {
                    if self.direct { fail(&e); }
                    self.leave(); self.error = Some(format!("Disconnected: {e}"));
                } else if app.ui.quit { mq::window::order_quit(); }
                else if app.ui.switch {
                    // back to the character list: log the character off and log in again with what we logged in with
                    app.ui.switch = false;
                    if self.direct { app.ui.note("This game was started straight into a character.".into()); return; }
                    let _ = app.g.conn.send(&[P::BP_REQ_QUIT as u8]);
                    let p = self.last_pass.clone(); self.leave(); self.open_form(); self.pass = p; self.submit();
                }
                else if app.ui.log_off {
                    let _ = app.g.conn.send(&[P::BP_REQ_QUIT as u8]);
                    if self.direct { mq::window::order_quit(); } else { self.leave(); }
                }
            }
            _ => {}
        }
    }
    fn leave(&mut self) { self.last_pass.clear(); crate::audio::stop_sounds(); crate::audio::music(SPLASH_MUSIC, 1.0); mq::window::set_cursor_grab(false); mq::window::show_mouse(true); self.step = Step::Closed; }
    fn frame(fb: &mut Fb, b: [i32; 4], fill: u32) { fb.frame(b, fill) }
    fn centred(fb: &mut Fb, b: [i32; 4], s: &str, c: u32) { fb.text(b[0] + (b[2] - gfx::width(s)) / 2, b[1] + (b[3] - 8) / 2, s, c); }
    fn heading(fb: &mut Fb, b: [i32; 4], s: &str) { fb.title(b[0] + (b[2] - gfx::title_width(s)) / 2, b[1] + (b[3] - 8) / 2, s, GOLD); }
    fn button(&mut self, b: [i32; 4], label: &str, hit: Hit, on: bool) {
        Self::frame(&mut self.fb, b, SLOT); Self::centred(&mut self.fb, b, label, if on { GOLD } else { DIM });
        if on { self.hits.push((b, hit)); }
    }
    fn paragraph(fb: &mut Fb, x: i32, y: i32, width: i32, text: &str) {
        for (i, line) in gfx::wrap(text, width).iter().enumerate() { fb.text(x, y + i as i32 * 15, line, TEXT); }
    }
    fn input(&mut self, b: [i32; 4], text: &str, focus: bool, hit: Hit) {
        Self::frame(&mut self.fb, b, SLOT);
        let s: String = format!("{text}{}", if focus { "_" } else { "" });
        self.fb.text(b[0] + 6, b[1] + (b[3] - 8) / 2, gfx::tail(&s, b[2] - 36), TEXT); self.hits.push((b, hit));
    }
    /// the splash picture filling the window, a little darker, and the logo at the top; made once per window size
    fn backdrop(&mut self, w: usize, h: usize) {
        if !matches!(&self.back, Some((_, a, b)) if (*a, *b) == (w, h)) {
            let mut fb = Fb::new(w, h); fb.px.fill(0xff000000);
            // the original splash (the troll) only when there is no slideshow; otherwise black until the first picture is read
            if let Some(p) = self.splash.as_ref().filter(|_| !self.slides.any()) { fb = slides::cover(p, w, h); }
            self.back = Some((fb, w, h));
        }
        if (self.fb.w, self.fb.h) != (w, h) { self.fb = Fb::new(w, h); }
        if !self.slides.draw(&mut self.fb) { self.fb.px.copy_from_slice(&self.back.as_ref().unwrap().0.px); }
        let fb = &mut self.fb;
        {
            if let Some(p) = &self.logo {
                let k = ((h as f32 * 0.38).max(140.0) / p.h as f32).min((w as f32 - 32.0) / p.w as f32);
                let (lw, lh) = ((p.w as f32 * k) as usize, (p.h as f32 * k) as usize);
                let (x0, y0) = ((w.saturating_sub(lw)) / 2, (h * 6 / 100).max(24));
                for y in 0..lh.min(h.saturating_sub(y0)) { for x in 0..lw.min(w) {
                    let i = ((y as f32 / k) as usize * p.w + (x as f32 / k) as usize) * 4; let a = p.rgba[i + 3] as u32;
                    let d = &mut fb.px[(y0 + y) * w + x0 + x];
                    let mix = |s: u8, sh: u32| ((s as u32 * a + ((*d >> sh) & 255) * (255 - a)) / 255) << sh;
                    *d = 0xff000000 | mix(p.rgba[i], 16) | mix(p.rgba[i + 1], 8) | mix(p.rgba[i + 2], 0);
                } }
            }
        }
    }
    fn draw_screen(&mut self) {
        let (w, h) = mq::window::screen_size(); let (w, h) = (w as usize, h as usize);
        if w == 0 || h == 0 { return; }
        self.backdrop(w, h); self.hits.clear();
        let (sw, sh) = (w as i32, h as i32);
        let message = |s: &mut Self, text: &str| {
            let b = [(sw - 300) / 2, sh / 2 - 35, 300, 70];
            Self::frame(&mut s.fb, b, PANEL); Self::centred(&mut s.fb, b, text, TEXT);
        };
        match self.step {
            Step::Closed => self.button([(sw - 220) / 2, sh - 100, 220, 48], "Log in", Hit::Open, true),
            Step::Connecting(_) => message(self, "Connecting..."),
            Step::Entering(..) => message(self, "Entering the world..."),
            Step::Select(ref a) => {
                let (chars, sel, ask, motd) = (a.chars.clone(), a.sel, a.ask, if a.motd == "<Default>" { String::new() } else { a.motd.clone() });
                let b = [(sw - 500) / 2, (sh - 400) / 2, 500, 400];
                Self::frame(&mut self.fb, b, PANEL); self.hits.push((b, Hit::Panel));
                let (x, y) = (b[0], b[1]);
                Self::heading(&mut self.fb, [x, y + 8, 500, 16], "Select character");
                Self::frame(&mut self.fb, [x + 20, y + 40, 330, 150], SLOT);
                let first = sel.saturating_sub(5);
                for (row, (i, c)) in chars.iter().enumerate().skip(first).take(6).enumerate() {
                    let r = [x + 21, y + 41 + row as i32 * 24, 328, 24];
                    if i == sel { self.fb.rect(r[0], r[1], r[2], r[3], 0xff3c5a7a); }
                    let label = match c.2 { 0 => c.1.clone(), 2 => format!("{} (other class mode)", c.1), _ => "<New character>".into() };
                    self.fb.text(r[0] + 8, r[1] + 8, &label, if c.2 == 2 { DIM } else { TEXT }); self.hits.push((r, Hit::Row(i)));
                }
                let on = chars.get(sel).map_or(false, |c| c.2 != 2);
                self.button([x + 370, y + 40, 110, 30], "OK", Hit::Ok, on);
                self.button([x + 370, y + 80, 110, 30], "Log off", Hit::Close, true);
                self.fb.title(x + 20, y + 206, "Message of the day", GOLD);
                Self::frame(&mut self.fb, [x + 20, y + 224, 460, 156], SLOT);
                Self::paragraph(&mut self.fb, x + 30, y + 236, 440, &motd);
                if ask {
                    self.hits.clear();
                    let b = [(sw - 390) / 2, sh / 2 - 60, 390, 120];
                    Self::frame(&mut self.fb, b, PANEL); self.hits.push((b, Hit::Panel));
                    Self::centred(&mut self.fb, [b[0], b[1] + 24, b[2], 16], "Are you sure you want to disconnect?", TEXT);
                    self.button([b[0] + 65, b[1] + 66, 120, 32], "Yes", Hit::LogOff(true), true);
                    self.button([b[0] + 205, b[1] + 66, 120, 32], "No", Hit::LogOff(false), true);
                }
            }
            Step::Create(..) => self.draw_creator(sw, sh),
            Step::Form => {
                let ex = if self.ask_server { 40 } else { 0 }; let b = [(sw - 500) / 2, (sh - 330 - ex) / 2, 500, 330 + ex];
                Self::frame(&mut self.fb, b, PANEL); self.hits.push((b, Hit::Panel));
                let (x, y) = (b[0], b[1]);
                Self::heading(&mut self.fb, [x, y + 8, 500, 16], "Login");
                self.fb.text(x + 480, y + 12, "x", DIM); self.hits.push(([x + 464, y, 36, 32], Hit::Close));
                Self::paragraph(&mut self.fb, x + 20, y + 40, 456, "To play you need an account on the server you join. Accounts are made by whoever runs that server.");
                Self::frame(&mut self.fb, [x + 14, y + 80, 472, 72], PANEL);
                self.fb.title(x + 26, y + 90, "No account yet?", GOLD);
                Self::paragraph(&mut self.fb, x + 26, y + 110, 440, "Ask the person running the server to make one for you in the launcher's Accounts tab.");
                Self::frame(&mut self.fb, [x + 14, y + 162, 472, 154 + ex], PANEL);
                self.fb.title(x + 26, y + 174, "Enter Your Account Information", GOLD);
                self.fb.text(x + 26, y + 207, "Login name:", TEXT);
                let name = self.name.clone(); self.input([x + 130, y + 197, 340, 28], &name, self.field == 0, Hit::Name);
                if !self.names.is_empty() { let a = [x + 442, y + 197, 28, 28]; Self::centred(&mut self.fb, a, "v", DIM); self.hits.push((a, Hit::List)); }
                self.fb.text(x + 26, y + 243, "Password:", TEXT);
                let dots = "*".repeat(self.pass.len()); self.input([x + 130, y + 233, 340, 28], &dots, self.field == 1, Hit::Pass);
                let mut yy = y + 274;
                if self.ask_server { self.fb.text(x + 26, y + 279, "Server:", TEXT); let sv = self.server.clone(); self.input([x + 130, y + 269, 340, 28], &sv, self.field == 2, Hit::Server); if self.server.is_empty() { self.fb.text(x + 138, y + 279, "address or address:port", DIM); } yy += 40; }
                let on = !self.name.trim().is_empty() && !self.pass.is_empty() && (!self.ask_server || !self.server.trim().is_empty()); self.button([x + 290, yy, 180, 30], "Log In", Hit::Ok, on);
                if self.list {
                    for (i, n) in self.names.clone().into_iter().enumerate() {
                        let r = [x + 130, y + 225 + i as i32 * 24, 340, 24];
                        Self::frame(&mut self.fb, r, SLOT); self.fb.text(r[0] + 6, r[1] + 8, &n, TEXT); self.hits.push((r, Hit::Pick(i)));
                        let f = [r[0] + 312, r[1], 28, 24]; Self::centred(&mut self.fb, f, "x", DIM); self.hits.push((f, Hit::Forget(i)));
                    }
                }
            }
            Step::Playing(_) => {}
        }
        let (m, s) = crate::audio::switches();
        self.button([sw - 130, 8, 122, 28], if m || s { "Sound: on" } else { "Sound: off" }, Hit::Audio, true);
        self.button([sw - 210, 42, 202, 28], &format!("Font: {}", gfx::STYLES[gfx::style()]), Hit::Font, true);
        self.button([sw - 210, 76, 202, 28], &format!("Windows: {}", gfx::LOOKS[gfx::look()]), Hit::Look, true);
        if let Some(e) = self.error.clone() {
            self.hits.clear();
            let b = [(sw - 440) / 2, sh / 2 - 65, 440, 130];
            Self::frame(&mut self.fb, b, PANEL); self.hits.push((b, Hit::Panel));
            Self::paragraph(&mut self.fb, b[0] + 20, b[1] + 26, 400, &e);
            self.button([b[0] + 160, b[1] + 84, 120, 30], "OK", Hit::Dismiss, true);
        }
        let ctx = &mut *self.ctx;
        let rgba: Vec<u8> = self.fb.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]).collect();
        if !matches!(&self.quad, Some((_, _, a, b)) if (*a, *b) == (w, h)) {
            let shader = ctx.new_shader(mq::ShaderSource::Glsl { vertex: render::UI_VERT, fragment: render::UI_FRAG }, mq::ShaderMeta { images: vec!["tex".into()], uniforms: mq::UniformBlockLayout { uniforms: vec![] } }).unwrap_or_else(|e| fail(&e.to_string()));
            let pipe = ctx.new_pipeline(&[mq::BufferLayout::default()], &[mq::VertexAttribute::new("pos", mq::VertexFormat::Float2)], shader, Default::default());
            if let Some((_, b, _, _)) = self.quad.take() { ctx.delete_texture(b.images[0]); ctx.delete_buffer(b.vertex_buffers[0]); ctx.delete_buffer(b.index_buffer); }
            let quad: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
            let tex = ctx.new_texture_from_data_and_format(&rgba, mq::TextureParams { width: w as u32, height: h as u32, min_filter: mq::FilterMode::Nearest, mag_filter: mq::FilterMode::Nearest, ..Default::default() });
            let bind = mq::Bindings { vertex_buffers: vec![ctx.new_buffer(mq::BufferType::VertexBuffer, mq::BufferUsage::Immutable, mq::BufferSource::slice(&quad))], index_buffer: ctx.new_buffer(mq::BufferType::IndexBuffer, mq::BufferUsage::Immutable, mq::BufferSource::slice(&[0u32, 1, 2, 0, 2, 3])), images: vec![tex] };
            self.quad = Some((pipe, bind, w, h));
        }
        let (pipe, bind, _, _) = self.quad.as_ref().unwrap();
        ctx.texture_update(bind.images[0], &rgba);
        ctx.begin_default_pass(mq::PassAction::clear_color(0.0, 0.0, 0.0, 1.0));
        ctx.apply_pipeline(pipe); ctx.apply_bindings(bind); ctx.draw(0, 6, 1);
        ctx.end_render_pass(); ctx.commit_frame();
    }
}
fn fail(e: &str) -> ! { eprintln!("{e}"); std::process::exit(1) }
impl mq::EventHandler for Shell {
    fn update(&mut self) { self.tick(); }
    fn draw(&mut self) {
        if let Step::Playing(app) = &mut self.step { app.draw(&mut *self.ctx); } else { self.draw_screen(); }
    }
    fn mouse_button_down_event(&mut self, b: mq::MouseButton, x: f32, y: f32) {
        if let Step::Playing(app) = &mut self.step { app.mouse_button_down_event(b, x, y); } else if b == mq::MouseButton::Left { self.click(x, y); }
    }
    fn mouse_button_up_event(&mut self, b: mq::MouseButton, x: f32, y: f32) { if let Step::Playing(app) = &mut self.step { app.mouse_button_up_event(b, x, y); } }
    fn mouse_motion_event(&mut self, x: f32, y: f32) { if let Step::Playing(app) = &mut self.step { app.mouse_motion_event(x, y); } }
    fn mouse_wheel_event(&mut self, x: f32, y: f32) { if let Step::Playing(app) = &mut self.step { app.mouse_wheel_event(x, y); } }
    fn raw_mouse_motion(&mut self, x: f32, y: f32) { if let Step::Playing(app) = &mut self.step { app.raw_mouse_motion(x, y); } }
    fn char_event(&mut self, c: char, m: mq::KeyMods, r: bool) { if let Step::Playing(app) = &mut self.step { app.char_event(c, m, r); } else { self.typed(c); } }
    fn key_up_event(&mut self, k: K, m: mq::KeyMods) { if let Step::Playing(app) = &mut self.step { app.key_up_event(k, m); } }
    fn key_down_event(&mut self, k: K, m: mq::KeyMods, repeat: bool) {
        if let Step::Playing(app) = &mut self.step { app.key_down_event(k, m, repeat); } else if !repeat || k == K::Backspace { self.key(k); }
    }
    fn quit_requested_event(&mut self) { if let Step::Playing(app) = &mut self.step { let _ = app.g.conn.send(&[P::BP_REQ_QUIT as u8]); } }
}
