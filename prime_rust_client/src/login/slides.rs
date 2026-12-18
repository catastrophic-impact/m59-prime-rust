// The pictures behind the login screen (web client Intro.tsx Slideshow): assets/login/*.modern.webp in a random order, each faded in over the last. They are read on
// another thread. Without any, the backdrop stays the original's splash.
use super::Picture;
use crate::gfx::Fb;
use std::{sync::mpsc, time::Instant};
const HOLD: f32 = 6.0; const FADE: f32 = 1.5;
pub(super) struct Slides { files: Vec<std::path::PathBuf>, order: Vec<usize>, seed: u64, loading: Option<mpsc::Receiver<Option<Picture>>>, cur: Option<Picture>, prev: Option<Picture>, since: Instant, scaled: [Option<Fb>; 2], size: (usize, usize) }
fn read(path: &std::path::Path) -> Option<Picture> {
    let mut d = image_webp::WebPDecoder::new(std::io::BufReader::new(std::fs::File::open(path).ok()?)).ok()?;
    let (w, h) = d.dimensions();
    let mut px = vec![0; d.output_buffer_size()?]; d.read_image(&mut px).ok()?;
    let rgba = if d.has_alpha() { px } else { px.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect() };
    Some(Picture { w: w as usize, h: h as usize, rgba })
}
/// the picture filling w x h, cropped, a little darker
pub(super) fn cover(p: &Picture, w: usize, h: usize) -> Fb {
    let mut fb = Fb::new(w, h);
    let k = (w as f32 / p.w as f32).max(h as f32 / p.h as f32);
    let (ox, oy) = ((p.w as f32 - w as f32 / k) / 2.0, (p.h as f32 - h as f32 / k) / 2.0);
    for y in 0..h { for x in 0..w {
        let i = (((oy + y as f32 / k) as usize).min(p.h - 1) * p.w + ((ox + x as f32 / k) as usize).min(p.w - 1)) * 4;
        let c = |j: usize| (p.rgba[i + j] as u32 * 3 / 4);
        fb.px[y * w + x] = 0xff000000 | c(0) << 16 | c(1) << 8 | c(2);
    } }
    fb
}
impl Slides {
    pub(super) fn new(assets: &str) -> Slides {
        let files = std::fs::read_dir(format!("{assets}/login")).into_iter().flatten().filter_map(|e| Some(e.ok()?.path())).filter(|p| p.to_string_lossy().ends_with(".modern.webp")).collect();
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64) | 1;
        Slides { files, order: vec![], seed, loading: None, cur: None, prev: None, since: Instant::now(), scaled: [None, None], size: (0, 0) }
    }
    /// are there pictures to show (else the original splash is the backdrop)
    pub(super) fn any(&self) -> bool { !self.files.is_empty() }
    fn load(&mut self) {
        // every picture once before any shows again
        if self.order.is_empty() {
            self.order = (0..self.files.len()).collect();
            for i in (1..self.order.len()).rev() { self.seed ^= self.seed << 13; self.seed ^= self.seed >> 7; self.seed ^= self.seed << 17; self.order.swap(i, (self.seed % (i as u64 + 1)) as usize); }
        }
        let Some(i) = self.order.pop() else { return };
        let (tx, rx) = mpsc::channel(); let path = self.files[i].clone();
        std::thread::spawn(move || { let _ = tx.send(read(&path)); });
        self.loading = Some(rx);
    }
    /// fills `fb` with the picture of the moment; false = there is none (yet)
    pub(super) fn draw(&mut self, fb: &mut Fb) -> bool {
        if self.files.is_empty() { return false; }
        let due = self.cur.is_none() || self.since.elapsed().as_secs_f32() > HOLD + FADE;
        match self.loading.as_ref().filter(|_| due).map(|rx| rx.try_recv()) {
            None => if due { self.load() },
            Some(Ok(Some(p))) => {
                self.loading = None;
                self.prev = self.cur.replace(p); self.since = Instant::now();
                self.scaled = [None, self.scaled[0].take()];
            }
            Some(Ok(None) | Err(mpsc::TryRecvError::Disconnected)) => self.loading = None,
            _ => {}
        }
        // the next one is read while this one holds
        if self.loading.is_none() && self.cur.is_some() && !due { self.load(); }
        let (w, h) = (fb.w, fb.h);
        if self.size != (w, h) { (self.size, self.scaled) = ((w, h), [None, None]); }
        let Some(cur) = &self.cur else { return false };
        let [s0, s1] = &mut self.scaled;
        let top = s0.get_or_insert_with(|| cover(cur, w, h));
        let a = (self.since.elapsed().as_secs_f32() / FADE).min(1.0);
        match &self.prev {
            Some(prev) if a < 1.0 => {
                let under = s1.get_or_insert_with(|| cover(prev, w, h));
                let t = (a * a * (3.0 - 2.0 * a) * 256.0) as u32;
                for ((d, &n), &o) in fb.px.iter_mut().zip(&top.px).zip(&under.px) {
                    let rb = ((n & 0xff00ff) * t + (o & 0xff00ff) * (256 - t)) >> 8;
                    let g = ((n & 0xff00) * t + (o & 0xff00) * (256 - t)) >> 8;
                    *d = 0xff000000 | rb & 0xff00ff | g & 0xff00;
                }
            }
            _ => fb.px.copy_from_slice(&top.px),
        }
        true
    }
}
