// Prime Rust client (headless and window). Talks the game's own TCP protocol directly (no gateway); std + miniquad (OpenGL window) + fontdue for text.
// --window without --user opens the login screen (login.rs); with --user it goes straight into the game (test scripts).
// Usage: prime_rust_client --addr 127.0.0.1:5962 --user NAME --pass PW --character NAME --rsc DIR --rooms DIR [--secret S]
//   parse .bgf/.roo files and print a hash of each: --formats FILE...   room changes on .roo files, hashed: --live FILE...
//   I = inventory, stats, spells and skills; left click targets, a short right click examines, right click an NPC for Buy/Sell/Deposit/Use, double click a lever to use it, or a chest to look inside. G or F picks up, P (inventory open) or `put` stores things in a chest, E attacks the target, ] [ pick the next/previous enemy. Chat commands: tell NAME TEXT, broadcast, yell, emote, tellguild, who, buy, offer, deposit [N], withdraw [N], balance.
//   headless: [--say TEXT] [--walk ANGLE,SECS] [--secs N]     window: --window --assets DIR     one picture of the 3D view: --shot FILE.png --assets DIR [--angle N] [--pitch RADIANS]
// Window keys are bindings (settings.rs, the web client's defaults), changed in the menu under Configuration; O = Preferences. Esc closes what is open.
#[path = "../../prime_rust/src/proto_gen.rs"]
mod proto_gen;
#[path = "../../prime_rust/src/room.rs"]
mod room;
#[path = "../../prime_rust/src/rng.rs"]
#[allow(dead_code)]
mod rng;
#[path = "../../prime_rust/src/path.rs"]
#[allow(dead_code)]
mod path;
mod prof; mod arena; mod arena_show; mod chess; mod audio; mod critters; mod nature; mod ambient_sounds; mod flyers; mod mail; mod news; mod effects; mod profanity; mod settings; mod follow; mod formats; mod friends; mod game; mod group; mod guild; mod pets; mod quests; mod gfx; mod live; mod login; mod render; mod ui;
use miniquad as mq; mod net; mod wire;
use std::time::{Duration, Instant};

fn arg(a: &[String], k: &str) -> Option<String> { a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).cloned() }

// per raw mouse count, 0.03 degrees both ways (CS2's default is 0.028, Valorant's 0.035); turning is in 4096ths of a circle, pitch in radians
const MOUSE_TURN: f64 = 0.03 * 4096.0 / 360.0; const MOUSE_PITCH: f32 = 0.03 * std::f32::consts::PI / 180.0;
struct App { eat: bool, fps: (Instant, u32, u32), lost: Option<String>, ui: ui::Ui, g: game::Game, view: render::Renderer, fb: gfx::Fb, typing: Option<String>, draft: String, looking: bool, press: Option<(f32, f32, Instant, f32)>, keys: std::collections::HashSet<mq::KeyCode>, shot: Option<String>, frames: u32, last: Instant }
impl App {
    fn new(ctx: &mut dyn mq::RenderingBackend, assets: &str, g: game::Game, shot: Option<String>) -> Result<App, String> {
        profanity::set_assets(assets);
        Ok(App { eat: false, fps: (Instant::now(), 0, 0), lost: None, ui: ui::Ui::new(assets)?, view: render::Renderer::new(ctx, assets)?, g: { let mut g = g; g.follow.set_assets(assets); g.quests.set_assets(assets); g.land = critters::Land::load(assets); g }, fb: gfx::Fb::new(960, 640), typing: None, draft: String::new(), looking: false, press: None, keys: Default::default(), shot, frames: 0, last: Instant::now() })
    }
    fn check(&mut self, r: Result<(), String>) { if let Err(e) = r { self.lost.get_or_insert(e); } }

