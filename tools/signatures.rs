use std::{env, fs, path::PathBuf};

const SOURCE: &str = "assets/security/eset-sha256.txt";
const ENTRIES: usize = 6158;

fn digest(line: &str) -> Option<[u8; 32]> {
    if line.len() != 64
        || !line
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    {
        return None;
    }
    let mut hash = [0; 32];
    for (n, byte) in hash.iter_mut().enumerate() {
        let start = 2 * n;
        *byte = u8::from_str_radix(&line[start..start + 2], 16).ok()?;
    }
    Some(hash)
}

fn main() {
    println!("cargo:rerun-if-changed={SOURCE}");
    let source = fs::read_to_string(SOURCE).expect("missing file signature list");
    let mut output = Vec::with_capacity(ENTRIES * 32);
    let mut previous = None;
    for (i, line) in source.lines().enumerate() {
        let hash = digest(line).unwrap_or_else(|| panic!("Invalid SHA-256 on line {}", i + 1));
        assert!(
            previous.is_none_or(|p| p < hash),
            "file signatures must be sorted and distinct"
        );
        previous = Some(hash);
        output.extend_from_slice(&hash);
    }
    assert_eq!(
        output.len(),
        ENTRIES * 32,
        "unexpected file signature count"
    );
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("file-signatures.bin"), output).expect("cannot pack file signatures");
}
