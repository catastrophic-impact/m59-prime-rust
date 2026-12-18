// The script layer: game logic in Lua (LuaJIT, Lua 5.1 subset), hot reloaded. A script file fills the global table `scripts`: scripts["Monster.MoveTowardsCoords"] = function(c) ... end
// replaces that compiled Blakod handler (c.self, c.arg("name"), c.original() = the compiled handler, the oracle). Kod values are plain Lua integers (tag in the top 4 bits, see mk/tag/data).
// The VM is reached from Lua through one thread-local pointer set for the duration of a script call (single threaded: the VM is never used on two threads); no Lua state outlives the Vm.
use crate::bof::Handler;
use crate::vm::{self, data, mk, tag, Vm, T_INT, T_OBJECT, T_ROOM_DATA};
use mlua::{Function, Lua, Table, Value};
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::SystemTime;

thread_local! { static CUR: Cell<*mut Vm> = const { Cell::new(std::ptr::null_mut()) }; }
fn vm<'a>() -> &'a mut Vm { unsafe { &mut *CUR.with(|c| c.get()) } }
fn lerr(e: String) -> mlua::Error { mlua::Error::external(e) }

/// the script files of a path: the file itself, or every *.lua in the directory (sorted)
fn script_files(path: &str) -> Result<Vec<String>, String> {
    if !std::path::Path::new(path).is_dir() { return Ok(vec![path.to_string()]); }
    let mut v: Vec<String> = std::fs::read_dir(path).map_err(|e| e.to_string())?.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().map_or(false, |x| x == "lua")).map(|p| p.to_string_lossy().to_string()).collect(); v.sort(); Ok(v)
}
/// newest modification time of the script files (a new or removed file changes the sum of names too, via the count)
fn stamp_of(path: &str) -> SystemTime {
    let files = script_files(path).unwrap_or_default();
    files.iter().filter_map(|f| std::fs::metadata(f).and_then(|m| m.modified()).ok()).max().map(|t| t + std::time::Duration::from_nanos(files.len() as u64)).unwrap_or(SystemTime::UNIX_EPOCH)
}
pub struct Scripts { last_check: std::time::Instant, lua: Lua, fns: Table, path: String, stamp: SystemTime, ids: Rc<HashMap<String, i32>> }
impl Scripts {
    /// the script of (class, message): kept in a Lua table, not as Rust-held references (mlua's reference stack is too small for 20000 handlers)
    pub fn get(&self, class: i32, msg: i32) -> Option<Function> { self.fns.raw_get::<Option<Function>>(class as i64 * 1_000_000 + msg as i64).ok().flatten() }
    /// load SCRIPT.lua into a fresh Lua state; `game` resolves "Class.Message" names to ids
    pub fn load(path: &str, game: &crate::bof::Game) -> Result<Scripts, String> {
        // the FFI library is needed for direct access to an object's property array (objp); scripts are our own open-source code, there is no sandbox
        { let t: (i32, i32) = (0x11, 0x22); let p = &t as *const (i32, i32) as *const i32; if unsafe { (*p, *p.add(1)) } != (0x11, 0x22) || std::mem::size_of::<(i32, i32)>() != 8 { return Err("list node layout is not (first, rest) in memory".into()); } }
        let lua = unsafe { Lua::unsafe_new() };
        let mut ids: HashMap<String, i32> = HashMap::new(); for (id, n) in &game.names { ids.insert(n.to_lowercase(), *id); }
        let ids = Rc::new(ids);
        Self::api(&lua, ids.clone()).map_err(|e| e.to_string())?;
        if let Ok(o) = std::env::var("PRIME_JIT") { lua.load(format!("jit.opt.start({o})")).exec().map_err(|e| e.to_string())?; }   // experiments with the JIT parameters
        lua.load(include_str!("rt.lua")).set_name("rt.lua").exec().map_err(|e| e.to_string())?;
        for f in script_files(path)? { let src = std::fs::read_to_string(&f).map_err(|e| e.to_string())?; lua.load(&src).set_name(f.as_str()).exec().map_err(|e| format!("{f}: {e}"))?; }
        let table: Table = lua.globals().get("scripts").map_err(|e| e.to_string())?;
        let fns = lua.create_table().map_err(|e| e.to_string())?; let mut skipped = 0;
        for pair in table.pairs::<String, Function>() {
            let (key, f) = pair.map_err(|e| e.to_string())?;
            let (cn, mn) = key.split_once('.').ok_or(format!("script key {key}: want Class.Message"))?;
            let Some(class) = game.classes.values().find(|k| k.name.eq_ignore_ascii_case(cn)).map(|k| k.id) else { skipped += 1; continue };   // source that is not in the compiled game (unused classes)
            let Some(&msg) = ids.get(&mn.to_lowercase()) else { skipped += 1; continue };
            fns.raw_set(class as i64 * 1_000_000 + msg as i64, f).map_err(|e| e.to_string())?;
        }
        if skipped > 0 { eprintln!("scripts: {skipped} handlers are not in the compiled game, skipped"); }
        let stamp = stamp_of(path);
        Ok(Scripts { last_check: std::time::Instant::now(), lua, fns, path: path.to_string(), stamp, ids })
    }
    /// reload when the file changed; a script with an error keeps the old version (the message is returned)
    pub fn check_reload(&mut self, game: &crate::bof::Game) -> Option<String> {
        if self.last_check.elapsed().as_secs() < 1 { return None; } self.last_check = std::time::Instant::now();   // stat'ing every script file 200 times a second would cost more than the game
        let now = stamp_of(&self.path);
        if now == self.stamp { return None; }
        match Scripts::load(&self.path, game) { Ok(s) => { *self = s; Some(format!("scripts: {} reloaded", self.path)) } Err(e) => { self.stamp = now; Some(format!("scripts: {} NOT reloaded, the old version stays: {e}", self.path)) } }
    }
    fn api(lua: &Lua, ids: Rc<HashMap<String, i32>>) -> mlua::Result<()> {
        let g = lua.globals(); g.set("scripts", lua.create_table()?)?;
        let t = lua.create_table()?; for (n, v) in [("NIL", 0), ("INT", 1), ("OBJECT", 2), ("LIST", 3), ("RESOURCE", 4), ("TIMER", 5), ("ROOM_DATA", 7), ("STRING", 9), ("CLASS", 10), ("MESSAGE", 11)] { t.set(n, v)?; }
        g.set("T", t)?; g.set("NIL", 0)?; g.set("TRUE", vm::KOD_TRUE)?; g.set("FALSE", vm::KOD_FALSE)?;
        g.set("mk", lua.create_function(|_, (t, d): (u32, i32)| Ok(mk(t, d)))?)?;
        g.set("tag", lua.create_function(|_, v: i32| Ok(tag(v)))?)?;
        g.set("data", lua.create_function(|_, v: i32| Ok(data(v)))?)?;
        g.set("INT", lua.create_function(|_, d: i32| Ok(mk(T_INT, d)))?)?;
        g.set("OBJ", lua.create_function(|_, d: i32| Ok(mk(T_OBJECT, d)))?)?;
        g.set("gridtoroo", lua.create_function(|_, (b, f): (i32, i32)| Ok(vm::grid_to_roo(b, f)))?)?;
        g.set("getprop", lua.create_function(|_, (o, name): (i32, String)| { let v = vm(); let c = v.obj(o).map(|x| x.class).ok_or_else(|| lerr(format!("getprop: no object {o}")))?; let i = v.prop_index(c, &name).ok_or_else(|| lerr(format!("no property {name}")))?; Ok(v.obj(o).unwrap().p[i]) })?)?;
        g.set("setprop", lua.create_function(|_, (o, name, val): (i32, String, i32)| { let v = vm(); let c = v.obj(o).map(|x| x.class).ok_or_else(|| lerr(format!("setprop: no object {o}")))?; let i = v.prop_index(c, &name).ok_or_else(|| lerr(format!("no property {name}")))?; v.objects[o as usize].p[i] = val; Ok(()) })?)?;
        let ids2 = ids.clone();
        g.set("send", lua.create_function(move |_, (o, msg, parms): (i32, String, Option<Table>)| {
            let m = *ids2.get(&msg.to_lowercase()).ok_or_else(|| lerr(format!("no message {msg}")))?; let mut named = vec![];
            if let Some(t) = parms { for p in t.pairs::<String, i32>() { let (k, val) = p?; named.push((*ids2.get(&k.to_lowercase()).ok_or_else(|| lerr(format!("no parameter {k}")))?, val)); } }
            let v = vm(); if v.aborted { return Err(lerr("call aborted by the runaway guard".to_string())); }
            Ok(v.send(o, m, &named))
        })?)?;
        // room data number of a ROOM_DATA value, or nil
        g.set("roomdata", lua.create_function(|_, v: i32| Ok(if tag(v) == T_ROOM_DATA && (data(v) as usize) < vm().rooms.len() { Some(data(v)) } else { None }))?)?;
        // the planner: x, y, flags of the next step, or nothing
        g.set("step_towards", lua.create_function(|_, (rd, sx, sy, ex, ey, flags, obj): (usize, f64, f64, f64, f64, i32, i32)| Ok(match vm().step_towards_rd(rd, sx, sy, ex, ey, flags, obj) { Some((x, y, f)) => mlua::MultiValue::from_iter([Value::Number(x), Value::Number(y), Value::Integer(f as i64)]), None => mlua::MultiValue::new() }))?)?;
        // the running handler (hand-written and generated scripts): arg("name") / argi(id) = the sent value or the default, original() = the compiled handler, propagate() = the next one up
        let ids3 = ids.clone();
        g.set("arg", lua.create_function(move |_, name: String| { let id = *ids3.get(&name.to_lowercase()).ok_or_else(|| lerr(format!("no parameter {name}")))?; Ok(argi_of(id)) })?)?;
        g.set("argi", lua.create_function(|_, id: i32| Ok(argi_of(id)))?)?;
        g.set("original", lua.create_function(|_, ()| { let (o, m, nm, h, hc) = top(|c| (c.obj, c.msg, c.named.clone(), c.h.clone(), c.hc)); Ok(vm().run_chain(o, m, &nm, h, hc)) })?)?;
        g.set("propagate", lua.create_function(|_, ()| { let (o, m, nm, hc) = top(|c| (c.obj, c.msg, c.named.clone(), c.hc)); Ok(vm().propagate_from(o, m, &nm, hc)) })?)?;
        // a built-in that does not touch the handler's locals (all but 74 79 80 81 82 122, which callfn serves)
        g.set("callf", lua.create_function(|_, (f, me, normal, named): (i32, i32, Table, Table)| {
            let normal: Vec<i32> = normal.sequence_values::<i32>().collect::<Result<_, _>>()?;
            let flat: Vec<i32> = named.sequence_values::<i32>().collect::<Result<_, _>>()?; let named: Vec<(i32, i32)> = flat.chunks(2).map(|c| (c[0], c[1])).collect();
            Ok(vm().call(f, me, &mut [], &normal, &named))
        })?)?;
        // fast paths for generated scripts: the address of an object's property array (read and written through the FFI as int32_t*), SendMessage and other built-ins with variadic arguments
        g.set("objp", lua.create_function(|_, o: i32| { let v = vm(); match v.obj(o) { Some(x) => Ok(x.p.as_ptr() as usize as f64), None => { v.err(&format!("objp: no object {o}")); Ok(0.0) } } })?)?;
        g.set("sendm", lua.create_function(|_, a: mlua::Variadic<i32>| { let named: Vec<(i32, i32)> = a[2..].chunks(2).map(|c| (c[0], c[1])).collect(); Ok(vm().call(11, 0, &mut [], &[a[0], a[1]], &named)) })?)?;
        g.set("call0", lua.create_function(|_, (f, me): (i32, i32)| Ok(vm().call(f, me, &mut [], &[], &vec![])))?)?;
        g.set("call1", lua.create_function(|_, (f, me, a): (i32, i32, i32)| Ok(vm().call(f, me, &mut [], &[a], &vec![])))?)?;
        g.set("call2", lua.create_function(|_, (f, me, a, b): (i32, i32, i32, i32)| Ok(vm().call(f, me, &mut [], &[a, b], &vec![])))?)?;
        g.set("call3", lua.create_function(|_, (f, me, a, b, c): (i32, i32, i32, i32, i32)| Ok(vm().call(f, me, &mut [], &[a, b, c], &vec![])))?)?;
        g.set("callp", lua.create_function(|_, a: mlua::Variadic<i32>| Ok(vm().call(a[0], a[1], &mut [], &a[2..], &vec![])))?)?;
        // ---- used by generated scripts (tools/kod2lua): property by index, class variables, built-in calls on the handler's locals, lists, debug strings ----
        g.set("getp", lua.create_function(|_, (o, i): (i32, usize)| { let v = vm(); match v.obj(o).and_then(|x| x.p.get(i).copied()) { Some(x) => Ok(x), None => { v.err(&format!("getp: no property {i} of object {o}")); Ok(0) } } })?)?;
        g.set("setp", lua.create_function(|_, (o, i, val): (i32, usize, i32)| { let v = vm(); match v.objects.get_mut(o as usize).filter(|x| !x.deleted).and_then(|x| x.p.get_mut(i)) { Some(x) => *x = val, None => v.err(&format!("setp: no property {i} of object {o}")) } Ok(()) })?)?;
        g.set("classvar", lua.create_function(|_, (o, i): (i32, usize)| { let v = vm(); let c = v.obj(o).map(|x| x.class).unwrap_or(0); let x = v.game.classes.get(&c).and_then(|k| k.vars.get(i).copied()).unwrap_or(0); Ok(if tag(x) == vm::T_OVERRIDE { v.obj(o).map_or(0, |ob| ob.p[data(x) as usize]) } else { x }) })?)?;
        g.set("callfn", lua.create_function(|_, (f, me, l, n, normal, named): (i32, i32, Table, usize, Table, Table)| {
            let v = vm(); let mut loc: Vec<i32> = (1..=n.max(1)).map(|i| l.raw_get::<Option<i32>>(i).ok().flatten().unwrap_or(0)).collect();
            let normal: Vec<i32> = normal.sequence_values::<i32>().collect::<Result<_, _>>()?;
            let flat: Vec<i32> = named.sequence_values::<i32>().collect::<Result<_, _>>()?; let named: Vec<(i32, i32)> = flat.chunks(2).map(|c| (c[0], c[1])).collect();
            let r = v.call(f, me, &mut loc, &normal, &named);
            for (i, x) in loc.iter().enumerate() { l.raw_set((i + 1) as i64, *x)?; } Ok(r)
        })?)?;
        g.set("mklist", lua.create_function(|_, items: Table| { let v = vm(); let items: Vec<i32> = items.sequence_values::<i32>().collect::<Result<_, _>>()?; let mut l = 0; for &x in items.iter().rev() { l = mk(vm::T_LIST, v.cons(x, l)); } Ok(l) })?)?;
        g.set("dstr", lua.create_function(|_, text: String| { let v = vm(); let cc = v.cur_class; let Some(k) = v.game.classes.get_mut(&cc) else { return Ok(0) }; let d = std::rc::Rc::make_mut(&mut k.dstrs); let i = match d.iter().position(|x| *x == text) { Some(i) => i, None => { d.push(text); d.len() - 1 } }; Ok(mk(vm::T_DEBUGSTR, i as i32)) })?)?;
        g.set("kerr", lua.create_function(|_, text: String| { vm().err(&text); Ok(()) })?)?;
        g.set("imul", lua.create_function(|_, (a, b): (i32, i32)| Ok(a.wrapping_mul(b)))?)?;
        g.set("isclass", lua.create_function(|_, (o, k): (i32, i32)| Ok(if tag(o) == T_OBJECT && tag(k) == vm::T_CLASS && vm().is_a(o, data(k)) { vm::KOD_TRUE } else { vm::KOD_FALSE }))?)?;
        Ok(())
    }
}

