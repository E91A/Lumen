use super::{font, Node, Span};
use alloc::vec::Vec;
use lumen_page_wire::{Bounds, Builder, Item};
use taffy::prelude::{AvailableSpace, Size};

#[derive(Clone, Copy)]
struct Word {
    begin: usize,
    end: usize,
    run: usize,
    width: i32,
    gap: i32,
    height: u16,
    left: u8,
    right: u8,
    hanging: i32,
}

#[derive(Default)]
pub(super) struct Flow {
    words: Vec<Word>,
    min: i32,
    max: i32,
}

fn height(node: &Node, span: &Span) -> i32 {
    i32::from(node.line.clamp(10, 128)).max(font::size(span.font) + 1)
}

impl Flow {
    pub fn shape(node: &Node) -> Option<Self> {
        if node.field.is_some() {
            return Some(Self::default());
        }
        let mut result = Self::default();
        let mut gap = 0;
        for (i, s) in node.runs.iter().enumerate() {
            let start = result.words.len();
            let line = height(node, s);
            let mut word = Word {
                begin: 0,
                end: 0,
                run: i,
                width: 0,
                gap: 0,
                height: line as u16,
                left: 0,
                right: 0,
                hanging: 0,
            };
            for (index, c) in s
                .text
                .char_indices()
                .chain(core::iter::once((s.text.len(), '\0')))
            {
                if c == '\0'
                    || c == '\n'
                    || c == ' ' && !node.preserve
                    || word.hanging > 0 && c != ' '
                    || index - word.begin >= 512
                {
                    if word.width > 0 {
                        word.end = index;
                        word.gap = gap;
                        gap = 0;
                        result.words.push(word);
                        word.width = 0;
                        word.hanging = 0;
                    }
                    if c == '\n' {
                        result.words.push(Word {
                            hanging: 0,
                            width: 0,
                            gap: 0,
                            ..word
                        });
                        gap = 0;
                        continue;
                    }
                    if c == ' ' && !node.preserve {
                        gap = font::spaced(s.font, ' ', s.spacing);
                        continue;
                    }
                    if c == '\0' {
                        continue;
                    }
                }
                if word.width == 0 {
                    word.begin = index;
                }
                let advance = font::spaced(s.font, c, s.spacing);
                word.width += advance;
                if c == ' ' && node.preserve && !node.nowrap {
                    word.hanging += advance;
                }
            }
            if result.words.len() > 8192 {
                return None;
            }
            if s.left != 0 {
                if let Some(first) = result.words[start..].iter_mut().find(|w| w.width != 0) {
                    first.left = s.left;
                    first.width += i32::from(s.left) * 64;
                }
            }
            if s.right != 0 {
                if let Some(last) = result.words[start..].iter_mut().rfind(|w| w.width != 0) {
                    last.right = s.right;
                    last.width += i32::from(s.right) * 64;
                }
            }
        }
        let mut total = 0;
        for word in &result.words {
            if word.width == 0 {
                total = 0;
                continue;
            }
            if total > 0 {
                total += word.gap;
            }
            total += word.width;
            result.min = result.min.max(word.width - word.hanging);
            result.max = result.max.max(total - word.hanging);
        }
        Some(result)
    }

    pub(super) fn intrinsic_width(&self, minimum: bool) -> f32 {
        let width = if minimum { self.min } else { self.max };
        (width as f32 / 64.).min(8192.)
    }

    fn lines(
        &self,
        node: &Node,
        width: i32,
        mut line: impl FnMut(&[Word], i32, i32, i32) -> Option<()>,
    ) -> Option<(i32, i32)> {
        let mut start = 0;
        let (mut advance, mut height, mut top, mut max) = (0, 0, 0, 0);
        let limit = width.clamp(0, 65535) * 64;
        for (i, w) in self.words.iter().enumerate() {
            let gap = if advance == 0 { 0 } else { w.gap };
            let newline = w.width == 0;
            if newline || !node.nowrap && advance > 0 && advance + gap + w.width - w.hanging > limit
            {
                let h = if height == 0 {
                    i32::from(w.height)
                } else {
                    height
                };
                let row = &self.words[start..i];
                let width = advance - row.last().map_or(0, |item| item.hanging);
                line(row, width, top, h)?;
                max = max.max(width);
                top += h;
                start = i + usize::from(newline);
                height = 0;
                advance = 0;
            }
            if !newline {
                if advance != 0 {
                    advance += w.gap;
                }
                advance += w.width;
                height = height.max(i32::from(w.height));
            }
        }
        if start < self.words.len() {
            let width = advance - self.words.last()?.hanging;
            line(&self.words[start..], width, top, height)?;
            max = max.max(width);
            top += height;
        }
        Some(((max + 63) / 64, top))
    }

