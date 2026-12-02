use dartel_color::Rgb;

use crate::keys::{Action, Keys, code, decoded};
use crate::{
    ACTIONS, COLUMNS, Config, FALLBACK_NAMES, FONT_SIZE, LINES, Language, NAME_BYTES, PADDING,
    SCROLLBACK,
};

const MAGIC: &[u8; 8] = b"DARTEL\x00\x0d";

fn fallback(bytes: &[u8]) -> Option<(Vec<String>, &[u8])> {
    let (&count, mut rest) = bytes.split_first()?;
    if usize::from(count) > FALLBACK_NAMES {
        return None;
    }
    let mut names = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        let (&length, tail) = rest.split_first()?;
        let (name, tail) = tail.split_at_checked(usize::from(length))?;
        if !NAME_BYTES.contains(&name.len()) {
            return None;
        }
        names.push(str::from_utf8(name).ok()?.to_owned());
        rest = tail;
    }
    Some((names, rest))
}

impl Config {
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(
            93 + 2 * ACTIONS
                + self
                    .font_fallback
                    .iter()
                    .map(|name| 1 + name.len())
                    .sum::<usize>()
                + self.font_family.len(),
        );
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&self.font_size.to_le_bytes());
        bytes.extend_from_slice(&self.padding.to_le_bytes());
        bytes.extend_from_slice(&self.columns.to_le_bytes());
        bytes.extend_from_slice(&self.lines.to_le_bytes());
        bytes.extend_from_slice(&self.scrollback.to_le_bytes());
        for rgb in [self.foreground, self.background, self.cursor]
            .iter()
            .chain(&self.ansi)
        {
            bytes.extend_from_slice(&[rgb.r, rgb.g, rgb.b]);
        }
        for action in Action::ALL {
            bytes.extend_from_slice(&code(self.keys.get(action)));
        }
        bytes.push(self.language as u8);
        bytes.push(u8::from(self.control));
        bytes.push(u8::from(self.clipboard_read));
        bytes.push(self.font_fallback.len() as u8);
        for name in &self.font_fallback {
            bytes.push(name.len() as u8);
            bytes.extend_from_slice(name.as_bytes());
        }
        bytes.extend_from_slice(self.font_family.as_bytes());
        bytes
    }

    #[must_use]
    pub fn decode(bytes: &[u8]) -> Option<Config> {
        let (magic, rest) = bytes.split_first_chunk::<8>()?;
        let (font_size, rest) = rest.split_first_chunk::<8>()?;
        let (padding, rest) = rest.split_first_chunk::<8>()?;
        let (columns, rest) = rest.split_first_chunk::<2>()?;
        let (lines, rest) = rest.split_first_chunk::<2>()?;
        let (scrollback, rest) = rest.split_first_chunk::<4>()?;
        let (colors, rest) = rest.split_first_chunk::<57>()?;
        let (codes, rest) = rest.split_first_chunk::<{ 2 * ACTIONS }>()?;
        let (&language, rest) = rest.split_first()?;
        let (&control, rest) = rest.split_first()?;
        let (&clipboard_read, rest) = rest.split_first()?;
        let (font_fallback, family) = fallback(rest)?;
        let mut keys = Keys([None; ACTIONS]);
        for (action, pair) in Action::ALL.into_iter().zip(codes.as_chunks::<2>().0) {
            keys.set(
                action,
                if *pair == [0, 0] {
                    None
                } else {
                    Some(decoded(*pair)?)
                },
            );
        }
        let color = |index: usize| {
            Rgb::new(
                colors[3 * index],
                colors[3 * index + 1],
                colors[3 * index + 2],
            )
        };
        let config = Config {
            language: *Language::ALL.get(usize::from(language))?,
            control: *[false, true].get(usize::from(control))?,
            clipboard_read: *[false, true].get(usize::from(clipboard_read))?,
            font_family: str::from_utf8(family).ok()?.to_owned(),
            font_fallback,
            font_size: f64::from_le_bytes(*font_size),
            columns: u16::from_le_bytes(*columns),
            lines: u16::from_le_bytes(*lines),
            padding: f64::from_le_bytes(*padding),
            scrollback: u32::from_le_bytes(*scrollback),
            foreground: color(0),
            background: color(1),
            cursor: color(2),
            ansi: std::array::from_fn(|index| color(index + 3)),
            keys,
        };
        (magic == MAGIC
            && Action::ALL
                .into_iter()
                .all(|action| keys.holder(action).is_none())
            && FONT_SIZE.contains(&config.font_size)
            && PADDING.contains(&config.padding)
            && COLUMNS.contains(&i64::from(config.columns))
            && LINES.contains(&i64::from(config.lines))
            && SCROLLBACK.contains(&i64::from(config.scrollback)))
        .then_some(config)
    }
}
