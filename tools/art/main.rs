mod color;
mod icons;
mod landscape;
mod noise;
mod pack;
mod prefix;
mod unicode;

use resvg::tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};
use std::path::Path;

fn wallpaper(name: &str, index: usize, out: &Path) {
    let png = Pixmap::load_png(format!("assets/wallpapers/{name}.png")).unwrap();
    let mut surface = Pixmap::new(1280, 800).unwrap();
    let scale = Transform::from_scale(1280. / png.width() as f32, 800. / png.height() as f32);
    let paint = PixmapPaint {
        quality: FilterQuality::Bicubic,
        ..Default::default()
    };
    surface.draw_pixmap(0, 0, png.as_ref(), &paint, scale, None);
    let bytes: Vec<u8> = surface
        .pixels()
        .iter()
        .flat_map(|p| [p.red(), p.green(), p.blue()])
        .collect();
    std::fs::write(out.join(format!("wall{index}.rgb")), bytes).unwrap();
}

fn main() {
    let output = Path::new("assets/generated");
    std::fs::create_dir_all(output).unwrap();
    wallpaper("Graphite", 0, output);
    wallpaper("Aurora", 1, output);
    let light = &color::THEMES[0];
    println!("Painting {}...", light.name);
    landscape::render(light, 2, output);
    for index in 0..3 {
        pack::compile(output, index);
    }
    icons::render(output);
    unicode::compile(output);
}
