// Player settings and key bindings (web client settings.ts), kept in settings.txt next to the binary. A key is named as miniquad names it ("W", "PageUp",
// "Kp1"), a mouse button Mouse0 left, Mouse1 right, Mouse2 middle; "Alt+" and "Ctrl+" in front need that key held.
use miniquad::{KeyCode as K, MouseButton as M};
use std::{collections::{BTreeMap, HashMap, HashSet}, sync::{Mutex, MutexGuard, OnceLock}};

/// the Bind Editor's tabs; per action: its name in the file, its label, its keys in the modern preset. Only what this client does is listed.
pub const TABS: [(&str, &[(&str, &str, &str)]); 6] = [
    ("Movement", &[("forward", "Forward", "W Up"), ("backward", "Backward", "S Down"), ("turnLeft", "Turn Left", "Left"), ("turnRight", "Turn Right", "Right"),
        ("strafeLeft", "Slide Left", "A Alt+Left"), ("strafeRight", "Slide Right", "D Alt+Right"), ("run", "Run/Walk", "LeftShift RightShift"),
        ("lookUp", "Look Up", "PageUp"), ("lookDown", "Look Down", "PageDown"), ("lookStraight", "Look Straight", "Home"), ("flip", "Flip", "End")]),
    ("Communication", &[("chat", "Chat", "Enter KpEnter"), ("tell", "Tell", "T"), ("yell", "Yell", "Y"), ("broadcast", "Broadcast", "B"), ("who", "Who", ""), ("emote", "Emote", "Semicolon")]),
    ("Interaction", &[("go", "Open", "Space"), ("interact", "Pick Up", "G F"), ("lookAt", "Look", "R"), ("examine", "Examine", "Mouse1"),
        ("offer", "Offer", ""), ("buy", "Buy", ""), ("deposit", "Deposit", ""), ("withdraw", "Withdraw", ""), ("attack", "Attack", "E")]),
    ("Targeting", &[("targetNext", "Target Next", "RightBracket Tab"), ("targetPrevious", "Target Previous", "LeftBracket"), ("targetClear", "Target Clear", "Escape"),
        ("targetSelf", "Target Self", "Backslash"), ("tabForward", "Tab Forward", ""), ("tabBackward", "Tab Backward", ""), ("selectTarget", "Select Target", "Mouse0")]),
    ("Map", &[("map", "Map", ""), ("mapZoomIn", "Map Zoom In", "KpAdd Equal"), ("mapZoomOut", "Map Zoom Out", "KpSubtract Minus")]),
    ("Interface", &[("inventory", "Inventory", "I"), ("settings", "Preferences", "O F10"), ("configuration", "Configuration", ""), ("friends", "Friends", "P"), ("pets", "Pets", "N"), ("companion", "Companion", "C"), ("quickEmotes", "Quick Emotes", "Q"), ("hideInterface", "Hide Interface", "H"), ("cameraView", "Camera View", "V"),
        ("quickSlot1", "Quick Slot 1", "Key1"), ("quickSlot2", "Quick Slot 2", "Key2"), ("quickSlot3", "Quick Slot 3", "Key3"), ("quickSlot4", "Quick Slot 4", "Key4"), ("quickSlot5", "Quick Slot 5", "Key5"),
        ("quickSlot6", "Quick Slot 6", "Key6"), ("quickSlot7", "Quick Slot 7", "Key7"), ("quickSlot8", "Quick Slot 8", "Key8"), ("quickSlot9", "Quick Slot 9", "Key9"), ("quickSlot10", "Quick Slot 10", "Key0"), ("quickSlot11", "Quick Slot 11", "Kp1"), ("quickSlot12", "Quick Slot 12", "Kp2"), ("quickSlot13", "Quick Slot 13", "Kp3"), ("quickSlot14", "Quick Slot 14", "Kp4"), ("quickSlot15", "Quick Slot 15", "Kp5"), ("quickSlot16", "Quick Slot 16", "Kp6"), ("quickSlot17", "Quick Slot 17", "Kp7"), ("quickSlot18", "Quick Slot 18", "Kp8"), ("quickSlot19", "Quick Slot 19", "Kp9"), ("quickSlot20", "Quick Slot 20", "Kp0")]),
];
/// the switches and their defaults
const FLAGS: [(&str, bool); 31] = [("enhanced", true), ("enhancedWater", true), ("seasons", true), ("weather", true), ("groundDetail", true), ("secondHotbar", false), ("logoutTimer", false), ("ambientSounds", true), ("critters", true), ("nature", true), ("flyers", true), ("questMarkers", true), ("questWay", true), ("questSuggestions", false), ("allHealthBars", true), ("damageNumbers", true), ("pain", true), ("loopSounds", true), ("bounce", true), ("targetLight", true), ("inventoryNumbers", true), ("chatTimestamps", false), ("dynamicMap", true), ("showFps", true),
    ("typeToChat", false), ("alwaysRun", false), ("attackOnTarget", false), ("dynamicLighting", true), ("profanityFilter", false), ("profanityIgnore", false), ("profanityExtra", false)];
