use serde::Deserialize;
use taffy::prelude::{AlignContent, AlignItems};

#[derive(Default, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub(super) enum DisplayMode {
    #[serde(alias = "inline-flex")]
    Flex,
    #[serde(alias = "inline-grid")]
    Grid,
    None,
    #[default]
    #[serde(other)]
    Block,
}

#[derive(Default, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub(super) enum PositionMode {
    Relative,
    Absolute,
    Fixed,
    Sticky,
    #[default]
    #[serde(other)]
    Static,
}

#[derive(Default, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Direction {
    Column,
    ColumnReverse,
    RowReverse,
    #[default]
    #[serde(other)]
    Row,
}

#[derive(Default, Deserialize, Clone, Copy)]
#[serde(rename_all = "kebab-case")]
pub(super) enum WrapMode {
    Wrap,
    WrapReverse,
    #[default]
    #[serde(other)]
    NoWrap,
}

#[derive(Default, Deserialize, Clone, Copy)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Alignment {
    #[default]
    #[serde(alias = "")]
    Auto,
    Center,
    #[serde(alias = "flex-start", alias = "left")]
    Start,
    #[serde(alias = "flex-end", alias = "right")]
    End,
    Stretch,
    Baseline,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
    #[serde(other)]
    Normal,
}

impl Alignment {
    pub fn items(self) -> AlignItems {
        match self {
            Self::Center => AlignItems::CENTER,
            Self::Start => AlignItems::START,
            Self::End => AlignItems::END,
            Self::Stretch => AlignItems::STRETCH,
            Self::Baseline => AlignItems::BASELINE,
            _ => AlignItems::NORMAL,
        }
    }

    pub fn content(self) -> AlignContent {
        match self {
            Self::Center => AlignContent::CENTER,
            Self::Start => AlignContent::START,
            Self::End => AlignContent::END,
            Self::Stretch => AlignContent::STRETCH,
            Self::SpaceBetween => AlignContent::SPACE_BETWEEN,
            Self::SpaceAround => AlignContent::SPACE_AROUND,
            Self::SpaceEvenly => AlignContent::SPACE_EVENLY,
            _ => AlignContent::NORMAL,
        }
    }
}

#[derive(Default, Deserialize, Clone, Copy)]
#[serde(rename_all = "kebab-case")]
pub(super) enum TextAlign {
    Center,
    #[serde(alias = "right")]
    End,
    #[default]
    #[serde(other)]
    Start,
}

impl TextAlign {
    pub fn offset(self, spare: i32) -> i32 {
        match self {
            Self::Center => spare / 2,
            Self::End => spare,
            Self::Start => 0,
        }
        .max(0)
    }
}
