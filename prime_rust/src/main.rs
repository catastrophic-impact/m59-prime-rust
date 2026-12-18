// prime_rust: the Rust core of the new Meridian 59 server (proof of concept, see devnotes/rust.md).
//   prime_rust lua [SCRIPT.lua] [SECONDS]                           step 2: embedded LuaJIT with hot reload
//   prime_rust boot --bof DIR --kodbase FILE [--rsc DIR] [--rooms DIR]       step 3: load the compiled game and create the four built-in objects
mod admin; mod save; mod bof; mod lua; mod net; mod proto_gen; mod path; mod rng; mod roo; mod room; mod show; mod vm;
use mlua::{Function, Lua, Table};
use std::time::{Duration, Instant, SystemTime};

fn load(lua: &Lua, path: &str) -> mlua::Result<Table> {
    let src = std::fs::read_to_string(path).map_err(mlua::Error::external)?;
    lua.load(&src).set_name(path).eval::<Table>()
}

fn lua_demo(args: &[String]) -> mlua::Result<()> {
    let path = args.get(0).map(String::as_str).unwrap_or("scripts/game.lua");
    let secs: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(10);
    let lua = unsafe { Lua::unsafe_new() };   // with the FFI library, like the script layer
    lua.globals().set("nested", lua.create_function(|_, f: Function| f.call::<String>(()))?)?;
    lua.globals().set("rust_add", lua.create_function(|_, (a, b): (i64, i64)| Ok(a + b))?)?;
    let mtime = |p: &str| std::fs::metadata(p).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
    let mut stamp = mtime(path);
    let mut game = load(&lua, path)?;
    println!("loaded {path}");
    let (start, mut n) = (Instant::now(), 0u32);
    while start.elapsed() < Duration::from_secs(secs) {
        let now = mtime(path);
        if now != stamp {
            stamp = now;
            match load(&lua, path) { Ok(g) => { game = g; println!("reloaded {path}"); } Err(e) => println!("NOT reloaded, the old version stays: {e}") }
        }
        let f: Function = game.get("on_tick")?;
        println!("{}", f.call::<String>(n)?);
        n += 1;
        std::thread::sleep(Duration::from_secs(1));
    }
    Ok(())
}

fn arg(args: &[String], name: &str) -> Option<String> { args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned() }

