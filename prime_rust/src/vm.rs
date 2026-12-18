// The bytecode interpreter: a port of prime_next/src/vm.ts (itself a line-for-line port of blakserv/sendmsg.c) and the first C built-ins.
// Values are the C ones: one i32 = 4-bit tag (high) + 28-bit signed data, so constants in the bytecode and the savegame need no conversion.
use crate::bof::{Game, Handler};
use crate::rng::Rng;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

pub const T_NIL: u32 = 0; pub const T_INT: u32 = 1; pub const T_OBJECT: u32 = 2; pub const T_LIST: u32 = 3; pub const T_RESOURCE: u32 = 4; pub const T_TIMER: u32 = 5;
pub const T_SESSION: u32 = 6; pub const T_TEMP_STRING: u32 = 8; pub const T_ROOM_DATA: u32 = 7; pub const T_STRING: u32 = 9; pub const T_CLASS: u32 = 10; pub const T_MESSAGE: u32 = 11; pub const T_DEBUGSTR: u32 = 12; pub const T_TABLE: u32 = 13; pub const T_OVERRIDE: u32 = 14;
pub fn tag(v: i32) -> u32 { (v as u32) >> 28 }
pub fn data(v: i32) -> i32 { (v << 4) >> 4 }
pub fn mk(t: u32, d: i32) -> i32 { ((t << 28) | (d as u32 & 0x0fff_ffff)) as i32 }
pub fn with_data(v: i32, d: i32) -> i32 { ((v as u32 & 0xf000_0000) | (d as u32 & 0x0fff_ffff)) as i32 }
pub const KOD_TRUE: i32 = (1 << 28) + 1; pub const KOD_FALSE: i32 = 1 << 28;
/// a top-level call slower than this (ms) is logged when it is a new worst for its handler
const SLOW_CALL_MS: f64 = 20.0;
/// a single built-in (path planner, room grid build ...) slower than this (ms) is counted
const SLOW_BUILTIN_MS: f64 = 2.0;
#[derive(Default, Clone)] pub struct Cost { pub count: u64, pub total_ms: f64, pub max_ms: f64, pub max_instr: u64, pub max_sends: u64 }
/// RUNAWAY GUARDS (the compiled interpreter's 40M-statement limit does not see Lua scripts): one top-level call may send at most this many messages and run this many seconds, then it is aborted (every
/// further send of that call fails, a Lua script is unwound with an error); at most this many posted followups and timers per call / per tick; logs and Debug lines are rate limited. Normal worst call: ~30000 sends, 0.2 s.
const MAX_SENDS_PER_CALL: u64 = 3_000_000; const MAX_CALL_SECS: f64 = 8.0; const MAX_FOLLOWUPS: u32 = 50_000; const MAX_TIMERS_PER_TICK: u32 = 100_000;
const MAX_DEBUG_PER_SEC: u32 = 100; const NOTES_PER_MINUTE: u32 = 20;
const MAX_DEPTH: usize = 100; const MAX_STATEMENTS: u64 = 40_000_000;

macro_rules! place { ($s:expr, $ri:expr) => {{ let d = &$s.rooms[$ri]; crate::path::Place { rd: $ri, room: &d.room, rows: d.facts.rows, cols: d.facts.cols, file: &d.file, blockers: &d.blockers } }}; }
pub struct Snap { free_nodes: Vec<i32>, objects: Vec<Obj>, lists: Vec<(i32, i32)>, strings: Vec<String>, tables: Vec<HashMap<i64, (i32, i32)>>, timers: HashMap<i32, Timer>, next_timer: i32, now_ms: i64, posted: VecDeque<(i32, i32, Named)>, rng: Rng, statements: u64, blockers: Vec<Vec<(i32, f64, f64)>>, planner: crate::path::PlannerState }
pub struct RoomData { pub file: String, pub facts: crate::roo::RoomFacts, pub room: std::rc::Rc<crate::room::Room>, pub blockers: Vec<(i32, f64, f64)> }   // blockers newest first (roofile.c BSPBlockerAdd)
/// grid position (row, col, finerow, finecol) -> ROO units (x east, y south), and back to Kod ints (ccode.c)
pub fn grid_to_roo(big: i32, fine: i32) -> f64 { (((big - 1) * 64 + fine) * 16) as f64 }
fn roo_to_kod(v: f64) -> i32 { (v * 0.0625).clamp(-134217728.0, 134217727.0).trunc() as i32 }
/// things the game code asks of the network layer (done in its next poll)
pub enum NetRequest { RecycleUser(i32) }
#[derive(Clone)] pub struct Obj { pub id: i32, pub class: i32, pub p: Vec<i32>, pub deleted: bool }
type Named = Vec<(i32, i32)>;
#[derive(Clone)] pub struct Timer { pub obj: i32, pub msg: i32, pub at: i64 }

pub struct Vm {
    pub resources: HashMap<i32, String>, pub debug_on: bool, pub rooms_dir: String, pub rooms: Vec<RoomData>, pub pathing: crate::path::Pathing, pub counts: Option<HashMap<(i32, i32), u64>>, pub cur_packet: Vec<u8>, pub outbox: Vec<(i32, Vec<u8>)>, pub temp_string: String, pub first_dynamic_resource: i32, pub scripts: Option<crate::lua::Scripts>, pub trace: Option<Vec<String>>, pub diff: bool, pub diff_stats: HashMap<String, (u64, u64, u64)>, room_cache: HashMap<String, std::rc::Rc<crate::room::Room>>,
    pub free_nodes: Vec<i32>, pub save_requested: bool, pub terminate: Option<bool>, pub session_last_msg: HashMap<i32, i64>, pub session_ip: HashMap<i32, [u8; 16]>, pub net_requests: Vec<NetRequest>, pub game: Game, pub objects: Vec<Obj>, pub lists: Vec<(i32, i32)>, pub strings: Vec<String>, pub tables: Vec<HashMap<i64, (i32, i32)>>,
    pub timers: HashMap<i32, Timer>, pub next_timer: i32, pub now_ms: i64, posted: VecDeque<(i32, i32, Named)>, pub built_in: [i32; 4],
    pub missing: HashMap<i32, (u64, String)>, pub log: Vec<String>, err_count: HashMap<String, u64>, depth: usize, pub statements: u64, limit: u64, pub cost: HashMap<(i32, i32), Cost>, pub sends: u64, pub aborted: bool, max_sends: u64, call_sends0: u64, notes: HashMap<String, (std::time::Instant, u32, u32)>, debug_win: (std::time::Instant, u32, u32), pub slow_builtins: HashMap<String, (u64, f64)>, pub builtin_totals: Vec<(u64, f64)>, call_stack: Vec<(i32, i32)>, top_t0: Option<std::time::Instant>, slow_sample: Option<String>, pub where_: (i32, i32), pub cur_class: i32, pub rng: Rng,
}

impl Vm {
    pub fn new(game: Game) -> Vm {
        Vm { resources: HashMap::new(), debug_on: std::env::var("PRIME_DEBUG").is_ok(), rooms_dir: String::new(), rooms: Vec::new(), pathing: crate::path::Pathing::new(None), counts: None, cur_packet: vec![], outbox: vec![], temp_string: String::new(), first_dynamic_resource: i32::MAX, scripts: None, trace: None, diff: false, diff_stats: HashMap::new(), room_cache: HashMap::new(), free_nodes: Vec::new(), save_requested: false, terminate: None, session_last_msg: HashMap::new(), session_ip: HashMap::new(), net_requests: Vec::new(), game, objects: Vec::new(), lists: Vec::with_capacity(1 << 26), strings: Vec::new(), tables: Vec::new(), timers: HashMap::new(), next_timer: 1, now_ms: 0, posted: VecDeque::new(), built_in: [0; 4],
             missing: HashMap::new(), log: Vec::new(), err_count: HashMap::new(), depth: 0, statements: 0, limit: MAX_STATEMENTS * 100, cost: HashMap::new(), sends: 0, aborted: false, max_sends: std::env::var("PRIME_MAX_SENDS_PER_CALL").ok().and_then(|v| v.parse().ok()).unwrap_or(MAX_SENDS_PER_CALL), call_sends0: 0, notes: HashMap::new(), debug_win: (std::time::Instant::now(), 0, 0), slow_builtins: HashMap::new(), builtin_totals: vec![(0, 0.0); 256], call_stack: Vec::new(), top_t0: None, slow_sample: None, where_: (0, 0), cur_class: 0, rng: Rng::new() }
    }
    /// "Class.Message" of the handler that is running (error context)
    pub fn where_str(&self) -> String { match self.game.classes.get(&self.where_.0) { Some(k) => format!("{}.{}", k.name, self.msg_name(self.where_.1)), None => String::new() } }
    pub fn msg_name(&self, id: i32) -> String { self.game.names.get(&id).cloned().unwrap_or_else(|| format!("msg{id}")) }
    pub fn err(&mut self, text: &str) {
        let k = format!("[{}] {}", self.where_str(), text); let c = self.err_count.entry(k.clone()).or_insert(0); *c += 1; if *c == 1 { self.log.push(k); }
    }
    pub fn obj(&self, id: i32) -> Option<&Obj> { self.objects.get(id as usize).filter(|o| !o.deleted) }
    /// Garbage collection of list nodes (blakserv frees lists; here nothing did, so a long run leaked ~4M nodes an hour). Only call at top level, between timers: no handler is running, so no list lives in a
    /// local variable. Roots: object properties, class variables, table values. Node numbers never change (scripts read the node memory directly); unreachable nodes go to a free stack that cons reuses.
    pub fn gc_lists(&mut self) -> (usize, usize) {
        let n = self.lists.len(); let mut mark = vec![false; n]; let mut stack: Vec<i32> = Vec::new();
        let mut roots: Vec<i32> = Vec::new();
        for o in self.objects.iter().filter(|o| !o.deleted) { roots.extend(o.p.iter().copied()); }
        for k in self.game.classes.values() { roots.extend(k.vars.iter().copied()); }
        for t in &self.tables { for &(a, b) in t.values() { roots.push(a); roots.push(b); } }
        for (_, _, named) in self.posted.iter() { roots.extend(named.iter().map(|x| x.1)); }
        stack.extend(roots.into_iter().filter(|&v| tag(v) == T_LIST));
        while let Some(v) = stack.pop() {
            let i = data(v) as usize; if i >= n || mark[i] { continue; } mark[i] = true;
            let (f, r) = self.lists[i]; if tag(f) == T_LIST { stack.push(f); } if tag(r) == T_LIST { stack.push(r); }
        }
        self.free_nodes.clear(); for i in (0..n).rev() { if !mark[i] { self.free_nodes.push(i as i32); } }   // lowest numbers are reused first
        (n - self.free_nodes.len(), self.free_nodes.len())
    }
    /// garbage.c: deletes every object not reachable from the user objects and the built-ins (through properties, lists and tables). Ids are never renumbered. Run only between top-level messages. Returns (live, deleted now).
    pub fn gc_objects(&mut self, users: &[i32]) -> (usize, usize) {
        let n = self.objects.len(); let mut mark = vec![false; n]; let mut lmark = vec![false; self.lists.len()]; let mut tmark = vec![false; self.tables.len()];
        let mut stack: Vec<i32> = users.to_vec(); stack.extend(self.built_in.iter().map(|&b| mk(T_OBJECT, b)));
        while let Some(v) = stack.pop() {
            match tag(v) {
                T_OBJECT => { let i = data(v) as usize; if i >= n || mark[i] || self.objects[i].deleted { continue; } mark[i] = true; stack.extend(self.objects[i].p.iter().copied().filter(|&x| matches!(tag(x), T_OBJECT | T_LIST | T_TABLE))); }
                T_LIST => { let i = data(v) as usize; if i >= lmark.len() || lmark[i] { continue; } lmark[i] = true; let (f, r) = self.lists[i]; stack.push(f); stack.push(r); }
                T_TABLE => { let i = data(v) as usize; if i >= tmark.len() || tmark[i] { continue; } tmark[i] = true; for &(a, b) in self.tables[i].values() { stack.push(a); stack.push(b); } }
                _ => {}
            }
        }
        let mut gone = 0;
        for i in 0..n { if !mark[i] && !self.objects[i].deleted { self.objects[i].deleted = true; self.objects[i].p = Vec::new(); gone += 1; } }
        if gone > 0 { let dead: Vec<i32> = self.timers.iter().filter(|(_, t)| self.objects.get(t.obj as usize).map_or(true, |o| o.deleted)).map(|(id, _)| *id).collect(); for id in dead { self.timers.remove(&id); } }
        (mark.iter().filter(|&&m| m).count(), gone)
    }
    /// replaces the list nodes keeping the big reserved capacity (scripts hold a raw pointer to the node memory: it must not move while a handler runs)
    pub fn set_lists(&mut self, nodes: &[(i32, i32)]) { let mut l = Vec::with_capacity((nodes.len() + (1 << 20)).max(1 << 26)); l.extend_from_slice(nodes); self.lists = l; }
    pub fn cons(&mut self, first: i32, rest: i32) -> i32 {
        if let Some(i) = self.free_nodes.pop() { self.lists[i as usize] = (first, rest); return i; }
        if self.lists.len() == self.lists.capacity() {   // scripts read the node array through a raw pointer: never free the old storage (a stale pointer then still reads valid memory)
            let mut n = Vec::with_capacity((self.lists.capacity() * 2).max(1 << 20)); n.extend_from_slice(&self.lists); std::mem::forget(std::mem::replace(&mut self.lists, n));
            self.err("list storage moved (reserved list space used up)");
        }
        self.lists.push((first, rest)); (self.lists.len() - 1) as i32
    }

