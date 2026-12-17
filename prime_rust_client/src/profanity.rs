// The profanity filter (web client packages/world/src/profanity.ts, original clientd3d/profane.c). Each term becomes a pattern that takes every letter as a run of
// look-alikes ("Ss$"), with colour codes, spaces and punctuation allowed between the letters, so "h e-c~rk" still matches "heck". A match counts only if it looks
// deliberate (verify). Incoming speech either loses the whole message or has each curse replaced by symbols, and outgoing speech with one is blocked.
// The terms come from <assets>/ui/profane.dat (each line XORed with 5). No regex crate: the patterns are only letter runs and fillers, matched here by backtracking
// (leftmost, greedy, like both of the original's engines).
use std::{cell::Cell, sync::Mutex};

const MAX_TERM: usize = 20;
const ALPHA: [&str; 26] = ["Aa@^", "Bb", "Cc", "Dd", "Ee", "Ff", "Gg", "Hh", "Ii1|!", "Jj", "Kk", "Ll1|!", "Mm", "Nn", "Oo0@", "Pp", "Qq", "Rr", "Ss$", "Tt", "UuVv", "VvUu", "Ww", "Xx", "Yy", "Zz2"];
const WITH: [&str; 8] = ["!#@*%", "@+$&!", "*!%#@", "&@!+$", "%#!@*", "!+@$&", "@*%!#", "$&!@+"];
pub const REMOVED: &str = "~r< ~Iprofane message blocked~I >";
pub const WARNING: &str = "The message was blocked.\n\nIt used language listed as profanity.  Review your profanity filter options and/or reconsider your message.";

