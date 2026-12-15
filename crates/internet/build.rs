use std::{env, fs, path::PathBuf};

const INPUTS: [&str; 2] = [
    "../../assets/privacy/1hosts-lite.txt",
    "../../assets/privacy/services.txt",
];
const STRIDE: usize = 32;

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
    let mut index = Vec::new();
    let mut data = Vec::new();
    for block in domains.chunks(STRIDE) {
        index.extend_from_slice(&u32::try_from(data.len()).unwrap().to_le_bytes());
        let mut previous: &[u8] = &[];
        for name in block {
            let prefix = previous
                .iter()
                .zip(name)
                .take_while(|(a, b)| a == b)
                .count();
            let suffix = &name[prefix..];
            data.push(prefix as u8);
            data.push(suffix.len() as u8);
            data.extend_from_slice(suffix);
            previous = name;
        }
    }
    index.extend_from_slice(&u32::try_from(data.len()).unwrap().to_le_bytes());
    let build = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(build.join("trackers.idx"), index).unwrap();
    fs::write(build.join("trackers.dat"), data).unwrap();
}
