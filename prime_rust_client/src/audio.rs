// Sound and music (web client audio.ts, after clientd3d/audio.c): one looping music track, up to 24 sounds, placed sounds get quieter and pan with where we
// stand and face. One thread mixes into PulseAudio; files are decoded by libvorbisfile / libmpg123 on threads of their own. All three libraries are loaded at
// run time: without them the game runs silent. PRIME_AUDIO=FILE writes the mix there (s16 stereo 44100) instead of playing it, and prints what plays (tests).
use std::{collections::HashMap, ffi::{c_char, c_int, c_long, c_void, CString}, io::Write, sync::{mpsc, Arc, OnceLock}, time::Duration};

const RATE: u32 = 44100; const CHUNK: usize = 512; const MAX_SOUNDS: usize = 24;
const ROLLOFF: f64 = 0.00016; const MAX_DIST: f64 = 1024.0 * 32.0;
const LOOP: u32 = 1;
const CACHE_BYTES: usize = 160 << 20;

enum Msg { Ambient(String, Cue), Bed(Option<(&'static str, f32)>), Music(String, f32), Play(String, u32, Option<(f64, f64)>), Stop(String), StopLoops, StopSounds, Listener(f64, f64, f64), Switch(bool, bool), Decoded(String, Option<Arc<Pcm>>) }
/// how one of our own ambient sounds is played (web audio.ts playAmbient): at a place it falls off to nothing at `range`
pub struct Cue { pub volume: f32, pub rate: f64, pub at: Option<(f64, f64)>, pub range: f64, pub delay_ms: f32, pub for_ms: f32, pub fade_in_ms: f32 }
impl Default for Cue { fn default() -> Cue { Cue { volume: 1.0, rate: 1.0, at: None, range: MAX_DIST, delay_ms: 0.0, for_ms: f32::INFINITY, fade_in_ms: 0.0 } } }
static TX: OnceLock<mpsc::Sender<Msg>> = OnceLock::new();
static ON: std::sync::Mutex<(bool, bool)> = std::sync::Mutex::new((true, true));
fn send(m: Msg) { if let Some(tx) = TX.get() { let _ = tx.send(m); } }
fn file() -> Option<std::path::PathBuf> { Some(std::env::current_exe().ok()?.parent()?.join("audio.txt")) }

/// called once, by the window
pub fn start(assets: &str) {
    let text = file().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
    let on = (!text.contains("music off"), !text.contains("sound off")); *ON.lock().unwrap() = on;
    let (tx, rx) = mpsc::channel();
    if TX.set(tx.clone()).is_err() { return; }
    let dir = assets.to_string();
    std::thread::spawn(move || Mixer { dir, tx, on, voices: vec![], music: None, wanted: None, cache: HashMap::new(), listener: (0.0, 0.0, 0.0) }.run(rx));
}
/// asking for the track that is playing does nothing
pub fn music(name: &str, fade_secs: f32) { send(Msg::Music(name.to_lowercase(), fade_secs)); }
/// at: fine coordinates, None = at the player
pub fn play(name: &str, flags: u32, at: Option<(f64, f64)>) { send(Msg::Play(name.to_lowercase(), flags, at)); }
pub fn ambient(name: &str, cue: Cue) { send(Msg::Ambient(name.to_lowercase(), cue)); }
/// the chatter looping under a crowd: file and volume, None = none. Asked every frame; only a change is sent
pub fn bed(wanted: Option<(&'static str, f32)>) {
    static LAST: std::sync::Mutex<Option<(&str, f32)>> = std::sync::Mutex::new(None);
    let mut last = LAST.lock().unwrap();
    if *last != wanted { *last = wanted; send(Msg::Bed(wanted)); }
}
pub fn stop(name: &str) { send(Msg::Stop(name.to_lowercase())); }
pub fn stop_loops() { send(Msg::StopLoops); }
pub fn stop_sounds() { send(Msg::StopSounds); }
/// angle in 4096ths of a circle
pub fn listener(x: f64, y: f64, angle: i32) { send(Msg::Listener(x, y, angle as f64 * std::f64::consts::TAU / 4096.0)); }
/// (music, sound)
pub fn switches() -> (bool, bool) { *ON.lock().unwrap() }
pub fn switch(music: bool, sound: bool) {
    *ON.lock().unwrap() = (music, sound);
    let word = |b: bool| if b { "on" } else { "off" };
    if let Some(f) = file() { if let Err(e) = std::fs::write(&f, format!("music {}\nsound {}\n", word(music), word(sound))) { eprintln!("{}: {e}", f.display()); } }
    send(Msg::Switch(music, sound));
}

struct Pcm { rate: u32, channels: usize, data: Vec<i16> }
struct Voice { name: String, flags: u32, at: Option<(f64, f64)>, pcm: Option<Arc<Pcm>>, pos: f64, fade: f32, fade_step: f32, amb: Option<Amb> }
/// ours: volume moves toward `target`; delay and left count output frames
struct Amb { volume: f32, target: f32, rate: f64, range: f64, delay: f32, left: f32, bed: bool }
impl Voice {
    fn new(name: String, flags: u32, at: Option<(f64, f64)>) -> Voice { Voice { name, flags, at, pcm: None, pos: 0.0, fade: 1.0, fade_step: 0.0, amb: None } }
    /// adds this voice to the chunk; false = it has ended
    fn mix(&mut self, out: &mut [f32], looped: bool, (gain, pan): (f32, f32)) -> bool {
        let Some(p) = &self.pcm else { return true };
        let frames = p.data.len() / p.channels;
        if frames == 0 { return false; }
        let mut step = p.rate as f64 / RATE as f64;
        let mut gain = gain;
        if let Some(a) = &mut self.amb {
            if a.delay > 0.0 { a.delay -= CHUNK as f32; return true; }
            a.left -= CHUNK as f32;
            if a.left <= 0.0 { a.target = 0.0; }
            a.volume += (a.target - a.volume) * CHUNK as f32 / (0.5 * RATE as f32);
            if a.target == 0.0 && a.volume < 0.005 { return false; }
            gain *= a.volume; step *= a.rate;
        }
        // the browser's StereoPannerNode: equal power for mono, one side folded into the other for stereo
        let x = if p.channels == 1 { (pan + 1.0) / 2.0 } else if pan <= 0.0 { pan + 1.0 } else { pan };
        let (c, s) = ((x * std::f32::consts::FRAC_PI_2).cos(), (x * std::f32::consts::FRAC_PI_2).sin());
        for f in out.chunks_exact_mut(2) {
            if self.pos >= frames as f64 { if !looped { return false; } self.pos %= frames as f64; }
            let (i, t) = (self.pos as usize, self.pos.fract() as f32);
            let j = if i + 1 < frames { i + 1 } else if looped { 0 } else { i };
            let at = |ch: usize| { let (a, b) = (p.data[i * p.channels + ch] as f32, p.data[j * p.channels + ch] as f32); a + (b - a) * t };
            let (l, r) = if p.channels == 1 { let m = at(0); (m * c, m * s) }
                else if pan <= 0.0 { let (l, r) = (at(0), at(1)); (l + r * c, r * s) } else { let (l, r) = (at(0), at(1)); (l * c, r + l * s) };
            f[0] += l * gain * self.fade; f[1] += r * gain * self.fade;
            self.fade = (self.fade + self.fade_step).min(1.0);
            self.pos += step;
        }
        true
    }
}
struct Mixer {
    dir: String, tx: mpsc::Sender<Msg>, on: (bool, bool), voices: Vec<Voice>, music: Option<Voice>, wanted: Option<String>,
    // None = being decoded, or could not be
    cache: HashMap<String, Option<Arc<Pcm>>>, listener: (f64, f64, f64),
}
impl Mixer {
    fn want(&mut self, name: &str) -> Option<Arc<Pcm>> {
        if let Some(p) = self.cache.get(name) { return p.clone(); }
        self.cache.insert(name.into(), None);
        let (tx, name, path) = (self.tx.clone(), name.to_string(), format!("{}/{name}", self.dir));
        std::thread::spawn(move || {
            let p = decode(&path).map_err(|e| eprintln!("sound {name}: {e}")).ok().map(Arc::new);
            let _ = tx.send(Msg::Decoded(name, p));
        });
        None
    }
    fn start_music(&mut self, name: String, fade: f32) {
        let mut v = Voice::new(name, LOOP, None);
        if fade > 0.0 { (v.fade, v.fade_step) = (0.0, 1.0 / (fade * RATE as f32)); }
        v.pcm = self.want(&v.name); self.music = Some(v);
    }
    fn handle(&mut self, m: Msg, log: bool) {
        match m {
            Msg::Music(name, fade) => {
                if log { eprintln!("audio: music {name}"); }
                self.wanted = Some(name.clone());
                if self.on.0 && self.music.as_ref().map_or(true, |v| v.name != name) { self.start_music(name, fade); }
            }
            Msg::Play(name, flags, at) => {
                if !self.on.1 || self.voices.len() >= MAX_SOUNDS || (flags & LOOP != 0 && !crate::settings::on("loopSounds")) { return; }
                if log { eprintln!("audio: sound {name} flags {flags} at {at:?}"); }
                let mut v = Voice::new(name, flags, at);
                v.pcm = self.want(&v.name);
                if v.pcm.is_some() || matches!(self.cache.get(&v.name), Some(None)) { self.voices.push(v); }
            }
            Msg::Ambient(name, c) => {
                if !self.on.1 || self.voices.len() >= MAX_SOUNDS || !crate::settings::on("ambientSounds") { return; }
                if log { eprintln!("audio: ambient {name} at {:?}", c.at); }
                let mut v = Voice::new(name, 0, c.at);
                if c.fade_in_ms > 0.0 { (v.fade, v.fade_step) = (0.0, 1000.0 / (c.fade_in_ms * RATE as f32)); }
                v.amb = Some(Amb { volume: c.volume, target: c.volume, rate: c.rate, range: c.range, delay: c.delay_ms * RATE as f32 / 1000.0, left: c.for_ms * RATE as f32 / 1000.0, bed: false });
                v.pcm = self.want(&v.name);
                if v.pcm.is_some() || matches!(self.cache.get(&v.name), Some(None)) { self.voices.push(v); }
            }
            Msg::Bed(wanted) => {
                if log { eprintln!("audio: bed {wanted:?}"); }
                let mut found = false;
                for v in &mut self.voices {
                    let Some(a) = v.amb.as_mut().filter(|a| a.bed) else { continue };
                    a.target = match wanted { Some((f, t)) if f == v.name && !found => { found = true; t } _ => 0.0 };
                }
                if let Some((f, t)) = wanted.filter(|_| !found && self.on.1) {
                    let mut v = Voice::new(f.into(), LOOP, None);
                    v.amb = Some(Amb { volume: 0.0, target: t, rate: 1.0, range: 0.0, delay: 0.0, left: f32::INFINITY, bed: true });
                    v.pcm = self.want(&v.name);
                    self.voices.push(v);
                }
            }
            Msg::Decoded(name, p) => {
                let Some(p) = p else { self.voices.retain(|v| v.name != name); return };
                let held: usize = self.cache.values().flatten().map(|p| p.data.len() * 2).sum();
                if held > CACHE_BYTES { self.cache.retain(|_, p| p.is_none()); }
                for v in self.voices.iter_mut().chain(self.music.as_mut()).filter(|v| v.name == name && v.pcm.is_none()) { v.pcm = Some(p.clone()); }
                self.cache.insert(name, Some(p));
            }
            Msg::Stop(name) => self.voices.retain(|v| v.name != name),
            Msg::StopLoops => self.voices.retain(|v| v.flags & LOOP == 0),
            Msg::StopSounds => self.voices.clear(),
            Msg::Listener(x, y, a) => self.listener = (x, y, a),
            Msg::Switch(music, sound) => {
                self.on = (music, sound);
                if !sound { self.voices.clear(); }
                if !music { self.music = None; } else if self.music.is_none() { if let Some(n) = self.wanted.clone() { self.start_music(n, 0.0); } }
            }
        }
    }
    fn place(&self, at: Option<(f64, f64)>) -> (f32, f32) {
        let Some((x, y)) = at else { return (1.0, 0.0) };
        let (dx, dy, a) = (x - self.listener.0, y - self.listener.1, self.listener.2);
        let d = dx.hypot(dy);
        ((1.0 / (1.0 + ROLLOFF * d.min(MAX_DIST))) as f32, if d < 1.0 { 0.0 } else { ((dx * -a.sin() + dy * a.cos()) / d).clamp(-1.0, 1.0) as f32 })
    }
    fn run(mut self, rx: mpsc::Receiver<Msg>) {
        let dump = std::env::var("PRIME_AUDIO").ok();
        let mut out = match dump.as_ref().map_or_else(Output::pulse, |f| std::fs::File::create(f).map(Output::File).map_err(|e| e.to_string())) {
            Ok(o) => o, Err(e) => { eprintln!("no sound: {e}"); return; }
        };
        loop {
            while let Ok(m) = rx.try_recv() { self.handle(m, dump.is_some()); }
            let (music_gain, sound_gain, loops) = { let s = crate::settings::get(); (s.num("musicVolume") as f32 / 100.0, s.num("soundVolume") as f32 / 100.0, s.on("loopSounds")) };
            if !loops { self.voices.retain(|v| v.flags & LOOP == 0); }
            let mut mix = [0f32; CHUNK * 2];
            if let Some(mut m) = self.music.take() { m.mix(&mut mix, true, (music_gain, 0.0)); self.music = Some(m); }
            let mut voices = std::mem::take(&mut self.voices);
            voices.retain_mut(|v| v.mix(&mut mix, v.flags & LOOP != 0, {
                let (mut g, mut pan) = self.place(v.at);
                if let (Some(a), Some((x, y))) = (&v.amb, v.at) {
                    g = (1.0 - (x - self.listener.0).hypot(y - self.listener.1) / a.range).max(0.0).powi(2) as f32; pan *= 0.85;
                }
                (g * sound_gain, pan)
            }));
            self.voices = voices;
            let bytes: Vec<u8> = mix.iter().flat_map(|s| (s.clamp(-32768.0, 32767.0) as i16).to_le_bytes()).collect();
            if let Err(e) = out.write(&bytes) { eprintln!("sound stopped: {e}"); return; }
        }
    }
}

extern "C" { fn dlopen(file: *const c_char, mode: c_int) -> *mut c_void; fn dlsym(lib: *mut c_void, name: *const c_char) -> *mut c_void; }
fn library(name: &str) -> Result<*mut c_void, String> {
    let c = CString::new(name).unwrap(); let l = unsafe { dlopen(c.as_ptr(), 2) };
    if l.is_null() { Err(format!("{name} is not installed")) } else { Ok(l) }
}
macro_rules! symbol {
    ($lib:expr, $name:literal, $ty:ty) => {{
        let p = unsafe { dlsym($lib, concat!($name, "\0").as_ptr() as *const c_char) };
        if p.is_null() { return Err(concat!($name, " is missing").into()); }
        unsafe { std::mem::transmute::<*mut c_void, $ty>(p) }
    }};
}
type PaWrite = unsafe extern "C" fn(*mut c_void, *const u8, usize, *mut c_int) -> c_int;
enum Output { Pulse(*mut c_void, PaWrite), File(std::fs::File) }
impl Output {
    fn pulse() -> Result<Output, String> {
        #[repr(C)] struct Spec { format: c_int, rate: u32, channels: u8 }
        #[repr(C)] struct Attr { maxlength: u32, tlength: u32, prebuf: u32, minreq: u32, fragsize: u32 }
        type New = unsafe extern "C" fn(*const c_char, *const c_char, c_int, *const c_char, *const c_char, *const Spec, *const c_void, *const Attr, *mut c_int) -> *mut c_void;
        let l = library("libpulse-simple.so.0")?;
        let new = symbol!(l, "pa_simple_new", New); let write = symbol!(l, "pa_simple_write", PaWrite);
        let (spec, attr) = (Spec { format: 3, rate: RATE, channels: 2 }, Attr { maxlength: !0, tlength: RATE * 4 / 20, prebuf: !0, minreq: !0, fragsize: !0 });
        let mut err = 0;
        let s = unsafe { new(std::ptr::null(), c"Meridian 59 Prime".as_ptr(), 1, std::ptr::null(), c"game".as_ptr(), &spec, std::ptr::null(), &attr, &mut err) };
        if s.is_null() { Err(format!("PulseAudio refused the connection (error {err})")) } else { Ok(Output::Pulse(s, write)) }
    }
    /// blocks for about as long as the chunk plays, which paces the mixer
    fn write(&mut self, b: &[u8]) -> Result<(), String> {
        match self {
            Output::Pulse(s, write) => { let mut err = 0; if unsafe { write(*s, b.as_ptr(), b.len(), &mut err) } < 0 { return Err(format!("PulseAudio error {err}")); } }
            Output::File(f) => { f.write_all(b).map_err(|e| e.to_string())?; std::thread::sleep(Duration::from_micros(CHUNK as u64 * 1_000_000 / RATE as u64)); }
        }
        Ok(())
    }
}

fn decode(path: &str) -> Result<Pcm, String> {
    match path.rsplit('.').next() { Some("ogg") => ogg(path), Some("mp3") => mp3(path), Some("wav") => wav(&std::fs::read(path).map_err(|e| e.to_string())?), _ => Err("not a sound format we play".into()) }
}
fn ogg(path: &str) -> Result<Pcm, String> {
    #[repr(C)] struct Info { version: c_int, channels: c_int, rate: c_long }
    let l = library("libvorbisfile.so.3")?;
    let open = symbol!(l, "ov_fopen", unsafe extern "C" fn(*const c_char, *mut c_void) -> c_int);
    let info = symbol!(l, "ov_info", unsafe extern "C" fn(*mut c_void, c_int) -> *const Info);
    let read = symbol!(l, "ov_read", unsafe extern "C" fn(*mut c_void, *mut u8, c_int, c_int, c_int, c_int, *mut c_int) -> c_long);
    let clear = symbol!(l, "ov_clear", unsafe extern "C" fn(*mut c_void) -> c_int);
    let mut vf = vec![0u64; 512];   // OggVorbis_File is under 1 KB
    let v = vf.as_mut_ptr() as *mut c_void;
    let c = CString::new(path).map_err(|e| e.to_string())?;
    if unsafe { open(c.as_ptr(), v) } != 0 { return Err("could not be opened".into()); }
    let (channels, rate) = unsafe { let i = &*info(v, -1); (i.channels as usize, i.rate as u32) };
    let (mut data, mut buf, mut section) = (vec![], [0u8; 16384], 0);
    loop {
        let n = unsafe { read(v, buf.as_mut_ptr(), buf.len() as c_int, 0, 2, 1, &mut section) };
        if n == 0 { break; }
        if n == -3 { continue; }   // OV_HOLE: a gap, decoding goes on
        if n < 0 { unsafe { clear(v) }; return Err(format!("decoding error {n}")); }
        data.extend(buf[..n as usize].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])));
    }
    unsafe { clear(v) };
    if !(1..=2).contains(&channels) { return Err(format!("{channels} channels")); }
    Ok(Pcm { rate, channels, data })
}
fn mp3(path: &str) -> Result<Pcm, String> {
    type H = *mut c_void;
    let l = library("libmpg123.so.0")?;
    let init = symbol!(l, "mpg123_init", unsafe extern "C" fn() -> c_int);
    let new = symbol!(l, "mpg123_new", unsafe extern "C" fn(*const c_char, *mut c_int) -> H);
    let open = symbol!(l, "mpg123_open", unsafe extern "C" fn(H, *const c_char) -> c_int);
    let format = symbol!(l, "mpg123_getformat", unsafe extern "C" fn(H, *mut c_long, *mut c_int, *mut c_int) -> c_int);
    let read = symbol!(l, "mpg123_read", unsafe extern "C" fn(H, *mut u8, usize, *mut usize) -> c_int);
    let delete = symbol!(l, "mpg123_delete", unsafe extern "C" fn(H));
    unsafe { init() };
    let h = unsafe { new(std::ptr::null(), std::ptr::null_mut()) };
    if h.is_null() { return Err("mpg123 would not start".into()); }
    let c = CString::new(path).map_err(|e| e.to_string())?;
    let (mut rate, mut channels, mut enc) = (0 as c_long, 0, 0);
    if unsafe { open(h, c.as_ptr()) != 0 || format(h, &mut rate, &mut channels, &mut enc) != 0 } || enc != 0xd0 { unsafe { delete(h) }; return Err("could not be opened as 16-bit mp3".into()); }
    let (mut data, mut buf) = (vec![], [0u8; 16384]);
    loop {
        let mut done = 0; let r = unsafe { read(h, buf.as_mut_ptr(), buf.len(), &mut done) };
        data.extend(buf[..done].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])));
        match r { 0 | -11 => {}, _ => break }
    }
    unsafe { delete(h) };
    Ok(Pcm { rate: rate as u32, channels: channels as usize, data })
}
/// uncompressed RIFF, 8 or 16 bit
fn wav(b: &[u8]) -> Result<Pcm, String> {
    let u16at = |i: usize| b.get(i..i + 2).map(|v| u16::from_le_bytes([v[0], v[1]]));
    let u32at = |i: usize| b.get(i..i + 4).map(|v| u32::from_le_bytes([v[0], v[1], v[2], v[3]]));
    if b.get(..4) != Some(b"RIFF".as_slice()) || b.get(8..12) != Some(b"WAVE".as_slice()) { return Err("not a wav file".into()); }
    let (mut at, mut fmt) = (12, None);
    while let Some(size) = u32at(at + 4).map(|n| n as usize) {
        match &b[at..at + 4] {
            b"fmt " => fmt = Some((u16at(at + 8), u16at(at + 10), u32at(at + 12), u16at(at + 22))),
            b"data" => {
                let Some((Some(1), Some(ch @ 1..=2), Some(rate), Some(bits @ (8 | 16)))) = fmt else { return Err("a kind of wav we don't play".into()) };
                let d = &b[at + 8..(at + 8 + size).min(b.len())];
                let data = if bits == 8 { d.iter().map(|&s| (s as i16 - 128) << 8).collect() } else { d.chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]])).collect() };
                return Ok(Pcm { rate, channels: ch as usize, data });
            }
            _ => {}
        }
        at += 8 + size + (size & 1);
    }
    Err("no sound data".into())
}