    fn update(&mut self) {
        let r = self.g.pump(Duration::from_millis(1)); self.check(r);
        let dt = self.last.elapsed().as_secs_f32().min(0.1); self.last = Instant::now();
        self.eat = false;
        let free = self.typing.is_none() && !self.ui.wants_keys();
        let s = settings::get().clone();
        let held = |a: &str| (free && s.held(a, &self.keys)) as i32;
        let mut i = game::Input { forward: held("forward") - held("backward"), strafe: held("strafeRight") - held("strafeLeft"),
            turn: held("turnRight") - held("turnLeft"), run: (held("run") == 1) != s.on("alwaysRun") };
        // on the full map the keys are the map's directions: we turn to face that way and walk (gameScene.ts mapMode)
        if self.ui.map_open() && !self.g.resting {
            let (north, east) = (i.forward, (held("strafeRight") + held("turnRight") - held("strafeLeft") - held("turnLeft")).clamp(-1, 1));
            if north != 0 || east != 0 {
                let facing = ((-north as f64).atan2(east as f64) * 4096.0 / std::f64::consts::TAU).round();
                self.g.turn_by((facing - self.g.angle as f64 + 6144.0).rem_euclid(4096.0) - 2048.0);
            }
            i = game::Input { forward: (north != 0 || east != 0) as i32, run: i.run, ..Default::default() };
        }
        if !self.ui.map_open() && !self.g.resting {
            if let Some(turn) = self.view.outside.steer(i.forward, i.strafe, self.g.angle) { self.g.turn_by(turn); (i.forward, i.strafe) = (1, 0); }
        }
        let attacking = held("attack") == 1;
        let look = (held("lookUp") - held("lookDown")) as f32 * 1.2 * dt;
        self.view.pitch = self.view.outside.tilt(self.view.pitch, look);
        let i = match self.g.follow_input(i) { Ok(i) => i, Err(e) => { self.check(Err(e)); game::Input::default() } };
        let r = self.g.update(i); self.check(r);
        self.g.update_pets();
        self.g.update_show();
        self.g.update_critters();
        self.g.update_nature();
        self.g.update_flyers();
        self.g.update_ambient_sounds();
        self.g.update_effects(dt as f64 * 1000.0);
        let r = self.ui.tick(&mut self.g); self.check(r);
        audio::listener(self.g.x, self.g.y, self.g.angle);
        if attacking { let r = self.ui.attack(&mut self.g, self.view.picks()); self.check(r); }
    }
    /// what a key or mouse button is bound to, done; true = something was
    fn bound(&mut self, code: &str, x: f32, y: f32) -> bool {
        let (alt, ctrl) = settings::mods(&self.keys);
        let acts: Vec<String> = settings::get().actions(code, alt, ctrl).into_iter().map(String::from).collect();
        for a in &acts {
            let r = match a.as_str() {
                "chat" => { self.typing = Some(String::new()); self.eat = true; Ok(()) }
                "tell" | "yell" | "broadcast" | "emote" => { self.typing = Some(format!("{a} ")); self.eat = true; Ok(()) }
                // intrface.c MainTab: the view, the inventory, the chat line, round; with Shift the other way
                "tabForward" | "tabBackward" => {
                    if a == "tabBackward" || self.keys.contains(&mq::KeyCode::LeftShift) || self.keys.contains(&mq::KeyCode::RightShift) { self.typing = Some(std::mem::take(&mut self.draft)); Ok(()) }
                    else { self.ui.focus_bag(&mut self.g) }
                }
                "go" => self.g.unfollow("you used an exit yourself").and_then(|_| self.g.go()),
                "lookStraight" => { self.view.pitch = self.view.outside.straight(); Ok(()) }
                "cameraView" => { let n = self.view.outside.cycle(self.g.angle, &mut self.view.pitch); self.ui.note(n.into()); Ok(()) }
                "flip" => { self.g.turn_by(2048.0); Ok(()) }
                _ => self.ui.action(a, x, y, &mut self.g, self.view.picks()),
            };
            self.check(r);
        }
        !acts.is_empty()
    }
    // right button held = mouse look, as in the web client
    fn mouse_button_down_event(&mut self, b: mq::MouseButton, x: f32, y: f32) {
        self.ui.stir();
        if self.ui.options_mouse(b, &self.keys) { return; }
        match b {
            mq::MouseButton::Left if self.ui.covers(x, y) || self.ui.click_is_ours() => { let r = self.ui.click(x, y, &mut self.g, self.view.picks()); self.check(r); }
            mq::MouseButton::Right if self.ui.covers(x, y) => { let r = self.ui.right_click(x, y, &mut self.g, self.view.picks()); self.check(r); }
            mq::MouseButton::Right => { self.looking = true; self.press = Some((x, y, Instant::now(), 0.0)); mq::window::set_cursor_grab(true); mq::window::show_mouse(false); }
            b => if let Some(c) = settings::mouse_code(b) { self.bound(c, x, y); },
        }
    }
    fn mouse_motion_event(&mut self, x: f32, y: f32) { self.ui.moved(x, y); }
    fn mouse_button_up_event(&mut self, b: mq::MouseButton, x: f32, y: f32) {
        if b == mq::MouseButton::Left { let r = self.ui.release(x, y, &mut self.g, self.view.picks()); self.check(r); }
        if b != mq::MouseButton::Right || !self.looking { return; }
        self.looking = false; mq::window::set_cursor_grab(false); mq::window::show_mouse(true);
        // the right button looks around; pressed and let go on the spot, it examines
        if let Some((x, y, t, moved)) = self.press.take() {
            if moved < 6.0 && t.elapsed() < Duration::from_millis(400) { self.bound("Mouse1", x, y); }
            // after looking around, the pointer comes back in the middle
            else { let (w, h) = mq::window::screen_size(); mq::window::set_cursor_position(w as i32 / 2, h as i32 / 2); }
        }
    }
    fn mouse_wheel_event(&mut self, _: f32, y: f32) {
        let p = self.ui.pointer();
        if self.ui.covers(p.0, p.1) || self.ui.map_open() { return self.ui.wheel(y, &self.g); }
        if y != 0.0 { if let Some(n) = self.view.outside.wheel(y < 0.0, self.g.angle, &mut self.view.pitch) { self.ui.note(n.into()); } }
    }
    fn raw_mouse_motion(&mut self, dx: f32, dy: f32) {
        if !self.looking { return; }
        if let Some(p) = self.press.as_mut() { p.3 += dx.abs() + dy.abs(); }
        let s = settings::get();
        let (sx, sy) = (s.num("mouseXScale"), s.num("mouseYScale") * if s.on("invertMouse") { -1 } else { 1 }); drop(s);
        let turn = dx as f64 * MOUSE_TURN * sx as f64 / 15.0;
        if !self.view.outside.orbit(turn) {
            if self.press.map_or(false, |p| p.3 >= 6.0) { let r = self.g.unfollow("you turned"); self.check(r); }
            self.g.turn_by(turn);
        }
        self.view.pitch = self.view.outside.tilt(self.view.pitch, -dy * MOUSE_PITCH * sy as f32 / 15.0);
    }
    fn draw(&mut self, ctx: &mut dyn mq::RenderingBackend) {
        prof::begin();
        let (w, h) = mq::window::screen_size(); let (w, h) = (w as usize, h as usize);
        if (self.fb.w, self.fb.h) != (w, h) { self.fb = gfx::Fb::new(w, h); }
        self.fb.px.fill(0);
        self.ui.set_typing(self.typing.as_deref());
        self.view.set_target(self.ui.target());
        self.fps.1 += 1;
        if self.fps.0.elapsed() >= Duration::from_secs(1) { self.fps = (Instant::now(), 0, self.fps.1); }
        let (ui, fps) = (&mut self.ui, self.fps.2);
        self.view.draw(ctx, &mut self.g, &mut self.fb, |fb, g| {
            if settings::on("showFps") && !ui.hidden() { let s = format!("{fps} FPS"); fb.text(fb.w as i32 - 40 - gfx::width(&s), 5, &s, 0xffb0a890); }
            ui.draw(fb, g)
        });
        self.frames += 1;
        if let Some(f) = self.shot.clone().filter(|_| self.frames == 5) {
            let mut raw = vec![0u8; w * h * 4];
            unsafe { mq::gl::glReadPixels(0, 0, w as i32, h as i32, mq::gl::GL_RGBA, mq::gl::GL_UNSIGNED_BYTE, raw.as_mut_ptr() as *mut _); }
            for y in 0..h { for x in 0..w { let i = ((h - 1 - y) * w + x) * 4; self.fb.px[y * w + x] = (raw[i] as u32) << 16 | (raw[i + 1] as u32) << 8 | raw[i + 2] as u32; } }
            let r = std::fs::write(&f, self.fb.png()).map_err(|e| e.to_string()); self.check(r);
            println!("picture written to {f}");
            let r = self.g.conn.send(&[proto_gen::BP_REQ_QUIT as u8]); self.check(r); std::process::exit(0);
        }
        ctx.commit_frame();
        prof::mark(10); prof::end(w, h);
    }
    fn char_event(&mut self, c: char, _: mq::KeyMods, _: bool) {
        // the letter of the key that just opened the chat line is not part of the line
        if std::mem::take(&mut self.eat) || c.is_control() { return; }
        self.ui.typed(c);
        if let Some(t) = self.typing.as_mut() { t.push(c); }
        else if settings::on("typeToChat") && !self.ui.wants_keys() && !self.ui.bag_owns(mq::KeyCode::Tab) { self.typing = Some(c.to_string()); }
    }
    fn key_up_event(&mut self, k: mq::KeyCode, _: mq::KeyMods) { self.keys.remove(&k); self.ui.options_key_up(k); }
    fn key_down_event(&mut self, k: mq::KeyCode, _: mq::KeyMods, repeat: bool) {
        use mq::KeyCode as K;
        self.ui.stir();
        let shift = self.keys.contains(&K::LeftShift) || self.keys.contains(&K::RightShift);
        if self.typing.is_none() && self.ui.bag_owns(k) {
            match self.ui.bag_key(k, shift, repeat, &mut self.g) { Ok(true) => self.typing = Some(std::mem::take(&mut self.draft)), Ok(false) => {}, Err(e) => self.check(Err(e)) }
            return;
        }
        self.keys.insert(k);
        if k == K::Tab && !repeat {
            // textin.c: Tab to the view, Shift+Tab to the inventory; the line waits
            if let Some(t) = self.typing.take() {
                self.draft = t;
                if shift { let r = self.ui.focus_bag(&mut self.g); self.check(r); }
                return;
            }
        }
        if let Some(t) = self.typing.as_mut() {
            match k {
                K::Backspace => { t.pop(); }
                K::Escape => self.typing = None,
                K::Enter | K::KpEnter if !repeat => { let line = self.typing.take().unwrap(); if !line.is_empty() { let r = self.ui.entered(&line, &mut self.g); self.check(r); } }
                _ => {}
            }
        } else if !repeat {
            match self.ui.key(k, &self.keys, &mut self.g) { Ok(true) => return, Ok(false) => {}, Err(e) => return self.check(Err(e)) }
            let (x, y) = self.ui.pointer();
            let code = settings::key_code(k);
            if self.bound(&code, x, y) || settings::mods(&self.keys) != (false, false) || self.ui.wants_keys() { return; }
            if let Some(n) = code.strip_prefix('F').and_then(|n| n.parse::<usize>().ok()).filter(|n| (1..=12).contains(n)) {
                match self.ui.hotkey(n, &mut self.g) { Ok(Some(line)) => self.typing = Some(line), Ok(None) => {}, Err(e) => self.check(Err(e)) }
            }
        }
    }
}

