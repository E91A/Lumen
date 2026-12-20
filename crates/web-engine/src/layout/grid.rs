use super::{length::Length, math::Calculations};
use alloc::{string::String, vec::Vec};
use serde::Deserialize;
use taffy::prelude::*;

pub(super) const LIMIT: usize = 32;

#[derive(Deserialize)]
struct Repetition {
    fit: bool,
    count: u8,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct Track {
    min: Length,
    max: Length,
    fr: Option<f32>,
    repeat: Option<Repetition>,
}

impl Track {
    fn size<'a>(&'a self, math: &mut Calculations<'a>, repeated: bool) -> TrackSizingFunction {
        let min = if repeated {
            MinTrackSizingFunction::calc(math.track_minimum(&self.min))
        } else {
            MinTrackSizingFunction::from(Dimension::from(self.min.optional(math, true)))
        };
        let max = if let Some(n) = self.fr {
            fr(n.clamp(0., 100.))
        } else {
            MaxTrackSizingFunction::from(Dimension::from(self.max.optional(math, true)))
        };
        minmax(min, max)
    }
}

pub(super) fn template<'a>(
    input: &'a [Track],
    math: &mut Calculations<'a>,
) -> Vec<GridTemplateComponent<String>> {
    let tracks = &input[..input.len().min(LIMIT)];
    let mut result = Vec::with_capacity(tracks.len());
    let mut index = 0;
    let mut repeated = false;
    while let Some(track) = tracks.get(index) {
        if let Some(group) = track.repeat.as_ref().filter(|_| !repeated) {
            let end = index + usize::from(group.count);
            if end > index && end <= tracks.len() {
                let mode = if group.fit {
                    RepetitionCount::AutoFit
                } else {
                    RepetitionCount::AutoFill
                };
                let sizes = tracks[index..end]
                    .iter()
                    .map(|t| t.size(math, true))
                    .collect();
                result.push(repeat(mode, sizes));
                repeated = true;
                index = end;
                continue;
            }
        }
        result.push(GridTemplateComponent::Single(track.size(math, false)));
        index += 1;
    }
    result
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct Implicit {
    column: bool,
    dense: bool,
    rows: Vec<Track>,
    columns: Vec<Track>,
}

impl Implicit {
    pub fn flow(&self, spans: u8) -> (GridAutoFlow, bool) {
        if usize::from(spans) > LIMIT && (self.column || self.dense) {
            return (GridAutoFlow::Row, true);
        }
        let flow = match (self.column, self.dense) {
            (false, false) => GridAutoFlow::Row,
            (true, false) => GridAutoFlow::Column,
            (false, true) => GridAutoFlow::RowDense,
            (true, true) => GridAutoFlow::ColumnDense,
        };
        (flow, false)
    }

    pub fn apply<'a>(&'a self, style: &mut Style, math: &mut Calculations<'a>) {
        let mut implicit = |tracks: &'a [Track]| {
            tracks
                .iter()
                .take(LIMIT)
                .map(|item| item.size(math, false))
                .collect()
        };
        style.grid_auto_columns = implicit(&self.columns);
        style.grid_auto_rows = implicit(&self.rows);
    }
}
