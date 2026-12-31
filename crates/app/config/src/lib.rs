mod edit;
mod features;
mod files;
mod from_toml;
mod hosts;
mod keys;
mod state;
mod to_toml;
mod warnings;

pub use edit::{Change, Dropped, Setting};
pub use features::FontFeature;
pub use files::{Error, LineError, Locations, active, expand, keep, load, read, save};
pub use hosts::{Host, split_host};
pub use keys::{Action, Key, Keys, Modifiers, Named, Shortcut};
pub use to_toml::quoted;
pub use warnings::{Issue, Parsed, Warning};

use std::net::{IpAddr, Ipv4Addr};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use dartel_color::{Palette, Rgb, SELECTION};
use tomlstone as toml;

#[cfg(target_os = "macos")]
const FONT_FAMILY: &str = "Menlo";
#[cfg(not(target_os = "macos"))]
const FONT_FAMILY: &str = "DejaVu Sans Mono";

pub const FONT_SIZE: RangeInclusive<f64> = 4.0..=96.0;
pub const CELL: RangeInclusive<i64> = -8..=32;
pub const PADDING: RangeInclusive<f64> = 0.0..=64.0;
pub const COLUMNS: RangeInclusive<i64> = 2..=1000;
pub const LINES: RangeInclusive<i64> = 1..=1000;
pub const SCROLLBACK: RangeInclusive<i64> = 0..=1_000_000;
pub const PORT: RangeInclusive<i64> = 1..=65_535;
pub const FALLBACK_NAMES: usize = 16;
pub const FEATURES: usize = 32;
const NAME_BYTES: RangeInclusive<usize> = 1..=255;
pub const ARGUMENTS: usize = 32;
const ARGUMENT_BYTES: RangeInclusive<usize> = 0..=255;
pub const HOSTS: usize = 64;
const HOST_BYTES: RangeInclusive<usize> = 1..=255;
pub const SHADES: [&str; 8] = [
    "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
];
const LANGUAGE_CODES: [&str; 2] = ["en", "ja"];
const LANGUAGE_LOCALES: [Option<&str>; 2] = [None, Some("ja_JP.UTF-8")];
const META_CODES: [&str; 4] = ["left", "right", "both", "none"];
const SHAPE_NAMES: [&str; 3] = ["block", "bar", "underline"];
const HOLD_NAMES: [&str; 3] = ["never", "non-zero", "always"];
const SCOPE_NAMES: [&str; 3] = ["read", "opened", "all"];
const ACTIONS: usize = 56;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Language {
    #[default]
    English,
    Japanese,
}

impl Language {
    pub const ALL: [Language; 2] = [Language::English, Language::Japanese];

    #[must_use]
    pub fn code(self) -> &'static str {
        LANGUAGE_CODES[self as usize]
    }

    #[must_use]
    pub fn locale(self) -> Option<&'static str> {
        LANGUAGE_LOCALES[self as usize]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Meta {
    #[default]
    Left,
    Right,
    Both,
    Neither,
}

impl Meta {
    pub const ALL: [Meta; 4] = [Meta::Left, Meta::Right, Meta::Both, Meta::Neither];

    #[must_use]
    pub fn code(self) -> &'static str {
        META_CODES[self as usize]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CursorShape {
    #[default]
    Block,
    Bar,
    Underline,
}

impl CursorShape {
    pub const ALL: [CursorShape; 3] =
        [CursorShape::Block, CursorShape::Bar, CursorShape::Underline];