#[derive(Clone, Copy)] enum El { Affix, Grout, Class(&'static str) }
struct Term { els: Vec<El> }
fn code(c: &[char], i: usize) -> bool { i + 1 < c.len() && (c[i] == '`' || c[i] == '~') && "rgbBIUn".contains(c[i + 1]) }
impl Term {
    fn new(term: &str, extra: bool) -> Term {
        let mut els = vec![]; if !extra { els.push(El::Affix); }
        let n = term.len();
        for (i, ch) in term.bytes().enumerate() { if ch.is_ascii_lowercase() { els.push(El::Class(ALPHA[(ch - b'a') as usize])); } if i + 1 < n { els.push(El::Grout); } }
        if !extra { els.push(El::Affix); } Term { els }
    }
    fn m(&self, k: usize, s: &[char], i: usize, steps: &Cell<u32>) -> Option<usize> {
        if steps.get() == 0 { return None; } steps.set(steps.get() - 1);
        let Some(el) = self.els.get(k) else { return Some(i) };
        match el {
            El::Class(set) => { let mut n = 0; while i + n < s.len() && set.contains(s[i + n]) { n += 1; } (1..=n).rev().find_map(|l| self.m(k + 1, s, i + l, steps)) }
            El::Affix => { let mut u = 0; while code(s, i + 2 * u) { u += 1; } (0..=u).rev().find_map(|c| self.m(k + 1, s, i + 2 * c, steps)) }
            El::Grout => self.grout(k, s, i, steps),
        }
    }
    /// (colour code | any character but a letter, digit or quote)* , greedy with the alternatives in that order
    fn grout(&self, k: usize, s: &[char], i: usize, steps: &Cell<u32>) -> Option<usize> {
        if steps.get() == 0 { return None; } steps.set(steps.get() - 1);
        if code(s, i) { if let Some(e) = self.grout(k, s, i + 2, steps) { return Some(e); } }
        if i < s.len() && !s[i].is_ascii_alphanumeric() && s[i] != '"' { if let Some(e) = self.grout(k, s, i + 1, steps) { return Some(e); } }
        self.m(k + 1, s, i, steps)
    }
    /// the first match at or after `from`: (start, end)
    fn find(&self, s: &[char], from: usize) -> Option<(usize, usize)> {
        for st in from..s.len() { let steps = Cell::new(200_000); if let Some(e) = self.m(0, s, st, &steps) { return Some((st, e)); } }
        None
    }
}
fn alpha(c: Option<&char>) -> bool { c.map_or(false, |c| c.is_ascii_alphabetic()) }
/// VerifyProfaneUsage: is the match from..to a deliberate curse?
fn verify(s: &[char], from: usize, to: usize, extra: bool) -> bool {
    if s.is_empty() { return false; } if extra { return true; }
    let (mut start, mut end) = (from == 0, to >= s.len());
    if matches!(s.get(from), Some('~' | '`')) { start = true; }
    if to >= 2 && matches!(s.get(to - 2), Some('~' | '`')) { end = true; }
    if from >= 1 && !alpha(s.get(from - 1)) { start = true; }
    if !alpha(s.get(to)) { end = true; }
    if start && end { return true; }
    let mut broken = false; let mut p = from;
    while p < s.len() && p < to {
        while matches!(s.get(p), Some('~' | '`')) && p + 1 < s.len() && p < to { p += 2; }
        if p >= s.len() || p >= to { break; }
        if !s[p].is_ascii_alphabetic() { broken = true; } p += 1;
    }
    if !broken { return true; }
    s[from..to.min(s.len())].iter().any(|c| *c as u32 & 0x80 != 0)
}
struct Filter { terms: Vec<String>, with: usize, loaded: bool }
static FILTER: Mutex<Filter> = Mutex::new(Filter { terms: vec![], with: 0, loaded: false });
static ASSETS: Mutex<String> = Mutex::new(String::new());
pub fn set_assets(dir: &str) { *ASSETS.lock().unwrap() = dir.to_string(); }
fn normalize(t: &str) -> String { t.chars().filter(|c| c.is_ascii_alphabetic()).map(|c| c.to_ascii_lowercase()).take(MAX_TERM).collect() }
impl Filter {
    fn load(&mut self) {
        if self.loaded || ASSETS.lock().unwrap().is_empty() { return; } self.loaded = true;
        let Ok(d) = std::fs::read(format!("{}/ui/profane.dat", ASSETS.lock().unwrap())) else { return };
        for raw in d.split(|&b| b == b'\n') {
            let l: Vec<u8> = raw.iter().copied().filter(|&b| b != b'\r').skip_while(|&b| b == b' ' || b == b'\t').collect();
            let Some(&c) = l.first() else { continue };
            let (add, text): (Option<bool>, String) = match c { b'+' => (Some(true), l[1..].iter().map(|&b| b as char).collect()), b'-' => (Some(false), l[1..].iter().map(|&b| b as char).collect()), b';' => continue, _ => (Some(true), l.iter().map(|&b| (b ^ 5) as char).collect()) };
            let t = normalize(&text); if t.is_empty() { continue; }
            self.terms.retain(|x| *x != t); if add == Some(true) { self.terms.push(t); }
        }
    }
}
/// ContainsProfaneTerms: the first term found decides
pub fn contains(text: &str, extra: bool) -> bool {
    let mut f = FILTER.lock().unwrap(); f.load(); let s: Vec<char> = text.chars().collect();
    for t in &f.terms { if let Some((a, b)) = Term::new(t, extra).find(&s, 0) { return verify(&s, a, b, extra); } }
    false
}
/// CleanseProfaneString: each term in turn, every deliberate match replaced by that term's symbols
pub fn cleanse(text: &str, extra: bool) -> String {
    let mut f = FILTER.lock().unwrap(); f.load(); let mut s: Vec<char> = text.chars().collect();
    let terms = f.terms.clone();
    for t in &terms {
        f.with = (f.with + 1) % WITH.len(); let sym: Vec<char> = WITH[f.with].chars().collect();
        let term = Term::new(t, extra); let (mut out, mut prev) = (Vec::new(), 0);
        while let Some((a, b)) = term.find(&s, prev) {
            out.extend_from_slice(&s[prev..a]); if verify(&s, a, b, extra) { out.extend_from_slice(&sym); } else { out.extend_from_slice(&s[a..b]); } prev = b;
        }
        out.extend_from_slice(&s[prev..]); s = out;
    }
    s.into_iter().collect()
}
/// what an incoming line shows with the filter on
pub fn incoming(text: &str, ignore: bool, extra: bool) -> String { if ignore { if contains(text, extra) { REMOVED.into() } else { text.into() } } else { cleanse(text, extra) } }
/// outgoing speech with profanity is blocked (only with the filter on)
pub fn blocks(text: &str) -> bool { crate::settings::on("profanityFilter") && contains(text, crate::settings::on("profanityExtra")) }

#[cfg(test)]
mod tests {
    use super::*;
    fn with(terms: &[&str]) { let mut f = FILTER.lock().unwrap(); f.loaded = true; f.terms = terms.iter().map(|s| s.to_string()).collect(); }
    #[test] fn finds_and_hides() {
        with(&["heck"]);
        assert!(contains("what the heck", false)); assert!(contains("what the h e-c~rk", false)); assert!(contains("HEcK", false)); assert!(!contains("the deck", false)); assert!(!contains("hello", false));
        let c = cleanse("oh heck no", false); assert!(!c.contains("heck") && c.starts_with("oh ") && c.ends_with(" no"), "{c}");
    }
}
#[cfg(test)]
mod file_tests {
    #[test] fn real_list() {
        let Ok(home) = std::env::var("HOME") else { return };
        let dir = format!("{home}/src/prime_work/assets"); if !std::path::Path::new(&dir).exists() { return; }
        super::set_assets(&dir);
        { let mut f = super::FILTER.lock().unwrap(); f.loaded = false; f.terms.clear(); }
        assert!(super::contains("oh sh-i t, no", false)); assert!(!super::contains("a clean hello", false));
        assert!(super::incoming("oh sh-i t, no", true, false) == super::REMOVED);
    }
}
