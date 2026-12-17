// zlib (RFC 1950/1951) inflate; the web client uses the browser's DecompressionStream, std has nothing.
struct Huff { count: [u16; 16], symbol: Vec<u16> }
impl Huff {
    fn new(lengths: &[u8]) -> Huff {
        let mut count = [0u16; 16]; for &l in lengths { count[l as usize] += 1; } count[0] = 0;
        let mut off = [0u16; 16]; for i in 1..16 { off[i] = off[i - 1] + count[i - 1]; }
        let mut symbol = vec![0u16; lengths.len()];
        for (s, &l) in lengths.iter().enumerate() { if l != 0 { symbol[off[l as usize] as usize] = s as u16; off[l as usize] += 1; } }
        Huff { count, symbol }
    }
}
struct Bits<'a> { d: &'a [u8], p: usize, buf: u32, n: u32 }
impl Bits<'_> {
    fn get(&mut self, k: u32) -> Result<u32, String> {
        while self.n < k { let b = *self.d.get(self.p).ok_or("inflate: truncated")?; self.p += 1; self.buf |= (b as u32) << self.n; self.n += 8; }
        let v = self.buf & ((1u32 << k) - 1); self.buf >>= k; self.n -= k; Ok(v)
    }
    fn sym(&mut self, h: &Huff) -> Result<u16, String> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for len in 1..16 {
            code |= self.get(1)? as i32; let c = h.count[len] as i32;
            if code - first < c { return Ok(h.symbol[(index + code - first) as usize]); }
            index += c; first = (first + c) << 1; code <<= 1;
        }
        Err("inflate: bad code".into())
    }
}
const LBASE: [u16; 29] = [3,4,5,6,7,8,9,10,11,13,15,17,19,23,27,31,35,43,51,59,67,83,99,115,131,163,195,227,258];
const LEXT: [u8; 29] = [0,0,0,0,0,0,0,0,1,1,1,1,2,2,2,2,3,3,3,3,4,4,4,4,5,5,5,5,0];
const DBASE: [u16; 30] = [1,2,3,4,5,7,9,13,17,25,33,49,65,97,129,193,257,385,513,769,1025,1537,2049,3073,4097,6145,8193,12289,16385,24577];
const DEXT: [u8; 30] = [0,0,0,0,1,1,2,2,3,3,4,4,5,5,6,6,7,7,8,8,9,9,10,10,11,11,12,12,13,13];
pub fn zlib(data: &[u8]) -> Result<Vec<u8>, String> {
    if data.len() < 6 || data[0] & 0x0f != 8 || (data[0] as u32 * 256 + data[1] as u32) % 31 != 0 || data[1] & 0x20 != 0 { return Err("inflate: not a zlib stream".into()); }
    let mut b = Bits { d: data, p: 2, buf: 0, n: 0 }; let mut out: Vec<u8> = vec![];
    loop {
        let last = b.get(1)? == 1;
        match b.get(2)? {
            0 => { b.buf = 0; b.n = 0; let h = data.get(b.p..b.p + 4).ok_or("inflate: truncated")?; let len = h[0] as usize | (h[1] as usize) << 8; b.p += 4;
                   out.extend_from_slice(data.get(b.p..b.p + len).ok_or("inflate: truncated")?); b.p += len; }
            t @ (1 | 2) => {
                let (lit, dist) = if t == 1 {
                    let mut l = [8u8; 288]; l[144..256].fill(9); l[256..280].fill(7); (Huff::new(&l), Huff::new(&[5u8; 30]))
                } else {
                    let (nl, nd, nc) = (b.get(5)? as usize + 257, b.get(5)? as usize + 1, b.get(4)? as usize + 4);
                    let mut cl = [0u8; 19]; for &i in [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15].iter().take(nc) { cl[i] = b.get(3)? as u8; }
                    let ch = Huff::new(&cl); let mut l: Vec<u8> = vec![];
                    while l.len() < nl + nd {
                        match b.sym(&ch)? {
                            s @ 0..=15 => l.push(s as u8),
                            16 => { let v = *l.last().ok_or("inflate: bad repeat")?; let n = 3 + b.get(2)?; l.extend(std::iter::repeat(v).take(n as usize)); }
                            17 => { let n = 3 + b.get(3)?; l.extend(std::iter::repeat(0).take(n as usize)); }
                            _ => { let n = 11 + b.get(7)?; l.extend(std::iter::repeat(0).take(n as usize)); }
                        }
                    }
                    if l.len() != nl + nd { return Err("inflate: bad lengths".into()); }
                    (Huff::new(&l[..nl]), Huff::new(&l[nl..]))
                };
                loop {
                    let s = b.sym(&lit)? as usize;
                    if s < 256 { out.push(s as u8); } else if s == 256 { break; } else {
                        let i = s - 257; if i >= 29 { return Err("inflate: bad length".into()); }
                        let len = LBASE[i] as usize + b.get(LEXT[i] as u32)? as usize;
                        let ds = b.sym(&dist)? as usize; if ds >= 30 { return Err("inflate: bad distance".into()); }
                        let d = DBASE[ds] as usize + b.get(DEXT[ds] as u32)? as usize;
                        if d > out.len() { return Err("inflate: distance too far".into()); }
                        let from = out.len() - d; for k in 0..len { out.push(out[from + k]); }
                    }
                }
            }
            _ => return Err("inflate: bad block".into()),
        }
        if last { return Ok(out); }
    }
}
