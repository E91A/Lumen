#[derive(Clone, Copy, Debug, Default)]
pub struct Color(pub f64, pub f64, pub f64);

pub fn rgb(hex: u32) -> Color {
    Color(
        ((hex >> 16) & 255) as f64,
        ((hex >> 8) & 255) as f64,
        (hex & 255) as f64,
    )
}

impl Color {
    pub fn mix(self, b: Self, t: f64) -> Self {
        let t = t.clamp(0., 1.);
        Self(
            self.0 + (b.0 - self.0) * t,
            self.1 + (b.1 - self.1) * t,
            self.2 + (b.2 - self.2) * t,
        )
    }

    pub fn grain(self, noise: f64) -> [u8; 3] {
        [
            (self.0 + noise).round() as u8,
            (self.1 + noise).round() as u8,
            (self.2 + noise).round() as u8,
        ]
    }
}

pub fn ramp(stops: &[(f64, u32)], t: f64) -> Color {
    for s in stops.windows(2) {
        if t < s[1].0 {
            return rgb(s[0].1).mix(rgb(s[1].1), (t - s[0].0) / (s[1].0 - s[0].0));
        }
    }
    rgb(stops.last().unwrap().1)
}

pub struct Light {
    pub name: &'static str,
    pub sky: &'static [(f64, u32)],
    pub sun: u32,
    pub glow: u32,
    pub hills: [u32; 7],
    pub water: u32,
    pub star: f64,
    pub x: f64,
    pub y: f64,
}

pub const THEMES: [Light; 3] = [
    Light {
        name: "Ember",
        sky: &[
            (0., 0x1e285f),
            (0.24, 0x645caa),
            (0.51, 0xc288bc),
            (0.73, 0xffac99),
            (0.9, 0xffcb98),
            (1., 0xffdfbc),
        ],
        sun: 0xfff3ce,
        glow: 0xffab68,
        hills: [
            0xc680a0, 0x9d6994, 0x725788, 0x4e467e, 0x302f5a, 0x1e2544, 0x101833,
        ],
        water: 0x372e67,
        star: 0.65,
        x: 0.846,
        y: 0.394,
    },
    Light {
        name: "Tide",
        sky: &[
            (0., 0x16677f),
            (0.32, 0x449fac),
            (0.69, 0xb4e3db),
            (1., 0xffefbf),
        ],
        sun: 0xfff9d8,
        glow: 0xffe6a3,
        hills: [
            0x99c0be, 0x72a5aa, 0x478891, 0x226976, 0x155162, 0x123848, 0x0d2937,
        ],
        water: 0x0b677b,
        star: 0.,
        x: 0.19,
        y: 0.285,
    },
    Light {
        name: "Nocturne",
        sky: &[
            (0., 0x080f29),
            (0.32, 0x122959),
            (0.6, 0x285699),
            (0.82, 0x5299bd),
            (1., 0x9cc8d8),
        ],
        sun: 0xe9f9ff,
        glow: 0x80bde8,
        hills: [
            0x5086ae, 0x396897, 0x2a517f, 0x1b3c70, 0x122953, 0x0e1e3e, 0x060e26,
        ],
        water: 0x0d2149,
        star: 1.55,
        x: 0.8,
        y: 0.248,
    },
];
