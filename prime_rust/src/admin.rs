// The admin console: the DEBUG SUBSET of blakserv's adminfn.c, same text format as prime_next/src/admin.ts (so claude_tools / admin_prime.py work against it: PRIME_ADMIN_PORT=5963).
// Commands (C syntax, case-insensitive; "object" may be "o"): show instances CLASS | show object N | show class CLASS | show list N | send object N MESSAGE [parm tag value ...] | create object CLASS [parm tag value ...] | set object N property NAME tag value | show difftest | save game | quit
// Values: tag is $/nil, int, object, class (name or id), resource (name or id), message (name), list (id), timer; like term.c GetTagNum by first letter.
use crate::net::Net;
use crate::vm::*;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};

pub struct Admin {
    listener: TcpListener, clients: Vec<(TcpStream, String)>,
    msg_id: HashMap<String, i32>, parm_id: HashMap<String, i32>, res_name: HashMap<i32, String>, res_id: HashMap<String, i32>, prop_name: HashMap<i32, HashMap<i32, String>>,
    pub save_requested: bool,
}
fn tagname(t: u32) -> String { match t { T_NIL => "$", T_INT => "INT", T_OBJECT => "OBJECT", T_LIST => "LIST", T_RESOURCE => "RESOURCE", T_TIMER => "TIMER", T_SESSION => "SESSION", T_ROOM_DATA => "ROOM_DATA", T_TEMP_STRING => "TEMP_STRING", T_STRING => "STRING", T_CLASS => "CLASS", T_MESSAGE => "MESSAGE", T_DEBUGSTR => "DEBUGSTR", T_TABLE => "TABLE", T_OVERRIDE => "OVERRIDE", _ => "?" }.to_string() }