    pub fn measure(
        &self,
        node: &Node,
        known: Size<Option<f32>>,
        limits: Size<AvailableSpace>,
    ) -> Size<f32> {
        if node.field.is_some() {
            let font = node.runs.first().map_or(5, |s| s.font);
            let h = i32::from(node.line.clamp(10, 128)).max(font::size(font) + 1);
            return Size {
                width: known.width.unwrap_or(160.),
                height: known.height.unwrap_or(h as f32),
            };
        }
        let max = ((self.max + 63) / 64) as f32;
        let min = if node.nowrap {
            max
        } else {
            ((self.min + 63) / 64) as f32
        };
        let w = known.width.unwrap_or_else(|| match limits.width {
            AvailableSpace::Definite(v) => v.clamp(min, max),
            AvailableSpace::MinContent => min,
            AvailableSpace::MaxContent => max,
        });
        let h = known.height.unwrap_or_else(|| {
            self.lines(node, w as i32, |_, _, _, _| Some(()))
                .map_or(0., |(_, h)| h as f32)
        });
        Size {
            width: w,
            height: h,
        }
    }

    pub fn paint(&self, out: &mut Builder, node: &Node, area: Bounds) -> Option<()> {
        if area.w < 1 || area.h < 1 {
            return Some(());
        }
        let centered = if node.middle {
            let h = self.lines(node, area.w, |_, _, _, _| Some(()))?.1;
            ((area.h - h) / 2).max(0)
        } else {
            0
        };
        self.lines(node, area.w, |words, width, top, height| {
            let y = area.y + centered + top;
            let spare = area.w - (width + 32) / 64;
            let mut x = area.x + node.align.offset(spare);
            let mut i = 0;
            while i < words.len() {
                let first = words[i];
                let s = &node.runs[first.run];
                if i != 0 {
                    x += (first.gap + 32) / 64;
                }
                let mut end = first.end;
                let mut advance = first.width;
                i += 1;

                while i < words.len()
                    && words[i].run == first.run
                    && words[i].end - first.begin <= 4096
                {
                    let w = words[i];
                    if w.begin - end > 1 {
                        break;
                    }
                    advance += w.gap + w.width;
                    end = w.end;
                    i += 1;
                }
                let span_width = ((advance + 32) / 64).max(1);
                let label = s.text.get(first.begin..end)?;
                let clip = span_width.min(area.x + area.w - x);
                if !s.concealed
                    && clip > 0
                    && (-8192..=8192).contains(&x)
                    && (-8192..=119800).contains(&y)
                {
                    let bounds = Bounds {
                        x,
                        y,
                        w: clip.min(8192),
                        h: height,
                    };
                    if s.background >> 24 != 0 {
                        out.push(Item::Box {
                            area: bounds,
                            color: s.background,
                            radius: s.radius.min(64),
                        })?;
                    }
                    let left = i32::from(first.left);
                    let right = i32::from(words[i - 1].right);
                    let overhang = (3 - i32::from(s.spacing)).max(0) / 4;
                    let room = (area.x + area.w - x - bounds.w).clamp(0, 8192 - bounds.w);
                    let ink = Bounds {
                        x: x + left,
                        w: (bounds.w - left).min(span_width - left - right) + overhang.min(room),
                        ..bounds
                    };
                    if ink.w > 0 && ink.x <= 8192 {
                        out.push(Item::Text {
                            area: ink,
                            font: s.font.min(font::LAST),
                            spacing: s.spacing,
                            color: s.color,
                            label,
                        })?;
                        if s.underline {
                            let bottom = y + (height + font::size(s.font)) / 2;
                            out.push(Item::Box {
                                area: Bounds {
                                    y: bottom,
                                    h: 1,
                                    ..ink
                                },
                                color: s.color,
                                radius: 0,
                            })?;
                        }
                    }
                    if s.node != 0 {
                        out.push(Item::Hit {
                            area: bounds,
                            node: s.node,
                            url: &s.url,
                        })?;
                    }
                }
                x += span_width;
            }
            Some(())
        })?;
        Some(())
    }
}