/// the class data: from --data FILE (made by gen_data.ts from the .kod sources; no compiled game) or, for the oracle runs, from the compiled game --bof DIR; --kodbase FILE gives the names either way
fn load_any(args: &[String]) -> Result<bof::Game, String> {
    let kodbase = arg(args, "--kodbase").ok_or("--kodbase FILE")?;
    match arg(args, "--data") { Some(d) => bof::load_data(&d, &kodbase), None => bof::load_game(&arg(args, "--bof").ok_or("--data FILE or --bof DIR")?, &kodbase) }
}
fn boot(args: &[String]) -> Result<(), String> {
    let t0 = Instant::now(); let game = load_any(args)?;
    println!("loaded {} classes in {} ms", game.classes.len(), t0.elapsed().as_millis());
    let mut vm = vm::Vm::new(game);
    if let Some(r) = arg(args, "--rsc") { vm.resources = roo::load_rsc(&r); println!("loaded {} resources", vm.resources.len()); }
    if let Some(r) = arg(args, "--rooms") { vm.rooms_dir = r; }
    vm.pathing.cache_dir = arg(args, "--pathcache").or_else(|| std::env::var("PATH_CACHE").ok());
    vm.diff = args.iter().any(|a| a == "--diff"); if args.iter().any(|a| a == "--profile") { lua::PROFILE.store(true, std::sync::atomic::Ordering::Relaxed); }
    if args.iter().any(|a| a == "--lua-first") { if let Some(f) = arg(args, "--lua") { vm.scripts = Some(lua::Scripts::load(&f, &vm.game)?); } }
    for (i, (name, class)) in [("System", 4), ("Settings", 35), ("RealTime", 36), ("EventEngine", 37)].iter().enumerate() {
        let before = vm.objects.len(); let t = Instant::now(); let id = vm.create_object(*class, &vec![]); vm.built_in[i] = id;
        println!("{name}: object {id}, created {} object(s) in {} ms", vm.objects.len() - before, t.elapsed().as_millis());
    }
    if args.iter().any(|a| a == "--doors") { for ri in 0..vm.rooms.len() { vm.ensure_doors(ri); for d in &vm.pathing.doors[&ri] { println!("door {ri} {} {} {} {}", d.row, d.col, d.lrow, d.lcol); } } }
    if vm.scripts.is_none() { if let Some(f) = arg(args, "--lua") { match lua::Scripts::load(&f, &vm.game) { Ok(sc) => { println!("scripts loaded: {f}"); vm.scripts = Some(sc); } Err(e) => return Err(format!("scripts: {e}")) } } }
    vm.diff = args.iter().any(|a| a == "--diff");
    if let Some(i) = args.iter().position(|a| a == "--diffall") {   // --diffall [CLASSPREFIX]: every handler of every class sent once on an instance (an existing one, else a new one), script vs compiled on the same state
        let pre = args.get(i + 1).filter(|x| !x.starts_with("--")).cloned().unwrap_or_default(); vm.diff = true;
        let mut ids: Vec<i32> = vm.game.classes.keys().copied().filter(|c| vm.game.classes[c].name.starts_with(&pre)).collect(); ids.sort();
        let (t, mut sent, mut made) = (Instant::now(), 0, 0);
        for c in ids {
            let mut msgs: Vec<i32> = vm.game.classes[&c].messages.keys().copied().collect(); msgs.sort();
            let have = vm.objects.iter().position(|o| o.class == c && !o.deleted).map(|x| x as i32);
            let obj = match have { Some(o) => o, None => { made += 1; vm.create_object(c, &vec![]) } };
            for m in msgs { if vm.obj(obj).is_none() { break; } vm.top_level(obj, m, &vec![]); sent += 1; }
            if sent % 2000 < 40 { eprintln!("  diffall: {sent} handlers sent, {made} objects made, {} s", t.elapsed().as_secs()); }
        }
        let (mut same, mut differ, mut keys) = (0, 0, 0); let mut bad: Vec<String> = vec![];
        for (k, (a, b, _)) in &vm.diff_stats { keys += 1; same += a; differ += b; if *b > 0 { bad.push(format!("{k}: same {a}, differ {b}")); } }
        bad.sort(); println!("diffall: {sent} handlers sent ({made} objects made) in {} s; {keys} distinct handlers compared, {same} same, {differ} differ", t.elapsed().as_secs()); for l in bad { println!("  DIFFERS {l}"); }
        for l in vm.log.iter().filter(|l| l.starts_with("difftest")) { println!("  {l}"); }
    }
    if let Some(secs) = arg(args, "--run").and_then(|v| v.parse::<i64>().ok()) {
        let gc_every: i64 = arg(args, "--gc").and_then(|v| v.parse().ok()).unwrap_or(0);
        if args.iter().any(|a| a == "--counts") { vm.counts = Some(Default::default()); } let (t, before, mut fired) = (Instant::now(), vm.objects.len(), 0);
        for ms in (1000..=secs * 1000).step_by(1000) { fired += vm.run_timers(ms); if gc_every > 0 && ms % (gc_every * 1000) == 0 { let (live, free) = vm.gc_lists(); println!("gc at {} s: {live} nodes live, {free} free", ms / 1000); } if let Some(mut sc) = vm.scripts.take() { if let Some(m) = sc.check_reload(&vm.game) { println!("{m}"); } vm.scripts = Some(sc); } }
        println!("ran {secs} s of game time in {} ms: {fired} timers fired, {} objects created", t.elapsed().as_millis(), vm.objects.len() - before);
        for (k, (same, differ, _)) in &vm.diff_stats { println!("  difftest {k}: compared {}, same {same}, differ {differ}", same + differ); }
        if let Some(c) = vm.counts.take() { let mut v: Vec<(String, u64)> = c.iter().map(|(k, n)| (format!("{}.{}", vm.game.classes[&k.0].name, vm.msg_name(k.1)), *n)).collect(); v.sort_by(|a, b| b.1.cmp(&a.1)); for (k, n) in v.iter().take(12) { println!("  {k}: {n}"); } }
    }
    if args.iter().any(|a| a == "--classes") { let mut h: std::collections::BTreeMap<String, usize> = Default::default(); for o in &vm.objects { *h.entry(vm.game.classes[&o.class].name.clone()).or_default() += 1; } for (k, n) in h { println!("class {k} {n}"); } }
    println!("objects {}, list nodes {}, strings {}, instructions {}, rooms loaded {}", vm.objects.len(), vm.lists.len(), vm.strings.len(), vm.statements, vm.rooms.len());
    if let Some(i) = args.iter().position(|a| a == "--send") { let (obj, msg) = (vm.built_in[args[i + 1].parse::<usize>().unwrap_or(0)], vm.msg_id_by_name(&args[i + 2]).unwrap_or(0)); let r = vm.top_level(obj, msg, &vec![]); println!("sent {} to object {obj}: returned tag {} data {}", args[i + 2], vm::tag(r), vm::data(r)); }   // run one message once (script tests)
    if args.iter().any(|a| a == "--profile") { for l in lua::profile_report(&vm) { println!("{l}"); } }
    if args.iter().any(|a| a == "--cost") { for l in vm.cost_lines(15) { println!("{l}"); } }
    for l in &vm.log { println!("  engine: {l}"); }
    let mut miss: Vec<_> = vm.missing.iter().collect(); miss.sort();
    for (f, (count, w)) in miss { println!("  MISSING built-in {f} x{count} (first in {w})"); }
    Ok(())
}

