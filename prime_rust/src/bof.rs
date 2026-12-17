// Loads the compiled game (.bof, version 9; blakserv/bof.h, doc/bof.txt) and the names in kod/kodbase.txt.
use std::collections::HashMap;
use std::rc::Rc;

pub struct Handler { pub code: Rc<Vec<u8>>, pub start: usize, pub n_locals: usize, pub params: Vec<(i32, i32)> }
pub struct Klass {
    pub id: i32, pub super_id: i32, pub name: String, pub num_props: usize, pub prop_defaults: Vec<(i32, i32)>,
    pub num_vars: usize, pub var_defaults: Vec<(i32, i32)>, pub vars: Vec<i32>, pub messages: HashMap<i32, Rc<Handler>>, pub dstrs: Rc<Vec<String>>,
}
pub struct Game { pub classes: HashMap<i32, Klass>, pub names: HashMap<i32, String>, pub prop_names: HashMap<i32, Vec<(i32, String)>> }   // prop_names: per class the (property index, lower-case name) of its own `Y` lines

fn i32at(b: &[u8], o: usize) -> i32 { i32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) }

type Names = (HashMap<i32, String>, HashMap<i32, String>, HashMap<i32, Vec<(i32, String)>>);
fn read_kodbase(kodbase: &str) -> Result<Names, String> {
    let mut names: HashMap<i32, String> = HashMap::new(); let mut class_names: HashMap<i32, String> = HashMap::new(); let mut prop_names: HashMap<i32, Vec<(i32, String)>> = HashMap::new(); let mut cur_class = 0;
    for line in std::fs::read_to_string(kodbase).map_err(|e| e.to_string())?.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() >= 3 && f[0] == "Y" { prop_names.entry(cur_class).or_default().push((f[2].parse().unwrap_or(-1), f[1].to_lowercase())); }
        else if f.len() >= 3 && f[0] == "C" { let id: i32 = f[2].parse().unwrap_or(0); cur_class = id; class_names.insert(id, f[1].to_string()); names.insert(id, f[1].to_string()); }
        else if f.len() >= 3 && (f[0] == "M" || f[0] == "P") { names.insert(f[2].parse().unwrap_or(0), f[1].to_string()); }
    }
    Ok((names, class_names, prop_names))
}

/// the class data from the text file made by prime_next/tools/kod2ts/gen_data.ts (no compiled game needed; handlers have no bytecode, only Lua scripts can run them)
pub fn load_data(data: &str, kodbase: &str) -> Result<Game, String> {
    let (names, class_names, prop_names) = read_kodbase(kodbase)?;
    let mut classes: HashMap<i32, Klass> = HashMap::new(); let mut cur: Option<i32> = None; let none = Rc::new(Vec::new());
    for (ln, line) in std::fs::read_to_string(data).map_err(|e| e.to_string())?.lines().enumerate() {
        let bad = || format!("{data}:{}: bad line", ln + 1); let mut it = line.splitn(2, ' '); let (kind, rest) = (it.next().unwrap_or(""), it.next().unwrap_or(""));
        let num = |s: &str| s.parse::<i32>().map_err(|_| bad());
        match kind {
            "C" => { let f: Vec<&str> = rest.split(' ').collect(); if f.len() != 4 { return Err(bad()); } let id = num(f[0])?;
                classes.insert(id, Klass { id, super_id: num(f[1])?, name: class_names.get(&id).cloned().unwrap_or_else(|| format!("class{id}")), num_props: num(f[2])? as usize, prop_defaults: vec![], num_vars: num(f[3])? as usize, var_defaults: vec![], vars: vec![], messages: HashMap::new(), dstrs: Rc::new(Vec::new()) }); cur = Some(id); }
            "p" | "v" => { let f: Vec<&str> = rest.split(' ').collect(); if f.len() != 2 { return Err(bad()); } let k = classes.get_mut(&cur.ok_or_else(bad)?).unwrap(); let e = (num(f[0])?, num(f[1])?); if kind == "p" { k.prop_defaults.push(e) } else { k.var_defaults.push(e) } }
            "m" => {
                let k = classes.get_mut(&cur.ok_or_else(bad)?).unwrap(); let mut f = rest.splitn(2, ' '); let id = num(f.next().unwrap_or(""))?; let mut params = Vec::new(); let mut s = f.next().unwrap_or("");
                while !s.is_empty() {
                    let c = s.find(':').ok_or_else(bad)?; let pid = num(&s[..c])?; s = &s[c + 1..];
                    if let Some(q) = s.strip_prefix('"') {   // a debug string: Rust {:?} escapes (\" \\ \n \t)
                        let (mut text, mut chars, mut end) = (String::new(), q.char_indices(), None);
                        while let Some((i, ch)) = chars.next() { match ch { '\\' => match chars.next().map(|x| x.1) { Some('n') => text.push('\n'), Some('t') => text.push('\t'), Some('r') => text.push('\r'), Some(o) => text.push(o), None => return Err(bad()) }, '"' => { end = Some(i + 1); break; } _ => text.push(ch) } }
                        let end = end.ok_or_else(bad)?; let d = Rc::make_mut(&mut k.dstrs); let idx = d.iter().position(|x| *x == text).unwrap_or_else(|| { d.push(text); d.len() - 1 });
                        params.push((pid, (12 << 28) | idx as i32)); s = q[end..].trim_start();
                    } else { let e = s.find(' ').unwrap_or(s.len()); params.push((pid, num(&s[..e])?)); s = s[e..].trim_start(); }
                }
                k.messages.insert(id, Rc::new(Handler { code: none.clone(), start: 0, n_locals: 0, params }));
            }
            "" => {}
            _ => return Err(bad()),
        }
    }
    finish_vars(&mut classes);
    Ok(Game { classes, names, prop_names })
}

