use super::{
    grid::{self, Track},
    math::{Calculations, Step},
};
use alloc::{boxed::Box, string::String, vec::Vec};
use serde::Deserialize;
use taffy::{prelude::*, style::Overflow};

#[derive(Default, Deserialize)]
#[serde(untagged)]
pub(super) enum Length {
    Px(f32),
    Value(String),
    Math {
        calc: Box<[Step]>,
    },
    #[default]
    Auto,
}

impl Length {
    pub(super) fn number(&self) -> Option<(f32, bool)> {
        match self {
            Self::Px(x) if x.is_finite() => Some((x.clamp(-8192., 8192.), false)),
            Self::Value(s) => {
                let pct = s.strip_suffix('%')?.parse::<f32>().ok()?;
                pct.is_finite()
                    .then_some((pct.clamp(-500., 500.) / 100., true))
            }
            _ => None,
        }
    }

    fn unit<'a>(&'a self, math: &mut Calculations<'a>) -> LengthPercentage {
        if let Self::Math { calc } = self {
            return LengthPercentage::calc(math.register(calc, true));
        }
        match self.number() {
            Some((v, true)) => percent(v.max(0.)),
            Some((v, false)) => length(v.max(0.)),
            _ => zero(),
        }
    }

    pub(super) fn optional<'a>(
        &'a self,
        math: &mut Calculations<'a>,
        nonnegative: bool,
    ) -> LengthPercentageAuto {
        if let Self::Math { calc } = self {
            return LengthPercentageAuto::calc(math.register(calc, nonnegative));
        }
        match self.number() {
            Some((v, true)) => percent(v),
            Some((v, false)) => length(v),
            _ => auto(),
        }
    }
}

fn edges<'a, T>(values: &'a [Length], mut convert: impl FnMut(&'a Length) -> T) -> Rect<T>
where
    T: TaffyZero,
{
    if values.len() != 4 {
        return Rect::zero();
    }
    Rect {
        top: convert(&values[0]),
        right: convert(&values[1]),
        bottom: convert(&values[2]),
        left: convert(&values[3]),
    }
}

fn sizes<'a, T: From<LengthPercentageAuto>>(
    values: &'a [Length],
    math: &mut Calculations<'a>,
) -> Size<T> {
    let mut read = |i: usize| T::from(values.get(i).map_or_else(auto, |v| v.optional(math, true)));
    Size {
        width: read(0),
        height: read(1),
    }
}

fn items(keyword: &str) -> AlignItems {
    match keyword {
        "center" => AlignItems::CENTER,
        "start" | "flex-start" | "left" => AlignItems::START,
        "end" | "flex-end" | "right" => AlignItems::END,
        "stretch" => AlignItems::STRETCH,
        "baseline" => AlignItems::BASELINE,
        _ => AlignItems::NORMAL,
    }
}