// walktest FILE.roo: floor heights on a grid and walk_ok on pseudo-random pairs; prints lines that prime_next/tools/walktest.ts prints too (diff them)
fn walktest(args: &[String]) -> Result<(), String> {
    let b = std::fs::read(args.get(0).ok_or("FILE.roo")?).map_err(|e| e.to_string())?; let room = room::parse(&b)?;
    let mut w = room::Walker::new(&room, vec![]);
    let (mx, my) = (room.max_x as i64, room.max_y as i64);
    let mut y = 256; while y < my { let mut x = 256; while x < mx { match room.floor_base(x as f64, y as f64) { Some(f) => println!("f {x} {y} {f}"), None => println!("f {x} {y} -") } x += 1024; } y += 1024; }
    let mut seed: u32 = 12345; let mut rnd = |m: i64| { seed = seed.wrapping_mul(1103515245).wrapping_add(12345); ((seed >> 8) as i64) % m.max(1) };
    for _ in 0..300 { let (sx, sy) = (rnd(mx), rnd(my)); let (ex, ey) = (sx + rnd(4000) - 2000, sy + rnd(4000) - 2000); println!("w {sx} {sy} {ex} {ey} {}", w.walk_ok(sx as f64, sy as f64, ex as f64, ey as f64)); }
    for _ in 0..300 { let (sx, sy) = (rnd(mx), rnd(my)); let (ex, ey) = (sx + rnd(8000) - 4000, sy + rnd(8000) - 4000); let z = |x: f64, y: f64| room.height(x, y).map_or(0.0, |h| h.1) + 768.0; let (sx, sy, ex, ey) = (sx as f64, sy as f64, ex as f64, ey as f64); println!("l {sx} {sy} {ex} {ey} {}", room.line_of_sight((sx, sy, z(sx, sy)), (ex, ey, z(ex, ey)))); }
    Ok(())
}

// pathtest FILE.roo < "srow scol grow gcol" lines (game squares): the same output as prime_next/tools/pathtest.ts (compare without the timing)
fn pathtest(args: &[String]) -> Result<(), String> {
    use std::io::Read;
    let f = args.get(0).ok_or("FILE.roo")?; let b = std::fs::read(f).map_err(|e| e.to_string())?;
    let facts = roo::parse_facts(&b)?; let room = std::rc::Rc::new(room::parse(&b)?);
    let mut pa = path::Pathing::new(std::env::var("PATH_CACHE").ok());
    let file = std::path::Path::new(f).file_name().unwrap().to_string_lossy().to_string();
    let place = path::Place { rd: 0, room: &room, rows: facts.rows, cols: facts.cols, file: &file, blockers: &[] };
    let mut input = String::new(); std::io::stdin().read_to_string(&mut input).map_err(|e| e.to_string())?;
    let roo = |sq: f64| (sq - 1.0) * 1024.0 + 512.0;
    for line in input.lines() {
        let v: Vec<f64> = line.split_whitespace().filter_map(|x| x.parse().ok()).collect(); if v.len() < 4 { continue; }
        let p = pa.find_step(&place, roo(v[1]), roo(v[0]), roo(v[3]), roo(v[2]), 0, path::DEFAULT_GOAL_RADIUS);
        match p { Some((x, y)) => println!("({},{})->({},{}) waypoint ({:.2},{:.2}) squares", v[0], v[1], v[2], v[3], y / 1024.0 + 0.5, x / 1024.0 + 0.5), None => println!("({},{})->({},{}) NO WAY", v[0], v[1], v[2], v[3]) }
    }
    for l in &pa.log { eprintln!("{l}"); }
    Ok(())
}