fn main() -> Result<(), String> {
    let a: Vec<String> = std::env::args().collect();
    if let Some(i) = a.iter().position(|x| x == "--formats") { for f in &a[i + 1..] { println!("{}", formats::check(f)); } return Ok(()); }
    if let Some(i) = a.iter().position(|x| x == "--live") { for f in &a[i + 1..] { println!("{}", live::check(f)); } return Ok(()); }
    if let Some(i) = a.iter().position(|x| x == "--sprites") { return render::sprites::check(&a[i + 1], &a[i + 2..]); }
    let login_screen_ask = arg(&a, "--addr").is_none();   // the login screen then looks for a local server or asks for one
    let addr = arg(&a, "--addr").unwrap_or("127.0.0.1:5962".into());
    let (user, pass, want) = (arg(&a, "--user"), arg(&a, "--pass").unwrap_or_default(), arg(&a, "--character").unwrap_or_default());
    let secret = arg(&a, "--secret").unwrap_or("prime-secret".into());
    let rsc = net::load_rsc(&arg(&a, "--rsc").unwrap_or("rsc".into()));
    let rooms = arg(&a, "--rooms").unwrap_or("rooms".into());
    let secs: f64 = arg(&a, "--secs").and_then(|s| s.parse().ok()).unwrap_or(4.0);
    let assets = arg(&a, "--assets").unwrap_or("assets".into());
    let shot = arg(&a, "--shot"); let window = has(&a, "--window") || shot.is_some();
    // before logging in: the room's music comes with the first packets
    if window { audio::start(&assets); gfx::init(&assets); }
    let conf = || {
        let mut c = mq::conf::Conf { window_title: "Meridian 59 Prime (Rust client)".into(), window_width: std::env::var("PRIME_SIZE").ok().and_then(|s| s.split_once('x').and_then(|(w, h)| w.parse().ok().zip(h.parse().ok()))).map_or(960, |s: (i32, i32)| s.0), window_height: std::env::var("PRIME_SIZE").ok().and_then(|s| s.split_once('x').and_then(|(w, h)| w.parse().ok().zip(h.parse().ok()))).map_or(640, |s: (i32, i32)| s.1), ..Default::default() };
        c.platform.linux_backend = mq::conf::LinuxBackend::X11WithWaylandFallback; c
    };
    // a window without --user starts at the login screen
    if window && shot.is_none() && user.is_none() {
        mq::start(conf(), move || Box::new(login::Shell::new(assets, if login_screen_ask { String::new() } else { addr }, secret, rsc, rooms, None)));
        return Ok(());
    }
    let user = user.ok_or("without the login screen, give --user NAME --pass PASSWORD --character NAME")?;
    let mut conn = net::Conn::connect(&addr)?; conn.login(&user, &pass, &secret, &want, &rsc)?;
    let mut g = game::Game::new(conn, rsc.clone(), rooms.clone());
    // wait until the world is there
    let t0 = Instant::now(); while !g.in_room && t0.elapsed() < Duration::from_secs(10) { g.pump(Duration::from_millis(100))?; }
    if !g.in_room { return Err("never got room contents".into()); }
    println!("in {} at Kod row {} col {}, {} other things", g.room_file, wire::fine_to_kod(g.y), wire::fine_to_kod(g.x), g.things.len());

    if window {
        if let Some(ang) = arg(&a, "--angle").and_then(|v| v.parse().ok()) { g.angle = ang; }
        let pitch: f32 = arg(&a, "--pitch").and_then(|v| v.parse().ok()).unwrap_or(0.0);
        mq::start(conf(), move || Box::new(login::Shell::new(assets, addr, secret, rsc, rooms, Some((g, shot, pitch)))));
        return Ok(());
    }

    if let Some(t) = arg(&a, "--say") { g.say(&t)?; println!("said {t:?}"); }
    let walk: Option<(i32, f64)> = arg(&a, "--walk").and_then(|w| { let (x, y) = w.split_once(',')?; Some((x.parse().ok()?, y.parse().ok()?)) });
    let start = (g.x, g.y); let t1 = Instant::now();
    let total = walk.map_or(secs, |w| w.1);
    let (mut frames, mut moved, mut jump, mut at) = (0, 0, 0.0f64, start);
    while t1.elapsed().as_secs_f64() < total {
        g.pump(Duration::from_millis(1))?; if let Some((ang, _)) = walk { g.angle = ang; } g.update(game::Input { forward: walk.is_some() as i32, ..Default::default() })?;
        let d = (g.x - at.0).hypot(g.y - at.1); frames += 1; if d > 0.0 { moved += 1; jump = jump.max(d); } at = (g.x, g.y);
        std::thread::sleep(Duration::from_millis(15));
    }
    if walk.is_some() { println!("SMOOTH: moved on {moved} of {frames} frames, biggest jump {jump:.0} units (a square is 1024)"); }
    g.flush()?; g.pump(Duration::from_millis(400))?;
    if walk.is_some() { println!("WALK: {} moves sent, moved {:.2} squares, now Kod row {} col {}, server snap-backs {}, room now {}", g.moves_sent, ((g.x - start.0).powi(2) + (g.y - start.1).powi(2)).sqrt() / 1024.0, wire::fine_to_kod(g.y), wire::fine_to_kod(g.x), g.snaps, g.room_file); }
    for l in g.chat.iter().rev().take(8).rev() { println!("chat: {}", l.iter().map(|s| s.0.as_str()).collect::<String>()); }
    g.conn.send(&[proto_gen::BP_REQ_QUIT as u8])?; Ok(())
}
fn has(a: &[String], k: &str) -> bool { a.iter().any(|x| x == k) }