impl Admin {
    pub fn listen(port: u16, kodbase: &str) -> Result<Admin, String> {
        let listener = TcpListener::bind(("127.0.0.1", port)).map_err(|e| format!("admin listen {port}: {e}"))?; listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let mut a = Admin { listener, clients: vec![], msg_id: HashMap::new(), parm_id: HashMap::new(), res_name: HashMap::new(), res_id: HashMap::new(), prop_name: HashMap::new(), save_requested: false };
        let mut cur = 0;
        // names from kodbase.txt: M message, P parameter, R resource, Y property (per class block)
        for line in std::fs::read_to_string(kodbase).map_err(|e| e.to_string())?.lines() {
            let f: Vec<&str> = line.split_whitespace().collect(); if f.len() < 3 { continue; } let id: i32 = f[2].parse().unwrap_or(0);
            match f[0] { "C" => { cur = id; a.prop_name.entry(id).or_default(); } "M" => { a.msg_id.entry(f[1].to_lowercase()).or_insert(id); } "P" => { a.parm_id.insert(f[1].to_lowercase(), id); }
                "R" => { a.res_name.insert(id, f[1].to_string()); a.res_id.insert(f[1].to_lowercase(), id); } "Y" => { a.prop_name.entry(cur).or_default().insert(id, f[1].to_string()); } _ => {} }
        }
        Ok(a)
    }
    pub fn poll(&mut self, vm: &mut Vm, net: &mut Net) {
        while let Ok((s, _)) = self.listener.accept() { let _ = s.set_nonblocking(true); self.clients.push((s, String::new())); }
        let mut i = 0;
        while i < self.clients.len() {
            let mut closed = false; let mut buf = [0u8; 4096];
            loop { match self.clients[i].0.read(&mut buf) { Ok(0) => { closed = true; break; } Ok(n) => self.clients[i].1.extend(buf[..n].iter().map(|&c| c as char)), Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break, Err(_) => { closed = true; break; } } }
            loop {
                let Some(p) = self.clients[i].1.find(|c| c == '\r' || c == '\n') else { break };
                let line: String = self.clients[i].1[..p].to_string(); let rest = self.clients[i].1[p..].trim_start_matches(|c| c == '\r' || c == '\n').to_string(); self.clients[i].1 = rest;
                if line.trim().eq_ignore_ascii_case("quit") { closed = true; break; }
                let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.run(&line, vm, net))).unwrap_or_else(|_| vec!["admin error: panic".to_string()]);
                net.flush(vm);
                if !out.is_empty() { let _ = self.clients[i].0.write_all((out.join("\n") + "\n").as_bytes()); }
            }
            if closed { self.clients.remove(i); } else { i += 1; }
        }
        for (session, line) in std::mem::take(&mut net.admin_lines) {
            let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.run(&line, vm, net))).unwrap_or_else(|_| vec!["admin error: panic".to_string()]);
            net.flush(vm); net.send_admin_text(session, &(out.join("\n") + "\n"));
        }
    }
    /// `set account admin NAME on|off`: admin is the class of the account's characters (User <-> Admin, the same objects)
    fn set_admin(&mut self, vm: &mut Vm, net: &mut Net, name: &str, on: bool) -> Vec<String> {
        let (Some(user), Some(admin)) = (Self::class_by_name(vm, "User"), Self::class_by_name(vm, "Admin")) else { return vec!["no class User or Admin".into()] };
        let Some(objs) = net.set_admin(name, on) else { return vec![format!("Cannot find account {name}.")] };
        let (from, to) = if on { (user, admin) } else { (admin, user) };
        let mut chain = vec![]; let mut c = to; while let Some(k) = vm.game.classes.get(&c) { chain.push(c); c = k.super_id; }
        for o in objs {
            if vm.obj(o).map(|x| x.class) != Some(from) { continue; }
            let (old, len) = (vm.objects[o as usize].p.len(), 1 + vm.game.classes[&to].num_props);
            let mut p = std::mem::take(&mut vm.objects[o as usize].p); p.resize(len, 0);
            for c in chain.iter().rev() { for &(i, v) in &vm.game.classes[c].prop_defaults { if i as usize >= old && (i as usize) < len { p[i as usize] = v; } } }
            // the DM class starts a character immortal, stealthed and ignored by monsters: an upgraded player keeps playing as before
            for (prop, v) in [("pbImmortal", 0), ("pbStealth", 0), ("pbHuntable", 1)] {
                if let Some(i) = (1..len).find(|&i| self.prop_name_of(vm, to, i as i32).map_or(false, |n| n.eq_ignore_ascii_case(prop))) { if on || prop == "pbHuntable" { p[i] = mk(T_INT, v); } }
            }
            let ob = &mut vm.objects[o as usize]; ob.p = p; ob.class = to;
        }
        self.save_requested = true;
        vec![format!("Account {name} is {} an admin.", if on { "now" } else { "no longer" })]
    }
    fn class_by_name(vm: &Vm, n: &str) -> Option<i32> { vm.game.classes.values().find(|k| k.name.eq_ignore_ascii_case(n)).map(|k| k.id) }
    fn is_a(vm: &Vm, mut c: i32, target: i32) -> bool { loop { if c == target { return true; } match vm.game.classes.get(&c) { Some(k) if k.super_id > 0 => c = k.super_id, _ => return false } } }
    fn prop_name_of(&self, vm: &Vm, mut c: i32, id: i32) -> Option<String> { loop { if let Some(n) = self.prop_name.get(&c).and_then(|m| m.get(&id)) { return Some(n.clone()); } match vm.game.classes.get(&c) { Some(k) if k.super_id > 0 => c = k.super_id, _ => return None } } }
    fn data_name(&self, vm: &Vm, v: i32) -> String {
        let d = data(v);
        match tag(v) { T_RESOURCE => self.res_name.get(&d).cloned().unwrap_or(d.to_string()), T_CLASS => vm.game.classes.get(&d).map(|k| k.name.clone()).unwrap_or(d.to_string()), T_INT => d.to_string(), _ => (d & 0x0fff_ffff).to_string() }
    }
    fn parse_value(&self, vm: &Vm, tag_s: &str, val: &str) -> Result<i32, String> {
        let c = tag_s.chars().next().map(|c| c.to_ascii_uppercase()).unwrap_or(' ');
        if tag_s == "$" || c == 'N' { return Ok(0); }
        let num = val.parse::<i32>().ok();
        match c {
            'I' => num.map(|n| mk(T_INT, n)).ok_or(format!("bad int '{val}'")), 'O' => num.map(|n| mk(T_OBJECT, n)).ok_or(format!("bad object '{val}'")),
            'L' => num.map(|n| mk(T_LIST, n)).ok_or(format!("bad list '{val}'")), 'T' => num.map(|n| mk(T_TIMER, n)).ok_or(format!("bad timer '{val}'")),
            'C' => { let id = match num { Some(n) => vm.game.classes.contains_key(&n).then_some(n), None => Self::class_by_name(vm, val) }; id.map(|i| mk(T_CLASS, i)).ok_or(format!("no class '{val}'")) }
            'M' => { let id = num.or_else(|| self.msg_id.get(&val.to_lowercase()).copied()); id.map(|i| mk(T_MESSAGE, i)).ok_or(format!("no message '{val}'")) }
            'R' => { let id = num.or_else(|| self.res_id.get(&val.to_lowercase()).copied()); id.map(|i| mk(T_RESOURCE, i)).ok_or(format!("no resource '{val}'")) }
            _ => Err(format!("unknown tag '{tag_s}'")),
        }
    }
    fn parse_parms(&self, vm: &Vm, w: &[&str]) -> Result<Vec<(i32, i32)>, String> {
        let mut named = vec![]; let mut i = 0;
        while i < w.len() {
            let id = *self.parm_id.get(&w[i].to_lowercase()).ok_or(format!("Cannot find parameter '{}'.", w[i]))?;
            if i + 1 >= w.len() { return Err(format!("parameter {} needs a tag and a value", w[i])); }
            let v = self.parse_value(vm, w[i + 1], w.get(i + 2).copied().unwrap_or("")).map_err(|e| e + ".")?; named.push((id, v)); i += 3;
        }
        Ok(named)
    }
    fn show(&self, vm: &Vm, v: i32) -> Vec<String> {
        let mut out = vec![format!(": {} {}", tagname(tag(v)), self.data_name(vm, v))];
        match tag(v) {
            T_STRING => { if let Some(s) = vm.strings.get(data(v) as usize) { if !s.is_empty() { out.push(format!(":   == \"{}{}\"", s.chars().take(1024).collect::<String>(), if s.len() > 1024 { "..." } else { "" })); } } }
            T_TEMP_STRING => { if !vm.temp_string.is_empty() { out.push(format!(":   == \"{}\"", vm.temp_string.chars().take(1024).collect::<String>())); } }
            T_RESOURCE => { if let Some(s) = vm.resources.get(&data(v)) { if !s.is_empty() { out.push(format!(":   == \"{}{}\"", s.chars().take(60).collect::<String>(), if s.chars().count() > 60 { "..." } else { "" })); } } }
            T_OBJECT => { if let Some(o) = vm.obj(data(v)) { out.push(format!(":   is CLASS {} ({})", vm.game.classes[&o.class].name, o.class)); } }
            _ => {}
        }
        out
    }
    fn list_paren(&self, vm: &Vm, lid: i32, out: &mut Vec<String>) {
        let Some(&(mut first, mut rest)) = vm.lists.get(lid as usize) else { out.push(format!("Invalid list node id {lid} (or it has been deleted).")); return };
        out.push(": [".into()); let mut count = 1;
        loop {
            if tag(first) == T_LIST { self.list_paren(vm, data(first), out); } else { out.push(format!(": {} {}", tagname(tag(first)), self.data_name(vm, first))); }
            if tag(rest) == T_NIL { break; } count += 1;
            if tag(rest) != T_LIST { out.push(": .".into()); out.push(format!(": {} {}", tagname(tag(rest)), self.data_name(vm, rest))); out.push(format!(": ] length {count}")); out.push("Invalid list node!".into()); return; }
            let Some(&n) = vm.lists.get(data(rest) as usize) else { out.push("Invalid list node id (or it has been deleted).".into()); return }; first = n.0; rest = n.1;
        }
        out.push(format!(": ] length {count}"));
    }
    /// reachability by the planner grid: per room, each arrival (landing squares of the doors/edges that lead in + the teleport square) -> the door squares and edge squares it can walk to
    fn test_reach(&self, vm: &mut Vm, only: Option<i32>) -> Vec<String> {
        let Some(rc) = Self::class_by_name(vm, "Room") else { return vec![] };
        let pidx = |vm: &Vm, class: i32, name: &str| -> Option<usize> { let n = vm.game.classes[&class].num_props; (1..=n).find(|&i| self.prop_name_of(vm, class, i as i32).map_or(false, |x| x.eq_ignore_ascii_case(name))) };
        let list = |vm: &Vm, v: i32| -> Vec<i32> { let (mut r, mut c) = (vec![], v); while tag(c) == T_LIST && r.len() < 100000 { let (f, n) = vm.lists[data(c) as usize]; r.push(f); c = n; } r };
        struct R { rid: i32, ri: usize, class: String, doors: Vec<(i32, i32, i32, i32, i32)>, edges: Vec<(i32, i32, i32, i32)>, tele: Option<(i32, i32)> }
        let mut rooms: Vec<R> = vec![];
        for o in vm.objects.iter().filter(|o| !o.deleted && Self::is_a(vm, o.class, rc)) {
            let (Some(ir), Some(ip), Some(ie), Some(ig)) = (pidx(vm, o.class, "piRoom_num"), pidx(vm, o.class, "prmRoom"), pidx(vm, o.class, "plExits"), pidx(vm, o.class, "plEdge_Exits")) else { continue };
            if tag(o.p[ir]) != T_INT || tag(o.p[ip]) != T_ROOM_DATA { continue; }
            let ints = |l: &Vec<i32>| l.iter().take(7).map(|&x| if tag(x) == T_INT { data(x) } else { i32::MIN }).collect::<Vec<i32>>();
            let doors = list(vm, o.p[ie]).into_iter().filter(|&d| tag(d) == T_LIST).map(|d| ints(&list(vm, d))).filter(|f| f.len() >= 5 && f[2] != -1).map(|f| (f[0], f[1], f[2], f[3], f[4])).collect();
            let edges = list(vm, o.p[ig]).into_iter().filter(|&d| tag(d) == T_LIST).map(|d| ints(&list(vm, d))).filter(|f| f.len() >= 4).map(|f| (f[0], f[1], f[2], f[3])).collect();
            let tele = match (pidx(vm, o.class, "viTeleport_row"), pidx(vm, o.class, "viTeleport_col")) { (Some(a), Some(b)) if tag(o.p[a]) == T_INT && tag(o.p[b]) == T_INT => Some((data(o.p[a]), data(o.p[b]))), _ => None };
            rooms.push(R { rid: data(o.p[ir]), ri: data(o.p[ip]) as usize, class: vm.game.classes[&o.class].name.clone(), doors, edges, tele });
        }
        rooms.sort_by_key(|r| r.rid);
        let mut out = vec![];
        for r in &rooms {
            if only.map_or(false, |x| x != r.rid) { continue; }
            let mut arr: Vec<(i32, i32, String)> = vec![];
            for q in &rooms { for d in &q.doors { if d.2 == r.rid { arr.push((d.3, d.4, format!("door {} ({},{})", q.rid, d.0, d.1))); } } for e in &q.edges { if e.1 == r.rid { arr.push((e.2, e.3, format!("edge {} side {}", q.rid, e.0))); } } }
            if let Some((tr, tc)) = r.tele { arr.push((tr, tc, "teleport".into())); }
            arr.sort(); arr.dedup_by(|a, b| a.0 == b.0 && a.1 == b.1 && { b.2 = format!("{}; {}", b.2, a.2); true });
            let (rows, cols) = { let d = &vm.rooms[r.ri]; (d.facts.rows, d.facts.cols) };
            let mut ent = vec![]; let arrs: Vec<(i32, i32, String)> = arr.clone();
            for (ar, ac, from) in arr {
                let (sx, sy) = ((ac as f64 - 0.5) * 1024.0, (ar as f64 - 0.5) * 1024.0);
                let Some((ncols, _nrows, start, seen)) = vm.flood_rd(r.ri, sx, sy) else { ent.push(format!("{{\"row\":{ar},\"col\":{ac},\"from\":{:?},\"grid\":false}}", from)); continue };
                let sq = |x: f64| (x / 1024.0).floor() as i32 + 1;
                let at = |c: usize| -> (i32, i32) { let (x, y) = (((c % ncols) as f64 + 0.5) * 128.0, ((c / ncols) as f64 + 0.5) * 128.0); (sq(y), sq(x)) };   // (row, col) of a cell
                let mut squares: std::collections::HashSet<(i32, i32)> = std::collections::HashSet::new(); let (mut n_, mut s_, mut w_, mut e_) = (std::collections::BTreeSet::new(), std::collections::BTreeSet::new(), std::collections::BTreeSet::new(), std::collections::BTreeSet::new());
                if start { for (c, &sn) in seen.iter().enumerate() { if !sn { continue; } let (rr, cc) = at(c); squares.insert((rr, cc));
                    let (cr, ccol) = (c / ncols, c % ncols); if cr == 0 { n_.insert(cc); } if cr as i32 == rows * 8 - 1 { s_.insert(cc); } if ccol == 0 { w_.insert(rr); } if ccol as i32 == cols * 8 - 1 { e_.insert(rr); } } }
                let doors: Vec<String> = r.doors.iter().filter(|d| squares.contains(&(d.0, d.1))).map(|d| format!("[{},{}]", d.0, d.1)).collect();
                let js = |s: &std::collections::BTreeSet<i32>| format!("[{}]", s.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(","));
                ent.push(format!("{{\"row\":{ar},\"col\":{ac},\"from\":{:?},\"grid\":true,\"start\":{start},\"cells\":{},\"doors\":[{}],\"N\":{},\"S\":{},\"W\":{},\"E\":{}}}", from, seen.iter().filter(|&&x| x).count(), doors.join(","), js(&n_), js(&s_), js(&w_), js(&e_)));
            }
            // each door trigger square on its own: is it on floor, how big is the part of the room it is in, can it walk to an arrival square
            let mut dd = vec![];
            for d in &r.doors {
                // the door fires on any point of its square: try nine points, keep every cell any of them can walk to
                let (mut ncols, mut start, mut seen) = (0usize, false, vec![]); let mut gridless = false;
                for (fy, fx) in [(0.5, 0.5), (0.25, 0.25), (0.25, 0.75), (0.75, 0.25), (0.75, 0.75), (0.5, 0.25), (0.5, 0.75), (0.25, 0.5), (0.75, 0.5)] {
                    let (sx, sy) = (((d.1 - 1) as f64 + fx) * 1024.0, ((d.0 - 1) as f64 + fy) * 1024.0);
                    match vm.flood_rd(r.ri, sx, sy) { None => { gridless = true; break }, Some((nc, _n, st, sn)) => { ncols = nc; if st { start = true; if seen.is_empty() { seen = sn; } else { for (a, b) in seen.iter_mut().zip(sn) { *a = *a || b; } } } else if seen.is_empty() { seen = sn; } } }
                }
                if gridless { continue; }
                let hit = |row: i32, col: i32| -> bool { let c = (((row as f64 - 0.5) * 1024.0 / 128.0).floor() as usize) * ncols + ((col as f64 - 0.5) * 1024.0 / 128.0).floor() as usize; seen.get(c).copied().unwrap_or(false) };
                let any = arrs.iter().filter(|a| hit(a.0, a.1)).count();
                dd.push(format!("{{\"door\":[{},{}],\"floor\":{start},\"cells\":{},\"arrivals\":{any}}}", d.0, d.1, seen.iter().filter(|&&x| x).count()));
            }
            out.push(format!("{{\"room\":{},\"class\":\"{}\",\"rows\":{rows},\"cols\":{cols},\"arrivals\":[{}],\"doors\":[{}]}}", r.rid, r.class, ent.join(","), dd.join(",")));
        }
        out
    }
    /// the exit test (see `test exits`): every number comes from the game's own handlers
    fn test_exits(&self, vm: &mut Vm, user: i32, only: Option<i32>) -> Vec<String> {
        if vm.obj(user).is_none() { return vec!["no such object".into()]; }
        let m = |n: &str| self.msg_id.get(n).copied().unwrap_or(0); let p = |n: &str| self.parm_id.get(n).copied().unwrap_or(0);
        let (go_sq, try_go, leave, rows_m, cols_m, getrow, getcol, getowner, roomnum, findroom) = (m("utilgotosquare"), m("somethingtrygo"), m("standardleavedir"), m("getroomrows"), m("getroomcols"), m("getrow"), m("getcol"), m("getowner"), m("getroomnum"), m("findroombynum"));
        let (what, wher, nrow, ncol, row, col, dir, pos, num) = (p("what"), p("where"), p("new_row"), p("new_col"), p("row"), p("col"), p("dir"), p("pos"), p("num"));
        let Some(rc) = Self::class_by_name(vm, "Room") else { return vec!["no class Room".into()] };
        let sys = vm.built_in[0]; let me = mk(T_OBJECT, user);
        let mut rooms: Vec<(i32, i32)> = vec![];   // (rid, object)
        for o in vm.objects.iter().filter(|o| !o.deleted && Self::is_a(vm, o.class, rc)) { if let Some(i) = (1..o.p.len()).find(|&i| self.prop_name_of(vm, o.class, i as i32).map_or(false, |n| n.eq_ignore_ascii_case("piRoom_num"))) { if tag(o.p[i]) == T_INT { rooms.push((data(o.p[i]), o.id)); } } }
        rooms.sort();
        let mut out = vec![]; let (mut ok, mut bad) = (0, 0);
        let prop = |vm: &Vm, obj: i32, name: &str| -> i32 { let o = vm.obj(obj).unwrap(); (1..o.p.len()).find(|&i| self.prop_name_of(vm, o.class, i as i32).map_or(false, |n| n.eq_ignore_ascii_case(name))).map_or(0, |i| o.p[i]) };
        let list = |vm: &Vm, v: i32| -> Vec<i32> { let (mut r, mut c) = (vec![], v); while tag(c) == T_LIST { let (f, n) = vm.lists[data(c) as usize]; r.push(f); c = n; } r };
        for &(rid, robj) in &rooms {
            if only.map_or(false, |x| x != rid) { continue; }
            let robj_v = mk(T_OBJECT, robj);
            let nrows = data(vm.top_level(robj, rows_m, &vec![])); let ncols = data(vm.top_level(robj, cols_m, &vec![]));
            // where the user is now: (room number, row, col)
            let here = |vm: &mut Vm| -> (i32, i32, i32) { let ow = vm.top_level(user, getowner, &vec![]); let rn = if tag(ow) == T_OBJECT { data(vm.top_level(data(ow), roomnum, &vec![])) } else { -999 }; (rn, data(vm.top_level(user, getrow, &vec![])), data(vm.top_level(user, getcol, &vec![]))) };
            let stand = |vm: &mut Vm, r: i32, c: i32| -> bool { vm.top_level(sys, go_sq, &vec![(what, me), (wher, robj_v), (nrow, mk(T_INT, r)), (ncol, mk(T_INT, c))]) == KOD_TRUE && { let h = here(vm); h == (rid, r, c) } };
            let doors: Vec<Vec<i32>> = list(vm, prop(vm, robj, "plExits")).into_iter().filter(|&d| tag(d) == T_LIST).map(|d| list(vm, d)).collect();
            for d in doors {
                if d.len() < 6 || tag(d[2]) != T_INT || data(d[2]) == -1 { continue; }
                let (r, c, to, ar, ac) = (data(d[0]), data(d[1]), data(d[2]), data(d[3]), data(d[4]));
                let st;
                if !stand(vm, r, c) { st = "trigger square not standable".to_string(); }
                else {
                    vm.top_level(robj, try_go, &vec![(what, me), (row, mk(T_INT, r)), (col, mk(T_INT, c))]);
                    let h = here(vm);
                    st = if h.0 != to { format!("ended in room {} not {}", h.0, to) } else if (h.1, h.2) != (ar, ac) { format!("landed ({},{}) not ({},{})", h.1, h.2, ar, ac) } else { "ok".into() };
                }
                if st == "ok" { ok += 1 } else { bad += 1 }
                out.push(format!("{{\"room\":{rid},\"kind\":\"door\",\"row\":{r},\"col\":{c},\"to\":{to},\"arr\":[{ar},{ac}],\"result\":\"{st}\"}}"));
            }
            // edges: each square along each side that the user can stand on, the game says where it leads
            for (dirv, name) in [(2, "N"), (1, "S"), (3, "W"), (4, "E")] {
                let n = if dirv <= 2 { ncols } else { nrows };
                let mut run: Option<(i32, String, i32)> = None;   // (start, outcome, last)
                let mut flush = |out: &mut Vec<String>, run: &mut Option<(i32, String, i32)>, ok: &mut i32, bad: &mut i32| { if let Some((s, o, l)) = run.take() { if o.starts_with("to ") { *ok += 1 } else { *bad += 1 } out.push(format!("{{\"room\":{rid},\"kind\":\"edge\",\"side\":\"{name}\",\"from\":{s},\"to\":{l},\"result\":\"{o}\"}}")); } };
                for k in 1..=n {
                    let (r, c) = match dirv { 2 => (1, k), 1 => (nrows, k), 3 => (k, 1), _ => (k, ncols) };
                    let outcome = if !stand(vm, r, c) { None } else {
                        vm.top_level(robj, leave, &vec![(what, me), (dir, mk(T_INT, dirv)), (pos, mk(T_INT, k))]);
                        let h = here(vm); let _ = (findroom, num);
                        Some(if h.0 == rid { "no exit applies".to_string() } else { format!("to {} lands ({},{})", h.0, h.1, h.2) })
                    };
                    match (outcome, &mut run) { (None, _) => flush(&mut out, &mut run, &mut ok, &mut bad), (Some(o), Some(ru)) if ru.1 == o => ru.2 = k, (Some(o), _) => { flush(&mut out, &mut run, &mut ok, &mut bad); run = Some((k, o, k)); } }
                }
                flush(&mut out, &mut run, &mut ok, &mut bad);
            }
        }
        out.push(format!("{{\"summary\":true,\"ok\":{ok},\"bad\":{bad}}}")); out.push(":>".into()); out
    }
    pub fn run(&mut self, line: &str, vm: &mut Vm, net: &mut Net) -> Vec<String> {
        let mut w: Vec<&str> = line.split_whitespace().collect(); if w.is_empty() { return vec![]; }
        // the old blakserv form `set object N prop int V` (the debug tools use it) is the same as `set object N property prop int V`
        if w.len() >= 6 && w[0].eq_ignore_ascii_case("set") && (w[1].eq_ignore_ascii_case("object") || w[1].eq_ignore_ascii_case("o")) && !w[3].eq_ignore_ascii_case("property") { w.insert(3, "property"); }
        if let Some(out) = net.admin_command(vm, &w) { return out; }
        if w.len() == 5 && w[..3].join(" ").eq_ignore_ascii_case("set account admin") && ["on", "off"].contains(&w[4]) { return self.set_admin(vm, net, w[3], w[4] == "on"); }
        let a: Vec<String> = w.iter().map(|x| x.to_lowercase()).collect(); let obj_word = |s: &String| s == "object" || s == "o";
        if a[0] == "show" && a.get(1).map_or(false, |x| x == "instances") && w.len() > 2 {
            let Some(c) = Self::class_by_name(vm, w[2]) else { return vec![format!("Cannot find CLASS {}.", w[2])] };
            let ids: Vec<i32> = vm.objects.iter().filter(|o| !o.deleted && Self::is_a(vm, o.class, c)).map(|o| o.id).collect();
            return vec![format!(":< instances of CLASS {} ({c})", vm.game.classes[&c].name), format!(":{}", ids.iter().map(|i| format!(" OBJECT {i}")).collect::<String>()), format!(": {} total", ids.len()), ":>".into()];
        }
        if a[0] == "show" && a.get(1).map_or(false, obj_word) && w.len() > 2 {
            let id: i32 = w[2].parse().unwrap_or(-1); let Some(o) = vm.obj(id) else { return vec![format!("Invalid object id {} (or it has been deleted).", w[2])] };
            let mut out = vec![format!(":< OBJECT {} is CLASS {}", o.id, vm.game.classes[&o.class].name)];
            for i in 0..o.p.len() { let n = if i == 0 { Some("self".to_string()) } else { self.prop_name_of(vm, o.class, i as i32) };
                out.push(format!("{} = {} {}", match n { Some(n) => format!(": {n:<20}"), None => format!(": #{i:<19}") }, tagname(tag(o.p[i])), self.data_name(vm, o.p[i]))); }
            out.push(":>".into()); return out;
        }
        if a[0] == "test" && a.get(1).map_or(false, |x| x == "reach") && w.len() > 2 {   // test reach FILE [ROOMRID]: which exits can be reached on foot (planner grid, the bots' own movement) from every arrival square of each room
            let lines = self.test_reach(vm, w.get(3).and_then(|x| x.parse().ok()));
            let _ = std::fs::write(w[2], lines.join("\n")); return vec![format!("{} lines", lines.len()), ":>".into()];
        }
        if a[0] == "test" && a.get(1).map_or(false, |x| x == "exits") && w.len() > 2 {   // test exits USEROBJ [ROOMRID]: uses every exit of every room with a real object (door: stand on the trigger square, TryGo; edge: stand on each square of the side, StandardLeaveDir); one JSON line per result
            let lines = self.test_exits(vm, w[2].parse().unwrap_or(-1), w.get(3).and_then(|x| x.parse().ok()).filter(|&x: &i32| x > 0));
            if let Some(f) = w.get(4) { let _ = std::fs::write(f, lines.join("\n")); return vec![lines.iter().rev().nth(1).cloned().unwrap_or_default(), ":>".into()]; }   // optional 4th word: write the lines to that file (a whole-world run takes minutes)
            return lines;
        }
        if a[0] == "show" && a.get(1).map_or(false, |x| x == "roomexits") {   // every room object with the exit lists the game really built (plExits doors, plEdge_Exits), as JSON lines: the source of truth for the exit table
            let Some(rc) = Self::class_by_name(vm, "Room") else { return vec!["no class Room".into()] };
            let mut out = vec![];
            for o in vm.objects.iter().filter(|o| !o.deleted && Self::is_a(vm, o.class, rc)) {
                let find = |name: &str| (1..o.p.len()).find(|&i| self.prop_name_of(vm, o.class, i as i32).map_or(false, |n| n.eq_ignore_ascii_case(name)));
                let (Some(ri), Some(ei), Some(gi)) = (find("piRoom_num"), find("plExits"), find("plEdge_Exits")) else { continue };
                fn js(vm: &Vm, v: i32, depth: u32) -> String {
                    match tag(v) { T_INT => data(v).to_string(), T_NIL => "null".into(), T_LIST if depth < 8 => { let mut items = vec![]; let (mut cur, mut n) = (v, 0); while tag(cur) == T_LIST && n < 10000 { let (f, r) = vm.lists[data(cur) as usize]; items.push(js(vm, f, depth + 1)); cur = r; n += 1; } format!("[{}]", items.join(",")) }
                        T_RESOURCE | T_CLASS | T_OBJECT | T_STRING | T_DEBUGSTR | T_MESSAGE | T_TABLE | T_TIMER | T_SESSION | T_ROOM_DATA | T_TEMP_STRING | T_OVERRIDE => format!("\"t{}:{}\"", tag(v), data(v)), _ => "null".into() }
                }
                out.push(format!("{{\"obj\":{},\"class\":\"{}\",\"rid\":{},\"doors\":{},\"edges\":{}}}", o.id, vm.game.classes[&o.class].name, js(vm, o.p[ri], 0), js(vm, o.p[ei], 0), js(vm, o.p[gi], 0)));
            }
            out.push(":>".into()); return out;
        }
        if a[0] == "show" && a.get(1).map_or(false, |x| x == "class") && w.len() > 2 {
            let Some(c) = Self::class_by_name(vm, w[2]) else { return vec![format!("Cannot find CLASS {}.", w[2])] }; let k = &vm.game.classes[&c];
            let mut out = vec![format!(":< CLASS {} ({}) super {}, {} properties, {} class variables, {} messages", k.name, k.id, vm.game.classes.get(&k.super_id).map_or("none", |s| &s.name), k.num_props, k.num_vars, k.messages.len())];
            for i in 1..=k.num_props { out.push(format!(": property {i} {}", self.prop_name_of(vm, c, i as i32).unwrap_or_default())); } out.push(":>".into()); return out;
        }
        if a[0] == "send" && a.get(1).map_or(false, obj_word) && w.len() > 3 {
            let id: i32 = w[2].parse().unwrap_or(-1); if vm.obj(id).is_none() { return vec![format!("Invalid object id {} (or it has been deleted).", w[2])]; }
            let Some(&m) = self.msg_id.get(&a[3]) else { return vec![format!("Cannot find message '{}'.", w[3])] };
            let named = match self.parse_parms(vm, &w[4..]) { Ok(n) => n, Err(e) => return vec![e] };
            let (t0, before) = (std::time::Instant::now(), vm.log.len()); let r = vm.top_level(id, m, &named);
            let mut out = vec![format!("Message {} completed in {:.3} microseconds.", w[3], t0.elapsed().as_secs_f64() * 1e6), format!(":< return from OBJECT {id} MESSAGE {} ({m})", w[3])];
            out.extend(self.show(vm, r)); out.push(":>".into()); out.extend(vm.log[before..].iter().map(|l| format!("engine: {l}"))); return out;
        }
        if a[0] == "create" && a.get(1).map_or(false, obj_word) && w.len() > 2 {
            let Some(c) = Self::class_by_name(vm, w[2]) else { return vec![format!("Cannot find CLASS {}.", w[2])] };
            let named = match self.parse_parms(vm, &w[3..]) { Ok(n) => n, Err(e) => return vec![e] };
            let id = vm.create_object(c, &named); return vec![format!(":< created OBJECT {id} ({})", vm.game.classes[&c].name), ":>".into()];
        }
        if a[0] == "set" && a.get(1).map_or(false, obj_word) && w.len() > 5 && a[3] == "property" {
            let id: i32 = w[2].parse().unwrap_or(-1); let Some(o) = vm.obj(id) else { return vec![format!("Invalid object id {} (or it has been deleted).", w[2])] }; let class = o.class;
            let mut pid = -1; for i in 1..o.p.len() { if self.prop_name_of(vm, class, i as i32).map_or(false, |n| n.to_lowercase() == a[4]) { pid = i as i32; } }
            if pid < 0 { return vec![format!("Cannot find property '{}' in CLASS {}.", w[4], vm.game.classes[&class].name)]; }
            let v = match self.parse_value(vm, w[5], w.get(6).copied().unwrap_or("")) { Ok(v) => v, Err(e) => return vec![e + "."] };
            vm.objects[id as usize].p[pid as usize] = v; return vec![format!("Set OBJECT {id} {} = {} {}", w[4], tagname(tag(v)), self.data_name(vm, v))];
        }
        if a[0] == "show" && a.get(1).map_or(false, |x| x == "dstrs") && w.len() > 2 {   // the debug strings of a class, as the trace ring names them (DEBUGSTR n): `n<TAB>text`
            let Some(c) = Self::class_by_name(vm, w[2]) else { return vec![format!("Cannot find CLASS {}.", w[2])] };
            let mut out = vec![":<".to_string()]; for (i, t) in vm.game.classes[&c].dstrs.iter().enumerate() { out.push(format!("{i}\t{}", t.replace('\n', " "))); } out.push(":>".into()); return out;
        }
        if a[0] == "show" && a.get(1).map_or(false, |x| x == "list") && w.len() > 2 { let mut out = vec![":<".to_string()]; self.list_paren(vm, w[2].parse().unwrap_or(-1), &mut out); out.push(":>".into()); return out; }
        if a[0] == "show" && a.get(1).map_or(false, |x| x == "difftest") { let mut v: Vec<String> = vm.diff_stats.iter().map(|(k, s)| format!("{k}: compared {}, same {}, differ {}", s.0 + s.1, s.0, s.1)).collect(); v.push(":>".into()); return v; }
        if a[0] == "save" && a.get(1).map_or(false, |x| x == "game") { self.save_requested = true; return vec!["Saved game.".into()]; }
        vec![format!("Unknown or unported admin command '{}'. Ported: show instances|object|class|list|difftest, send object, create object, set object property, save game.", line.trim())]
    }
}