fn content(keyword: &str) -> AlignContent {
    match keyword {
        "center" => AlignContent::CENTER,
        "start" | "flex-start" | "left" => AlignContent::START,
        "end" | "flex-end" | "right" => AlignContent::END,
        "stretch" => AlignContent::STRETCH,
        "space-between" => AlignContent::SPACE_BETWEEN,
        "space-around" => AlignContent::SPACE_AROUND,
        "space-evenly" => AlignContent::SPACE_EVENLY,
        _ => AlignContent::NORMAL,
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct Css {
    display: String,
    size: Vec<Length>,
    min: Vec<Length>,
    max: Vec<Length>,
    content_box: bool,
    padding: Vec<Length>,
    margin: Vec<Length>,
    pub position: String,
    pub containing: bool,
    pub overflow: [u8; 2],
    translate: Vec<Length>,
    pub edges: Option<[u8; 4]>,
    inset: Vec<Length>,
    pub border: u8,
    gap: Vec<Length>,
    direction: String,
    wrap: String,
    grow: f32,
    shrink: Option<f32>,
    basis: Length,
    align: String,
    align_self: String,
    align_content: String,
    justify: String,
    justify_items: String,
    pub implicit: Option<Box<grid::Implicit>>,
    columns: Vec<Track>,
    rows: Vec<Track>,
    column: Vec<i16>,
    row: Vec<i16>,
    aspect: Option<f32>,
}

fn placement(values: &[i16], last: i16) -> Line<GridPlacement> {
    let mut placement = Line {
        start: auto(),
        end: auto(),
    };
    if let Some(&v) = values.first().filter(|v| **v != 0) {
        placement.start = line(v.clamp(-32, last));
    }
    if let Some(&v) = values.get(1).filter(|v| **v > 0) {
        placement.end = span(v.min(32) as u16);
    }
    placement
}

fn overflow(mode: u8) -> Overflow {
    match mode {
        1 => Overflow::Hidden,
        2 => Overflow::Scroll,
        3 => Overflow::Clip,
        _ => Overflow::Visible,
    }
}

impl Css {
    pub fn column_span(&self) -> u8 {
        self.column
            .get(1)
            .copied()
            .unwrap_or(1)
            .clamp(1, grid::LIMIT as i16) as u8
    }

    pub fn translate(&self, axis: usize, base: i32) -> i32 {
        match self.translate.get(axis).and_then(Length::number) {
            Some((v, pct)) => {
                libm::roundf(if pct { v * base as f32 } else { v }).clamp(-8192., 8192.) as i32
            }
            _ => 0,
        }
    }

    pub fn positioned(&self) -> bool {
        self.containing
            || matches!(
                self.position.as_str(),
                "relative" | "fixed" | "absolute" | "sticky"
            )
    }

    pub fn row(&self) -> bool {
        matches!(self.display.as_str(), "flex" | "inline-flex")
            && !self.direction.starts_with("column")
    }

    pub fn width(&self) -> Option<(f32, bool)> {
        self.size.first().and_then(Length::number)
    }

    pub fn proportional_panel(&self, parent: &Self) -> bool {
        parent.row()
            && self.aspect.is_some()
            && !matches!(self.position.as_str(), "fixed" | "absolute")
            && matches!(parent.size.get(1), None | Some(Length::Auto))
            && matches!((self.width(),self.basis.number()),(Some((width,true)),Some((basis,true))) if basis<width)
            && self.overflow[0] == 0
    }

    pub fn auto_minimum(&self, content: f32) -> Option<f32> {
        if !matches!(self.min.first(), None | Some(Length::Auto)) {
            return None;
        }
        Some(if self.content_box {
            content
        } else {
            self.preferred(content)
        })
    }

    pub fn natural_basis(&self) -> bool {
        matches!(self.size.first(), None | Some(Length::Auto))
            && matches!(self.basis, Length::Auto)
            && self.shrink == Some(0.)
            && self.grow == 0.
    }

    pub fn constrained_width(&self) -> bool {
        matches!(self.min.first().and_then(Length::number), Some((0., _)))
            && matches!(self.max.first().and_then(Length::number), Some((_, true)))
    }

    pub fn preferred(&self, content: f32) -> f32 {
        let absolute = |v: &Length| match v.number() {
            Some((v, false)) => Some(v.max(0.)),
            _ => None,
        };
        let padding = self.padding.get(1).and_then(absolute).unwrap_or(0.)
            + self.padding.get(3).and_then(absolute).unwrap_or(0.);
        let edges = self.edges.unwrap_or([self.border; 4]);
        let extra = padding + f32::from(edges[1].min(32)) + f32::from(edges[3].min(32));
        let convert = |w: f32| {
            if self.content_box {
                w + extra
            } else {
                w.max(extra)
            }
        };
        let width = self
            .size
            .first()
            .and_then(absolute)
            .map(convert)
            .unwrap_or(content + extra);
        let min = self
            .min
            .first()
            .and_then(absolute)
            .map(convert)
            .unwrap_or(0.);
        let max = self
            .max
            .first()
            .and_then(absolute)
            .map(convert)
            .unwrap_or(8192.);
        width.min(max).max(min).min(8192.)
    }

    pub fn taffy<'a>(&'a self, math: &mut Calculations<'a>) -> Style {
        let sides = self
            .edges
            .unwrap_or([self.border; 4])
            .map(|value| length(f32::from(value.min(32))));
        let gap = |i: usize, table: &mut Calculations<'a>| {
            self.gap.get(i).map_or_else(zero, |v| v.unit(table))
        };
        Style {
            display: match self.display.as_str() {
                "flex" | "inline-flex" => Display::Flex,
                "grid" | "inline-grid" => Display::Grid,
                "none" => Display::None,
                _ => Display::Block,
            },
            box_sizing: if self.content_box {
                BoxSizing::ContentBox
            } else {
                BoxSizing::BorderBox
            },
            size: sizes(&self.size, math),
            min_size: sizes(&self.min, math),
            max_size: sizes(&self.max, math),
            aspect_ratio: self.aspect.filter(|a| (0.01..=100.).contains(a)),
            padding: edges(&self.padding, |v| v.unit(math)),
            margin: edges(&self.margin, |v| v.optional(math, false)),
            position: match self.position.as_str() {
                "relative" => Position::Relative,
                "absolute" | "fixed" => Position::Absolute,
                _ => Position::Static,
            },
            inset: if self.inset.len() == 4 {
                edges(&self.inset, |v| v.optional(math, false))
            } else {
                Rect::auto()
            },
            border: Rect {
                top: sides[0],
                right: sides[1],
                bottom: sides[2],
                left: sides[3],
            },
            overflow: taffy::geometry::Point {
                x: overflow(self.overflow[0]),
                y: overflow(self.overflow[1]),
            },
            gap: Size {
                width: gap(1, math),
                height: gap(0, math),
            },
            flex_direction: match self.direction.as_str() {
                "column" => FlexDirection::Column,
                "column-reverse" => FlexDirection::ColumnReverse,
                "row-reverse" => FlexDirection::RowReverse,
                _ => FlexDirection::Row,
            },
            flex_wrap: match self.wrap.as_str() {
                "wrap" => FlexWrap::Wrap,
                "wrap-reverse" => FlexWrap::WrapReverse,
                _ => FlexWrap::NoWrap,
            },
            flex_grow: self.grow.clamp(0., 100.),
            flex_shrink: self.shrink.unwrap_or(1.).clamp(0., 100.),
            flex_basis: self.basis.optional(math, true).into(),
            align_items: items(&self.align),
            align_self: (!self.align_self.is_empty() && self.align_self != "auto")
                .then(|| items(&self.align_self)),
            align_content: content(&self.align_content),
            justify_content: content(&self.justify),
            justify_items: items(&self.justify_items),
            grid_template_columns: grid::template(&self.columns, math),
            grid_template_rows: grid::template(&self.rows, math),
            grid_column: placement(&self.column, grid::LIMIT as i16),
            grid_row: placement(&self.row, super::MAX_NODES as i16),
            ..Style::DEFAULT
        }
    }
}
