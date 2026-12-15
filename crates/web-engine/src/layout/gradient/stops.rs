use super::{geometry::resolve, Length};

pub(super) const MAX_STOPS: usize = 8;

#[derive(Clone, Copy, Default)]
pub(super) struct Color {
    pub rgb: [f32; 3],
    pub alpha: f32,
}

impl Color {
    pub fn from(ink: u32) -> Self {
        let [a, r, g, b] = ink.to_be_bytes();
        let alpha = f32::from(a) / 255.;
        Self {
            rgb: [r, g, b].map(|v| f32::from(v) * alpha),
            alpha,
        }
    }

    fn interpolate(self, next: Self, t: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Self {
            rgb: core::array::from_fn(|i| mix(self.rgb[i], next.rgb[i])),
            alpha: mix(self.alpha, next.alpha),
        }
    }

    pub fn over(self, back: Self) -> Self {
        let k = 1. - self.alpha;
        Self {
            rgb: core::array::from_fn(|i| self.rgb[i] + k * back.rgb[i]),
            alpha: self.alpha + k * back.alpha,
        }
    }

    pub fn bytes(self) -> [u8; 4] {
        if self.alpha < 0.5 / 255. {
            return [0; 4];
        }
        let [r, g, b] = self.rgb.map(|n| (n / self.alpha + 0.5) as u8);
        [r, g, b, (self.alpha * 255. + 0.5) as u8]
    }
}

pub(super) struct Ramp {
    points: [(f32, Color); MAX_STOPS],
    count: usize,
}

impl Ramp {
    pub fn new(stops: &[(u32, Length)], span: f32) -> Option<Self> {
        let count = stops.len();
        if !(2..=MAX_STOPS).contains(&count) {
            return None;
        }
        let mut points = [(0., Color::default()); MAX_STOPS];
        let mut previous = 0;
        for (i, (ink, length)) in stops.iter().enumerate() {
            points[i].1 = Color::from(*ink);
            let stop = if matches!(length, Length::Auto) {
                if i == 0 {
                    0.
                } else if i + 1 == count {
                    1.
                } else {
                    continue;
                }
            } else {
                resolve(length, span)? / span
            };
            if i == 0 {
                points[0].0 = stop;
                continue;
            }
            let start = points[previous].0;
            let position = stop.max(start);
            let step = (position - start) / (i - previous) as f32;
            for (j, p) in points[previous + 1..i].iter_mut().enumerate() {
                p.0 = start + (j + 1) as f32 * step;
            }
            points[i].0 = position;
            previous = i;
        }
        Some(Self { points, count })
    }

    pub fn sample(&self, t: f32) -> Color {
        let (mut at, mut color) = self.points[0];
        if t < at {
            return color;
        }
        for &(position, next) in &self.points[1..self.count] {
            if t < position {
                return color.interpolate(next, (t - at) / (position - at));
            }
            at = position;
            color = next;
        }
        color
    }
}
