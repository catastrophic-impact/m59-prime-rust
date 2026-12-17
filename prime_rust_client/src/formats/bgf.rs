// .bgf bitmap groups: sprites, wall/floor textures and icons. Port of packages/formats/src/bgf.ts (reading only).
use super::inflate;
pub const TRANSPARENT_INDEX: u8 = 254;
pub struct Hotspot { pub number: i8, pub x: i32, pub y: i32 }
/// width * height palette indices, row-major as stored (grd*.bgf textures are stored transposed).
pub struct Bitmap { pub width: i32, pub height: i32, pub x_offset: i32, pub y_offset: i32, pub hotspots: Vec<Hotspot>, pub pixels: Vec<u8> }
pub struct Bgf { pub name: String, pub version: i32, pub shrink: i32, pub bitmaps: Vec<Bitmap>, pub groups: Vec<Vec<i32>> }
pub fn parse(data: &[u8]) -> Result<Bgf, String> {
    if !data.starts_with(b"BGF\x11") { return Err("not a .bgf file".into()); }
    let mut p = 4usize;
    let mut take = |n: usize| -> Result<&[u8], String> { let s = data.get(p..p + n).ok_or("truncated .bgf")?; p += n; Ok(s) };
    macro_rules! i32 { () => { i32::from_le_bytes(take(4)?.try_into().unwrap()) } }
    let version = i32!(); if version < 10 { return Err(format!(".bgf version {version} unsupported")); }
    let name = take(32)?.iter().take_while(|&&c| c != 0).map(|&c| c as char).collect();
    let (num_bitmaps, num_groups) = (i32!(), i32!()); let _max_indices = i32!();
    let shrink = match i32!() & 0xff { 0 => 1, s => s };
    let mut bitmaps = vec![];
    for _ in 0..num_bitmaps {
        let (width, height, x_offset, y_offset) = (i32!(), i32!(), i32!(), i32!());
        let mut hotspots = vec![];
        for _ in 0..take(1)?[0] { hotspots.push(Hotspot { number: take(1)?[0] as i8, x: i32!(), y: i32!() }); }
        let (compressed, len, size) = (take(1)?[0], i32!() as usize, (width * height) as usize);
        let pixels = match compressed {
            1 => { let mut px = inflate::zlib(take(len)?)?; px.truncate(size); px }
            0 => take(size)?.to_vec(),
            c => return Err(format!("bad .bgf compression byte {c}")),
        };
        bitmaps.push(Bitmap { width, height, x_offset, y_offset, hotspots, pixels });
    }
    let mut groups = vec![];
    for _ in 0..num_groups { let mut g = vec![]; for _ in 0..i32!() { g.push(i32!()); } groups.push(g); }
    Ok(Bgf { name, version, shrink, bitmaps, groups })
}
/// Texture file name for a grid (wall/floor) texture number (GetGridPdib).
pub fn grid_texture_name(id: u16) -> String { format!("grd{id:05}.bgf") }