    #[must_use]
    pub fn name(self) -> &'static str {
        SHAPE_NAMES[self as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ligatures {
    Off,
    On,
}

impl Ligatures {
    pub const ALL: [Ligatures; 2] = [Ligatures::Off, Ligatures::On];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ambiguous {
    Narrow,
    Wide,
}

impl Ambiguous {
    pub const ALL: [Ambiguous; 2] = [Ambiguous::Narrow, Ambiguous::Wide];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Hold {
    Never,
    NonZero,
    Always,
}

impl Hold {
    pub const ALL: [Hold; 3] = [Hold::Never, Hold::NonZero, Hold::Always];

    #[must_use]
    pub fn name(self) -> &'static str {
        HOLD_NAMES[self as usize]
    }

    #[must_use]
    pub fn keeps(self, success: bool) -> bool {
        match self {
            Hold::Never => false,
            Hold::NonZero => !success,
            Hold::Always => true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scope {
    Read,
    Opened,
    Every,
}

impl Scope {
    pub const ALL: [Scope; 3] = [Scope::Read, Scope::Opened, Scope::Every];

    #[must_use]
    pub fn name(self) -> &'static str {
        SCOPE_NAMES[self as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Mouse {
    pub hide_while_typing: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Paste {
    pub confirm: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Remote {
    pub port: u16,
    pub bind: IpAddr,
    pub hosts: Vec<Host>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub language: Language,
    pub control: bool,
    pub control_scope: Scope,
    pub clipboard_read: bool,
    pub paste: Paste,
    pub option_as_meta: Meta,
    pub font_family: String,
    pub font_fallback: Vec<String>,
    pub font_size: f64,
    pub cell_height: i8,
    pub cell_width: i8,
    pub ligatures: Ligatures,
    pub font_features: Vec<FontFeature>,
    pub ambiguous: Ambiguous,
    pub columns: u16,
    pub lines: u16,
    pub padding: f64,
    pub scrollback: u32,
    pub program: String,
    pub arguments: Vec<String>,
    pub directory: String,
    pub hold: Hold,
    pub foreground: Rgb,
    pub background: Rgb,
    pub cursor: Rgb,
    pub ansi: [Rgb; 16],
    pub cursor_shape: CursorShape,
    pub cursor_blink: bool,
    pub selection_background: Rgb,
    pub selection_foreground: Option<Rgb>,
    pub mouse: Mouse,
    pub remote: Remote,
    pub keys: Keys,
    pub changes: Vec<Change>,
}

impl Default for Config {
    fn default() -> Config {
        let palette = Palette::default();
        Config {
            language: Language::English,
            control: false,
            control_scope: Scope::Every,
            clipboard_read: false,
            paste: Paste { confirm: true },
            option_as_meta: Meta::Left,
            font_family: FONT_FAMILY.into(),
            font_fallback: Vec::new(),
            font_size: 13.0,
            cell_height: 0,
            cell_width: 0,
            ligatures: Ligatures::On,
            font_features: Vec::new(),
            ambiguous: Ambiguous::Narrow,
            columns: 120,
            lines: 30,
            padding: 8.0,
            scrollback: 10_000,
            program: String::new(),
            arguments: Vec::new(),
            directory: String::new(),
            hold: Hold::NonZero,
            foreground: palette.foreground,
            background: palette.background,
            cursor: palette.cursor,
            ansi: std::array::from_fn(|index| palette.indexed(index as u8)),
            cursor_shape: CursorShape::Block,
            cursor_blink: false,
            selection_background: SELECTION,
            selection_foreground: None,
            mouse: Mouse {
                hide_while_typing: true,
            },
            remote: Remote {
                port: 7422,
                bind: IpAddr::V4(Ipv4Addr::UNSPECIFIED),
                hosts: Vec::new(),
            },
            keys: Keys::default(),
            changes: Vec::new(),
        }
    }
}

impl Config {
    #[must_use]
    pub fn palette(&self) -> Palette {
        let mut palette = Palette::default();
        for (index, rgb) in (0..).zip(self.ansi) {
            palette.set_indexed(index, rgb);
        }
        palette.foreground = self.foreground;
        palette.background = self.background;
        palette.cursor = self.cursor;
        palette
    }

    #[must_use]
    pub fn start_directory(&self, home: Option<&Path>) -> Option<PathBuf> {
        (!self.directory.is_empty()).then(|| expand(&self.directory, home))
    }

    #[must_use]
    pub fn missing_directory(&self, home: Option<&Path>) -> bool {
        self.start_directory(home)
            .is_some_and(|directory| !directory.is_dir())
    }
}