// pointtest FILE.roo: 30 random points (GetRandomPoint with the C server's rand sequence) and 40 ExplainMove verdicts; prime_next/tools/pointtest.ts prints the same
fn pointtest(args: &[String]) -> Result<(), String> {
    let f = args.get(0).ok_or("FILE.roo")?; let b = std::fs::read(f).map_err(|e| e.to_string())?; let facts = roo::parse_facts(&b)?; let room = std::rc::Rc::new(room::parse(&b)?);
    let bl = vec![(5, 6000.0, 6000.0), (6, 9000.0, 4000.0)]; let place = path::Place { rd: 0, room: &room, rows: facts.rows, cols: facts.cols, file: "x", blockers: &bl };
    let mut rng = rng::Rng::new();
    for _ in 0..30 { println!("p {:?}", path::random_point(&place, &mut rng, 50)); }
    let mut pa = path::Pathing::new(None); pa.avoid.push((6, 6));
    let (mx, my) = (room.max_x as i64, room.max_y as i64); let mut seed: u32 = 777; let mut rnd = |m: i64| { seed = seed.wrapping_mul(1103515245).wrapping_add(12345); ((seed >> 8) as i64) % m.max(1) };
    for i in 0..400 {
        let (sx, sy) = (rnd(mx), rnd(my)); let (ex, ey) = (sx + rnd(1500) - 750, sy + rnd(1500) - 750);
        pa.avoid.clear(); if i % 5 == 1 { pa.avoid.push((((ey as f64 / 16.0).trunc() / 64.0).trunc() as i64 + 1, ((ex as f64 / 16.0).trunc() / 64.0).trunc() as i64 + 1)); }
        let b2 = if i % 5 == 2 { vec![(5, ex as f64, ey as f64)] } else { bl.clone() }; let pl = path::Place { rd: 0, room: &room, rows: facts.rows, cols: facts.cols, file: "x", blockers: &b2 };
        println!("e {:?}", pa.explain(&pl, sx as f64, sy as f64, ex as f64, ey as f64, 9));
    }
    Ok(())
}

// steptest FILE.roo: 12 mobs walk 80 GetStepTowards steps each toward random goals (fake clock, the C rand sequence); prime_next/tools/steptest.ts prints the same
fn steptest(args: &[String]) -> Result<(), String> {
    let f = args.get(0).ok_or("FILE.roo")?; let b = std::fs::read(f).map_err(|e| e.to_string())?; let facts = roo::parse_facts(&b)?; let room = std::rc::Rc::new(room::parse(&b)?);
    let file = std::path::Path::new(f).file_name().unwrap().to_string_lossy().to_string();
    let bl = vec![(5, 6000.0, 6000.0)]; let place = path::Place { rd: 0, room: &room, rows: facts.rows, cols: facts.cols, file: &file, blockers: &bl };
    let mut pa = path::Pathing::new(std::env::var("PATH_CACHE").ok()); let mut rng = rng::Rng::new();
    let (mx, my) = (room.max_x as i64, room.max_y as i64); let mut seed: u32 = 4242; let mut rnd = |m: i64| { seed = seed.wrapping_mul(1103515245).wrapping_add(12345); ((seed >> 8) as i64) % m.max(1) };
    let mut pick = |rnd: &mut dyn FnMut(i64) -> i64| loop { let (x, y) = ((rnd(mx) / 16 * 16) as f64, (rnd(my) / 16 * 16) as f64); if room.floor_base(x, y).is_some() { return (x, y); } };
    for mob in 0..12 {
        let (mut x, mut y) = pick(&mut rnd); let (gx, gy) = pick(&mut rnd); let mut flags = 0; let mut trace = String::new();
        for k in 0..80 { pa.now_ms = (mob * 80 + k) as f64 * 100.0;
            match pa.step_towards(&place, &mut rng, x, y, gx, gy, flags, 100 + mob) { Some((nx, ny, nf)) => { x = nx; y = ny; flags = nf; } None => { trace += "N"; } }
            if k % 10 == 9 { trace += &format!(" ({x},{y},{flags})"); } }
        println!("m{mob} goal ({gx},{gy}){trace}");
    }
    Ok(())
}

