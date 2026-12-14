use super::Color;

pub const ORANGE: Color = 0xff611e;
pub const INK: Color = 0x110e0c;

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub surface: Color,
    pub control: Color,
    pub hover: Color,
    pub line: Color,
    pub ink: Color,
    pub body: Color,
    pub muted: Color,
    pub accent: Color,
    pub selection: Color,
    pub good: Color,
    pub bad: Color,
}

impl Theme {
    pub const LIGHT: Self = Self {
        dark: false,
        surface: 0xfafaf9,
        control: 0xeeeeec,
        hover: 0xe9e9e7,
        line: 0xdededa,
        ink: 0x161617,
        body: 0x343434,
        muted: 0x656567,
        accent: 0xb63b00,
        selection: 0xffe6d6,
        good: 0x087453,
        bad: 0xb9373a,
    };
    pub const DARK: Self = Self {
        dark: true,
        surface: 0x171719,
        control: 0x222225,
        hover: 0x29292c,
        line: 0x353538,
        ink: 0xf6f6f7,
        body: 0xdfdfe1,
        muted: 0xa8a8af,
        accent: 0xff793e,
        selection: 0x422c23,
        good: 0x77d6b1,
        bad: 0xff8a82,
    };

    pub fn get(dark: bool) -> Self {
        if dark {
            Self::DARK
        } else {
            Self::LIGHT
        }
    }
}
