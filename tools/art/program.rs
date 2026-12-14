use super::raster;
use std::{fs, path::Path};

const SIZES: [u8; 3] = [16, 20, 32];

fn frame(svg: &str, size: u8) -> Vec<u8> {
    let side = size as usize;
    let stride = side.div_ceil(32) * 4;
    let mask = 40 + side * side * 4;
    let mut bytes = vec![0u8; mask + stride * side];
    let pixels = raster(svg, u32::from(size));
    bytes[..4].copy_from_slice(&40u32.to_le_bytes());
    bytes[4..8].copy_from_slice(&u32::from(size).to_le_bytes());
    bytes[8..12].copy_from_slice(&(2 * u32::from(size)).to_le_bytes());
    bytes[12..16].copy_from_slice(&[1, 0, 32, 0]);
    for y in 0..side {
        for x in 0..side {
            let px = pixels.pixels()[(side - 1 - y) * side + x].demultiply();
            let at = 40 + 4 * (y * side + x);
            bytes[at..at + 4].copy_from_slice(&[px.blue(), px.green(), px.red(), px.alpha()]);
            if px.alpha() == 0 {
                bytes[mask + y * stride + x / 8] |= 0x80 >> (x % 8);
            }
        }
    }
    bytes
}

pub(super) fn compile(out: &Path) {
    for item in fs::read_dir("assets/programs").unwrap() {
        let path = item.unwrap().path();
        if path.extension().and_then(|s| s.to_str()) != Some("svg") {
            continue;
        }
        let data = fs::read_to_string(&path).unwrap();
        let mut ico = vec![0; 6 + 16 * SIZES.len()];
        ico[2] = 1;
        ico[4] = SIZES.len() as u8;
        for (i, &size) in SIZES.iter().enumerate() {
            let offset = ico.len() as u32;
            let image = frame(&data, size);
            let at = 6 + 16 * i;
            ico[at..at + 8].copy_from_slice(&[size, size, 0, 0, 1, 0, 32, 0]);
            ico[at + 8..at + 12].copy_from_slice(&(image.len() as u32).to_le_bytes());
            ico[at + 12..at + 16].copy_from_slice(&offset.to_le_bytes());
            ico.extend_from_slice(&image);
        }
        let dest = out.join(path.file_name().unwrap()).with_extension("ico");
        fs::write(dest, ico).unwrap();
    }
}
