use super::{
    grid::{self, Track},
    keywords::{Alignment, Direction, DisplayMode, PositionMode, WrapMode},
    length::Length,
    math::Calculations,
};
use alloc::boxed::Box;
use serde::Deserialize;
use taffy::{prelude::*, style::Overflow};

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

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct Css {
    display: DisplayMode,
    size: Box<[Length]>,
    min: Box<[Length]>,
    max: Box<[Length]>,
    content_box: bool,
    pub contain_size: bool,
    padding: Box<[Length]>,
    margin: Box<[Length]>,
    position: PositionMode,
    pub containing: bool,
    pub overflow: [u8; 2],
    translate: Box<[Length]>,
    pub edges: Option<[u8; 4]>,
    inset: Box<[Length]>,
    pub border: u8,
    gap: Box<[Length]>,
    direction: Direction,
    wrap: WrapMode,
    grow: f32,
    shrink: Option<f32>,
    basis: Length,
    align: Alignment,
    align_self: Alignment,
    align_content: Alignment,
    justify: Alignment,
    justify_items: Alignment,
    pub implicit: Option<Box<grid::Implicit>>,
    columns: Box<[Track]>,
    rows: Box<[Track]>,
    column: Box<[i16]>,
    row: Box<[i16]>,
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
        self.containing || self.position != PositionMode::Static
    }

    pub fn out_of_flow(&self) -> bool {
        matches!(self.position, PositionMode::Absolute | PositionMode::Fixed)
    }

    pub fn fixed(&self) -> bool {
        self.position == PositionMode::Fixed
    }

    pub fn row(&self) -> bool {
        self.display == DisplayMode::Flex
            && matches!(self.direction, Direction::Row | Direction::RowReverse)
    }

    pub fn width(&self) -> Option<(f32, bool)> {
        self.size.first().and_then(Length::number)
    }

    pub fn proportional_panel(&self, parent: &Self) -> bool {
        parent.row()
            && self.aspect.is_some()
            && !self.out_of_flow()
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
            display: match self.display {
                DisplayMode::Flex => Display::Flex,
                DisplayMode::Grid => Display::Grid,
                DisplayMode::None => Display::None,
                DisplayMode::Block => Display::Block,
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
            position: match self.position {
                PositionMode::Relative => Position::Relative,
                PositionMode::Absolute | PositionMode::Fixed => Position::Absolute,
                PositionMode::Sticky | PositionMode::Static => Position::Static,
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
            flex_direction: match self.direction {
                Direction::Column => FlexDirection::Column,
                Direction::ColumnReverse => FlexDirection::ColumnReverse,
                Direction::RowReverse => FlexDirection::RowReverse,
                Direction::Row => FlexDirection::Row,
            },
            flex_wrap: match self.wrap {
                WrapMode::Wrap => FlexWrap::Wrap,
                WrapMode::WrapReverse => FlexWrap::WrapReverse,
                WrapMode::NoWrap => FlexWrap::NoWrap,
            },
            flex_grow: self.grow.clamp(0., 100.),
            flex_shrink: self.shrink.unwrap_or(1.).clamp(0., 100.),
            flex_basis: self.basis.optional(math, true).into(),
            align_items: self.align.items(),
            align_self: (!matches!(self.align_self, Alignment::Auto))
                .then(|| self.align_self.items()),
            align_content: self.align_content.content(),
            justify_content: self.justify.content(),
            justify_items: self.justify_items.items(),
            grid_template_columns: grid::template(&self.columns, math),
            grid_template_rows: grid::template(&self.rows, math),
            grid_column: placement(&self.column, grid::LIMIT as i16),
            grid_row: placement(&self.row, super::MAX_NODES as i16),
            ..Style::DEFAULT
        }
    }
}