/// the sliders: default, least, most
const NUMBERS: [(&str, i32, i32, i32); 6] = [("logoutMinutes", 1440, 0, 99999), ("musicVolume", 100, 0, 100), ("soundVolume", 100, 0, 100), ("haloColor", 0, 0, 2), ("mouseXScale", 15, 1, 30), ("mouseYScale", 15, 1, 30)];
/// settings.ts PRESETS.original: the original game's keys; an action not named has none
const ORIGINAL: &[(&str, &str)] = &[("forward", "Up Kp8"), ("backward", "Down Kp2"), ("turnLeft", "Left Kp4"), ("turnRight", "Right Kp6"), ("strafeLeft", "Alt+Left Alt+Kp4"), ("strafeRight", "Alt+Right Alt+Kp6"),
    ("run", "LeftShift RightShift"), ("lookUp", "PageUp Kp9"), ("lookDown", "PageDown Kp3"), ("lookStraight", "Home Kp5"), ("flip", "End Kp1"), ("chat", "Apostrophe"), ("go", "Space"), ("lookAt", "Enter KpEnter"),
    ("examine", "Mouse1"), ("attack", "LeftControl RightControl"), ("targetNext", "RightBracket"), ("targetPrevious", "LeftBracket"), ("targetClear", "Escape"), ("targetSelf", "Backslash"), ("tabForward", "Tab"),
    ("selectTarget", "Mouse0"), ("mapZoomIn", "KpAdd"), ("mapZoomOut", "KpSubtract"), ("settings", "F10")];
const INVERT: &str = "invertMouse";
/// alias.c default_aliases: what F1 to F12 send, without the two this client has nothing for (help, addgroup)
const HOTKEYS: [&str; 12] = ["", "rest", "stand", "neutral", "happy", "sad", "wry", "wave", "point", "", "mail", "quit"];

