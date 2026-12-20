use std::{env, fs, path::PathBuf};

fn main() {
    let source = "../../assets/generated/type.bin";
    println!("cargo:rerun-if-changed={source}");
    let atlas =
        fs::read(source).expect("Generate the Lumen font atlas with python tools/assets.py");
    let mut advances = Vec::new();
    for glyph in atlas[..21 * 210 * 10].chunks_exact(10) {
        advances.extend_from_slice(&glyph[4..6]);
    }
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(dir.join("advances.bin"), advances).unwrap();
}
