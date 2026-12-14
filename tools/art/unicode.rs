use crate::prefix::{Book, Stream};
use std::{fs, path::Path};

const COUNT: usize = 0xd800 - 0x100 + 0xfffe - 0xf900;
const CHOICES: usize = 64;
const GROUP: usize = 16;

fn visit(glyph: &[u8], mut row: impl FnMut(usize, u8)) {
    let mut previous = 0;
    for &byte in glyph {
        row(previous, byte);
        previous = usize::from(byte);
    }
}

pub fn compile(dir: &Path) {
    let source = fs::read(dir.join("unicode.raw")).unwrap();
    let mut glyphs = Vec::with_capacity(COUNT);
    let mut data = &source[..];
    while let Some((&n, rest)) = data.split_first() {
        assert!(matches!(n, 16 | 32));
        let (glyph, tail) = rest.split_at(usize::from(n));
        glyphs.push(glyph);
        data = tail;
    }
    assert_eq!(glyphs.len(), COUNT);
    let mut counts = vec![[0usize; 256]; 256];
    for glyph in &glyphs {
        visit(glyph, |p, value| counts[p][usize::from(value)] += 1);
    }
    let mut ranks = vec![[CHOICES; 256]; 256];
    let mut codes = Vec::with_capacity(256 * CHOICES);
    let mut frequencies = [0; 256];
    for (prev, row) in counts.iter().enumerate() {
        let mut values: Vec<_> = (0..=255u8).collect();
        values.sort_by_key(|&b| core::cmp::Reverse(row[usize::from(b)]));
        codes.extend_from_slice(&values[..CHOICES]);
        for (i, &value) in values.iter().enumerate() {
            let rank = i.min(CHOICES);
            ranks[prev][usize::from(value)] = rank;
            frequencies[rank] += row[usize::from(value)];
        }
    }
    let book = Book::limited(&frequencies, CHOICES + 1);
    book.append_lookup(&mut codes);
    let mut stream = Stream::default();
    let mut meta = Vec::with_capacity(COUNT);
    let mut wide = vec![0u8; COUNT.div_ceil(8)];
    for (index, glyph) in glyphs.iter().enumerate() {
        let before = stream.position() / 8;
        if index % GROUP == 0 {
            codes.extend_from_slice(&before.to_le_bytes());
        }
        visit(glyph, |prev, value| {
            let rank = ranks[prev][usize::from(value)];
            stream.symbol(&book, rank);
            if rank == CHOICES {
                stream.write(u32::from(value), 8);
            }
        });
        stream.align();
        let size = stream.position() / 8 - before;
        assert!(size > 0 && size <= 76);
        meta.push(size as u8);
        if glyph.len() == 32 {
            wide[index / 8] |= 1 << (index % 8);
        }
    }
    codes.extend(meta);
    stream.finish(&mut codes);
    println!(
        "{} fallback masks in {} bytes",
        COUNT,
        codes.len() + wide.len()
    );
    fs::write(dir.join("unicode.bin"), codes).unwrap();
    fs::write(dir.join("widths.bin"), wide).unwrap();
}