    // ---- objects (object.c) ----
    pub fn create_object(&mut self, class_id: i32, named: &Named) -> i32 {
        if !self.game.classes.contains_key(&class_id) { self.err(&format!("CreateObject: no class {class_id}")); return -1; }
        let mut chain = Vec::new(); let mut x = class_id; loop { chain.push(x); let s = self.game.classes[&x].super_id; if s <= 0 || !self.game.classes.contains_key(&s) { break; } x = s; }
        let id = self.objects.len() as i32;
        let mut p = vec![0i32; 1 + self.game.classes[&class_id].num_props];
        for &c in chain.iter().rev() { for &(i, v) in &self.game.classes[&c].prop_defaults { if (i as usize) < p.len() { p[i as usize] = v; } } }
        p[0] = mk(T_OBJECT, id);   // self; set after the defaults (one of them has id 0)
        self.objects.push(Obj { id, class: class_id, p, deleted: false });
        if self.depth > 0 { self.send(id, 10, named); } else { self.top_level(id, 10, named); }   // CONSTRUCTOR_MSG
        id
    }
    /// a log line of a kind (SLOW-CALL, PATH-SLOW ...): at most NOTES_PER_MINUTE per kind per minute, the rest are only counted ("n more suppressed" in the next line)
    pub fn note(&mut self, kind: &str, text: String) {
        let e = self.notes.entry(kind.to_string()).or_insert((std::time::Instant::now(), 0, 0));
        if e.0.elapsed().as_secs() >= 60 { *e = (std::time::Instant::now(), 0, e.2); }
        if e.1 >= NOTES_PER_MINUTE { e.2 += 1; return; }
        e.1 += 1; let sup = std::mem::take(&mut e.2);
        self.log.push(if sup > 0 { format!("{text} ({sup} {kind} lines suppressed before this one)") } else { text });
    }
    /// every 1024 sends of a call: has it sent too many messages or run too long? Then it is aborted.
    fn runaway_check(&mut self) {
        let Some(t0) = self.top_t0 else { return };
        let (n, secs) = (self.sends - self.call_sends0, t0.elapsed().as_secs_f64());
        if n > self.max_sends || secs > MAX_CALL_SECS {
            let chain: Vec<String> = self.call_stack.iter().map(|&(c, m)| format!("{}.{}", self.game.classes.get(&c).map_or("?", |k| k.name.as_str()), self.msg_name(m))).collect();
            self.err(&format!("RUNAWAY CALL ABORTED after {n} sends and {secs:.1} s, in: {}", chain.join(" > ")));
            self.aborted = true;
        }
    }
    /// ALWAYS-ON COST TRACKER: wall time and compiled instructions of every top-level call (a timer, a client message), kept per class.message: count, total, worst. Time is the measure that matters (the server runs one
    /// thread, a slow call stalls everybody) and it also covers Lua scripts, which do not count instructions. A call over SLOW_CALL_MS is logged when it is a new worst for its handler. Read with admin `show cost`.
    fn track(&mut self, obj: i32, msg: i32, t0: std::time::Instant, instr0: u64, sends0: u64) {
        let ms = t0.elapsed().as_secs_f64() * 1000.0; let instr = self.statements - instr0; let sends = self.sends - sends0; let sample = self.slow_sample.take();
        let class = self.objects.get(obj as usize).map_or(0, |o| o.class);
        let c = self.cost.entry((class, msg)).or_default(); c.count += 1; c.total_ms += ms;
        if ms > c.max_ms {
            c.max_ms = ms; c.max_instr = instr; c.max_sends = sends;
            if ms >= SLOW_CALL_MS { let k = self.game.classes.get(&class).map_or("?".to_string(), |k| k.name.clone()); let m = self.msg_name(msg); self.note("SLOW-CALL", format!("SLOW-CALL {k}.{m} {ms:.1} ms, {sends} sends, {instr} instructions (new worst); when it got slow it was in: {}", sample.unwrap_or_else(|| "(not sampled)".into()))); }
        }
    }
    pub fn cost_lines(&self, n: usize) -> Vec<String> {
        let mut v: Vec<_> = self.cost.iter().collect(); v.sort_by(|a, b| b.1.max_ms.partial_cmp(&a.1.max_ms).unwrap());
        let mut out = vec![format!("{:>9} {:>9} {:>9} {:>10} {:>12} {:>9}  top-level call", "worst ms", "avg ms", "calls", "max sends", "worst instr", "total ms")];
        for ((cl, m), c) in v.into_iter().take(n) { let k = self.game.classes.get(cl).map_or("?".to_string(), |k| k.name.clone()); out.push(format!("{:>9.2} {:>9.3} {:>9} {:>10} {:>12} {:>9.0}  {}.{}", c.max_ms, c.total_ms / c.count as f64, c.count, c.max_sends, c.max_instr, c.total_ms, k, self.msg_name(*m))); }
        let mut t: Vec<(usize, &(u64, f64))> = self.builtin_totals.iter().enumerate().filter(|(_, x)| x.0 > 0).collect(); t.sort_by(|a, b| b.1 .1.partial_cmp(&a.1 .1).unwrap());
        for (f, (n, ms)) in t.into_iter().take(6) { out.push(format!("{ms:>9.0} {:>9.4} {:>9} {:>10} {:>12} {:>9}  built-in {f}: total ms, avg ms, calls (SendMessage 11 not timed)", ms / *n as f64, n, "", "", "")); }
        let mut b: Vec<_> = self.slow_builtins.iter().collect(); b.sort_by(|a, c| c.1 .1.partial_cmp(&a.1 .1).unwrap());
        for (k, (n, ms)) in b.into_iter().take(8) { out.push(format!("{ms:>9.2} {:>9} {:>9} {:>10} {:>12} {:>9}  {k} (slow built-in: worst ms, count)", "", n, "", "", "")); }
        out
    }
    pub fn top_level(&mut self, obj: i32, msg: i32, named: &Named) -> i32 {
        let t0 = std::time::Instant::now(); let (instr0, sends0) = (self.statements, self.sends);
        self.top_t0 = Some(t0); self.slow_sample = None; self.aborted = false; self.call_sends0 = self.sends;
        let ret = self.top_level_inner(obj, msg, named);
        self.top_t0 = None; self.track(obj, msg, t0, instr0, sends0);
        ret
    }
    fn top_level_inner(&mut self, obj: i32, msg: i32, named: &Named) -> i32 {
        let start = self.statements; self.limit = start + MAX_STATEMENTS;
        let ret = self.send(obj, msg, named);
        let mut followups = 0u32;
        while let Some((o, m, n)) = self.posted.pop_front() {
            followups += 1; if followups > MAX_FOLLOWUPS { self.err("too many posted followups in one call: the rest are dropped"); self.posted.clear(); break; }
            if self.aborted { self.posted.clear(); break; }
            self.limit = self.statements + MAX_STATEMENTS;
            if self.statements - start > 10 * MAX_STATEMENTS { self.err("too many instructions in posted followups"); self.posted.clear(); break; }
            self.send(o, m, &n);
        }
        ret
    }
    /// fires every timer due at or before the virtual time ms, oldest first (timer.c); returns how many fired
    pub fn run_timers(&mut self, ms: i64) -> u32 {
        let mut fired = 0;
        loop {
            let t = self.timers.iter().filter(|(_, t)| t.at <= ms).min_by_key(|(id, t)| (t.at, **id)).map(|(id, _)| *id);
            let Some(id) = t else { return fired };
            if fired > MAX_TIMERS_PER_TICK { self.err("too many timers fired in one tick (a timer that re-creates itself with no delay?): the rest wait for the next tick"); return fired; }
            let t = self.timers.remove(&id).unwrap(); self.now_ms = self.now_ms.max(t.at); fired += 1;
            if self.obj(t.obj).is_some() { self.top_level(t.obj, t.msg, &vec![(30, mk(T_TIMER, id))]); }
        }
    }
    pub fn lookup(&self, class_id: i32, msg: i32) -> Option<(Rc<Handler>, i32)> {
        let mut c = class_id;
        loop { let k = self.game.classes.get(&c)?; if let Some(h) = k.messages.get(&msg) { return Some((h.clone(), c)); } if k.super_id <= 0 { return None; } c = k.super_id; }
    }
    pub fn send(&mut self, obj_id: i32, msg: i32, named: &Named) -> i32 {
        if self.aborted { return 0; }
        if let Some(t) = &mut self.trace { let mut n = named.clone(); n.sort(); t.push(format!("send {obj_id} {msg} {n:?}")); }   // named parameters have no order
        let Some(o) = self.obj(obj_id) else { let m = self.msg_name(msg); self.err(&format!("send {m}: no object {obj_id}")); return 0 };
        let class = o.class;
        let Some((h, hc)) = self.lookup(class, msg) else { let (cn, m) = (self.game.classes[&class].name.clone(), self.msg_name(msg)); self.err(&format!("class {cn} has no handler for {m}")); return 0 };
        if self.depth >= MAX_DEPTH { self.err("message depth exceeded"); return 0; }
        self.sends += 1; if self.sends & 1023 == 0 { self.sample_if_slow(); self.runaway_check(); }
        self.call_stack.push((class, msg));
        self.depth += 1; let saved = std::mem::take(&mut self.where_); let saved_class = self.cur_class;
        // a Lua script replaces the compiled handler (only the outermost one: while a difftest traces, everything inside runs compiled)
        let script = if self.trace.is_none() { self.scripts.as_ref().and_then(|s| s.get(hc, msg)) } else { None };
        let ret = match script { Some(f) => crate::lua::run_script(self, f, obj_id, msg, named, &h, hc), None => self.run_chain(obj_id, msg, named, h, hc) };
        self.depth -= 1; self.call_stack.pop(); self.where_ = saved; self.cur_class = saved_class; ret
    }
    /// every 1024 sends: if this top-level call has already run past SLOW_CALL_MS and nothing was noted yet, remember the handler chain it is in now (the likely culprit) for the SLOW-CALL line
    fn sample_if_slow(&mut self) {
        if self.slow_sample.is_some() { return; }
        let Some(t0) = self.top_t0 else { return };
        if t0.elapsed().as_secs_f64() * 1000.0 < SLOW_CALL_MS { return; }
        let chain: Vec<String> = self.call_stack.iter().map(|&(c, m)| format!("{}.{}", self.game.classes.get(&c).map_or("?", |k| k.name.as_str()), self.msg_name(m))).collect();
        self.slow_sample = Some(chain.join(" > "));
    }
    /// Propagate from a script: the handler of the next class up (a script if there is one, else the compiled code), like the compiled PROPAGATE
    pub fn propagate_from(&mut self, obj_id: i32, msg: i32, named: &Named, hc: i32) -> i32 {
        let sup = self.game.classes[&hc].super_id;
        match if sup > 0 { self.lookup(sup, msg) } else { None } {
            Some((h, c2)) => { let script = if self.trace.is_none() { self.scripts.as_ref().and_then(|s| s.get(c2, msg)) } else { None }; match script { Some(f) => crate::lua::run_script(self, f, obj_id, msg, named, &h, c2), None => self.run_chain(obj_id, msg, named, h, c2) } }
            None => { let n = self.game.classes[&hc].name.clone(); let m = self.msg_name(msg); self.err(&format!("cannot propagate {m} from {n}")); 0 }
        }
    }
    /// the compiled handler of class hc and, while it propagates, those of its ancestors
    pub fn run_chain(&mut self, obj_id: i32, msg: i32, named: &Named, mut h: Rc<Handler>, mut hc: i32) -> i32 {
        loop {
            self.where_ = (hc, msg); self.cur_class = hc;
            if let Some(c) = &mut self.counts { *c.entry(self.where_).or_insert(0) += 1; }
            let (propagate, value) = self.run(obj_id, &h, named);
            if propagate {
                let sup = self.game.classes[&hc].super_id;
                match if sup > 0 { self.lookup(sup, msg) } else { None } {
                    Some((nh, nc)) => { h = nh; hc = nc; continue; }
                    None => { let n = self.game.classes[&hc].name.clone(); let m = self.msg_name(msg); self.err(&format!("cannot propagate {m} from {n}")); return 0; }
                }
            }
            return value;
        }
    }
    /// the world state a difftest saves and puts back (hidden engine state included: planner caches, blockers)
    pub fn snapshot(&self) -> Snap { Snap { free_nodes: self.free_nodes.clone(), objects: self.objects.clone(), lists: self.lists.clone(), strings: self.strings.clone(), tables: self.tables.clone(), timers: self.timers.clone(), next_timer: self.next_timer, now_ms: self.now_ms, posted: self.posted.clone(), rng: self.rng.clone(), statements: self.statements, blockers: self.rooms.iter().map(|r| r.blockers.clone()).collect(), planner: self.pathing.save_state() } }
    pub fn restore(&mut self, s: &Snap) {
        self.free_nodes = s.free_nodes.clone();
        // in place: a script that is running further out holds raw pointers to the property arrays and the list nodes, so their memory must stay where it is
        self.objects.truncate(s.objects.len()); for (o, so) in self.objects.iter_mut().zip(&s.objects) { o.class = so.class; o.deleted = so.deleted; if o.p.len() == so.p.len() { o.p.copy_from_slice(&so.p); } else { o.p = so.p.clone(); } }
        self.lists.clear(); self.lists.extend_from_slice(&s.lists); self.strings = s.strings.clone(); self.tables = s.tables.clone(); self.timers = s.timers.clone(); self.next_timer = s.next_timer; self.now_ms = s.now_ms; self.posted = s.posted.clone(); self.rng = s.rng.clone(); self.statements = s.statements;
        for (r, b) in self.rooms.iter_mut().zip(&s.blockers) { r.blockers = b.clone(); } self.pathing.restore_state(&s.planner);
    }
    fn fingerprint(&self) -> String { let mut h: i32 = 0; for o in &self.objects { h = h.wrapping_mul(31).wrapping_add(if o.deleted { 7 } else { 3 }); for &v in &o.p { h = h.wrapping_mul(31).wrapping_add(v); } } format!("{}/{}/{}/{}", self.objects.len(), self.lists.len(), h, self.timers.len()) }
    /// difftest of one handler: the script and the compiled code run on the SAME state (put back in between); return value, the messages sent and the final state must be identical. The world continues with the COMPILED result.
    pub fn diff_run(&mut self, key: &str, run_script: &mut dyn FnMut(&mut Vm) -> i32, run_compiled: &mut dyn FnMut(&mut Vm) -> i32) -> i32 {
        let s0 = self.snapshot(); self.trace = Some(vec![]);
        let rs = run_script(self); let (ts, fs) = (self.trace.take().unwrap(), self.fingerprint()); let after_script: Vec<Vec<i32>> = self.objects.iter().map(|o| o.p.clone()).collect();
        self.restore(&s0); self.trace = Some(vec![]);
        let rc = run_compiled(self); let (tc, fc) = (self.trace.take().unwrap(), self.fingerprint());
        let st = self.diff_stats.entry(key.to_string()).or_insert((0, 0, 0));
        if rs == rc && fs == fc && ts == tc { st.0 += 1; } else {
            st.1 += 1;
            if st.1 <= 3 {
                let i = (0..ts.len().max(tc.len())).find(|&i| ts.get(i) != tc.get(i));
                let mut prop = String::new(); 'o: for (i, o) in self.objects.iter().enumerate() { if let Some(a) = after_script.get(i) { for (k, v) in o.p.iter().enumerate() { if a.get(k) != Some(v) { prop = format!("; object {i} property {k}: script {:?} vs compiled {v}", a.get(k)); break 'o; } } } }
                let msg = format!("difftest {key}: DIFFERS return {rs} vs {rc}, state {fs} vs {fc}, first different step {i:?}: script {:?} vs compiled {:?} ({} vs {} steps){prop}", i.and_then(|i| ts.get(i)), i.and_then(|i| tc.get(i)), ts.len(), tc.len());
                self.log.push(msg);
            }
        }
        rc
    }

    // ---- the interpreter ----
    fn retrieve(&mut self, o: i32, locals: &[i32], ty: u8, d: i32) -> i32 {
        match ty {
            0 => locals[d as usize], 1 => self.objects[o as usize].p[d as usize], 2 => d,
            3 => {
                let class = self.objects[o as usize].class;
                if d < 0 || d as usize >= self.game.classes[&class].num_vars { self.err(&format!("bad class var {d}")); return 0; }
                let v = self.game.classes[&class].vars[d as usize];
                if tag(v) == T_OVERRIDE { self.objects[o as usize].p[data(v) as usize] } else { v }
            }
            _ => { self.err(&format!("bad source type {ty}")); 0 }
        }
    }
    fn store(&mut self, o: i32, locals: &mut [i32], ty: u8, id: i32, v: i32) {
        match ty { 0 => locals[id as usize] = v, 1 => self.objects[o as usize].p[id as usize] = v, _ => self.err(&format!("cannot store to source type {ty}")) }
    }
    fn run(&mut self, o: i32, h: &Handler, sent: &Named) -> (bool, i32) {
        if h.code.is_empty() { self.err("no script for a handler that has no compiled code"); return (false, 0); }
        let code = h.code.clone(); let mut ip = h.start;
        let mut locals = vec![0i32; h.n_locals.max(1)];
        for (i, &(pid, def)) in h.params.iter().enumerate() { locals[i] = sent.iter().find(|x| x.0 == pid).map_or(def, |x| x.1); }
        macro_rules! i32r { () => {{ let v = i32::from_le_bytes([code[ip], code[ip + 1], code[ip + 2], code[ip + 3]]); ip += 4; v }}; }
        macro_rules! u8r { () => {{ let v = code[ip]; ip += 1; v }}; }
        loop {
            self.statements += 1; if self.statements > self.limit { self.err("too many instructions"); return (false, 0); }
            let op = u8r!();
            match op {
                0 => { let d = u8r!(); if d & 15 == 1 { return (true, 0); } let v = i32r!(); return (false, self.retrieve(o, &locals, d >> 4, v)); }
                1 => { let d = i32r!(); ip = (ip as i64 + d as i64) as usize; }
                2..=17 => {
                    let dest = i32r!(); let x = i32r!(); let kind = (op - 2) / 4; let src = (op - 2) % 4;
                    let v = match src { 0 => x, 1 => locals[x as usize], 2 => self.objects[o as usize].p[x as usize], _ => self.retrieve(o, &locals, 3, x) };
                    let jump = match kind { 0 => data(v) != 0, 1 => data(v) == 0, 2 => v == 0, _ => v != 0 };
                    if jump { ip = (ip as i64 + dest as i64) as usize; }
                }
                18..=20 => {
                    let f = u8r!(); let dest = if op == 18 { -1 } else { i32r!() };
                    let np = u8r!(); let mut normal = Vec::with_capacity(np as usize); for _ in 0..np { let t = u8r!(); let v = i32r!(); normal.push(self.retrieve(o, &locals, t, v)); }
                    let nn = u8r!(); let mut named: Named = Vec::new(); for _ in 0..nn { let nid = i32r!(); let t = u8r!(); let v = i32r!(); named.push((nid, self.retrieve(o, &locals, t, v))); }
                    let r = self.call(f as i32, o, &mut locals, &normal, &named);
                    if op == 19 { locals[dest as usize] = r; } else if op == 20 { self.objects[o as usize].p[dest as usize] = r; }
                }
                21..=28 => {
                    let d = u8r!(); let dst = i32r!(); let s = i32r!(); let mut v = self.retrieve(o, &locals, d >> 4, s); let kind = (op - 21) / 2;
                    if kind != 2 {
                        if tag(v) != T_INT { self.err("unary on non-int"); continue; }
                        let x = data(v); v = with_data(v, match kind { 0 => (x == 0) as i32, 1 => -x, _ => !x });
                    }
                    if (op - 21) % 2 == 0 { locals[dst as usize] = v; } else { self.objects[o as usize].p[dst as usize] = v; }
                }
                29..=32 => {
                    let d = u8r!(); let dst = i32r!(); let s = i32r!(); let (t1, t2) = (d >> 4, d & 15); let mut v = self.retrieve(o, &locals, t1, s);
                    if tag(v) != T_INT { self.err("inc/dec on non-int"); continue; }
                    let delta = if op == 29 || op == 31 { 1 } else { -1 }; let different = s != dst || t1 != t2;
                    if op <= 30 { if different { self.store(o, &mut locals, t2, dst, v); } v = with_data(v, data(v) + delta); self.store(o, &mut locals, t1, s, v); }
                    else { v = with_data(v, data(v) + delta); if different { self.store(o, &mut locals, t1, s, v); } self.store(o, &mut locals, t2, dst, v); }
                }
                33..=62 => {
                    let d = u8r!(); let dst = i32r!(); let s1 = i32r!(); let s2 = i32r!();
                    let a = self.retrieve(o, &locals, d >> 4, s1); let b = self.retrieve(o, &locals, d & 15, s2); let kind = (op - 33) / 2;
                    let r = if kind == 7 || kind == 8 {   // EQ, NEQ
                        let eq = tag(a) == tag(b) && data(a) == data(b); mk(T_INT, if (kind == 7) == eq { 1 } else { 0 })
                    } else {
                        if tag(a) != T_INT || tag(b) != T_INT { self.err("binary on non-ints"); continue; }
                        let (x, y) = (data(a), data(b));
                        let v = match kind {
                            0 => x.wrapping_add(y), 1 => x.wrapping_sub(y), 2 => x.wrapping_mul(y),
                            3 => { if y == 0 { self.err("div by 0"); continue; } x.wrapping_div(y) }
                            4 => { if y == 0 { self.err("mod by 0"); continue; } (x % y).abs() }
                            5 => (x != 0 && y != 0) as i32, 6 => (x != 0 || y != 0) as i32,
                            9 => (x < y) as i32, 10 => (x > y) as i32, 11 => (x <= y) as i32, 12 => (x >= y) as i32, 13 => x & y, _ => x | y,
                        };
                        with_data(a, v)
                    };
                    if (op - 33) % 2 == 0 { locals[dst as usize] = r; } else { self.objects[o as usize].p[dst as usize] = r; }
                }
                63..=66 => {
                    let d = u8r!(); let dst = i32r!(); let s1 = i32r!(); let s2 = i32r!(); let ov = self.retrieve(o, &locals, d >> 4, s1);
                    let cv = if op >= 65 { s2 } else { self.retrieve(o, &locals, d & 15, s2) }; let mut res = KOD_FALSE;
                    if tag(ov) == T_OBJECT && tag(cv) == T_CLASS { if let Some(ob) = self.obj(data(ov)) { let mut c = ob.class; loop { if c == data(cv) { res = KOD_TRUE; break; } match self.game.classes.get(&c) { Some(k) if k.super_id > 0 => c = k.super_id, _ => break } } } }
                    if op % 2 == 1 { locals[dst as usize] = res; } else { self.objects[o as usize].p[dst as usize] = res; }
                }
                _ => { self.err(&format!("unknown opcode {op}")); return (false, 0); }
            }
        }
    }

    /// the in-room doors of Kod room data `ri`, read from the world (doors.ts): every Room object with this prmRoom, its plExits entries [row, col, destRoomNum, landingRow, landingCol, ...] whose destination is its own room number; computed once per room data
    /// loads the room file of a room resource name as a new room data (each Room object has its own copy); returns its index
    pub fn load_room_data(&mut self, name: &str) -> Result<usize, String> {
        let f = crate::roo::find_room_file(&self.rooms_dir, name).ok_or(format!("no file {name}"))?; let key = f.to_string_lossy().to_string();
        let b = std::fs::read(&f).map_err(|e| e.to_string())?; let facts = crate::roo::parse_facts(&b)?;
        let room = match self.room_cache.get(&key) { Some(r) => r.clone(), None => { let r = std::rc::Rc::new(crate::room::parse(&b)?); self.room_cache.insert(key, r.clone()); r } };
        self.rooms.push(RoomData { file: name.to_string(), facts, room, blockers: vec![] }); Ok(self.rooms.len() - 1)
    }
    pub fn ensure_doors(&mut self, ri: usize) {
        if self.pathing.doors.contains_key(&ri) { return; }
        let find = |cls: i32, name: &str| -> Option<usize> { let mut c = cls; loop { if let Some(v) = self.game.prop_names.get(&c) { if let Some(x) = v.iter().find(|x| x.1 == name) { return Some(x.0 as usize); } } match self.game.classes.get(&c) { Some(k) if k.super_id > 0 => c = k.super_id, _ => return None } } };
        let room_class = self.game.classes.values().find(|k| k.name == "Room").map(|k| k.id);
        let mut out = Vec::new();
        if let Some(rc) = room_class { for o in self.objects.iter().filter(|o| !o.deleted) {
            let mut c = o.class; let mut is_room = false; loop { if c == rc { is_room = true; break; } match self.game.classes.get(&c) { Some(k) if k.super_id > 0 => c = k.super_id, _ => break } }
            if !is_room { continue; }
            let (Some(pr), Some(pe), Some(pn)) = (find(o.class, "prmroom"), find(o.class, "plexits"), find(o.class, "piroom_num")) else { continue };
            if tag(o.p[pr]) != T_ROOM_DATA || data(o.p[pr]) as usize != ri || tag(o.p[pn]) != T_INT { continue; }
            let num = data(o.p[pn]);
            let elems = |list: i32| -> Vec<i32> { let mut v = vec![]; let mut l = list; while tag(l) == T_LIST && v.len() < 10000 { v.push(self.lists[data(l) as usize].0); l = self.lists[data(l) as usize].1; } v };
            for e in elems(o.p[pe]) { let f = elems(e); if f.len() >= 5 && f[..5].iter().all(|&x| tag(x) == T_INT) && data(f[2]) == num { out.push(crate::path::Door { row: data(f[0]), col: data(f[1]), lrow: data(f[3]), lcol: data(f[4]) }); } }
        } }
        self.pathing.doors.insert(ri, out);
    }
    /// the cells of room data ri reachable from the point (ROO units), see Pathing::flood
    pub fn flood_rd(&mut self, ri: usize, sx: f64, sy: f64) -> Option<(usize, usize, bool, Vec<bool>)> { self.ensure_doors(ri); let place = place!(self, ri); self.pathing.flood(&place, sx, sy) }
    /// GetStepTowards for room data ri (built-in 80 and the Lua API): the step (x, y) in ROO units and the new flags
    pub fn step_towards_rd(&mut self, ri: usize, sx: f64, sy: f64, ex: f64, ey: f64, flags: i32, obj: i32) -> Option<(f64, f64, i32)> {
        self.ensure_doors(ri); let place = place!(self, ri); self.pathing.now_ms = self.wall_ms();
        self.pathing.step_towards(&place, &mut self.rng, sx, sy, ex, ey, flags, obj)
    }
    /// the property index of a property by name (own or inherited)
    pub fn prop_index(&self, class: i32, name: &str) -> Option<usize> {
        let name = name.to_lowercase(); let mut c = class;
        loop { if let Some(v) = self.game.prop_names.get(&c) { if let Some(x) = v.iter().find(|x| x.1 == name) { return Some(x.0 as usize); } } match self.game.classes.get(&c) { Some(k) if k.super_id > 0 => c = k.super_id, _ => return None } }
    }
    /// list.c SendListMessage and its variants: position 0 = the objects in the list, 1 = the first element of each sublist, n = the nth element of each sublist; with a class only objects of that class (or a subclass)
    fn send_list(&mut self, list: i32, pos: i32, ret_false: bool, msg: i32, named: &Named, class: Option<i32>) -> bool {
        let mut result = true; let mut l = list as usize;
        loop {
            if l >= self.lists.len() { self.err("SendListMsg got an invalid list node"); return result; }
            let (first, rest) = self.lists[l];
            let target = if pos == 0 { first } else if tag(first) == T_LIST && (data(first) as usize) < self.lists.len() {
                let mut x = data(first) as usize; let mut ok = true; for _ in 1..pos { let r = self.lists[x].1; if tag(r) != T_LIST { ok = false; break; } x = data(r) as usize; } if ok { self.lists[x].0 } else { 0 }
            } else { self.err("SendListMsg called on an invalid sublist"); 0 };
            if tag(target) == T_OBJECT && self.obj(data(target)).is_some() && class.map_or(true, |c| self.is_a(target, c)) {
                let r = self.send(data(target), msg, named);
                if tag(r) == T_INT && data(r) == 0 { if ret_false { return false; } result = false; }
            }
            if tag(rest) != T_LIST { return result; }
            l = data(rest) as usize;
        }
    }
    pub fn timer_count(&self) -> usize { self.timers.len() }
    pub fn timer_lines(&self, max: usize) -> Vec<String> { let mut t: Vec<_> = self.timers.iter().collect(); t.sort_by_key(|(id, x)| (x.at, **id)); t.iter().take(max).map(|(id, x)| format!("  timer {id}: object {} message {} in {} ms", x.obj, self.msg_name(x.msg), (x.at - self.now_ms).max(0))).collect() }
    pub fn msg_id_by_name(&self, name: &str) -> Option<i32> { self.game.names.iter().find(|(_, n)| n.eq_ignore_ascii_case(name)).map(|(i, _)| *i) }
    /// queue a message to run after the current top-level message (Post)
    pub fn post(&mut self, obj: i32, msg: i32) { self.posted.push_back((obj, msg, vec![])); }
    /// the real clock in ms (the no-way memory of the planner counts wall-clock time, like performance.now() in the TS engine)
    fn wall_ms(&self) -> f64 { use std::time::{SystemTime, UNIX_EPOCH}; SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0) }
    /// commcli.c AddPacket: the data as `size` bytes (1, 2, 4), a string (2 byte length + latin1), a number-object (5) or a resource string (6)
    fn add_packet(&mut self, size: i32, d: i32) {
        if tag(size) != T_INT { self.err("AddPacket wants a size"); return; }
        let (n, t) = (data(size), tag(d));
        let put_str = |p: &mut Vec<u8>, s: &str| { let b: Vec<u8> = s.chars().map(|c| c as u32 as u8).collect(); p.extend_from_slice(&(b.len() as u16).to_le_bytes()); p.extend_from_slice(&b); };
        if t == T_STRING { let s = self.strings.get(data(d) as usize).cloned().unwrap_or_default(); put_str(&mut self.cur_packet, &s); }
        else if t == T_TEMP_STRING { let s = self.temp_string.clone(); put_str(&mut self.cur_packet, &s); }
        else if n == 1 { self.cur_packet.push(data(d) as u8); }
        else if n == 2 { self.cur_packet.extend_from_slice(&(data(d) as u16).to_le_bytes()); }
        else if n == 4 { self.cur_packet.extend_from_slice(&data(d).to_le_bytes()); }
        else if n == 5 { self.cur_packet.extend_from_slice(&((1i32 << 28) | (data(d) & 0x0fff_ffff)).to_le_bytes()); }
        else if n == 6 { if t != T_RESOURCE { self.err("AddPacket can't send a non-resource as a resource string"); return; } match self.resources.get(&data(d)).cloned() { Some(s) => put_str(&mut self.cur_packet, &s), None => self.err("AddPacket can't find the resource") } }
        else { self.err(&format!("AddPacket can't send {n} bytes")); }
    }
    /// LookupString: the text of a string, temp string, resource (language 0) or debug string of the running class
    /// table.c GetTableHash / EqualTableEntry: strings and resources are one key when their trimmed texts match in any case; anything else is its own value
    fn table_key(&self, k: i32) -> i64 {
        match (tag(k), self.str_of(k)) {
            (T_STRING | T_TEMP_STRING | T_RESOURCE, Some(s)) => (s.trim().to_uppercase().bytes().fold(0xcbf29ce484222325u64, |h, c| (h ^ c as u64).wrapping_mul(0x100000001b3)) >> 2 | 1 << 62) as i64,
            _ => k as i64 & 0xffff_ffff,
        }
    }
    /// keys are worked out again after a save is read (older saves keyed names by resource id)
    pub fn rekey_tables(&mut self) {
        let tables = std::mem::take(&mut self.tables);
        self.tables = tables.into_iter().map(|t| t.into_values().map(|e| (self.table_key(e.0), e)).collect()).collect();
    }
    fn str_of(&self, v: i32) -> Option<String> {
        match tag(v) { T_STRING => self.strings.get(data(v) as usize).cloned(), T_TEMP_STRING => Some(self.temp_string.clone()), T_RESOURCE => self.resources.get(&data(v)).cloned(), T_DEBUGSTR => self.game.classes.get(&self.cur_class).and_then(|k| k.dstrs.get(data(v) as usize)).cloned(), _ => None }
    }
    pub fn is_a(&self, v: i32, class: i32) -> bool {
        let Some(o) = (if tag(v) == T_OBJECT { self.obj(data(v)) } else { None }) else { return false };
        let mut c = o.class; loop { if c == class { return true; } match self.game.classes.get(&c) { Some(k) if k.super_id > 0 => c = k.super_id, _ => return false } }
    }
    /// four Kod ints (row, col, finerow, finecol) -> ROO (x, y)
    fn pos_of(&self, v: &[i32]) -> Option<(f64, f64)> { if v.len() < 4 || v[..4].iter().any(|&x| tag(x) != T_INT) { return None; } Some((grid_to_roo(data(v[1]), data(v[3])), grid_to_roo(data(v[0]), data(v[2])))) }
    // ---- the C built-ins (blakserv/ccode.c): the first ones; anything else is counted in `missing` ----
    /// every built-in call is timed; one over SLOW_BUILTIN_MS is counted per built-in number and calling handler (admin `show cost`), and logged the first time (BUILTIN-SLOW)
    pub fn call(&mut self, f: i32, me: i32, loc: &mut [i32], n: &[i32], named: &Named) -> i32 {
        if self.aborted { return 0; }
        if f == 11 { return self.call_inner(f, me, loc, n, named); }   // SendMessage: its time is the nested handler's, already tracked
        let grids0 = if f == 81 { self.pathing.grids.len() } else { 0 }; let plog0 = self.pathing.log.len();
        let goal = if f == 81 && n.len() >= 9 && n[5..9].iter().all(|&v| tag(v) == T_INT && (data(v) as usize) < loc.len()) { n[5..7].iter().map(|&v| data(loc[data(v) as usize])).collect::<Vec<_>>() } else { vec![] };
        let t0 = std::time::Instant::now();
        let r = self.call_inner(f, me, loc, n, named);
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        if let Some(t) = self.builtin_totals.get_mut(f as usize) { t.0 += 1; t.1 += ms; }
        if f == 81 && ms >= SLOW_CALL_MS { let built = self.pathing.grids.len() > grids0; let room = if n.is_empty() { -1 } else { data(n[0]) }; let start = if n.len() > 2 { (data(n[1]), data(n[2])) } else { (0, 0) }; self.note("PATH-SLOW", format!("PATH-SLOW {ms:.1} ms room index {room} start {start:?} goal {goal:?} grid built in this call: {built}, result {}, planner says: {}", data(r), self.pathing.log[plog0.min(self.pathing.log.len())..].join(" | "))); }
        if ms >= SLOW_BUILTIN_MS {
            let k = format!("built-in {f} in {}", self.where_str());
            let e = self.slow_builtins.entry(k.clone()).or_insert((0, 0.0)); e.0 += 1;
            if ms > e.1 { e.1 = ms; if ms >= SLOW_CALL_MS { self.note("BUILTIN-SLOW", format!("BUILTIN-SLOW {k} {ms:.1} ms")); } }
        }
        r
    }
    fn call_inner(&mut self, f: i32, me: i32, loc: &mut [i32], n: &[i32], named: &Named) -> i32 {
        let int = |v: i32| mk(T_INT, v);
        match f {
            1 => { let c = n[0]; if tag(c) != T_CLASS { self.err("CreateObject of non-class"); return 0; } let id = self.create_object(data(c), named); mk(T_OBJECT, id) }
            5 => { let v = n[0]; if tag(v) == T_OBJECT { if let Some(o) = self.obj(data(v)) { return mk(T_CLASS, o.class); } } 0 }
            11 => {   // SendMessage
                let (target, msg) = (n[0], n[1]); if tag(msg) != T_MESSAGE { self.err("send of non-message"); return 0; }
                if tag(target) == T_OBJECT { return self.send(data(target), data(msg), named); }
                if tag(target) == T_INT { let which = data(target); if (0..4).contains(&which) { let id = self.built_in[which as usize]; return self.send(id, data(msg), named); } }
                if tag(target) == T_CLASS {   // sendmsg.c SendBlakodClassMessage: the message goes to every object of that class (or a subclass); returns how many ran
                    let (cid, mut ran) = (data(target), 0); let count = self.objects.len();
                    for id in 0..count { if self.obj(id as i32).is_none() { continue; } if self.is_a(mk(T_OBJECT, id as i32), cid) { self.send(id as i32, data(msg), named); ran += 1; } }
                    return mk(T_INT, ran);
                }
                let m = self.msg_name(data(msg)); self.err(&format!("send {m} to non-object {},{}", tag(target), data(target))); 0
            }
            12 => {   // PostMessage
                let (mut t, m) = (n[0], n[1]); if tag(m) != T_MESSAGE { self.err("post of non-message"); return 0; }
                if tag(t) == T_INT { let w = data(t); if !(0..4).contains(&w) { self.err("post to bad built-in"); return 0; } t = mk(T_OBJECT, self.built_in[w as usize]); }
                if tag(t) != T_OBJECT { self.err("post to non-object"); return 0; }
                self.posted.push_back((data(t), data(m), named.clone())); 0
            }
            13..=16 => {   // SendListMsg[Break] / SendListMsgByClass[Break]: list, position (0 = the elements are objects, k = k-th element of each sublist), [class], message
                let by_class = f >= 15; let ret_false = f == 14 || f == 16; let list = n[0]; if tag(list) != T_LIST { return KOD_TRUE; }
                let pos = n[1]; let ci = if by_class { 3 } else { 2 };
                let cls = if by_class { if tag(n[2]) != T_CLASS { self.err("SendListMsgByClass non-class"); return KOD_TRUE; } Some(data(n[2])) } else { None };
                let m = n[ci]; if tag(pos) != T_INT || data(pos) < 0 || tag(m) != T_MESSAGE { self.err("SendListMsg bad arguments"); return KOD_TRUE; }
                let mut r = KOD_TRUE; let mut l = list;
                while tag(l) == T_LIST && (data(l) as usize) < self.lists.len() {
                    let (el, rest) = self.lists[data(l) as usize]; l = rest;
                    let target = if data(pos) == 0 { el } else if tag(el) == T_LIST { let mut x = el; for _ in 1..data(pos) { if tag(x) != T_LIST { break; } x = self.lists[data(x) as usize].1; } if tag(x) == T_LIST { self.lists[data(x) as usize].0 } else { 0 } } else { 0 };
                    if tag(target) != T_OBJECT { continue; }
                    if let Some(c) = cls { let Some(o) = self.obj(data(target)) else { continue }; let mut k = o.class; let mut ok = false; loop { if k == c { ok = true; break; } match self.game.classes.get(&k) { Some(kk) if kk.super_id > 0 => k = kk.super_id, _ => break } } if !ok { continue; } }
                    let v = self.send(data(target), data(m), named);
                    if tag(v) == T_INT && data(v) == 0 { if ret_false { return KOD_FALSE; } r = KOD_FALSE; }
                }
                r
            }
            23 => { let mut i = 0; while i + 1 < n.len() { self.add_packet(n[i], n[i + 1]); i += 2; } 0 }   // AddPacket(size, data, ...) (commcli.c)
            24 | 25 => { let sv = n[0]; if tag(sv) != T_SESSION { self.err(&format!("SendPacket to non-session {}", tag(sv))); return 0; } let body = if f == 25 { self.cur_packet.clone() } else { std::mem::take(&mut self.cur_packet) }; if !body.is_empty() { self.outbox.push((data(sv), body)); } 0 }
            26 => { self.cur_packet.clear(); 0 }
            22 => {   // Debug: silent unless PRIME_DEBUG is set, then one line on stderr (server.log) with the arguments joined
                if self.debug_on {
                    if self.debug_win.0.elapsed().as_secs() >= 1 { if self.debug_win.2 > 0 { eprintln!("DEBUG ({} lines suppressed in the last second)", self.debug_win.2); } self.debug_win = (std::time::Instant::now(), 0, 0); }
                    if self.debug_win.1 >= MAX_DEBUG_PER_SEC { self.debug_win.2 += 1; return 0; } self.debug_win.1 += 1;
                    let t: Vec<String> = n.iter().map(|&v| match tag(v) { T_INT => data(v).to_string(), _ => self.str_of(v).unwrap_or_else(|| "?".into()) }).collect();
                    eprintln!("DEBUG {}", t.join(" "));
                }
                0
            }
            35 => {   // SetString(dest, src): a string, a message or class name, or an int 
                let (mut d, src) = (n[0], n[1]); let sd = data(src);
                if tag(d) == T_NIL { self.strings.push(String::new()); d = mk(T_STRING, (self.strings.len() - 1) as i32); } else if tag(d) != T_STRING { self.err("SetString non-string"); return 0; }
                let text = match tag(src) {
                    T_STRING => self.strings.get(sd as usize).cloned(), T_DEBUGSTR => self.str_of(src), T_TEMP_STRING => Some(self.temp_string.clone()), T_INT => Some(sd.to_string()), T_RESOURCE => self.resources.get(&sd).cloned(), T_MESSAGE => Some(self.msg_name(sd)), T_CLASS => self.game.classes.get(&sd).map(|k| k.name.clone()), T_INT => Some(sd.to_string()),
                    t => { self.err(&format!("SetString from tag {t} not ported")); return 0; }
                };
                match text { Some(t) => { self.strings[data(d) as usize] = t; d } None => { self.err("SetString from invalid source"); 0 } }
            }
            36 => { self.strings.push(String::new()); mk(T_STRING, (self.strings.len() - 1) as i32) }   // CreateString
            51 => {   // CreateTimer
                let (o, m, ms) = (n[0], n[1], n[2]);
                if tag(o) != T_OBJECT || tag(m) != T_MESSAGE || tag(ms) != T_INT || data(ms) < 0 { self.err("CreateTimer bad arguments"); return 0; }
                let id = self.next_timer; self.next_timer += 1; self.timers.insert(id, Timer { obj: data(o), msg: data(m), at: self.now_ms + data(ms) as i64 }); mk(T_TIMER, id)
            }
            52 => { let t = n[0]; if tag(t) != T_TIMER { self.err("DeleteTimer of non-timer"); return 0; } int(self.timers.remove(&data(t)).is_some() as i32) }
            53 => { let t = n[0]; if tag(t) == T_TIMER { if let Some(x) = self.timers.get(&data(t)) { return int((x.at - self.now_ms).max(0) as i32); } } self.err("GetTimeRemaining of unknown timer"); 0 }
            54 => int((tag(n[0]) == T_TIMER) as i32),
            61 => {   // CreateRoomData(resource): a NEW room data on every call (each Room object loads its own copy)
                if tag(n[0]) != T_RESOURCE { self.err("LoadRoom non-resource"); return 0; }
                let Some(name) = self.resources.get(&data(n[0])).cloned() else { self.err(&format!("LoadRoom: no resource {}", data(n[0]))); return 0 };
                match self.load_room_data(&name) { Ok(i) => mk(T_ROOM_DATA, i as i32), Err(e) => { self.err(&format!("LoadRoom {name}: {e}")); 0 } }
            }
            63 => {   // RoomData(room) -> [ rows, cols, security, rowsHigh, colsHigh ]
                if tag(n[0]) != T_ROOM_DATA || data(n[0]) as usize >= self.rooms.len() { self.err("RoomData bad room"); return 0; }
                let r = &self.rooms[data(n[0]) as usize].facts; let xs = [r.cols_high, r.rows_high, r.security, r.cols, r.rows];
                let mut l = 0; for x in xs { let c = self.cons(mk(T_INT, x), l); l = mk(T_LIST, c); } l
            }
            75 | 76 | 77 => {   // BlockerAdd / BlockerMove / BlockerRemove (room, object, row, col, finerow, finecol)
                let ri = data(n[0]) as usize; if tag(n[0]) != T_ROOM_DATA || ri >= self.rooms.len() || tag(n[1]) != T_OBJECT || (f != 77 && n.len() < 6) { self.err("Blocker bad arguments"); return 0; }
                let o = data(n[1]); let pos = if f != 77 { self.pos_of(&n[2..6]) } else { None };
                if f != 77 && pos.is_none() { self.err("Blocker bad arguments"); return 0; }
                let bl = &mut self.rooms[ri].blockers;
                match f {
                    75 => { let (x, y) = pos.unwrap(); bl.insert(0, (o, x, y)); mk(T_INT, 1) }
                    76 => { let (x, y) = pos.unwrap(); match bl.iter_mut().find(|b| b.0 == o) { Some(b) => { b.1 = x; b.2 = y; mk(T_INT, 1) } None => mk(T_INT, 0) } }
                    _ => match bl.iter().position(|b| b.0 == o) { Some(i) => { bl.remove(i); mk(T_INT, 1) } None => mk(T_INT, 0) },
                }
            }
            70 => {   // LineOfSight(room, start row,col,finerow,finecol, end ...): both ends are raised by the object height (768) above the floor with the depth modifier
                if tag(n[0]) != T_ROOM_DATA || data(n[0]) as usize >= self.rooms.len() || n.len() < 9 { self.err("LineOfSight bad arguments"); return mk(T_INT, 0); }
                let (Some((sx, sy)), Some((ex, ey))) = (self.pos_of(&n[1..5]), self.pos_of(&n[5..9])) else { self.err("LineOfSight bad arguments"); return mk(T_INT, 0) };
                let room = &self.rooms[data(n[0]) as usize].room; let z = |x: f64, y: f64| room.height(x, y).map_or(0.0, |h| h.1) + 768.0;
                mk(T_INT, room.line_of_sight((sx, sy, z(sx, sy)), (ex, ey, z(ex, ey))) as i32)
            }
            73 => {   // CanMoveInRoom(room, start row,col,finerow,finecol, dest ..., object, moveOutsideBSP): the player's own walk, a door square entered, then the other bodies (blocker circles)
                if tag(n[0]) != T_ROOM_DATA || data(n[0]) as usize >= self.rooms.len() || n.len() < 11 || tag(n[9]) != T_OBJECT || tag(n[10]) != T_INT { self.err("CanMoveInRoom bad arguments"); return 0; }
                let (Some((sx, sy)), Some((ex, ey))) = (self.pos_of(&n[1..5]), self.pos_of(&n[5..9])) else { self.err("CanMoveInRoom bad arguments"); return 0 };
                let ri = data(n[0]) as usize; let place = place!(self, ri);
                mk(T_INT, self.pathing.can_move(&place, sx, sy, ex, ey, data(n[9]), true, data(n[10]) == 0) as i32)
            }
            82 => {   // ExplainMove(room, start ..., dest ..., object, *o1, *o2, *o3, *o4): the verdict (0 allowed, 1 walk refuses, 2 a body, 4 a door square), the four details written to the local numbers; 3 = bad arguments
                if tag(n[0]) != T_ROOM_DATA || data(n[0]) as usize >= self.rooms.len() || n.len() < 14 || tag(n[9]) != T_OBJECT || n[10..14].iter().any(|&v| tag(v) != T_INT || data(v) < 0 || data(v) as usize >= loc.len() || tag(loc[data(v) as usize]) != T_INT) { return mk(T_INT, 3); }
                let (Some((sx, sy)), Some((ex, ey))) = (self.pos_of(&n[1..5]), self.pos_of(&n[5..9])) else { return mk(T_INT, 3) };
                let ri = data(n[0]) as usize; let place = place!(self, ri); let r = self.pathing.explain(&place, sx, sy, ex, ey, data(n[9]));
                for k in 0..4 { loc[data(n[10 + k]) as usize] = mk(T_INT, r[k + 1]); } mk(T_INT, r[0])
            }
            79 => {   // GetRandomPoint(room, maxattempts, *row, *col, *finerow, *finecol) -> TRUE and the four local numbers written, or FALSE
                if tag(n[0]) != T_ROOM_DATA || data(n[0]) as usize >= self.rooms.len() || n.len() < 6 || tag(n[1]) != T_INT || n[2..6].iter().any(|&v| tag(v) != T_INT || data(v) < 0 || data(v) as usize >= loc.len()) { self.err("GetRandomPoint bad arguments"); return mk(T_INT, 0); }
                let ri = data(n[0]) as usize; let place = place!(self, ri);
                match crate::path::random_point(&place, &mut self.rng, data(n[1])) { Some((r, c, fr, fc)) => { for (k, v) in [r, c, fr, fc].iter().enumerate() { loc[data(n[2 + k]) as usize] = mk(T_INT, *v); } mk(T_INT, 1) } None => mk(T_INT, 0) }
            }
            80 => {   // GetStepTowards(room, start ..., dest row,col,finerow,finecol (LOCAL NUMBERS: the goal in, the step out), stateflags, object) -> the new flags, or nil
                if tag(n[0]) != T_ROOM_DATA || data(n[0]) as usize >= self.rooms.len() || n.len() < 11 || tag(n[9]) != T_INT || tag(n[10]) != T_OBJECT || n[5..9].iter().any(|&v| tag(v) != T_INT || data(v) < 0 || data(v) as usize >= loc.len()) { self.err("GetStepTowards bad arguments"); return 0; }
                let Some((sx, sy)) = self.pos_of(&n[1..5]) else { self.err("GetStepTowards bad arguments"); return 0 };
                let dv: Vec<usize> = n[5..9].iter().map(|&v| data(v) as usize).collect();
                let (ex, ey) = (grid_to_roo(data(loc[dv[1]]), data(loc[dv[3]])), grid_to_roo(data(loc[dv[0]]), data(loc[dv[2]])));
                let ri = data(n[0]) as usize;
                let Some((x, y, fl)) = self.step_towards_rd(ri, sx, sy, ex, ey, data(n[9]), data(n[10])) else { return 0 };
                let (kx, ky) = ((x / 16.0).trunc() as i32, (y / 16.0).trunc() as i32);
                loc[dv[3]] = mk(T_INT, kx % 64); loc[dv[2]] = mk(T_INT, ky % 64); loc[dv[1]] = mk(T_INT, kx / 64 + 1); loc[dv[0]] = mk(T_INT, ky / 64 + 1);
                mk(T_INT, fl)
            }
            81 => {   // FindPathStep(room, start ..., dest row,col,finerow,finecol (LOCAL NUMBERS, in and out), object) -> 1 and the dest written
                if tag(n[0]) != T_ROOM_DATA || data(n[0]) as usize >= self.rooms.len() || n.len() < 10 || tag(n[9]) != T_OBJECT || n[5..9].iter().any(|&v| tag(v) != T_INT || data(v) < 0 || data(v) as usize >= loc.len() || tag(loc[data(v) as usize]) != T_INT) { self.err("FindPathStep bad arguments"); return mk(T_INT, 0); }
                let Some((sx, sy)) = self.pos_of(&n[1..5]) else { self.err("FindPathStep bad arguments"); return mk(T_INT, 0) };
                let dv: Vec<usize> = n[5..9].iter().map(|&v| data(v) as usize).collect();
                let (ex, ey) = (grid_to_roo(data(loc[dv[1]]), data(loc[dv[3]])), grid_to_roo(data(loc[dv[0]]), data(loc[dv[2]])));
                let ri = data(n[0]) as usize; self.ensure_doors(ri); let place = place!(self, ri);
                let Some((x, y)) = self.pathing.find_step(&place, sx, sy, ex, ey, data(n[9]), crate::path::DEFAULT_GOAL_RADIUS) else { return mk(T_INT, 0) };
                let (kx, ky) = ((x / 16.0).trunc() as i32, (y / 16.0).trunc() as i32);
                loc[dv[3]] = mk(T_INT, kx % 64); loc[dv[2]] = mk(T_INT, ky % 64); loc[dv[1]] = mk(T_INT, kx / 64 + 1); loc[dv[0]] = mk(T_INT, ky / 64 + 1);
                mk(T_INT, 1)
            }
            83 => {   // SetBodyRadius([radius 64..1024]) -> the old radius
                let old = self.pathing.body_radius as i32; if n.len() == 1 && tag(n[0]) == T_INT && (64..=1024).contains(&data(n[0])) { self.pathing.body_radius = data(n[0]) as f64; } mk(T_INT, old)
            }
            84 => {   // AvoidSquare(row, col): a door square no move may enter (at most 64) -> how many
                if n.len() == 2 && tag(n[0]) == T_INT && tag(n[1]) == T_INT && self.pathing.avoid.len() < 64 { self.pathing.avoid.push((data(n[0]) as i64, data(n[1]) as i64)); } mk(T_INT, self.pathing.avoid.len() as i32)
            }
            85 => { self.pathing.avoid.clear(); mk(T_INT, 0) }   // ClearAvoid
            74 => {   // GetLocationInfo(room, queryflags, row, col, finerow, finecol, *returnflags, *floorheight, *floorheightwd, *ceilingheight, *serverid): the last five are local numbers to write into
                if tag(n[0]) != T_ROOM_DATA || data(n[0]) as usize >= self.rooms.len() || n.len() < 11 || tag(n[1]) != T_INT || n[6..11].iter().any(|&v| tag(v) != T_INT) { self.err("GetLocationInfo bad arguments"); return 0; }
                let Some((x, y)) = self.pos_of(&n[2..6]) else { self.err("GetLocationInfo bad arguments"); return 0 };
                let (q, d) = (data(n[1]), &self.rooms[data(n[0]) as usize]); let mut flags = 0; let mut h = None;
                if q & 2 != 0 { if x <= 0.0 { flags |= 8 } else if x >= d.room.max_x { flags |= 2 } if y <= 0.0 { flags |= 1 } else if y >= d.room.max_y { flags |= 4 } }
                if q & 4 != 0 && d.blockers.iter().any(|b| (x - b.1).powi(2) + (y - b.2).powi(2) < 768.0 * 768.0) { flags |= 0x100; }
                if q & 1 != 0 { h = d.room.height(x, y); if let Some((_, _, _, s)) = &h { flags |= 0x10; if s.floor_type > 0 { flags |= 0x20; } if s.ceil_type > 0 { flags |= 0x40; } } }
                let out: Vec<usize> = n[6..11].iter().map(|&v| data(v) as usize).collect();
                loc[out[0]] = mk(T_INT, flags);
                if let Some((f, fwd, c, s)) = h { loc[out[1]] = mk(T_INT, roo_to_kod(f)); loc[out[2]] = mk(T_INT, roo_to_kod(fwd)); loc[out[3]] = mk(T_INT, roo_to_kod(c)); loc[out[4]] = mk(T_INT, s.server_id as i32); }
                else if q & 1 != 0 { for k in 1..4 { loc[out[k]] = mk(T_INT, 0); } }   // no floor under the point: C still writes the three heights (uninitialised floats there), so they are ints, never nil; the server id stays untouched like C
                mk(T_INT, 1)
            }
            59 => {   // MoveSector(room, serverid, animation, height, speed): returns FALSE like C
                let ri = data(n[0]) as usize; if tag(n[0]) != T_ROOM_DATA || ri >= self.rooms.len() || n.len() < 5 || n[1..5].iter().any(|&v| tag(v) != T_INT) { self.err("MoveSector bad arguments"); return mk(T_INT, 0); }
                std::rc::Rc::make_mut(&mut self.rooms[ri].room).move_sector(data(n[1]), data(n[2]), data(n[3])); mk(T_INT, 0)
            }
            60 => {   // ChangeTexture(room, serverid, newtexture, flags): returns nil
                let ri = data(n[0]) as usize; if tag(n[0]) != T_ROOM_DATA || ri >= self.rooms.len() || n.len() < 4 || n[1..4].iter().any(|&v| tag(v) != T_INT) { self.err("ChangeTexture bad arguments"); return 0; }
                std::rc::Rc::make_mut(&mut self.rooms[ri].room).change_texture(data(n[1]), data(n[2]), data(n[3])); 0
            }
            114 => {   // Last(list)
                let mut l = n[0]; if tag(l) != T_LIST { self.err("Last non-list"); return 0; }
                while tag(self.lists[data(l) as usize].1) == T_LIST { l = self.lists[data(l) as usize].1; } self.lists[data(l) as usize].0
            }
            116 => {   // GetListElemByClass(list, class): the first object element that is of the class
                let (list, c) = (n[0], n[1]); if tag(list) != T_LIST || tag(c) != T_CLASS { return 0; }
                let mut l = list; while tag(l) == T_LIST { let el = self.lists[data(l) as usize].0; if self.is_a(el, data(c)) { return el; } l = self.lists[data(l) as usize].1; } 0
            }
            117 => {   // GetListNode(list, position, elem): the sublist whose position-th element equals elem
                let (list, pos, elem) = (n[0], n[1], n[2]); if tag(list) != T_LIST || tag(pos) != T_INT || data(pos) < 1 || elem == 0 { return 0; }
                let mut l = list;
                while tag(l) == T_LIST {
                    let sub = self.lists[data(l) as usize].0; if tag(sub) != T_LIST { self.err("GetListNode invalid list"); return 0; }
                    let mut x = sub; for _ in 1..data(pos) { if tag(x) != T_LIST { break; } x = self.lists[data(x) as usize].1; }
                    let nth = if tag(x) == T_LIST { self.lists[data(x) as usize].0 } else { 0 };
                    if nth == elem { return sub; } l = self.lists[data(l) as usize].1;
                }
                0
            }
            31 | 32 => {   // StringEqual / StringContain: case-insensitive on the trimmed texts, empty never matches
                let (a, b) = (self.str_of(n[0]), self.str_of(n[1]));
                let (Some(a), Some(b)) = (a, b) else { if tag(n[0]) == T_RESOURCE || tag(n[1]) == T_RESOURCE { return mk(T_INT, 0); } self.err("StringEqual/Contain bad arguments"); return 0 };
                let (a, b) = (a.trim_matches(|c| " \t\n\r".contains(c)).to_uppercase(), b.trim_matches(|c| " \t\n\r".contains(c)).to_uppercase());
                mk(T_INT, (!a.is_empty() && !b.is_empty() && if f == 31 { a == b } else { a.contains(&b) }) as i32)
            }
            43 => match self.str_of(n[0]) { Some(s) => mk(T_INT, s.encode_utf16().count() as i32), None => { self.err("StringLength of a non-string"); 0 } },
            44 => { let (a, b) = (self.str_of(n[0]), self.str_of(n[1])); let (Some(a), Some(b)) = (a, b) else { self.err("StringConsistsOf of a non-string"); return 0 }; mk(T_INT, a.chars().all(|c| b.contains(c)) as i32) }
            34 => {   // ParseString(temp string, separators (debug string), message): the message is sent once per token, the token in the temp string
                if tag(n[0]) != T_TEMP_STRING || tag(n[1]) != T_DEBUGSTR || tag(n[2]) != T_MESSAGE { self.err("ParseString bad arguments"); return 0; }
                let seps = self.str_of(n[1]).unwrap_or_default(); let whole = self.temp_string.clone(); let (mut tokens, mut cur) = (vec![], String::new());
                for ch in whole.chars() { if seps.contains(ch) { if !cur.is_empty() { tokens.push(std::mem::take(&mut cur)); } } else { cur.push(ch); } } if !cur.is_empty() { tokens.push(cur); }
                for t in tokens { self.temp_string = t; self.send(me, data(n[2]), &vec![(14, mk(T_TEMP_STRING, 0))]); } 0
            }
            40 => mk(T_TEMP_STRING, 0),
            39 => { self.temp_string.clear(); mk(T_TEMP_STRING, 0) }
            38 => { let v = n[0]; if tag(v) == T_INT { self.temp_string += &data(v).to_string(); } else { match self.str_of(v) { Some(t) => self.temp_string += &t, None => self.err("AppendTempString bad argument") } } 0 }
            33 => {   // SetResource(resource, string): only dynamic resources (new character names) can change
                if tag(n[0]) != T_RESOURCE || data(n[0]) < self.first_dynamic_resource { self.err("SetResource of a fixed resource"); return 0; }
                match self.str_of(n[1]) { Some(t) => { self.resources.insert(data(n[0]), t); } None => self.err("SetResource from a non-string") } 0
            }
            108 => {   // SetFirst(list, value): returns the value
                let l = n[0]; if tag(l) != T_LIST || data(l) as usize >= self.lists.len() { self.err("SetFirst of a non-list"); return 0; }
                self.lists[data(l) as usize].0 = n[1]; n[1]
            }
            122 => {   // GetDateAndTime(*year, *month, *day, *hour, *minute, *second): local time into the six local numbers
                let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64); let (y, mo, d, h, mi, s2) = civil(secs + local_offset_secs());
                for (i, x) in [y, mo, d, h, mi, s2].iter().enumerate() { if i < n.len() && tag(n[i]) == T_INT && (data(n[i]) as usize) < loc.len() { loc[data(n[i]) as usize] = mk(T_INT, *x as i32); } } 0
            }
            100 => {   // AppendListElem(elem, list)
                let (src, list) = (n[0], n[1]); if tag(list) != T_LIST && tag(list) != T_NIL { self.err("AppendListElem non-list"); return list; }
                let node = { let c = self.cons(src, 0); mk(T_LIST, c) }; if tag(list) == T_NIL { return node; }
                let mut l = list; while tag(self.lists[data(l) as usize].1) == T_LIST { l = self.lists[data(l) as usize].1; } self.lists[data(l) as usize].1 = node; list
            }
            101 => { let (s, d) = (n[0], n[1]); if tag(d) != T_LIST && tag(d) != T_NIL { self.err("cons onto non-list"); return d; } let c = self.cons(s, d); mk(T_LIST, c) }
            102 => { let l = n[0]; if tag(l) == T_LIST { self.lists.get(data(l) as usize).map_or(0, |x| x.0) } else { 0 } }
            103 => { let l = n[0]; if tag(l) == T_LIST { self.lists.get(data(l) as usize).map_or(0, |x| x.1) } else { 0 } }
            104 => { let mut l = n[0]; let mut c = 0; while tag(l) == T_LIST && (data(l) as usize) < self.lists.len() { c += 1; l = self.lists[data(l) as usize].1; } int(c) }
            105 => { let mut l = n[0]; let k = data(n[1]); for _ in 1..k { if tag(l) != T_LIST { return 0; } l = self.lists[data(l) as usize].1; } if tag(l) == T_LIST { self.lists[data(l) as usize].0 } else { 0 } }
            106 => { let mut r = 0; for i in (0..n.len()).rev() { let c = self.cons(n[i], r); r = mk(T_LIST, c); } r }
            107 => { let t = tag(n[0]); int((t == T_LIST || t == T_NIL) as i32) }
            109 => {   // SetNth(list, n, value)
                let (mut l, k, v) = (n[0], n[1], n[2]); if tag(l) != T_LIST || tag(k) != T_INT { self.err("SetNth bad arguments"); return 0; }
                for _ in 1..data(k) { if tag(l) != T_LIST { self.err("SetNth past end"); return 0; } l = self.lists[data(l) as usize].1; }
                if tag(l) == T_LIST { self.lists[data(l) as usize].0 = v; } 0
            }
            111 => {   // FindListElem
                let (list, e) = (n[0], n[1]); if tag(list) == T_NIL { return int(0); } if tag(list) != T_LIST { self.err("FindListElem non-list"); return 0; }
                let (mut l, mut i) = (list, 1); while tag(l) == T_LIST { if self.lists[data(l) as usize].0 == e { return int(i); } l = self.lists[data(l) as usize].1; i += 1; } int(0)
            }
            110 => {   // DelListElem: the list without the first occurrence of elem
                let (list, e) = (n[0], n[1]); if tag(list) != T_LIST { self.err("DelListElem non-list"); return 0; }
                if self.lists[data(list) as usize].0 == e { return self.lists[data(list) as usize].1; }
                let mut l = list; while tag(self.lists[data(l) as usize].1) == T_LIST { let nx = self.lists[data(l) as usize].1; if self.lists[data(nx) as usize].0 == e { self.lists[data(l) as usize].1 = self.lists[data(nx) as usize].1; return list; } l = nx; } list
            }
            118 => {   // ListCopy: the spine and, recursively, nested lists in first position
                fn copy(vm: &mut Vm, l: i32) -> i32 {
                    if tag(l) != T_LIST || data(l) as usize >= vm.lists.len() { return l; }
                    let (f0, r0) = vm.lists[data(l) as usize]; let f = if tag(f0) == T_LIST { copy(vm, f0) } else { f0 }; let r = copy(vm, r0); let c = vm.cons(f, r); mk(T_LIST, c)
                }
                let l = n[0]; if tag(l) != T_LIST { if tag(l) != T_NIL { self.err("ListCopy of non-list"); } return 0; } copy(self, l)
            }
            120 => int((std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) as i64 - 1_760_000_000) as i32),   // GetTime
            121 => int((self.now_ms & 0x0fff_ffff) as i32),  // GetTickCount
            131 => { if tag(n[0]) != T_INT { self.err("Abs non-int"); return 0; } int(data(n[0]).abs()) }
            132 => {   // Bound(v, lo, hi)
                let (v, lo, hi) = (n[0], n[1], n[2]); if tag(v) != T_INT || (lo != 0 && tag(lo) != T_INT) || (hi != 0 && tag(hi) != T_INT) { self.err("Bound bad arguments"); return 0; }
                let mut x = data(v); if lo != 0 && x < data(lo) { x = data(lo); } if hi != 0 && x > data(hi) { x = data(hi); } int(x)
            }
            133 => { let v = n[0]; if tag(v) != T_INT { self.err("Sqrt can't use non int"); return 0; } if data(v) < 0 { self.err("Sqrt result undefined for negative value"); return 0; } int((data(v) as f64).sqrt() as i32) }
            141 => { self.tables.push(HashMap::new()); mk(T_TABLE, (self.tables.len() - 1) as i32) }
            142 | 143 | 144 => {
                let t = n[0]; if tag(t) != T_TABLE { self.err("table builtin on non-table"); return 0; }
                let k = self.table_key(n[1]); let ti = data(t) as usize;
                match f { 142 => { self.tables[ti].insert(k, (n[1], n[2])); 0 } 143 => self.tables[ti].get(&k).map_or(0, |e| e.1), _ => { self.tables[ti].remove(&k); 0 } }
            }
            146 => int((tag(n[0]) == T_TABLE && (data(n[0]) as usize) < self.tables.len()) as i32),
            161 => int((tag(n[0]) == T_OBJECT && self.obj(data(n[0])).is_some()) as i32),
            201 => {   // Random
                let (lo, hi) = (n[0], n[1]); if tag(lo) != T_INT || tag(hi) != T_INT || data(lo) > data(hi) { self.err("Random bad bounds"); return 0; }
                int(data(lo) + self.rng.kod_random() % (data(hi) - data(lo) + 1))
            }
            210 => 0,   // RecordStat
            13 | 14 | 15 | 16 => {   // SendListMsg[Break] (list, pos, message, ...) and SendListMsgByClass[Break] (list, pos, class, message, ...): list.c SendListMessage and its variants
                let by_class = f >= 15; let (mi, ci) = if by_class { (3, 2) } else { (2, 0) };
                if tag(n[0]) == T_NIL { return KOD_TRUE; }
                if tag(n[1]) != T_INT || data(n[1]) < 0 { self.err("SendListMsg: non-int list position"); return KOD_TRUE; }
                let mut msg = n[mi]; if tag(msg) == T_STRING { let name = self.str_of(msg).unwrap_or_default().to_lowercase(); match self.game.names.iter().find(|(_, nm)| nm.to_lowercase() == name) { Some((id, _)) => msg = mk(T_MESSAGE, *id), None => { self.err("SendListMsg: bad message name"); return KOD_TRUE; } } }
                if tag(msg) != T_MESSAGE { self.err("SendListMsg: not a message"); return KOD_TRUE; }
                if tag(n[0]) != T_LIST { self.err("SendListMsg: not a list"); return KOD_TRUE; }
                let class = if by_class { Some(data(n[ci])) } else { None };
                int(self.send_list(data(n[0]), data(n[1]), f == 14 || f == 16, data(msg), named, class) as i32)
            }
            19 => { self.save_requested = true; self.strings.push("0".into()); mk(T_STRING, (self.strings.len() - 1) as i32) }   // SaveGame: the server's main loop saves; returns the time as a string
            20 => { self.err("LoadGame is not supported (restart the server with the save file)"); 0 }
            21 => {   // GodLog: logged with the handler's name
                let mut s = format!("[{}] ", self.where_str()); for &x in n { s += &match tag(x) { T_INT => data(x).to_string(), T_NIL => "$".into(), _ => self.str_of(x).unwrap_or_else(|| format!("{}:{}", tag(x), data(x))) }; } self.log.push(format!("godlog {s}")); 0
            }
            27 => { if tag(n[0]) != T_SESSION { self.err("GetInactiveTime non-session"); return 0; } let last = self.session_last_msg.get(&data(n[0])).copied().unwrap_or(self.now_ms); int(((self.now_ms - last) / 1000).max(0) as i32) }
            30 => int((tag(n[0]) == T_STRING) as i32),
            37 => {   // StringSubstitute(dest, old, new): the first match of old (case-insensitive) in dest becomes new; returns 1 if it did
                let (dv, ov) = (n[0], n[1]); if tag(dv) != T_STRING && tag(dv) != T_TEMP_STRING { self.err("StringSubstitute can't modify a non-string"); return 0; }
                let Some(old) = (match tag(ov) { T_STRING | T_TEMP_STRING | T_RESOURCE | T_DEBUGSTR => self.str_of(ov), _ => None }) else { self.err("StringSubstitute bad string to replace"); return 0 };
                if old.is_empty() || old.len() > 2048 { self.err("StringSubstitute empty or long string to replace"); return 0; }
                let Some(new) = self.str_of(n[2]) else { self.err("StringSubstitute bad replacement"); return 0 };
                let dest = self.str_of(dv).unwrap_or_default(); if dest.len() - 0 + new.len() > 2048 + old.len() { self.err("StringSubstitute: string too long"); return 0; }
                let (dl, ol) = (dest.to_ascii_lowercase(), old.to_ascii_lowercase());
                match dl.find(&ol) { Some(p) => { let r = format!("{}{}{}", &dest[..p], new, &dest[p + old.len()..]); if tag(dv) == T_STRING { self.strings[data(dv) as usize] = r; } else { self.temp_string = r; } mk(T_INT, 1) } None => mk(T_INT, 0) }
            }
            62 => 0,   // FreeRoom: rooms stay loaded (their memory is shared and small)
            69 => {   // LineOfSightView(angle, source row,col,finerow,finecol, target ...): roofile.c BSPLineOfSightView, the view frustum test in f32 like C (no walls)
                if n.len() < 9 || tag(n[0]) != T_INT { self.err("LineOfSightView bad arguments"); return mk(T_INT, 0); }
                let (Some((sx, sy)), Some((ex, ey))) = (self.pos_of(&n[1..5]), self.pos_of(&n[5..9])) else { self.err("LineOfSightView bad arguments"); return mk(T_INT, 0) };
                let rad = ((data(n[0]) % 4096) as f32) * 6.283185307f32 / 4096.0f32;
                let (ex, ey) = ((ex - sx) as f32, (ey - sy) as f32);
                let (ca, cb) = (rad.cos() * 1024.0f32, rad.sin() * 1024.0f32);
                let ok = ca * ex + cb * ey >= 0.0 && (-cb + ca * 600.0f32 / 512.0f32) * ex + (ca + cb * 600.0f32 / 512.0f32) * ey >= 0.0 && (cb + ca * 600.0f32 / 512.0f32) * ex + (-ca + cb * 600.0f32 / 512.0f32) * ey >= 0.0;
                mk(T_INT, ok as i32)
            }
            72 => { match tag(n[0]) { T_STRING | T_TEMP_STRING => { let s = self.str_of(n[0]).unwrap_or_default(); let t = s.trim_start(); let (sign, d) = match t.strip_prefix('-') { Some(r) => (-1i64, r), None => (1, t.strip_prefix('+').unwrap_or(t)) }; let digits: String = d.chars().take_while(|c| c.is_ascii_digit()).collect(); int((sign * digits.parse::<i64>().unwrap_or(0)) as i32) } _ => { self.err("StringToNumber of a non-string"); 0 } } }
            98 => {   // DelLastListElem(list): the list without its last element (nil stays nil)
                if tag(n[0]) != T_LIST { self.err("DelLastListElem of a non-list"); return 0; }
                let first = data(n[0]) as usize; if first >= self.lists.len() { self.err("DelLastListElem bad list"); return 0; }
                if tag(self.lists[first].1) != T_LIST { return 0; }
                let mut l = first; loop { let r = self.lists[l].1; let nx = data(r) as usize; if tag(self.lists[nx].1) != T_LIST { self.lists[l].1 = self.lists[nx].1; break; } l = nx; }
                n[0]
            }
            113 => {   // InsertListElem(list, n, value): value becomes the nth element (1 = new head)
                let (l, k, val) = (n[0], n[1], n[2]); if tag(l) != T_LIST && tag(l) != T_NIL { self.err("InsertListElem into a non-list"); return l; }
                if tag(k) != T_INT { self.err("InsertListElem with a non-int position"); return l; }
                if data(k) == 1 || tag(l) == T_NIL { let c = self.cons(val, l); return mk(T_LIST, c); }
                if data(k) == 0 { self.err("InsertListElem position 0"); return l; }
                let mut prev = data(l) as usize;
                for _ in 2..data(k) { let r = self.lists[prev].1; if tag(r) != T_LIST { break; } prev = data(r) as usize; }
                let after = self.lists[prev].1; let c = self.cons(val, after); self.lists[prev].1 = mk(T_LIST, c); l
            }
            115 => {   // IsListMatch(list1, list2): same elements, nested lists compared the same way
                fn same(vm: &Vm, a: i32, b: i32) -> bool {
                    let (mut x, mut y) = (a, b);
                    loop {
                        if tag(x) != T_LIST || tag(y) != T_LIST || data(x) as usize >= vm.lists.len() || data(y) as usize >= vm.lists.len() { return false; }
                        let ((f1, r1), (f2, r2)) = (vm.lists[data(x) as usize], vm.lists[data(y) as usize]);
                        if tag(f1) == T_LIST && tag(f2) == T_LIST { if !same(vm, f1, f2) { return false; } } else if f1 != f2 { return false; }
                        if tag(r1) == T_NIL || tag(r2) == T_NIL { return tag(r1) == T_NIL && tag(r2) == T_NIL; }
                        x = r1; y = r2;
                    }
                }
                if tag(n[0]) != T_LIST || tag(n[1]) != T_LIST { self.err("IsListMatch of a non-list"); return 0; }
                int(same(self, n[0], n[1]) as i32)
            }
            151 => { if tag(n[0]) == T_OBJECT { self.net_requests.push(NetRequest::RecycleUser(data(n[0]))); } else { self.err("RecycleUser of a non-object"); } 0 }
            220 => {   // GetSessionIP(session): the 16 bytes of the IPv6 address as a list
                if tag(n[0]) != T_SESSION { self.err("GetSessionIP non-session"); return 0; }
                let a = self.session_ip.get(&data(n[0])).copied().unwrap_or([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 255, 127, 0, 0, 1]);
                let mut l = 0; for i in (0..16).rev() { let c = self.cons(mk(T_INT, a[i] as i32), l); l = mk(T_LIST, c); } l
            }
            _ => { let w = self.where_str(); let e = self.missing.entry(f).or_insert((0, w)); e.0 += 1; let _ = (me, &loc); 0 }
        }
    }
}


/// days since 1970 -> (year, month, day, hour, minute, second) of a unix time in seconds (civil calendar, no time zone: the caller adds the offset)
fn civil(t: i64) -> (i64, i64, i64, i64, i64, i64) {
    let (days, rem) = (t.div_euclid(86400), t.rem_euclid(86400)); let z = days + 719468; let era = z.div_euclid(146097); let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365; let y = yoe + era * 400; let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1; let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d, rem / 3600, rem % 3600 / 60, rem % 60)
}
/// the local time zone offset: the TZ-less server runs in UTC unless the C library says otherwise; the game only uses the date for day counts, so UTC is used (documented difference to the TS engine, which uses local time)
fn local_offset_secs() -> i64 { 0 }