/// class variables: from the top ancestor down to the class itself (class.c SetOneClassVariables)
fn finish_vars(classes: &mut HashMap<i32, Klass>) {
    let ids: Vec<i32> = classes.keys().cloned().collect();
    for id in ids {
        let mut chain = Vec::new(); let mut x = id; while let Some(k) = classes.get(&x) { chain.push(x); if k.super_id <= 0 { break; } x = k.super_id; }
        let n = classes[&id].num_vars; let mut vars = vec![0i32; n];
        for &cid in chain.iter().rev() { for &(i, v) in &classes[&cid].var_defaults { if (i as usize) < n { vars[i as usize] = v; } } }
        classes.get_mut(&id).unwrap().vars = vars;
    }
}

pub fn load_game(bof_dir: &str, kodbase: &str) -> Result<Game, String> {
    let (names, class_names, prop_names) = read_kodbase(kodbase)?;
    let mut files: Vec<_> = std::fs::read_dir(bof_dir).map_err(|e| e.to_string())?.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().map_or(false, |x| x == "bof")).collect();
    files.sort();
    let mut classes: HashMap<i32, Klass> = HashMap::new();
    for path in files {
        let b = Rc::new(std::fs::read(&path).map_err(|e| e.to_string())?);
        if b[0..4] != [0x42, 0x4f, 0x46, 0xff] || i32at(&b, 4) != 9 { return Err(format!("{}: not a version 9 BOF", path.display())); }
        let dstr = i32at(&b, 12) as usize; let line_off = i32at(&b, 16) as usize; let n_cls = i32at(&b, 20) as usize;
        let nd = i32at(&b, dstr) as usize; let mut dstrs = Vec::new();
        for i in 0..nd { let o = i32at(&b, dstr + 4 + i * 4) as usize; let e = b[o..].iter().position(|&c| c == 0).map_or(b.len(), |p| o + p); dstrs.push(b[o..e].iter().map(|&c| c as char).collect::<String>()); }
        let dstrs = Rc::new(dstrs);
        let (mut ids, mut offs) = (Vec::new(), Vec::new());
        for i in 0..n_cls { ids.push(i32at(&b, 24 + i * 8)); offs.push(i32at(&b, 28 + i * 8) as usize); }
        let mut bounds: Vec<usize> = offs.clone(); bounds.push(dstr); bounds.push(b.len()); if line_off != 0 { bounds.push(line_off); } bounds.sort();
        for ci in 0..n_cls {
            let c = offs[ci]; let off_props = i32at(&b, c + 4) as usize; let off_disp = i32at(&b, c + 8) as usize;
            let n_vars = i32at(&b, c + 12) as usize; let n_var_def = i32at(&b, c + 16) as usize;
            let var_defaults: Vec<(i32, i32)> = (0..n_var_def).map(|i| (i32at(&b, c + 20 + i * 8), i32at(&b, c + 24 + i * 8))).collect();
            let n_props = i32at(&b, off_props) as usize; let n_prop_def = i32at(&b, off_props + 4) as usize;
            let prop_defaults: Vec<(i32, i32)> = (0..n_prop_def).map(|i| (i32at(&b, off_props + 8 + i * 8), i32at(&b, off_props + 12 + i * 8))).collect();
            let n_msg = i32at(&b, off_disp) as usize;
            let hs: Vec<(i32, usize)> = (0..n_msg).map(|m| (i32at(&b, off_disp + 4 + m * 12), i32at(&b, off_disp + 8 + m * 12) as usize)).collect();
            let mut messages = HashMap::new();
            for &(id, off) in &hs {
                let mut p = off; let n_locals = b[p] as usize; let n_par = b[p + 1] as usize; p += 2;
                let mut params = Vec::new(); for _ in 0..n_par { params.push((i32at(&b, p), i32at(&b, p + 4))); p += 8; }
                messages.insert(id, Rc::new(Handler { code: b.clone(), start: p, n_locals: n_locals + n_par, params }));
            }
            classes.insert(ids[ci], Klass { id: ids[ci], super_id: i32at(&b, c), name: class_names.get(&ids[ci]).cloned().unwrap_or_else(|| format!("class{}", ids[ci])), num_props: n_props, prop_defaults, num_vars: n_vars, var_defaults, vars: vec![0; n_vars], messages, dstrs: dstrs.clone() });
        }
    }
    finish_vars(&mut classes);
    Ok(Game { classes, names, prop_names })
}

/// canonical text of the class data (what the Rust server needs from the compiled game): `dumpgame`, compared with the one made from the .kod sources by prime_next/tools/kod2ts/gen_data.ts
pub fn dump_game(g: &Game) -> String {
    let mut ids: Vec<&i32> = g.classes.keys().collect(); ids.sort(); let mut s = String::new();
    for id in ids {
        let k = &g.classes[id]; s += &format!("C {} {} {} {}\n", k.id, k.super_id, k.num_props, k.num_vars);
        let mut p = k.prop_defaults.clone(); p.sort(); for (i, v) in p { s += &format!("p {i} {v}\n"); }
        let mut p = k.var_defaults.clone(); p.sort(); for (i, v) in p { s += &format!("v {i} {v}\n"); }
        let mut ms: Vec<&i32> = k.messages.keys().collect(); ms.sort();
        for m in ms { let h = &k.messages[m]; s += &format!("m {m}"); for (a, b) in &h.params { if (*b as u32) >> 28 == 12 { s += &format!(" {a}:{:?}", k.dstrs[(*b & 0x0fff_ffff) as usize]); } else { s += &format!(" {a}:{b}"); } } s += "\n"; }
    }
    s
}
