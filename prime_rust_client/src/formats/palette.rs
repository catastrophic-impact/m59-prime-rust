// The game palette (palette.bin: 256 x r,g,b). Port of packages/formats/src/palette.ts.
pub struct Palette { pub rgb: [u8; 768] }
pub fn parse(data: &[u8]) -> Result<Palette, String> {
    let rgb = data.get(..768).ok_or(format!("palette.bin is {} bytes, expected 768", data.len()))?;
    Ok(Palette { rgb: rgb.try_into().unwrap() })
}
