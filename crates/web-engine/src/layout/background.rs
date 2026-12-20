use super::{gradient, length::Length, Bounds, Builder, FrameImages, Node};
use alloc::{string::String, vec::Vec};
use serde::Deserialize;

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct Texture {
    image: u8,
    index: u8,
    natural: [u16; 2],
    position: Vec<Length>,
    size: Vec<Length>,
    fit: String,
    repeat: String,
    mask: Option<u32>,
}

fn resolve(value: Option<&Length>, base: f32) -> Option<f32> {
    let (n, relative) = value?.number()?;
    Some(if relative { base * n } else { n })
}

fn round(n: f32) -> i32 {
    (n + if n < 0.0 { -0.5 } else { 0.5 }) as i32
}

fn first(offset: i32, step: i32, repeat: bool) -> i32 {
    if repeat {
        (offset - 1).rem_euclid(step) + 1 - step
    } else {
        offset
    }
}

pub(super) fn paint(
    node: &Node,
    area: Bounds,
    radius: u8,
    images: &mut FrameImages<'_>,
    out: &mut Builder,
) -> Option<()> {
    if area.w <= 0 || area.h <= 0 {
        return Some(());
    }
    if node.textures.len() > 3 || node.gradients.len() > 3 {
        out.mark_partial();
        return Some(());
    }
    let mut gradients = node.gradients.as_ref();
    for texture in node.textures.iter().rev() {
        let back = gradients.partition_point(|layer| layer.index < texture.index);
        gradient::paint(&gradients[back..], area, radius, out)?;
        texture.paint(area, radius, images, node.invert, out)?;
        gradients = &gradients[..back];
    }
    gradient::paint(gradients, area, radius, out)
}

impl Texture {
    pub(super) fn tile(&self, area: Bounds) -> Option<Bounds> {
        let [w, h] = self.natural;
        if !(1..=8192).contains(&w) || !(1..=8192).contains(&h) || area.w < 1 || area.h < 1 {
            return None;
        }
        let (w, h) = (f32::from(w), f32::from(h));
        let (aw, ah) = (area.w as f32, area.h as f32);
        let (width, height) = match self.fit.as_str() {
            "fill" => (aw, ah),
            "contain" | "cover" | "scale-down" => {
                let (x, y) = (aw / w, ah / h);
                let scale = match self.fit.as_str() {
                    "cover" => x.max(y),
                    "scale-down" => x.min(y).min(1.0),
                    _ => x.min(y),
                };
                (w * scale, h * scale)
            }
            _ => match (
                resolve(self.size.first(), aw),
                resolve(self.size.get(1), ah),
            ) {
                (Some(a), Some(b)) => (a, b),
                (Some(a), None) => (a, h * a / w),
                (None, Some(b)) => (w * b / h, b),
                _ => (w, h),
            },
        };
        if width <= 0.0 || height <= 0.0 || width > 65535.0 || height > 65535.0 {
            return None;
        }
        let w = round(width).max(1);
        let h = round(height).max(1);
        let x = round(resolve(self.position.first(), aw - width).unwrap_or(0.0));
        let y = round(resolve(self.position.get(1), ah - height).unwrap_or(0.0));
        Some(Bounds {
            x: area.x + x,
            y: area.y + y,
            w,
            h,
        })
    }

    fn paint(
        &self,
        area: Bounds,
        radius: u8,
        images: &mut FrameImages<'_>,
        invert: u8,
        out: &mut Builder,
    ) -> Option<()> {
        let Some(tile) = self.tile(area) else {
            return Some(());
        };
        let both = self.repeat == "repeat";
        let repeat_x = both || self.repeat == "repeat-x";
        let repeat_y = both || self.repeat == "repeat-y";
        let left = first(tile.x - area.x, tile.w, repeat_x);
        let mut y = first(tile.y - area.y, tile.h, repeat_y);

        let columns = if repeat_x {
            (area.w - left + tile.w - 1) / tile.w
        } else {
            1
        };
        let rows = if repeat_y {
            (area.h - y + tile.h - 1) / tile.h
        } else {
            1
        };
        let repeat = i64::from(columns) * i64::from(rows) <= 32;
        while y < area.h {
            let mut x = left;
            while x < area.w {
                let target = Bounds {
                    x: area.x + x,
                    y: area.y + y,
                    ..tile
                };
                if !images.crop(
                    self.image,
                    target,
                    area.rounded(radius),
                    invert,
                    self.mask,
                    out,
                )? {
                    return Some(());
                }
                if !repeat || !repeat_x {
                    break;
                }
                x += tile.w;
            }
            if !repeat || !repeat_y {
                break;
            }
            y += tile.h;
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const AREA: Bounds = Bounds {
        x: 10,
        y: 15,
        w: 100,
        h: 50,
    };

    fn tile(source: &str) -> Bounds {
        serde_json::from_str::<Texture>(source)
            .unwrap()
            .tile(AREA)
            .unwrap()
    }

    #[test]
    fn replaced_images_keep_their_ratio_and_position_relative_to_unused_space() {
        for (fit, natural, expected) in [
            (
                "scale-down",
                [12, 24],
                Bounds {
                    x: 76,
                    y: 28,
                    w: 12,
                    h: 24,
                },
            ),
            (
                "scale-down",
                [200, 200],
                Bounds {
                    x: 48,
                    y: 15,
                    w: 50,
                    h: 50,
                },
            ),
            (
                "cover",
                [300, 100],
                Bounds {
                    x: -28,
                    y: 15,
                    w: 150,
                    h: 50,
                },
            ),
            (
                "none",
                [20, 20],
                Bounds {
                    x: 70,
                    y: 30,
                    w: 20,
                    h: 20,
                },
            ),
            ("fill", [4, 8], AREA),
        ] {
            let object = Texture {
                fit: fit.into(),
                natural,
                position: alloc::vec![Length::Ratio(0.75), Length::Ratio(0.5)],
                ..Texture::default()
            };
            assert_eq!(object.tile(AREA), Some(expected));
        }
    }

    #[test]
    fn size_and_position_use_different_percentage_bases() {
        assert_eq!(
            tile(r#"{"natural":[32,32],"fit":"contain","position":["50%","50%"]}"#),
            Bounds {
                x: 35,
                y: 15,
                w: 50,
                h: 50
            }
        );
        assert_eq!(
            tile(r#"{"natural":[32,32],"fit":"cover","position":["50%","50%"]}"#),
            Bounds {
                x: 10,
                y: -10,
                w: 100,
                h: 100
            }
        );
        assert_eq!(
            tile(r#"{"natural":[100,500],"size":["50%",null],"position":["100%",-120]}"#),
            Bounds {
                x: 60,
                y: -105,
                w: 50,
                h: 250
            }
        );
        assert_eq!(first(-40, 16, true), -8);
        assert_eq!(first(80, 16, true), 0);
    }
}
