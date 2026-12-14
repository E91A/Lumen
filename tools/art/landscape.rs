use crate::{
    color::{ramp, rgb, Color, Light},
    noise::{fbm, random, value},
};
use resvg::tiny_skia::Pixmap;
use std::path::Path;

const W: usize = 2560;
const H: usize = 1600;
const LAKE: usize = 980;

struct Scene {
    pixels: Vec<Color>,
}

impl Scene {
    fn new() -> Self {
        Self {
            pixels: vec![Color::default(); W * H],
        }
    }

    fn at(&self, x: usize, y: usize) -> Color {
        self.pixels[y * W + x]
    }

    fn paint(&mut self, x: i32, y: i32, c: Color, a: f64) {
        if x < 0 || y < 0 || x >= W as i32 || y >= H as i32 {
            return;
        }
        let pixel = &mut self.pixels[y as usize * W + x as usize];
        *pixel = pixel.mix(c, a);
    }

    fn sky(&mut self, light: &Light, seed: u32) {
        let sx = light.x * W as f64;
        let sy = light.y * H as f64;
        let radius = if light.star > 1. { 57. } else { 85. };
        for y in 0..LAKE {
            let v = y as f64 / LAKE as f64;
            let base = ramp(light.sky, v);
            for x in 0..W {
                let u = x as f64 / W as f64;
                let r = (x as f64 - sx).hypot(y as f64 - sy);
                let mut c = base.mix(rgb(0x10214d), 0.17 * (u - light.x).abs());
                c = c.mix(rgb(light.glow), (-r / 540.).exp() * 0.72);
                c = c.mix(rgb(light.sun), (-r / 140.).exp() * 0.5);
                c = c.mix(rgb(light.sun), radius + 1. - r);
                let streaks = fbm(u * 6. + 1.2 * v, v * 29. + u * 2.7, seed + 88, 5);
                let cloud = (streaks - 0.09).max(0.) * v.min(0.7);
                c = c.mix(rgb(light.sun), cloud * 1.35);
                self.pixels[y * W + x] = c;
            }
        }
        for i in 0..(950. * light.star) as i32 {
            let x = (random(i, 2, seed) * W as f64) as i32;
            let y = (random(i, 3, seed) * LAKE as f64 * 0.78) as i32;
            let alpha = random(i, 4, seed) * (1. - y as f64 / LAKE as f64) * light.star.min(1.);
            let size = if i % 17 == 0 { 2 } else { 1 };
            for dy in -size..=size {
                for dx in -size..=size {
                    self.paint(
                        x + dx,
                        y + dy,
                        rgb(0xfffefa),
                        alpha / (1. + (dx * dx + dy * dy) as f64),
                    );
                }
            }
        }
    }

    fn hills(&mut self, light: &Light, seed: u32) {
        let profiles = [
            [
                0.42, 0.44, 0.52, 0.57, 0.48, 0.44, 0.50, 0.52, 0.48, 0.51, 0.40,
            ],
            [
                0.49, 0.51, 0.48, 0.54, 0.52, 0.50, 0.54, 0.55, 0.54, 0.52, 0.48,
            ],
            [
                0.45, 0.50, 0.54, 0.54, 0.56, 0.58, 0.56, 0.55, 0.55, 0.56, 0.52,
            ],
            [
                0.51, 0.54, 0.55, 0.58, 0.58, 0.60, 0.60, 0.59, 0.58, 0.56, 0.53,
            ],
            [
                0.55, 0.57, 0.59, 0.60, 0.60, 0.62, 0.62, 0.62, 0.61, 0.60, 0.58,
            ],
        ];
        for (i, p) in profiles.iter().enumerate() {
            let k = seed + 431 * (i as u32 + 1);
            let mut tops = vec![0; W];
            for (x, top) in tops.iter_mut().enumerate() {
                let u = x as f64 / W as f64;
                let idx = (u * 10.) as usize;
                let t = u * 10. - idx as f64;
                let center = p[idx] * (1. - t) + p[idx + 1] * t;
                let rough = [0.144, 0.11, 0.083, 0.048, 0.024][i];
                let ridge = fbm(u * 23., i as f64, k, 8);
                let edge = (center + rough * ridge) * H as f64;
                *top = edge as usize;
                let c = rgb(light.hills[i]);
                for y in *top..LAKE {
                    let distance = (y as f64 - edge) / H as f64;
                    let pattern = fbm(
                        (x as f64 + y as f64 * 0.6) / 85.,
                        y as f64 / 350.,
                        k + 78,
                        4,
                    );
                    let mist = (distance * 3.2).min(0.30);
                    let sunlit = 0.11 * (-(u - light.x).abs() * 11.).exp();
                    let rock = (pattern + 0.08).max(0.) * (1. - distance * 14.).max(0.);
                    let c = c.mix(
                        rgb(light.sky[light.sky.len() - 1].1),
                        mist + sunlit + rock * 0.22,
                    );
                    self.pixels[y * W + x] = c;
                }
            }
            if i >= 2 {
                for x in (0..W).step_by(2) {
                    if tops[x] >= LAKE {
                        continue;
                    }
                    let h = (random(x as i32, 0, k) * [0., 0., 9., 22., 42.][i] + 2.) as i32;
                    self.pine(x as i32, tops[x] as i32 + 3, h, rgb(light.hills[i]), k);
                }
            }
        }
    }

