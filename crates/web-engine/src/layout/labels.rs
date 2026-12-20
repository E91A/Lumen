use super::font;
use crate::vector::Label;
use lumen_page_wire::{Bounds, Builder, Item};

fn nearest(size: f32) -> u8 {
    match size as i32 {
        ..=11 => 0,
        12 => 1,
        13 => 3,
        14 => 5,
        15 => 7,
        16..=17 => 15,
        18..=20 => 16,
        21..=25 => 10,
        26..=32 => 11,
        _ => 12,
    }
}

pub(super) fn paint(
    out: &mut Builder,
    area: Bounds,
    clip: Bounds,
    labels: &[Label],
    invert: u8,
) -> Option<()> {
    for label in labels {
        let size = area.h as f32 * label.size;
        if !(6.0..=128.0).contains(&size) {
            continue;
        }
        let font = nearest(size + 0.5);
        let width = (label
            .text
            .chars()
            .map(|c| font::advance(font, c))
            .sum::<i32>()
            + 63)
            / 64;
        let height = font::size(font) + 3;
        let x = (area.w as f32 * label.x - width as f32 * label.anchor + 0.5) as i32;
        let y = (area.h as f32 * label.y - (font::size(font) as f32 * 0.8 + 1.5)) as i32;
        if width <= 0
            || x < 0
            || y < 0
            || y + height > area.h
            || x + width > area.w
            || area.x + x < clip.x
            || area.y + y < clip.y
            || area.x + x + width > clip.x + clip.w
            || area.y + y + height > clip.y + clip.h
            || !(-8192..=8192).contains(&(x + area.x))
            || !(-8192..=119800).contains(&(y + area.y))
        {
            continue;
        }
        let mut color = label.color.to_be_bytes();
        let weight = u16::from(invert);
        for channel in &mut color[1..] {
            let value = u16::from(*channel);
            *channel = ((value * (255 - weight) + (255 - value) * weight + 127) / 255) as u8;
        }
        out.push(Item::Text {
            area: Bounds {
                x: area.x + x,
                y: area.y + y,
                w: width,
                h: height,
            },
            font,
            spacing: 0,
            color: u32::from_be_bytes(color),
            label: &label.text,
        })?;
    }
    Some(())
}
