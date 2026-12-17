// Palette translations (skin, hair, clothing colours, dyes, effects). Port of packages/render/src/xlat.ts.
use std::collections::HashMap;
pub type Table = [u8; 256];
pub const DYE_BASE: u32 = 0x10000;
const OLDHAIR1: [u8; 16] = [0x23, 0x32, 0x34, 0x36, 0x59, 0x39, 0x3a, 0x3b, 0x36, 0x38, 0x5b, 0x47, 0x3c, 0x5c, 0x5e, 0x5e];
const OLDHAIR2: [u8; 16] = [0x50, 0x23, 0x24, 0x33, 0x25, 0x34, 0x26, 0x35, 0x27, 0x36, 0x28, 0x37, 0x29, 0x38, 0x2a, 0x39];
const OLDHAIR3: [u8; 16] = [0xc4, 0x52, 0xc6, 0x53, 0xc8, 0x54, 0xca, 0x55, 0x56, 0x57, 0x58, 0x58, 0x59, 0x59, 0x5a, 0x5b];
const PLATBLOND: [u8; 16] = [0xb0, 0xb0, 0xb1, 0xb1, 0xb2, 0xb2, 0xd0, 0xd1, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd9, 0xda];
const SKIN1: [u8; 16] = [0x20, 0xf0, 0xf0, 0x21, 0x21, 0x22, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x2b];
const SKIN2: [u8; 16] = [0x20, 0x20, 0xf0, 0x21, 0x22, 0x23, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x2b, 0x2c];
const GREEN_SKIN: [u8; 16] = [0xd0, 0xd0, 0xb0, 0xb8, 0x60, 0x60, 0x61, 0x61, 0x62, 0x63, 0x64, 0x66, 0x67, 0x68, 0x6a, 0x6c];
const YELLOW_SKIN: [u8; 16] = [0xd0, 0xd0, 0xb0, 0xb0, 0xb1, 0xb2, 0xb3, 0xc0, 0xc6, 0xc9, 0xca, 0xcc, 0xcd, 0xce, 0xcf, 0xcf];
const RAMPS: [u8; 11] = [0x10, 0x20, 0x30, 0x40, 0x50, 0x70, 0x90, 0xa0, 0xc0, 0xd0, 0xe0];
fn identity() -> Table { std::array::from_fn(|i| i as u8) }
fn ramp(mut t: Table, from: u8, to: u8) -> Table {
    if from != to { for i in 0..256 { if i as u8 & 0xf0 == from { t[i] = (i as u8 & 0x0f) | to; } } } t
}
fn half(mut t: Table, from: u8, to: u8, offset: u8) -> Table {
    for i in 0..256 { if i as u8 & 0xf0 == from { t[i] = (((i as u8 & 0x0f) / 2) | to).wrapping_add(offset); } } t
}
fn moved(from: u8, idx: &[u8; 16]) -> Table { let mut t = identity(); t[from as usize..from as usize + 16].copy_from_slice(idx); t }
pub struct Xlats { tables: HashMap<u32, Table>, rgb: [u8; 768], light: Option<Vec<u8>> }
impl Xlats {
    pub fn new(rgb: &[u8; 768], light: Option<Vec<u8>>) -> Xlats {
        let mut x = Xlats { tables: HashMap::new(), rgb: *rgb, light }; x.init(); x
    }
    pub fn get(&self, id: u32) -> Table {
        if let Some(t) = self.tables.get(&id) { return *t; }
        if (DYE_BASE..DYE_BASE * 2).contains(&id) {
            let code = id - DYE_BASE; let mut t = identity();
            t = dye_ramp(t, 0x10, code & 0x3f); t = dye_ramp(t, 0xd0, (code >> 6) & 0x3f);
            let skin = ((code >> 12) & 0xf) as usize;
            if skin > 0 && skin <= RAMPS.len() { t = ramp(t, 0x90, RAMPS[skin - 1]); }
            return t;
        }
        identity()
    }
    pub fn compose(&self, a: u32, b: u32) -> Table { let (a, b) = (self.get(a), self.get(b)); std::array::from_fn(|i| b[a[i] as usize]) }
    fn nearest(&self, c: [i32; 3]) -> u8 {
        let (mut best, mut best_d) = (0u8, i32::MAX);
        for i in 0..256 {
            let d: i32 = (0..3).map(|k| (self.rgb[i * 3 + k] as i32 - c[k]).pow(2)).sum();
            if d < best_d { best_d = d; best = i as u8; if d == 0 { break; } }
        }
        best
    }
    fn blend(&mut self, id: u32, mix: [i32; 3], first: i32, second: i32) {
        let t: Table = std::array::from_fn(|i| self.nearest(std::array::from_fn(|k| (self.rgb[i * 3 + k] as i32 * first + mix[k] * second) / (first + second))));
        self.tables.insert(id, t);
    }
    fn filter(&mut self, id: u32, mix: [i32; 3]) {
        let t: Table = std::array::from_fn(|i| { let l = *self.rgb[i * 3..i * 3 + 3].iter().max().unwrap() as i32; self.nearest(mix.map(|m| m * l / 256)) });
        self.tables.insert(id, t);
    }
    fn light_only(&self, from: u8, level: usize) -> Table {
        let mut t = identity();
        if let Some(p) = &self.light { for i in 0..256 { if i as u8 & 0xf0 == from { t[i] = p[level * 256 + t[i] as usize]; } } }
        t
    }
    fn init(&mut self) {
        let (red, white, green, blue) = ([255, 0, 0], [255, 255, 255], [0, 255, 0], [0, 0, 255]);
        for k in 0..9u32 { let p = (k as i32 + 1) * 10; self.blend(0x41 + k, red, 100 - p, p); }
        self.tables.insert(0x4a, [0x10; 256]);
        for k in 0..9u32 { let p = (k as i32 + 1) * 10; self.blend(0x70 + k, white, 100 - p, p); }
        self.tables.insert(0x79, [255; 256]);
        for (id, mix, a, b) in [(0x39, [255, 255, 0], 75, 25), (0x51, red, 75, 25), (0x53, green, 75, 25), (0x52, blue, 75, 25), (0x45, red, 50, 50), (0x56, green, 50, 50), (0x55, blue, 50, 50), (0x57, red, 25, 75), (0x59, green, 25, 75), (0x58, blue, 25, 75)] { self.blend(id, mix, a, b); }
        for (id, mix) in [(0x4d, red), (0x4f, green), (0x4e, blue), (0x31, [240; 3]), (0x32, [220; 3]), (0x33, [200; 3]), (0x36, [253; 3]), (0x37, [250; 3]), (0x38, [245; 3])] { self.filter(id, mix); }
        let mut set: Vec<(u32, Table)> = vec![(0, identity())];
        let i = identity();
        for (id, to) in [(0x12, 0x10), (0x0a, 0x50), (0x0b, 0x60), (0x0c, 0x70), (0x0d, 0x80), (0x0e, 0x90), (0x0f, 0xa0), (0x10, 0xc0), (0x11, 0xe0)] { set.push((id, ramp(i, 0xd0, to))); }
        for (id, to) in [(0x21, 0x10), (0x13, 0x50), (0x14, 0x60), (0x15, 0x70), (0x16, 0x80), (0x20, 0x90), (0x18, 0xa0), (0x19, 0xc0), (0x17, 0xe0)] { set.push((id, half(i, 0xd0, to, 0))); }
        for (id, to) in [(0x2a, 0x10), (0x22, 0x50), (0x23, 0x60), (0x24, 0x70), (0x25, 0x80), (0x29, 0x90), (0x27, 0xa0), (0x28, 0xc0), (0x26, 0xe0), (0x2b, 0xd0)] { set.push((id, half(i, 0xd0, to, 8))); }
        set.push((0x5a, self.light_only(0x10, 0))); set.push((0x5b, self.light_only(0x90, 0))); set.push((0x5c, self.light_only(0xa0, 0))); set.push((0x2c, self.light_only(0xd0, 10)));
        set.extend([(0x2d, moved(0xd0, &OLDHAIR1)), (0x2e, moved(0xd0, &OLDHAIR2)), (0x2f, moved(0xd0, &OLDHAIR3)), (0x30, moved(0xd0, &PLATBLOND))]);
        set.extend([(0x1a, ramp(i, 0xd0, 0x20)), (0x1b, ramp(i, 0xd0, 0x30)), (0x1c, half(i, 0xd0, 0x30, 5)), (0x1d, ramp(i, 0xd0, 0x40)), (0x1e, half(i, 0xd0, 0x40, 8))]);
        set.extend([(0x01, moved(0x90, &SKIN1)), (0x02, moved(0x90, &SKIN2)), (0x03, ramp(i, 0x90, 0x30)), (0x04, ramp(i, 0x90, 0x40)), (0x07, ramp(i, 0x90, 0xd0)), (0x08, ramp(i, 0x90, 0x80)), (0x05, moved(0x90, &GREEN_SKIN)), (0x06, moved(0x90, &YELLOW_SKIN))]);
        set.push((0x09, ramp(ramp(i, 0x90, 0xd0), 0xd0, 0x10)));
        for (k, to) in [0x20u8, 0x30, 0x40].into_iter().enumerate() {
            let k = k as u32;
            set.push((0x7a + k, ramp(half(i, 0x10, 0x70, 8), 0x90, to)));
            set.push((0x7d + k, ramp(half(i, 0x10, 0xd0, 8), 0x90, to)));
            set.push((0x80 + k, ramp(self.light_only(0x10, 0), 0x90, to)));
        }
        set.push((0x83, ramp(self.light_only(0x10, 0), 0x90, 0xd0))); set.push((0x84, ramp(self.light_only(0x90, 0), 0x10, 0xd0)));
        for (id, to) in [(0x3a, 0x80), (0x3b, 0x10), (0x3c, 0x70), (0x3d, 0x50)] { set.push((id, ramp(i, 0xa0, to))); }
        for (id, off) in [(0x60, 1i32), (0x61, 2), (0x6e, -2), (0x6f, -1)] {
            let mut t = i; let n = RAMPS.len() as i32;
            for r in 0..n { let base = RAMPS[r as usize]; for x in base..=base + 15 { t[x as usize] = (x & 0x0f) | RAMPS[(r + off).rem_euclid(n) as usize]; } }
            set.push((id, t));
        }
        for a in 0..11u32 { for b in 0..11u32 { let id = 0x87 + a * 11 + b; if id <= 0xff { set.push((id, ramp(ramp(i, 0x10, RAMPS[a as usize]), 0x90, RAMPS[b as usize]))); } } }
        self.tables.extend(set);
    }
}
fn dye_ramp(t: Table, from: u8, field: u32) -> Table {
    let (shade, to) = (field & 3, (((field >> 2) & 0xf) << 4) as u8);
    match shade { 0 => t, 2 => ramp(t, from, to), s => half(t, from, to, if s == 1 { 0 } else { 8 }) }
}