thread_local! { static LAST_LP: Cell<usize> = const { Cell::new(0) }; }
/// scripts read the list nodes straight from the Vec's memory (LP, LCAP in Lua); tell Lua when the storage moved (growth, load, difftest restore)
fn refresh_lists(v: &Vm, lua: &Lua) {
    let p = v.lists.as_ptr() as usize; if LAST_LP.with(|c| c.get()) == p { return; }
    LAST_LP.with(|c| c.set(p));
    if let Ok(f) = lua.globals().get::<Function>("lrefresh") { let _ = f.call::<()>((p as f64, v.lists.capacity() as f64)); }
}
thread_local! { static SEEN: std::cell::RefCell<HashMap<(i32, i32), u64>> = std::cell::RefCell::new(HashMap::new()); }
/// --profile: per handler the calls and the time spent in its own code (children subtracted)
pub static PROFILE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
thread_local! { static PROF: std::cell::RefCell<(HashMap<(i32, i32), (u64, u128)>, Vec<u128>)> = std::cell::RefCell::new((HashMap::new(), Vec::new())); }
pub fn profile_report(v: &Vm) -> Vec<String> {
    PROF.with(|p| { let p = p.borrow(); let mut e: Vec<_> = p.0.iter().collect(); e.sort_by_key(|(_, (_, t))| std::cmp::Reverse(*t)); let total: u128 = e.iter().map(|(_, (_, t))| *t).sum();
        let mut out = vec![format!("script time total {} ms", total / 1_000_000)];
        for ((c, m), (n, t)) in e.iter().take(25) { out.push(format!("  {}.{}: {} calls, {} ms self, {} ns/call", v.game.classes[c].name, v.msg_name(*m), n, t / 1_000_000, t / (*n as u128).max(1))); } out })
}
/// every handler that ran (profile on): "Class.msg count" lines, for the coverage check
pub fn coverage_lines(v: &Vm) -> Vec<String> { PROF.with(|p| p.borrow().0.iter().map(|((c, m), (n, _))| format!("{}.{} {}", v.game.classes[c].name, v.msg_name(*m), n)).collect()) }
/// the handler calls that are running (innermost last): what a script's arg()/argi()/original()/propagate() refer to
struct Call { obj: i32, msg: i32, hc: i32, named: Vec<(i32, i32)>, h: Rc<Handler> }
thread_local! { static CALLS: std::cell::RefCell<Vec<Call>> = const { std::cell::RefCell::new(Vec::new()) }; }
fn top<R>(f: impl FnOnce(&Call) -> R) -> R { CALLS.with(|c| f(c.borrow().last().expect("script API used outside a script"))) }
fn argi_of(id: i32) -> i32 { top(|c| c.named.iter().find(|x| x.0 == id).map(|x| x.1).or_else(|| c.h.params.iter().find(|x| x.0 == id).map(|x| x.1)).unwrap_or(0)) }