// serve --bof .. --kodbase .. --rsc .. --rooms .. [--port 5962] [--secret S] [--pathcache DIR] [--lua FILE]: boot the game and serve the client protocol; the game clock follows the wall clock
fn serve(args: &[String]) -> Result<(), String> {
    let kodbase = arg(args, "--kodbase").ok_or("--kodbase FILE")?; let game = load_any(args)?; let mut vm = vm::Vm::new(game);
    vm.resources = roo::load_rsc(&arg(args, "--rsc").ok_or("--rsc DIR")?); vm.rooms_dir = arg(args, "--rooms").ok_or("--rooms DIR")?;
    vm.pathing.cache_dir = arg(args, "--pathcache").or_else(|| std::env::var("PATH_CACHE").ok());
    if let Some(f) = arg(args, "--lua") { vm.scripts = Some(lua::Scripts::load(&f, &vm.game)?); }
    vm.diff = args.iter().any(|a| a == "--diff");   // every scripted handler is compared with the compiled one (slow); admin: show difftest
    let port: u16 = arg(args, "--port").and_then(|p| p.parse().ok()).unwrap_or(5962);
    let bind = arg(args, "--bind").unwrap_or("127.0.0.1".into());   // 0.0.0.0 = other computers may join (LAN, port forward)
    let mut net = net::Net::listen(&mut vm, &bind, port, &arg(args, "--secret").unwrap_or("prime-secret".into()), &kodbase, "system_success_rsc")?;
    net.closed = args.iter().any(|a| a == "--closed");   // only accounts made by the admin (launcher) may log in
    if let Some(s) = arg(args, "--idle-seconds").and_then(|p| p.parse().ok()) { net.idle_drop = Duration::from_secs(s); }   // default 1800
    let mut admin = admin::Admin::listen(arg(args, "--admin-port").and_then(|p| p.parse().ok()).unwrap_or(5963), &kodbase)?;
    let save_file = arg(args, "--save").unwrap_or("save/world.save".into()); let save_minutes: u64 = arg(args, "--save-minutes").and_then(|p| p.parse().ok()).unwrap_or(5);
    if std::path::Path::new(&save_file).exists() { save::load_world(&save_file, &mut vm, &mut net)?; println!("loaded the saved world ({} objects, {} accounts) from {save_file}", vm.objects.len(), net.account_count()); }
    else { for (i, class) in [4, 35, 36, 37].iter().enumerate() { let id = vm.create_object(*class, &vec![]); vm.built_in[i] = id; } }
    println!("booted: {} objects; serving the client protocol on {bind}:{port}", vm.objects.len());
    let cov = args.iter().position(|a| a == "--coverage").and_then(|i| args.get(i + 1)).cloned(); let write_cov = |vm: &vm::Vm| if let Some(f) = &cov { let _ = std::fs::write(f, lua::coverage_lines(vm).join("\n")); };
    stop_signals(); if cov.is_some() || args.iter().any(|a| a == "--profile") { lua::PROFILE.store(true, std::sync::atomic::Ordering::Relaxed); }
    let started = Instant::now() - Duration::from_millis(vm.now_ms.max(0) as u64);   // the game clock continues where a loaded save stopped
    let mut last_save = Instant::now(); let mut last_gc = Instant::now(); let mut show = show::Show::new(Some(&save_file));
    let do_save = |vm: &vm::Vm, net: &net::Net, why: &str| { let t = Instant::now(); match save::save_world(&save_file, vm, net) { Ok(()) => println!("saved ({why}) in {} ms", t.elapsed().as_millis()), Err(e) => println!("SAVE FAILED: {e}") } }; let mut next_hour: i64 = 0; let (mut seen_log, mut seen_net) = (0, 0);
    loop {
        let now = started.elapsed().as_millis() as i64; vm.now_ms = vm.now_ms.max(now);
        if now >= next_hour { next_hour += 5 * 60_000; let sys = vm.built_in[0]; net.run(&mut vm, |vm| { vm.top_level(sys, net::NEW_HOUR_MSG, &vec![]); }); }
        net.run(&mut vm, |vm| { vm.run_timers(now); }); vm.now_ms = vm.now_ms.max(now);
        net.poll(&mut vm); admin.poll(&mut vm, &mut net); show.poll(&mut vm, &mut net);
        if vm.save_requested { vm.save_requested = false; admin.save_requested = true; }
        if admin.save_requested { admin.save_requested = false; do_save(&vm, &net, "admin"); last_save = Instant::now(); }
        if last_gc.elapsed().as_secs() >= 60 { last_gc = Instant::now(); let t = Instant::now(); let (ol, od) = vm.gc_objects(&net.user_objects()); let (live, free) = vm.gc_lists(); println!("gc: {ol} objects live, {od} deleted; {live} list nodes live, {free} free, {} ms", t.elapsed().as_millis()); }
        if last_save.elapsed().as_secs() >= save_minutes * 60 { do_save(&vm, &net, "timer"); last_save = Instant::now(); }
        if let Some(save) = vm.terminate { if save { do_save(&vm, &net, "terminate"); } write_cov(&vm); return Ok(()); }
        if STOP.load(std::sync::atomic::Ordering::Relaxed) { do_save(&vm, &net, "shutdown"); write_cov(&vm); for l in lua::profile_report(&vm) { println!("{l}"); } return Ok(()); }
        if let Some(mut sc) = vm.scripts.take() { if let Some(m) = sc.check_reload(&vm.game) { println!("{m}"); } vm.scripts = Some(sc); }
        while seen_log < vm.log.len() { println!("  engine: {}", vm.log[seen_log]); seen_log += 1; }
        while seen_net < net.log.len() { println!("  net: {}", net.log[seen_net]); seen_net += 1; }
        std::thread::sleep(Duration::from_millis(5));
    }
}