    fn water(&mut self, light: &Light, seed: u32) {
        for y in LAKE..H {
            let t = (y - LAKE) as f64 / (H - LAKE) as f64;
            for x in 0..W {
                let u = x as f64 / W as f64;
                let wave = fbm(u * 49., y as f64 * 0.42, seed + 66, 3);
                let jitter = (wave * (12. + 150. * t)) as i32;
                let sy = (2 * LAKE as i32 - y as i32 - 1 + jitter).clamp(0, LAKE as i32 - 1);
                let sample = self.at(x, sy as usize);
                let mut c = sample.mix(rgb(light.water), 0.23 + t * 0.50);
                let horizon = rgb(light.sky[light.sky.len() - 1].1);
                c = c.mix(horizon, 0.16 * (1. - t) + wave.max(0.) * 0.35);
                let dx = (u - light.x + 0.014 * wave).abs();
                let path = (-dx * (100. - 65. * t)).exp();
                let specular = value(u * 71., y as f64 * 0.82, seed + 9);
                c = c.mix(rgb(light.glow), path * 0.40);
                if specular > 0.63 {
                    c = c.mix(rgb(light.sun), path * (specular - 0.63) * 3.3);
                }
                self.pixels[y * W + x] = c;
            }
        }
    }

    fn pine(&mut self, x: i32, y: i32, h: i32, color: Color, seed: u32) {
        let width = (h as f64) * (0.105 + 0.067 * random(x, y, seed));
        for dy in 0..h {
            let t = dy as f64 / h as f64;
            let level = (t * 12. + random(x, 1, seed) * 1.5).fract();
            let b = (0.43 + 0.57 * level) * (0.78 + 0.35 * random(x, dy, seed));
            let w = (width * t.powf(0.81) * b).max(0.75) as i32;
            let bend = ((t - 1.) * width * 0.08 * (random(x, y, seed) - 0.5)) as i32;
            for dx in -w..=w {
                let drop = (dx.abs() as f64 * (0.16 + 0.16 * random(x + dx, dy, seed))) as i32;
                self.paint(x + dx + bend, y - h + dy + drop, color, 1.);
            }
        }
    }

    fn shore(&mut self, light: &Light, seed: u32) {
        for i in 0..2 {
            let c = rgb(light.hills[5 + i]);
            let k = seed + i as u32 * 34;
            let mut edge = vec![0; W];
            for (x, bottom) in edge.iter_mut().enumerate() {
                let u = x as f64 / W as f64;
                let shape = if i == 0 {
                    0.61 + u * 0.54 + (u * 4.).sin() * 0.04
                } else {
                    0.74 + u * 0.78 - (u * 1.4).sin() * 0.06
                };
                let right = if i == 0 {
                    0.705 + (1. - u) * 1.53
                } else {
                    0.825 + (1. - u) * 1.33
                };
                let y = (shape.min(right) + 0.065 * fbm(u * 14., 1., k, 5)) * H as f64;
                *bottom = y as usize;
                for line in *bottom..H {
                    self.pixels[line * W + x] = c;
                }
            }
            for x in (0..W).step_by(4 + i * 3) {
                let u = x as f64 / W as f64;
                let scale = if i == 0 { 1. } else { 2.6 };
                let h = scale
                    * (24. + 142. * random(x as i32, 5, k).powf(2.))
                    * (1. - u.min(1. - u) * 3.2).max(0.05);
                self.pine(x as i32, edge[x] as i32 + 16, h as i32, c, k);
            }
        }
    }
}

pub fn render(light: &Light, index: usize, out: &Path) {
    let seed = 1277 + index as u32 * 27691;
    let mut scene = Scene::new();
    scene.sky(light, seed);
    scene.hills(light, seed);
    scene.water(light, seed);
    scene.shore(light, seed);
    let mut result = Vec::with_capacity(W * H * 3 / 4);
    let mut png = Pixmap::new(W as u32 / 2, H as u32 / 2).unwrap();
    for y in (0..H).step_by(2) {
        for x in (0..W).step_by(2) {
            let c1 = scene.at(x, y).mix(scene.at(x + 1, y), 0.5);
            let c2 = scene.at(x, y + 1).mix(scene.at(x + 1, y + 1), 0.5);
            let pixel = c1
                .mix(c2, 0.5)
                .grain((random(x as i32, y as i32, seed) - 0.5) * 3.5);
            result.extend(pixel);
            let i = (y / 2 * W / 2 + x / 2) * 4;
            png.data_mut()[i..i + 3].copy_from_slice(&pixel);
            png.data_mut()[i + 3] = 255;
        }
    }
    std::fs::write(out.join(format!("wall{index}.rgb")), result).unwrap();
    png.save_png(format!("out/wall{index}.png")).unwrap();
}
