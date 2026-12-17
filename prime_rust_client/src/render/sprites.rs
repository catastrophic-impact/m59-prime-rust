// One object's picture: the base bitmap plus its overlays (heads, arms, equipment) in one palette-index image. Port of packages/render/src/sprites.ts.
use super::xlat::{Table, Xlats};
use crate::formats::{bgf::{Bgf, Bitmap, TRANSPARENT_INDEX}, Fnv};
pub struct Part<'a> { pub bgf: &'a Bgf, pub group: i32, pub translation: u32, pub hotspot: i32 }
/// left/top: fine units from the object's ground point to the image's left and top edges
pub struct Composite { pub width: i32, pub height: i32, pub pixels: Vec<u8>, pub left: f64, pub top: f64, pub width_fine: f64, pub height_fine: f64, pub base_top: f64,
    /// the image's top left in base-bitmap pixels, and image pixels per base-bitmap pixel
    pub min: (f64, f64), pub res: f64 }
const HS_OVER_FIGURE: i8 = 127;
fn over_figure(b: &Bitmap) -> bool { b.hotspots.iter().any(|h| h.number == HS_OVER_FIGURE) }
/// draw.c GetObjectPdib: the bitmap of `group` seen from `angle`
pub fn frame_for(bgf: &Bgf, angle: i32, group: i32) -> Option<(usize, &Bitmap)> {
    let g = bgf.groups.get(usize::try_from(group).ok()?)?; if g.is_empty() { return None; }
    let interval = 4096 / g.len() as i32 + 1;
    let index = usize::try_from(*g.get((((angle + interval / 2) % 4096) / interval) as usize)?).ok()?;
    Some((index, bgf.bitmaps.get(index)?))
}
fn hotspot(b: &Bitmap, n: i32) -> Option<(f64, f64, bool, bool)> {
    b.hotspots.iter().find(|h| (h.number as i32).abs() == n).map(|h| (h.x as f64, h.y as f64, h.number > 0, h.number == 2))
}
struct Placed<'a> { bmp: &'a Bitmap, x: f64, y: f64, scale: f64, layer: f64, xlat: Table, hotspot: i32 }
pub fn composite(base: &Part, overlays: &[Part], angle: i32, second: u32, second_only: bool, xl: &Xlats) -> Option<Composite> { composite_of(true, base, overlays, angle, second, second_only, xl) }
/// draw_base false: only what hangs from the base (a player's face without the body)
pub fn composite_of(draw_base: bool, base: &Part, overlays: &[Part], angle: i32, second: u32, second_only: bool, xl: &Xlats) -> Option<Composite> {
    let (_, bmp) = frame_for(base.bgf, angle, base.group)?;
    let s = base.bgf.shrink as f64;
    let xlat = |t: u32| xl.compose(if second_only { 0 } else { t }, second);
    let mut placed = vec![];
    if draw_base { placed.push(Placed { bmp, x: 0.0, y: 0.0, scale: 1.0, layer: 10.0, xlat: xlat(base.translation), hotspot: 0 }); }
    let mut first: Vec<(&Part, &Bitmap, f64, f64, bool)> = vec![];
    for part in overlays {
        let Some((_, ob)) = frame_for(part.bgf, angle, part.group) else { continue };
        let Some((hx, hy, over, helm)) = hotspot(bmp, part.hotspot) else { continue };
        let layer = if over_figure(ob) { 14.0 } else if helm { 10.5 } else if over { 13.0 } else { 3.0 };
        placed.push(Placed { bmp: ob, x: hx + ob.x_offset as f64, y: hy + ob.y_offset as f64, scale: s / part.bgf.shrink as f64, layer, xlat: xlat(part.translation), hotspot: part.hotspot });
        first.push((part, ob, hx, hy, over));
    }
    for part in overlays {
        let Some((_, ob)) = frame_for(part.bgf, angle, part.group) else { continue };
        if hotspot(bmp, part.hotspot).is_some() { continue; }
        for &(parent, pb, px, py, parent_over) in &first {
            let Some((hx, hy, over, _)) = hotspot(pb, part.hotspot) else { continue };
            let ps = s / parent.bgf.shrink as f64;
            let layer = if over_figure(ob) { 10.25 } else { match (over, parent_over) { (true, true) => 15.0, (true, false) => 6.0, (false, true) => 11.0, (false, false) => 1.0 } };
            placed.push(Placed { bmp: ob, x: px + pb.x_offset as f64 + (hx + ob.x_offset as f64) * ps, y: py + pb.y_offset as f64 + (hy + ob.y_offset as f64) * ps, scale: s / part.bgf.shrink as f64, layer, xlat: xlat(part.translation), hotspot: part.hotspot });
            break;
        }
    }
    if placed.is_empty() { return None; }
    let (mut min_x, mut min_y, mut max_x, mut max_y) = if draw_base { (0.0f64, 0.0f64, bmp.width as f64, bmp.height as f64) } else { (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY) };
    for p in &placed {
        min_x = min_x.min(p.x.floor()); min_y = min_y.min(p.y.floor());
        max_x = max_x.max((p.x + p.bmp.width as f64 * p.scale).ceil()); max_y = max_y.max((p.y + p.bmp.height as f64 * p.scale).ceil());
    }
    let face = |h: i32| (11..=14).contains(&h);
    let mut res = 1.0f64;
    if placed.iter().any(|p| face(p.hotspot)) { for p in &placed { if p.hotspot == 1 || face(p.hotspot) { res = res.max((1.0 / p.scale - 1e-6).ceil()); } } }
    let res = res.min(4.0);
    placed.sort_by(|a, b| a.layer.total_cmp(&b.layer));
    let (width, height) = (((max_x - min_x) * res) as i32, ((max_y - min_y) * res) as i32);
    let mut pixels = vec![TRANSPARENT_INDEX; (width * height) as usize];
    let round = |v: f64| (v + 0.5).floor() as i32;
    for p in &placed {
        let k = p.scale * res;
        let (pw, ph) = (round(p.bmp.width as f64 * k), round(p.bmp.height as f64 * k));
        let (ox, oy) = (round((p.x - min_x) * res), round((p.y - min_y) * res));
        for y in 0.max(-oy)..ph.min(height - oy) {
            let sy = (p.bmp.height - 1).min((y as f64 / k).floor() as i32);
            for x in 0.max(-ox)..pw.min(width - ox) {
                let src = p.bmp.pixels[(sy * p.bmp.width + (p.bmp.width - 1).min((x as f64 / k).floor() as i32)) as usize];
                if src != TRANSPARENT_INDEX { pixels[((oy + y) * width + ox + x) as usize] = p.xlat[src as usize]; }
            }
        }
    }
    let px = 16.0 / s;
    let base_left = -8.0 * (bmp.width as f64 / s) - bmp.x_offset as f64;
    let base_top = 16.0 * (bmp.height as f64 / s) - bmp.y_offset as f64 * 4.0;
    Some(Composite { width, height, pixels, left: base_left + min_x * px, top: base_top - min_y * px, width_fine: (max_x - min_x) * px, height_fine: (max_y - min_y) * px, base_top, min: (min_x, min_y), res })
}
/// For comparing with the TypeScript (`--sprites ASSETS FILE...`): all recolour tables, then each file as a figure wearing the next file on each of its hotspots.
pub fn check(assets: &str, files: &[String]) -> Result<(), String> {
    let pal = crate::formats::palette::parse(&std::fs::read(format!("{assets}/palette.bin")).map_err(|e| e.to_string())?)?;
    let xl = Xlats::new(&pal.rgb, std::fs::read(format!("{assets}/lightpal.bin")).ok());
    let mut h = Fnv::new();
    for id in (0..256).chain([0x10000 + 0x1234, 0x10000 + 0xbeef, 0x10000 + 0x7a5d]) { h.bytes(&xl.get(id)); }
    println!("xlats {:08x}", h.0);
    let bgfs: Vec<_> = files.iter().filter_map(|f| Some((f, crate::formats::bgf::parse(&std::fs::read(f).ok()?).ok()?))).collect();
    let (mut h, mut n) = (Fnv::new(), 0);
    for (i, (_, b)) in bgfs.iter().enumerate() {
        let other = &bgfs[(i + 1) % bgfs.len()].1;
        let mut spots: Vec<i32> = b.bitmaps.first().map_or(vec![], |m| m.hotspots.iter().map(|h| (h.number as i32).abs()).collect()); spots.truncate(4);
        let parts: Vec<Part> = spots.iter().map(|&s| Part { bgf: other, group: 0, translation: 0x0c, hotspot: s }).collect();
        for angle in [0, 1100, 2600] {
            let Some(c) = composite(&Part { bgf: b, group: 0, translation: 0x12, hotspot: 0 }, &parts, angle, 0, false, &xl) else { continue };
            n += 1;
            for v in [c.width as f64, c.height as f64, c.left, c.top, c.width_fine, c.height_fine, c.base_top] { h.num(v); }
            h.bytes(&c.pixels);
        }
    }
    println!("{n} sprites {:08x}", h.0);
    Ok(())
}