// a clean shutdown (Ctrl-C / kill) saves the world: the handler only sets a flag, the main loop does the work (the only unsafe code besides lua.rs)
static STOP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
extern "C" { fn signal(sig: i32, handler: extern "C" fn(i32)) -> usize; }
extern "C" fn on_stop(_: i32) { STOP.store(true, std::sync::atomic::Ordering::Relaxed); }
fn stop_signals() { unsafe { signal(2, on_stop); signal(15, on_stop); } }

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("lua") => { if let Err(e) = lua_demo(&args[1..]) { eprintln!("{e}"); std::process::exit(1); } }
        Some("dumpgame") => match load_any(&args[1..]) { Ok(g) => print!("{}", bof::dump_game(&g)), Err(e) => { eprintln!("{e}"); std::process::exit(1); } },
        Some("boot") => { if let Err(e) = boot(&args[1..]) { eprintln!("{e}"); std::process::exit(1); } }
        Some("serve") => { if let Err(e) = serve(&args[1..]) { eprintln!("{e}"); std::process::exit(1); } }
        Some("pointtest") => { if let Err(e) = pointtest(&args[1..]) { eprintln!("{e}"); std::process::exit(1); } }
        Some("steptest") => { if let Err(e) = steptest(&args[1..]) { eprintln!("{e}"); std::process::exit(1); } }
        Some("pathtest") => { if let Err(e) = pathtest(&args[1..]) { eprintln!("{e}"); std::process::exit(1); } }
        Some("walktest") => { if let Err(e) = walktest(&args[1..]) { eprintln!("{e}"); std::process::exit(1); } }
        _ => eprintln!("usage: prime_rust lua [SCRIPT.lua] [SECONDS] | boot --bof DIR --kodbase FILE"),
    }
}
