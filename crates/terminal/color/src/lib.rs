#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8) -> Rgb {
        Rgb { r, g, b }
    }

    #[must_use]
    pub fn parse(spec: &str) -> Option<Rgb> {
        match spec.strip_prefix("rgb:") {
            Some(channels) => {
                let mut parts = channels.split('/').map(scaled);
                let rgb = Rgb::new(parts.next()??, parts.next()??, parts.next()??);
                parts.next().is_none().then_some(rgb)
            }
            None => hex(spec),
        }
    }

    #[must_use]
    pub fn contrast(self, other: Rgb) -> f64 {
        let [first, second] = [self, other].map(luminance);
        (first.max(second) + 0.05) / (first.min(second) + 0.05)
    }

    #[must_use]
    pub fn to_spec(self) -> String {
        format!(
            "rgb:{0:02x}{0:02x}/{1:02x}{1:02x}/{2:02x}{2:02x}",
            self.r, self.g, self.b
        )
    }
}

fn hex(spec: &str) -> Option<Rgb> {
    let digits = spec.strip_prefix('#')?;
    if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let channel =
        |start: usize, width: usize| u8::from_str_radix(&digits[start..start + width], 16).ok();
    match digits.len() {
        3 => Some(Rgb::new(
            channel(0, 1)? * 17,
            channel(1, 1)? * 17,
            channel(2, 1)? * 17,
        )),
        6 | 8 => Some(Rgb::new(channel(0, 2)?, channel(2, 2)?, channel(4, 2)?)),
        _ => None,
    }
}

fn linear(channel: u8) -> f64 {
    let srgb = f64::from(channel) / 255.0;
    if srgb <= 0.03928 {
        srgb / 12.92
    } else {
        ((srgb + 0.055) / 1.055).powf(2.4)
    }
}

fn luminance(rgb: Rgb) -> f64 {
    0.2126 * linear(rgb.r) + 0.7152 * linear(rgb.g) + 0.0722 * linear(rgb.b)
}

fn scaled(part: &str) -> Option<u8> {
    if !(1..=4).contains(&part.len()) || !part.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(part, 16)
        .ok()
        .map(|value| (value * 255 / ((1 << (4 * part.len())) - 1)) as u8)
}

const KIND: u32 = 24;
const INDEXED: u32 = 1;
const DIRECT: u32 = 2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Color(u32);

impl Color {
    pub const DEFAULT: Color = Color(0);

    #[inline]
    #[must_use]
    pub fn indexed(index: u8) -> Color {
        Color(INDEXED << KIND | u32::from(index))
    }

    #[inline]
    #[must_use]
    pub fn rgb(rgb: Rgb) -> Color {
        Color(DIRECT << KIND | u32::from(rgb.r) << 16 | u32::from(rgb.g) << 8 | u32::from(rgb.b))
    }

    #[inline]
    #[must_use]
    pub fn bits(self) -> u32 {
        self.0
    }
}

const ANSI: [Rgb; 16] = [
    Rgb::new(0x35, 0x42, 0x4C),
    Rgb::new(0xB4, 0x56, 0x48),
    Rgb::new(0x6C, 0xAA, 0x71),
    Rgb::new(0xC4, 0xAC, 0x62),
    Rgb::new(0x6D, 0x96, 0xB4),
    Rgb::new(0xBD, 0x7B, 0xCD),
    Rgb::new(0x7C, 0xCB, 0xCD),
    Rgb::new(0xDE, 0xE5, 0xEB),
    Rgb::new(0x46, 0x5C, 0x6D),
    Rgb::new(0xDF, 0x6C, 0x5A),
    Rgb::new(0x79, 0xBE, 0x7E),
    Rgb::new(0xE5, 0xC8, 0x72),
    Rgb::new(0x67, 0xB5, 0xED),
    Rgb::new(0xD3, 0x89, 0xE5),
    Rgb::new(0x84, 0xDD, 0xE0),
    Rgb::new(0xE5, 0xEF, 0xF5),
];

const FOREGROUND: Rgb = Rgb::new(0xE0, 0xE0, 0xE0);
const BACKGROUND: Rgb = Rgb::new(0x19, 0x1D, 0x27);
pub const SELECTION: Rgb = Rgb::new(0x26, 0x4F, 0x78);

const fn cube(step: usize) -> u8 {
    if step == 0 { 0 } else { (55 + 40 * step) as u8 }
}

const fn default_table() -> [Rgb; 256] {
    let mut table = [Rgb::new(0, 0, 0); 256];
    let mut index = 0;
    while index < 256 {
        table[index] = if index < 16 {
            ANSI[index]
        } else if index < 232 {
            Rgb::new(
                cube((index - 16) / 36),
                cube((index - 16) / 6 % 6),
                cube((index - 16) % 6),
            )
        } else {
            Rgb::new(
                (8 + 10 * (index - 232)) as u8,
                (8 + 10 * (index - 232)) as u8,
                (8 + 10 * (index - 232)) as u8,
            )
        };
        index += 1;
    }
    table
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Palette {
    table: [Rgb; 256],
    pub foreground: Rgb,
    pub background: Rgb,
    pub cursor: Rgb,
}

impl Default for Palette {
    fn default() -> Palette {
        Palette {
            table: const { default_table() },
            foreground: FOREGROUND,
            background: BACKGROUND,
            cursor: FOREGROUND,
        }
    }
}

impl Palette {
    #[inline]
    #[must_use]
    pub fn indexed(&self, index: u8) -> Rgb {
        self.table[usize::from(index)]
    }

    pub fn set_indexed(&mut self, index: u8, rgb: Rgb) {
        self.table[usize::from(index)] = rgb;
    }

    #[inline]
    #[must_use]
    pub fn resolve(&self, color: Color, fallback: Rgb) -> Rgb {
        match color.0 >> KIND {
            INDEXED => self.indexed(color.0 as u8),
            DIRECT => Rgb::new((color.0 >> 16) as u8, (color.0 >> 8) as u8, color.0 as u8),
            _ => fallback,
        }
    }
}
