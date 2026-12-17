// The weapon and shield in our hands, drawn over the view (BP_PLAYER_OVERLAY). Port of the player overlays in the web client's screenOverlays.ts (d3drender.c D3DRenderPlayerOverlaysDraw).
use super::{objects::{self, Light}, sprites::{self, Composite, Part}, xlat::Xlats};
use crate::{formats::{bgf, palette, roo}, game::Game, gfx::Fb};
use std::collections::HashMap;
pub struct Hands { assets: String, xl: Xlats, bgfs: HashMap<u32, Option<bgf::Bgf>>, made: [Option<(String, Option<Composite>)>; 2], last: std::time::Instant }
impl Hands {
    pub fn new(assets: &str, pal: &palette::Palette) -> Hands {
        Hands { xl: Xlats::new(&pal.rgb, std::fs::read(format!("{assets}/lightpal.bin")).ok()), assets: assets.into(), bgfs: HashMap::new(), made: [None, None], last: std::time::Instant::now() }
    }
    fn load(&mut self, g: &Game, res: u32) {
        let assets = &self.assets;
        self.bgfs.entry(res).or_insert_with(|| std::fs::read(format!("{assets}/{}", g.name(res).to_lowercase())).ok().and_then(|d| bgf::parse(&d).ok()));
    }
    pub fn draw(&mut self, fb: &mut Fb, g: &mut Game, room: &roo::Room, lights: &[Light], pal: &palette::Palette, mood: &super::moods::Frame, sun: &super::sunmap::Sun) {
        let dt = self.last.elapsed().as_secs_f64() * 1000.0; self.last = std::time::Instant::now();
        // our own draw effect: black, or more or less see-through
        let kind = g.me_info.as_ref().map_or(0, |o| o.drawing);
        let alpha: u32 = match kind { 1 => 64, 3 => 191, 2 | 7 | 8 | 11 => 128, 5 => 51, _ => 255 };
        let sector = room.sector_at(g.x, g.y).filter(|&s| s != 0).map_or(0.0, |s| room.sectors[s as usize - 1].light as f64);
        let sky = room.sector_at(g.x, g.y).filter(|&s| s != 0).map_or(false, |s| room.sectors[s as usize - 1].ceiling_type == 0);
        let light = if kind == 4 { [0.0; 3] } else { mood.light(objects::brightness((g.x, g.y, g.z), sector, g.player_light as f64, g.ambient as f64, lights, 0.0), sky, 0.6, 1.0 - mood.shadow * (1.0 - sun.at(g.x, g.y))) };
        // an overlay pixel is 1.75 x 2.25 pixels of the original's 800 x 600 view; measured on the largest 4:3 area that fits
        let (w, h) = (fb.w as f64, fb.h as f64);
        let w43 = w.min(h * 4.0 / 3.0); let (sx, sy) = (1.75 / 800.0 * w43, 2.25 / 600.0 * w43 * 0.75);
        for slot in 0..2 {
            let Some((hs, o)) = g.hands[slot].clone() else { continue };
            if !(1..=9).contains(&hs) { continue; }
            self.load(g, o.icon);
            for l in &o.look.overlays { self.load(g, l.icon); }
            let groups = |b: &HashMap<u32, Option<bgf::Bgf>>, r: u32| b.get(&r).and_then(|b| b.as_ref()).map_or(0, |b| b.groups.len() as i32);
            // a swing is an animation on the overlay
            let look = &mut g.hands[slot].as_mut().unwrap().1.look;
            look.anim.step(groups(&self.bgfs, o.icon), dt);
            for l in &mut look.overlays { let n = groups(&self.bgfs, l.icon); l.anim.step(n, dt); }
            let look = look.clone();
            let Some(Some(base)) = self.bgfs.get(&o.icon) else { continue };
            let Some((_, bmp)) = sprites::frame_for(base, 0, look.anim.group) else { continue };
            let mut key = format!("{}:{}:{}", o.icon, look.anim.group, look.translation);
            for l in &look.overlays { key += &format!("|{}:{}:{}:{}", l.icon, l.anim.group, l.translation, l.hotspot); }
            if self.made[slot].as_ref().map_or(true, |m| m.0 != key) {
                let parts: Vec<Part> = look.overlays.iter().filter_map(|l| Some(Part { bgf: self.bgfs.get(&l.icon)?.as_ref()?, group: l.anim.group, translation: l.translation, hotspot: l.hotspot as i32 })).collect();
                self.made[slot] = Some((key, sprites::composite(&Part { bgf: base, group: look.anim.group, translation: look.translation, hotspot: 0 }, &parts, 0, 0, false, &self.xl)));
            }
            let Some(c) = &self.made[slot].as_ref().unwrap().1 else { continue };
            // hotspots 1-8 go round from the north west corner, 9 is the middle
            let (bw, bh) = (bmp.width as f64 * sx, bmp.height as f64 * sy);
            let x = match hs { 1 | 7 | 8 => 0.0, 3 | 4 | 5 => w - bw, _ => (w - bw) / 2.0 } + bmp.x_offset as f64 * sx;
            let y = match hs { 1 | 2 | 3 => 0.0, 5 | 6 | 7 => h - bh, _ => (h - bh) / 2.0 } + bmp.y_offset as f64 * sy;
            let (x, y) = (x + c.min.0 * sx, y + c.min.1 * sy);
            let (kx, ky) = (sx / c.res, sy / c.res);
            for py in (y.round() as i32).max(0)..((y + c.height as f64 * ky).round() as i32).min(h as i32) {
                let iy = (((py as f64 + 0.5 - y) / ky) as i32).clamp(0, c.height - 1);
                for px in (x.round() as i32).max(0)..((x + c.width as f64 * kx).round() as i32).min(w as i32) {
                    let v = c.pixels[(iy * c.width + (((px as f64 + 0.5 - x) / kx) as i32).clamp(0, c.width - 1)) as usize];
                    if v == bgf::TRANSPARENT_INDEX { continue; }
                    let ch = |i: usize| (pal.rgb[v as usize * 3 + i] as f32 * light[i]).min(255.0) as u32;
                    fb.dot(px, py, alpha << 24 | ch(0) << 16 | ch(1) << 8 | ch(2));
                }
            }
        }
    }
}
