#[path = "program.rs"]
mod program;
#[path = "atlas.rs"]
mod tiles;
use resvg::{
    tiny_skia::{Pixmap, Transform},
    usvg,
};
use std::{fmt::Write as _, fs, path::Path};

fn raster(data: &str, side: u32) -> Pixmap {
    let svg = usvg::Tree::from_data(data.as_bytes(), &usvg::Options::default()).unwrap();
    let mut px = Pixmap::new(side, side).unwrap();
    let scale = side as f32 / svg.size().width();
    resvg::render(&svg, Transform::from_scale(scale, scale), &mut px.as_mut());
    px
}

pub fn render(out: &Path) {
    program::compile(out);
    let root = Path::new("assets/identity");
    let mut icons = fs::read_dir(root)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("svg"))
        .collect::<Vec<_>>();
    icons.sort();
    let mut source = String::new();
    let mut atlas = Vec::new();
    writeln!(
        source,
        "#[derive(Debug,Clone,Copy,PartialEq,Eq)]\n#[repr(usize)]\npub enum Icon {{"
    )
    .unwrap();
    for file in icons {
        let name = file.file_stem().unwrap().to_str().unwrap();
        writeln!(source, "    {name},").unwrap();
        let data = fs::read_to_string(&file).unwrap();
        for size in [20, 32, 48, 64, 80] {
            let px = raster(&data, size);
            atlas.extend_from_slice(px.data());
        }
    }
    writeln!(
        source,
        "}}\n#[derive(Debug,Clone,Copy,PartialEq,Eq)]\n#[repr(usize)]\npub enum Symbol {{"
    )
    .unwrap();
    let mut masks = Vec::new();
    let mut glyphs = fs::read_dir("assets/glyphs")
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("svg"))
        .collect::<Vec<_>>();
    glyphs.sort();
    let rows = glyphs.len().div_ceil(8) as u32;
    let mut preview = Pixmap::new(8 * 100 + 32, rows * 108 + 32).unwrap();
    preview.fill(resvg::tiny_skia::Color::from_rgba8(23, 23, 25, 255));
    for (index, file) in glyphs.into_iter().enumerate() {
        let name = file.file_stem().unwrap().to_str().unwrap();
        let data = fs::read_to_string(&file).unwrap();
        writeln!(source, "    {name},").unwrap();
        for size in tiles::SIZES {
            let px = raster(&data, size);
            masks.extend(px.pixels().iter().map(|p| p.alpha()));
            let x = 16 + (index as i32 % 8) * 100 + 50;
            let y = 16 + (index as i32 / 8) * 108;
            let offset = match size {
                14 => (-35, 65),
                18 => (-11, 63),
                24 => (14, 60),
                32 => (-16, 12),
                _ => continue,
            };
            preview.draw_pixmap(
                x + offset.0,
                y + offset.1,
                px.as_ref(),
                &Default::default(),
                Transform::identity(),
                None,
            );
        }
    }
    source.push_str("}\n");
    tiles::icons(out, &atlas);
    tiles::masks(out, &masks);
    fs::write(out.join("names.rs"), source).unwrap();
    preview.save_png("out/glyphs.png").unwrap();
}
