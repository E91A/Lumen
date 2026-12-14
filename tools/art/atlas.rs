use std::{collections::BTreeMap, fs, path::Path};

pub fn icons(dir: &Path, rgba: &[u8]) {
    let mut palette = BTreeMap::new();
    let mut out = vec![0; 256 * 4];
    for pixel in rgba.chunks_exact(4) {
        let index = palette.len();
        let entry = palette.entry(pixel).or_insert_with(|| {
            assert!(index < 256, "The icon artwork needs a larger palette");
            out[index * 4..index * 4 + 4].copy_from_slice(pixel);
            index as u8
        });
        out.push(*entry);
    }
    fs::write(dir.join("icons.rgba"), rgba).unwrap();
    fs::write(dir.join("icons.pal"), &out).unwrap();
    println!(
        "Icons  {} to {} bytes, {} distinct colors",
        rgba.len(),
        out.len(),
        palette.len()
    );
}

pub const SIZES: [u32; 6] = [14, 16, 18, 20, 24, 32];

pub fn masks(dir: &Path, alpha: &[u8]) {
    let tile_size = SIZES.iter().map(|&s| (s * s) as usize).sum::<usize>();
    assert_eq!(alpha.len() % tile_size, 0);
    let count = alpha.len() / tile_size;
    let mut data = vec![0; count * SIZES.len() * 4];
    let mut cursor = 0;
    for (i, size) in SIZES
        .into_iter()
        .cycle()
        .take(count * SIZES.len())
        .enumerate()
    {
        let start = data.len() as u32;
        data[i * 4..i * 4 + 4].copy_from_slice(&start.to_le_bytes());
        for _ in 0..size {
            let end = cursor + size as usize;
            let row = &alpha[cursor..end];
            let first = row.iter().position(|v| *v != 0).unwrap_or(0);
            let stop = row.iter().rposition(|v| *v != 0).map_or(0, |v| v + 1);
            data.extend_from_slice(&[first as u8, (stop - first) as u8]);
            data.extend_from_slice(&row[first..stop]);
            cursor = end;
        }
    }
    assert_eq!(cursor, alpha.len());
    fs::write(dir.join("symbols.a8"), alpha).unwrap();
    fs::write(dir.join("symbols.rows"), &data).unwrap();
    println!("Interface masks  {} to {} bytes", alpha.len(), data.len());
}
