use std::{env, fs, path::PathBuf};

const INPUTS: [&str; 2] = [
    "../../assets/privacy/1hosts-lite.txt",
    "../../assets/privacy/services.txt",
];
const STRIDE: usize = 32;

const ALPHABET: [&[u8]; 5] = [
    b"eaitsorn",
    b"cldmpug.bh",
    b"yfwkv-x",
    b"zjq1245",
    b"036789",
];

struct Codebook {
    codes: [(u8, u8); 128],
    table: [u8; 512],
}

impl Codebook {
    fn new() -> Self {
        let mut book = Self {
            codes: [(0, 0); 128],
            table: [0; 512],
        };
        let mut next = 0usize;
        for (i, symbols) in ALPHABET.iter().enumerate() {
            let width = i + 4;
            let step = 256usize >> width;
            for &ch in *symbols {
                assert!(next.is_multiple_of(step));
                assert_eq!(book.codes[usize::from(ch)].1, 0);
                book.codes[usize::from(ch)] = ((next as u8).reverse_bits(), width as u8);
                for n in next..next + step {
                    let pos = 2 * usize::from((n as u8).reverse_bits());
                    book.table[pos] = ch;
                    book.table[pos + 1] = width as u8;
                }
                next += step;
            }
        }
        assert_eq!(next, 256);
        book
    }

    fn append(&self, out: &mut Vec<u8>, name: &[u8], prefix: usize) {
        let tail = &name[prefix..];
        let length = tail.len() - 1;
        out.push((prefix.min(15) << 4 | length.min(15)) as u8);
        if prefix >= 15 {
            out.push(prefix as u8);
        }
        if length >= 15 {
            out.push(length as u8);
        }
        let mut word = 0u16;
        let mut used = 0;
        for &ch in tail {
            let (code, bits) = self.codes[usize::from(ch)];
            assert!(bits > 0);
            word |= u16::from(code) << used;
            used += bits;
            if used >= 8 {
                out.push(word as u8);
                word >>= 8;
                used -= 8;
            }
        }
        if used > 0 {
            out.push(word as u8);
        }
    }
}

fn main() {
    let mut domains = Vec::new();
    for file in INPUTS {
        println!("cargo:rerun-if-changed={file}");
        let listing = fs::read_to_string(file).expect("tracker data missing");
        for name in listing.lines() {
            assert!(
                name.len() <= 253
                    && name.contains('.')
                    && name.split('.').all(|label| {
                        (1..=63).contains(&label.len())
                            && !label.starts_with('-')
                            && !label.ends_with('-')
                            && label
                                .bytes()
                                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                    }),
                "invalid domain in {file}"
            );
            domains.push(name.bytes().rev().collect::<Vec<_>>());
        }
    }
    domains.sort_unstable();
    domains.dedup();
    let book = Codebook::new();
    let mut index = Vec::new();
    let mut data = Vec::new();
    for block in domains.chunks(STRIDE) {
        index.extend_from_slice(&u32::try_from(data.len()).unwrap().to_le_bytes());
        let mut previous = &block[0];
        data.push(previous.len() as u8);
        data.extend_from_slice(previous);
        for name in &block[1..] {
            let prefix = previous
                .iter()
                .zip(name)
                .take_while(|(a, b)| a == b)
                .count();
            book.append(&mut data, name, prefix);
            previous = name;
        }
    }
    index.extend_from_slice(&u32::try_from(data.len()).unwrap().to_le_bytes());
    let build = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    data.push(0);
    fs::write(build.join("trackers.codes"), book.table).unwrap();
    fs::write(build.join("trackers.idx"), index).unwrap();
    fs::write(build.join("trackers.dat"), data).unwrap();
}
