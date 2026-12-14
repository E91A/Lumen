use crate::prefix;
use std::{collections::BTreeMap, fs, path::Path};

const WIDTH: usize = 1280;
const HEIGHT: usize = 800;
const SHORT: usize = 240;
const LARGE: usize = SHORT + (255 - SHORT) * 256;

fn steps(row: &[u8]) -> impl Iterator<Item = u32> + '_ {
    let mut previous = [0; 3];
    row.chunks_exact(3).map(move |p| {
        let mut step = 0;
        for i in 0..3 {
            step = (step << 10) | u32::from(p[i].wrapping_sub(previous[i]));
            previous[i] = p[i];
        }
        step
    })
}

pub fn compile(dir: &Path, id: usize) {
    let source = fs::read(dir.join(format!("wall{id}.rgb"))).unwrap();
    assert_eq!(source.len(), WIDTH * HEIGHT * 3);
    let mut frequencies = BTreeMap::<u32, usize>::new();
    for row in source.chunks_exact(WIDTH * 3) {
        for step in steps(row) {
            *frequencies.entry(step).or_default() += 1;
        }
    }
    let mut ranked = frequencies.into_iter().collect::<Vec<_>>();
    ranked.sort_unstable_by_key(|&(step, n)| (std::cmp::Reverse(n), step));
    let mut dictionary = BTreeMap::new();
    let mut table = vec![0; LARGE * 4];
    for (i, &(step, _)) in ranked.iter().take(LARGE).enumerate() {
        table[4 * i..4 * i + 4].copy_from_slice(&step.to_le_bytes());
        dictionary.insert(step, i);
    }
    let mut counts = [0usize; 256];
    for (i, &(_, count)) in ranked.iter().enumerate() {
        let token = if i < SHORT {
            i
        } else if i < LARGE {
            SHORT + (i - SHORT) / 256
        } else {
            255
        };
        counts[token] += count;
    }
    let book = prefix::Book::new(&counts);
    book.append_lookup(&mut table);
    let mut data = prefix::Stream::default();
    let mut thumb = Vec::new();
    for (n, row) in source.chunks_exact(WIDTH * 3).enumerate() {
        if n % 5 == 0 {
            thumb.extend(row.chunks_exact(3).step_by(5).flatten().copied());
        }
        table.extend_from_slice(&data.position().to_le_bytes());
        for step in steps(row) {
            match dictionary.get(&step).copied() {
                Some(i) if i < SHORT => data.symbol(&book, i),
                Some(i) => {
                    let ext = i - SHORT;
                    data.symbol(&book, SHORT + ext / 256);
                    data.write((ext & 255) as u32, 8);
                }
                None => {
                    data.symbol(&book, 255);
                    let packed = ((step >> 4) & 0xff0000) | ((step >> 2) & 0xff00) | (step & 255);
                    data.write(packed, 24);
                }
            }
        }
    }
    table.extend_from_slice(&data.position().to_le_bytes());
    data.finish(&mut table);
    println!(
        "Landscape {id}  {} to {} bytes including preview",
        source.len(),
        table.len() + thumb.len()
    );
    fs::write(dir.join(format!("wall{id}.rows")), table).unwrap();
    fs::write(dir.join(format!("wall{id}.thumb")), thumb).unwrap();
}
