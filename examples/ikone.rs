//! Iz `assets/icon.svg` naredi `assets/ikone/icon-<velikost>.png` in `assets/icon.ico`:
//!   cargo run --example ikone
use medene_nalepke::output;
use std::fs;
use std::path::Path;

/// Stranica SVG v mm pri 96 pikah na palec (256 pik).
const SIDE_MM: f64 = 256.0 * 25.4 / 96.0;
const PNG_SIZES: [u32; 8] = [16, 24, 32, 48, 64, 128, 256, 512];
/// Format ICO pozna slike do 256 pik.
const ICO_MAX: u32 = 256;

/// Vsebnik ICO: glava, seznam slik (po 16 bajtov), nato slike PNG.
fn ico(images: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut out = vec![0, 0, 1, 0];
    out.extend((images.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * images.len() as u32;
    for (size, png) in images {
        // 256 se zapiše kot 0
        let side = (*size % 256) as u8;
        out.extend([side, side, 0, 0, 1, 0, 32, 0]);
        out.extend((png.len() as u32).to_le_bytes());
        out.extend(offset.to_le_bytes());
        offset += png.len() as u32;
    }
    for (_, png) in images {
        out.extend(png);
    }
    out
}

fn main() -> Result<(), String> {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let svg = fs::read_to_string(assets.join("icon.svg")).map_err(|e| e.to_string())?;
    let mut small = Vec::new();
    for size in PNG_SIZES {
        let image = output::rasterize(&svg, f64::from(size) / SIDE_MM, false)?;
        assert_eq!((image.width(), image.height()), (size, size));
        let png = image.encode_png().map_err(|e| e.to_string())?;
        fs::write(assets.join(format!("ikone/icon-{size}.png")), &png).map_err(|e| e.to_string())?;
        if size <= ICO_MAX {
            small.push((size, png));
        }
    }
    fs::write(assets.join("icon.ico"), ico(&small)).map_err(|e| e.to_string())
}