/// run the script of handler class hc for message msg on object obj_id; with `vm.diff` it is compared with the compiled handler (difftest) and the compiled result is used
pub fn run_script(v: &mut Vm, f: Function, obj_id: i32, msg: i32, named: &Vec<(i32, i32)>, h: &Rc<Handler>, hc: i32) -> i32 {
    let ctx_call = |v: &mut Vm| -> i32 {
        let (saved_where, saved_class) = (v.where_, v.cur_class); v.where_ = (hc, msg); v.cur_class = hc;
        let ptr = v as *mut Vm; CUR.with(|c| c.set(ptr)); if let Some(sc) = v.scripts.as_ref() { refresh_lists(v, &sc.lua); }
        CALLS.with(|c| c.borrow_mut().push(Call { obj: obj_id, msg, hc, named: named.clone(), h: h.clone() }));
        let prof = PROFILE.load(std::sync::atomic::Ordering::Relaxed); let t0 = std::time::Instant::now(); if prof { PROF.with(|p| p.borrow_mut().1.push(0)); }
        let res = f.call::<i32>(obj_id);
        if prof { let el = t0.elapsed().as_nanos(); PROF.with(|p| { let mut p = p.borrow_mut(); let child = p.1.pop().unwrap_or(0); let e = p.0.entry((hc, msg)).or_insert((0, 0)); e.0 += 1; e.1 += el.saturating_sub(child); if let Some(par) = p.1.last_mut() { *par += el; } }); }
        CALLS.with(|c| c.borrow_mut().pop());
        CUR.with(|c| c.set(ptr)); v.where_ = saved_where; v.cur_class = saved_class;
        match res { Ok(r) => r, Err(e) => { let key = format!("{}.{}", v.game.classes[&hc].name, v.msg_name(msg)); v.err(&format!("script {key}: {e}")); 0 } }
    };
    // difftest at every depth: the first 3 calls of each handler, then every 300th (a full world copy per comparison is expensive); the others run as plain scripts
    let compare = v.diff && SEEN.with(|m| { let mut m = m.borrow_mut(); let n = m.entry((hc, msg)).or_insert(0); *n += 1; *n <= 3 || *n % 300 == 0 });
    if compare {
        let (mut a, mut b) = (ctx_call, |v: &mut Vm| v.run_chain(obj_id, msg, named, h.clone(), hc));
        let k2 = format!("{}.{}", v.game.classes[&hc].name, v.msg_name(msg));
        return v.diff_run(&k2, &mut a, &mut b);
    }
    ctx_call(v)
}
