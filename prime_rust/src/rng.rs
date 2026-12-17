// The C server's random numbers: glibc rand() with its default seed 1 (blakserv never calls srand). TYPE_3: r[i] = r[i-3] + r[i-31], output = r >> 1, the first 310 values are discarded.
#[derive(Clone)] pub struct Rng { ring: [i32; 34], idx: usize }
impl Rng {
    pub fn new() -> Rng {
        let mut ring = [0i32; 34];
        ring[0] = 1;
        for i in 1..31 {
            let p = ring[i - 1] as i64;
            let (hi, lo) = (p / 127773, p % 127773);
            let mut w = 16807 * lo - 2836 * hi;
            if w < 0 { w += 2147483647; }
            ring[i] = w as i32;
        }
        for i in 31..34 { ring[i] = ring[i - 31]; }
        let mut r = Rng { ring, idx: 34 };
        for _ in 0..310 { r.rand(); }
        r
    }
    pub fn rand(&mut self) -> i32 {
        let v = self.ring[(self.idx + 34 - 31) % 34].wrapping_add(self.ring[(self.idx + 34 - 3) % 34]);
        self.ring[self.idx % 34] = v; self.idx += 1; ((v as u32) >> 1) as i32
    }
    /// C_Random's value: (rand() << 15) + rand(), masked to 27 bits
    pub fn kod_random(&mut self) -> i32 { let a = self.rand(); let b = self.rand(); (a.wrapping_mul(1 << 15).wrapping_add(b)) & 0x07ffffff }
}