/// aliases: a word -> the command it stands for. hotkeys: what F1..F12 type, and whether it is sent at once.
#[derive(Clone)] pub struct Settings { keys: HashMap<String, Vec<String>>, values: HashMap<String, i32>, pub aliases: BTreeMap<String, String>, pub groups: BTreeMap<String, Vec<String>>, /** lower case names of players whose speech we don't show (msgfiltr.c ignore list) */ pub ignored: Vec<String>, pub hotkeys: [(String, bool); 12] }
impl Settings {
    fn defaults() -> Settings {
        let keys = TABS.iter().flat_map(|t| t.1).map(|a| (a.0.to_string(), a.2.split_whitespace().map(String::from).collect())).collect();
        let mut values: HashMap<String, i32> = FLAGS.iter().map(|f| (f.0.to_string(), f.1 as i32)).chain(NUMBERS.iter().map(|n| (n.0.to_string(), n.1))).collect();
        values.insert(INVERT.into(), 0);
        Settings { keys, values, aliases: BTreeMap::new(), groups: BTreeMap::new(), ignored: vec![], hotkeys: HOTKEYS.map(|c| (c.to_string(), true)) }
    }
    fn parse(text: &str) -> Settings {
        let mut s = Settings::defaults();
        for l in text.lines() {
            // names can have spaces: tabs between them
            if let Some(n) = l.strip_prefix("ignore\t") { s.ignored.push(n.to_lowercase()); continue; }
            if let Some(g) = l.strip_prefix("group\t") { let mut n = g.split('\t').map(String::from); if let Some(name) = n.next() { s.groups.insert(name, n.collect()); } continue; }
            let mut w = l.split_whitespace();
            match (w.next(), w.next()) {
                (Some("alias"), Some(a)) => { s.aliases.insert(a.to_string(), w.collect::<Vec<_>>().join(" ")); }
                (Some("hotkey"), Some(n)) => if let (Some(h), Some(e)) = (n.parse::<usize>().ok().and_then(|n| s.hotkeys.get_mut(n.wrapping_sub(1))), w.next()) { *h = (w.collect::<Vec<_>>().join(" "), e == "1"); },
                (Some("key"), Some(a)) => if let Some(k) = s.keys.get_mut(a) { *k = w.map(String::from).collect(); },
                (Some("set"), Some(n)) => if let (Some(v), Some(x)) = (s.values.get_mut(n), w.next().and_then(|x| x.parse::<i32>().ok())) {
                    *v = NUMBERS.iter().find(|d| d.0 == n).map_or(x.clamp(0, 1), |d| x.clamp(d.2, d.3));
                },
                _ => {}
            }
        }
        s
    }
    fn text(&self) -> String {
        let mut out: Vec<String> = self.values.iter().map(|(n, v)| format!("set {n} {v}")).chain(self.keys.iter().map(|(a, k)| format!("key {a} {}", k.join(" ")).trim_end().to_string())).collect();
        out.extend(self.aliases.iter().map(|(w, c)| format!("alias {w} {c}")));
        out.extend(self.ignored.iter().map(|n| format!("ignore\t{n}")));
        out.extend(self.groups.iter().map(|(g, m)| std::iter::once("group").chain([g.as_str()]).chain(m.iter().map(String::as_str)).collect::<Vec<_>>().join("\t")));
        out.extend(self.hotkeys.iter().enumerate().map(|(i, h)| format!("hotkey {} {} {}", i + 1, h.1 as i32, h.0).trim_end().to_string()));
        out.sort(); out.join("\n") + "\n"
    }
    /// commands.ts matchAlias: the line an alias turns `body` into, "~~" in it being the rest of the line. `prefix`: the start of the word will do (lines with a /).
    pub fn alias(&self, body: &str, prefix: bool) -> Result<Option<String>, &'static str> {
        let (word, rest) = body.split_once(char::is_whitespace).map_or((body, ""), |(w, a)| (w, a.trim()));
        let word = word.to_lowercase();
        if word.is_empty() { return Ok(None); }
        let text = match self.aliases.get(&word) {
            Some(t) => t,
            None if prefix => { let mut hits = self.aliases.iter().filter(|a| a.0.starts_with(&word)); match (hits.next(), hits.next()) { (Some(a), None) => a.1, (Some(_), Some(_)) => return Err("That command is ambiguous."), _ => return Ok(None) } }
            None => return Ok(None),
        };
        Ok(Some(text.replacen("~~", rest, 1)))
    }
    /// commands.ts defineAlias: "word command" defines, "word" alone removes
    pub fn define_alias(&mut self, args: &str) -> &'static str {
        let end = args.find(|c: char| c.is_whitespace() || c == '=').unwrap_or(args.len());
        let (word, text) = (args[..end].to_lowercase(), args[end..].trim_start_matches(|c: char| c.is_whitespace() || c == '=').trim());
        if word.is_empty() { return "An alias needs a word."; }
        if text.is_empty() { self.aliases.remove(&word); "Command Alias removed." } else { self.aliases.insert(word, text.to_string()); "Command Alias defined." }
    }
    pub fn num(&self, name: &str) -> i32 { self.values[name] }
    pub fn on(&self, name: &str) -> bool { self.values[name] != 0 }
    pub fn set(&mut self, name: &str, v: i32) { *self.values.get_mut(name).expect("unknown setting") = v; }
    pub fn keys(&self, action: &str) -> &[String] { &self.keys[action] }
    pub fn keys_mut(&mut self, action: &str) -> &mut Vec<String> { self.keys.get_mut(action).expect("unknown action") }
    pub fn default_keys(&mut self) {
        let d = Settings::defaults(); (self.keys, self.hotkeys) = (d.keys, d.hotkeys);
        for n in ["typeToChat", "alwaysRun", "attackOnTarget"] { self.set(n, 0); }
    }
    /// settings.ts presetSettings("original"): the keys, and typing starts a chat line
    pub fn original_keys(&mut self) {
        for (a, k) in self.keys.iter_mut() { *k = ORIGINAL.iter().find(|o| o.0 == a).map_or(vec![], |o| o.1.split_whitespace().map(String::from).collect()); }
        self.set("typeToChat", 1);
    }
    /// settings.ts actionsFor: with Alt or Ctrl held, a key that is bound with exactly those does only that; otherwise its plain bindings work
    pub fn actions(&self, code: &str, alt: bool, ctrl: bool) -> Vec<&str> {
        let bound = |want: &str| -> Vec<&str> { self.keys.iter().filter(|(_, k)| k.iter().any(|b| b == want)).map(|(a, _)| a.as_str()).collect() };
        if alt || ctrl { let v = bound(&with_mods(code, alt, ctrl)); if !v.is_empty() { return v; } }
        bound(code)
    }
    pub fn held(&self, action: &str, down: &HashSet<K>) -> bool {
        let (alt, ctrl) = mods(down);
        down.iter().any(|k| self.actions(&key_code(*k), alt, ctrl).contains(&action))
    }
}
pub fn mods(down: &HashSet<K>) -> (bool, bool) { (down.contains(&K::LeftAlt) || down.contains(&K::RightAlt), down.contains(&K::LeftControl) || down.contains(&K::RightControl)) }
pub fn is_modifier(k: K) -> bool { matches!(k, K::LeftAlt | K::RightAlt | K::LeftControl | K::RightControl | K::LeftShift | K::RightShift | K::LeftSuper | K::RightSuper) }
pub fn key_code(k: K) -> String { format!("{k:?}") }
pub fn mouse_code(b: M) -> Option<&'static str> { match b { M::Left => Some("Mouse0"), M::Right => Some("Mouse1"), M::Middle => Some("Mouse2"), _ => None } }
pub fn with_mods(code: &str, alt: bool, ctrl: bool) -> String { format!("{}{}{code}", if ctrl { "Ctrl+" } else { "" }, if alt { "Alt+" } else { "" }) }
/// a binding as the Configuration window shows it
pub fn label(b: &str) -> String {
    let (mods, code) = b.rsplit_once('+').map_or((String::new(), b), |(m, c)| (format!("{m}+"), c));
    let name = match code {
        "LeftBracket" => "[", "RightBracket" => "]", "Backslash" => "\\", "Semicolon" => ";", "Apostrophe" => "'", "Equal" => "=", "Minus" => "-", "Comma" => ",", "Period" => ".", "Slash" => "/", "GraveAccent" => "`",
        "Escape" => "Esc", "PageUp" => "Page Up", "PageDown" => "Page Down", "LeftShift" => "Shift", "RightShift" => "Right Shift", "LeftControl" => "Ctrl", "RightControl" => "Right Ctrl", "LeftAlt" => "Alt", "RightAlt" => "Right Alt",
        "KpAdd" => "Num +", "KpSubtract" => "Num -", "KpEnter" => "Num Enter", "Mouse0" => "Left click", "Mouse1" => "Right click", "Mouse2" => "Middle click",
        c => return format!("{mods}{}", if let Some(d) = c.strip_prefix("Key") { d.to_string() } else if let Some(d) = c.strip_prefix("Kp") { format!("Num {d}") } else { c.to_string() }),
    };
    format!("{mods}{name}")
}

static NOW: OnceLock<Mutex<Settings>> = OnceLock::new();
fn file() -> Option<std::path::PathBuf> { Some(std::env::current_exe().ok()?.parent()?.join("settings.txt")) }
pub fn get() -> MutexGuard<'static, Settings> {
    NOW.get_or_init(|| Mutex::new(Settings::parse(&file().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default()))).lock().unwrap()
}
pub fn num(name: &str) -> i32 { get().num(name) }
pub fn on(name: &str) -> bool { get().on(name) }
pub fn save() {
    let text = get().text();
    if let Some(f) = file() { if let Err(e) = std::fs::write(&f, text) { eprintln!("{}: {e}", f.display()); } }
}
