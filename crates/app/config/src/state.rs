use std::net::IpAddr;

use dartel_color::{Rgb, SELECTION};

use crate::keys::{Action, Keys, Shortcut, code, decoded};
use crate::{
    ACTIONS, ARGUMENTS, Ambiguous, CELL, COLUMNS, Change, Config, CursorShape, FALLBACK_NAMES,
    FEATURES, FONT_SIZE, FontFeature, HOST_BYTES, HOSTS, Hold, Host, LINES, Language, Ligatures,
    Meta, Mouse, NAME_BYTES, PADDING, PORT, Paste, SCROLLBACK, Scope, split_host,
};

const HEADER: &[u8; 7] = b"DARTEL\x01";
const RELEASED_ACTIONS: [&str; 33] = [
    "paste",
    "copy",
    "copy-output",
    "search",
    "previous-prompt",
    "next-prompt",
    "new-tab",
    "close-tab",
    "new-window",
    "previous-tab",
    "next-tab",
    "tab-1",
    "tab-2",
    "tab-3",
    "tab-4",
    "tab-5",
    "tab-6",
    "tab-7",
    "tab-8",
    "tab-9",
    "zoom-in",
    "zoom-out",
    "zoom-reset",
    "save-settings",
    "load-settings",
    "page-up",
    "page-down",
    "mouse-reporting",
    "settings",
    "command-palette",
    "filter-output",
    "rerun-command",
    "copy-mode",
];
const FIRST_ACTIONS: [&str; 25] = [
    "paste",
    "copy",
    "copy-output",
    "search",
    "previous-prompt",
    "next-prompt",
    "new-tab",
    "close-tab",
    "new-window",
    "tab-1",
    "tab-2",
    "tab-3",
    "tab-4",
    "tab-5",
    "tab-6",
    "tab-7",
    "tab-8",
    "tab-9",
    "zoom-in",
    "zoom-out",
    "zoom-reset",
    "save-settings",
    "load-settings",
    "page-up",
    "page-down",
];

mod id {
    pub(super) const LANGUAGE: u16 = 1;
    pub(super) const CONTROL: u16 = 2;
    pub(super) const CLIPBOARD_READ: u16 = 3;
    pub(super) const FONT_FAMILY: u16 = 4;
    pub(super) const FONT_FALLBACK: u16 = 5;
    pub(super) const FONT_SIZE: u16 = 6;
    pub(super) const COLUMNS: u16 = 7;
    pub(super) const LINES: u16 = 8;
    pub(super) const PADDING: u16 = 9;
    pub(super) const SCROLLBACK: u16 = 10;
    pub(super) const FOREGROUND: u16 = 11;
    pub(super) const BACKGROUND: u16 = 12;
    pub(super) const CURSOR: u16 = 13;
    pub(super) const ANSI: u16 = 14;
    pub(super) const SHORTCUT: u16 = 15;
    pub(super) const HOLD: u16 = 16;
    pub(super) const PROGRAM: u16 = 17;
    pub(super) const ARGUMENTS: u16 = 18;
    pub(super) const DIRECTORY: u16 = 19;
    pub(super) const PASTE_CONFIRM: u16 = 20;
    pub(super) const CURSOR_SHAPE: u16 = 21;
    pub(super) const CURSOR_BLINK: u16 = 22;
    pub(super) const SELECTION_BACKGROUND: u16 = 23;
    pub(super) const SELECTION_FOREGROUND: u16 = 24;
    pub(super) const CELL_HEIGHT: u16 = 25;
    pub(super) const CELL_WIDTH: u16 = 26;
    pub(super) const LIGATURES: u16 = 27;
    pub(super) const AMBIGUOUS: u16 = 28;
    pub(super) const OPTION_AS_META: u16 = 29;
    pub(super) const HIDE_WHILE_TYPING: u16 = 30;
    pub(super) const REMOTE_PORT: u16 = 31;
    pub(super) const REMOTE_BIND: u16 = 32;
    pub(super) const REMOTE_HOSTS: u16 = 33;
    pub(super) const FONT_FEATURES: u16 = 34;
    pub(super) const CONTROL_SCOPE: u16 = 35;
    pub(super) const CHANGE: u16 = 64;
}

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
        let name = str::from_utf8(name).ok()?.to_owned();
        if !names.contains(&name) {
            names.push(name);
        }
        rest = tail;
    }
    Some((names, rest))
}

fn features(bytes: &[u8]) -> Option<Vec<FontFeature>> {
    let (stored, []) = bytes.as_chunks::<6>() else {
        return None;
    };
    if stored.len() > FEATURES {
        return None;
    }
    let mut features: Vec<FontFeature> = Vec::with_capacity(stored.len());
    for &[first, second, third, fourth, low, high] in stored {
        let feature = FontFeature::new(
            [first, second, third, fourth],
            u16::from_le_bytes([low, high]),
        )?;
        if features.iter().all(|kept| kept.tag != feature.tag) {
            features.push(feature);
        }
    }
    Some(features)
}

fn arguments(bytes: &[u8]) -> Option<Vec<String>> {
    let (&count, mut rest) = bytes.split_first()?;
    if usize::from(count) > ARGUMENTS {
        return None;
    }
    let mut arguments = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        let (&length, tail) = rest.split_first()?;
        let (argument, tail) = tail.split_at_checked(usize::from(length))?;
        arguments.push(str::from_utf8(argument).ok()?.to_owned());
        rest = tail;
    }
    rest.is_empty().then_some(arguments)
}

fn field(bytes: &[u8]) -> Option<(String, &[u8])> {
    let (&length, rest) = bytes.split_first()?;
    let (text, rest) = rest.split_at_checked(usize::from(length))?;
    let text = str::from_utf8(text)
        .ok()
        .filter(|text| HOST_BYTES.contains(&text.len()))?;
    Some((text.to_owned(), rest))
}

fn hosts(bytes: &[u8]) -> Option<Vec<Host>> {
    let (&count, mut rest) = bytes.split_first()?;
    if usize::from(count) > HOSTS {
        return None;
    }
    let mut hosts: Vec<Host> = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        let (name, tail) = field(rest)?;
        let (address, tail) = field(tail)?;
        split_host(&address).ok()?;
        if hosts.iter().all(|kept| kept.name != name) {
            hosts.push(Host { name, address });
        }
        rest = tail;
    }
    rest.is_empty().then_some(hosts)
}

fn change(value: &[u8]) -> Option<Change> {
    let (&length, rest) = value.split_first()?;
    let (key, before) = rest.split_at_checked(usize::from(length))?;
    Some(Change {
        key: str::from_utf8(key)
            .ok()
            .filter(|key| !key.is_empty())?
            .to_owned(),
        before: str::from_utf8(before).ok()?.to_owned(),
    })
}

fn record(bytes: &mut Vec<u8>, id: u16, write: impl FnOnce(&mut Vec<u8>)) {
    bytes.extend_from_slice(&id.to_le_bytes());
    let start = bytes.len() + 4;
    bytes.extend_from_slice(&[0; 4]);
    write(bytes);
    let length = (bytes.len() - start) as u32;
    bytes[start - 4..start].copy_from_slice(&length.to_le_bytes());
}

fn next(bytes: &[u8]) -> Option<(u16, &[u8], &[u8])> {
    let (id, rest) = bytes.split_first_chunk::<2>()?;
    let (length, rest) = rest.split_first_chunk::<4>()?;
    let (value, rest) = rest.split_at_checked(u32::from_le_bytes(*length) as usize)?;
    Some((u16::from_le_bytes(*id), value, rest))
}

fn fixed<const N: usize>(value: &[u8]) -> Option<[u8; N]> {
    value.try_into().ok()
}

fn pick<T: Copy>(byte: u8, values: &[T]) -> Option<T> {
    values.get(usize::from(byte)).copied()
}

fn adjustment(value: &[u8]) -> Option<i8> {
    fixed(value)
        .map(i8::from_le_bytes)
        .filter(|pixels| CELL.contains(&i64::from(*pixels)))
}

fn address(value: &[u8]) -> Option<IpAddr> {
    fixed::<4>(value)
        .map(IpAddr::from)
        .or_else(|| fixed::<16>(value).map(IpAddr::from))
}

fn update<T>(field: &mut T, value: Option<T>) {
    if let Some(value) = value {
        *field = value;
    }
}

fn rgbs<const N: usize>(bytes: &[u8]) -> [Rgb; N] {
    let chunks = bytes.as_chunks::<3>().0;
    std::array::from_fn(|index| {
        let [r, g, b] = chunks[index];
        Rgb::new(r, g, b)
    })
}

fn named(name: &[u8]) -> Option<Action> {
    Action::ALL
        .into_iter()
        .find(|action| action.name().as_bytes() == name)
}

fn claim(keys: &mut Keys, action: Action, shortcut: Option<Shortcut>) {
    keys.set(action, shortcut);
    if keys.holder(action).is_some() {
        keys.set(action, None);
    }
}

struct Stored {
    shortcuts: Keys,
    read: [bool; ACTIONS],
}

impl Stored {
    fn new() -> Stored {
        Stored {
            shortcuts: Keys([None; ACTIONS]),
            read: [false; ACTIONS],
        }
    }

    fn take(&mut self, action: Action, pair: [u8; 2]) {
        let shortcut = decoded(pair);
        if shortcut.is_some() || pair == [0, 0] {
            self.shortcuts.set(action, shortcut);
            self.read[action as usize] = true;
        }
    }

    fn settle(&self) -> Keys {
        let base = Config::upgraded().keys;
        let mut keys = Keys([None; ACTIONS]);
        for action in Action::ALL {
            if self.read[action as usize] {
                claim(&mut keys, action, self.shortcuts.get(action));
            }
        }
        for action in Action::ALL {
            if !self.read[action as usize] {
                claim(&mut keys, action, base.get(action));
            }
        }
        keys
    }
}

fn records(mut bytes: &[u8]) -> Config {
    let mut config = Config::upgraded();
    let mut stored = Stored::new();
    while let Some((id, value, rest)) = next(bytes) {
        bytes = rest;
        match id {
            id::LANGUAGE => update(
                &mut config.language,
                fixed(value).and_then(|[byte]| pick(byte, &Language::ALL)),
            ),
            id::CONTROL => update(
                &mut config.control,
                fixed(value).and_then(|[byte]| pick(byte, &[false, true])),
            ),
            id::CLIPBOARD_READ => update(
                &mut config.clipboard_read,
                fixed(value).and_then(|[byte]| pick(byte, &[false, true])),
            ),
            id::FONT_FAMILY => update(
                &mut config.font_family,
                str::from_utf8(value)
                    .ok()
                    .filter(|family| !family.is_empty())
                    .map(str::to_owned),
            ),
            id::FONT_FALLBACK => update(
                &mut config.font_fallback,
                fallback(value).and_then(|(names, rest)| rest.is_empty().then_some(names)),
            ),
            id::FONT_SIZE => update(
                &mut config.font_size,
                fixed(value)
                    .map(f64::from_le_bytes)
                    .filter(|size| FONT_SIZE.contains(size)),
            ),
            id::COLUMNS => update(
                &mut config.columns,
                fixed(value)
                    .map(u16::from_le_bytes)
                    .filter(|columns| COLUMNS.contains(&i64::from(*columns))),
            ),
            id::LINES => update(
                &mut config.lines,
                fixed(value)
                    .map(u16::from_le_bytes)
                    .filter(|lines| LINES.contains(&i64::from(*lines))),
            ),
            id::PADDING => update(
                &mut config.padding,
                fixed(value)
                    .map(f64::from_le_bytes)
                    .filter(|padding| PADDING.contains(padding)),
            ),
            id::SCROLLBACK => update(
                &mut config.scrollback,
                fixed(value)
                    .map(u32::from_le_bytes)
                    .filter(|lines| SCROLLBACK.contains(&i64::from(*lines))),
            ),
            id::FOREGROUND => update(
                &mut config.foreground,
                fixed(value).map(|[r, g, b]| Rgb::new(r, g, b)),
            ),
            id::BACKGROUND => update(
                &mut config.background,
                fixed(value).map(|[r, g, b]| Rgb::new(r, g, b)),
            ),
            id::CURSOR => update(
                &mut config.cursor,
                fixed(value).map(|[r, g, b]| Rgb::new(r, g, b)),
            ),
            id::ANSI => update(
                &mut config.ansi,
                fixed::<48>(value).map(|bytes| rgbs(&bytes)),
            ),
            id::OPTION_AS_META => update(
                &mut config.option_as_meta,
                fixed(value).and_then(|[byte]| pick(byte, &Meta::ALL)),
            ),
            id::CURSOR_SHAPE => update(
                &mut config.cursor_shape,
                fixed(value).and_then(|[byte]| pick(byte, &CursorShape::ALL)),
            ),
            id::CURSOR_BLINK => update(
                &mut config.cursor_blink,
                fixed(value).and_then(|[byte]| pick(byte, &[false, true])),
            ),
            id::PROGRAM => update(
                &mut config.program,
                str::from_utf8(value).ok().map(str::to_owned),
            ),
            id::ARGUMENTS => update(&mut config.arguments, arguments(value)),
            id::DIRECTORY => update(
                &mut config.directory,
                str::from_utf8(value).ok().map(str::to_owned),
            ),
            id::SELECTION_BACKGROUND => update(
                &mut config.selection_background,
                fixed(value).map(|[r, g, b]| Rgb::new(r, g, b)),
            ),
            id::SELECTION_FOREGROUND => update(
                &mut config.selection_foreground,
                match value {
                    [] => Some(None),
                    &[r, g, b] => Some(Some(Rgb::new(r, g, b))),
                    _ => None,
                },
            ),
            id::HIDE_WHILE_TYPING => update(
                &mut config.mouse.hide_while_typing,
                fixed(value).and_then(|[byte]| pick(byte, &[false, true])),
            ),
            id::SHORTCUT => {
                if let Some((pair, name)) = value.split_first_chunk::<2>()
                    && let Some(action) = named(name)
                {
                    stored.take(action, *pair);
                }
            }
            id::HOLD => update(
                &mut config.hold,
                fixed(value).and_then(|[byte]| pick(byte, &Hold::ALL)),
            ),
            id::CELL_HEIGHT => update(&mut config.cell_height, adjustment(value)),
            id::CELL_WIDTH => update(&mut config.cell_width, adjustment(value)),
            id::LIGATURES => update(
                &mut config.ligatures,
                fixed(value).and_then(|[byte]| pick(byte, &Ligatures::ALL)),
            ),
            id::PASTE_CONFIRM => update(
                &mut config.paste.confirm,
                fixed(value).and_then(|[byte]| pick(byte, &[false, true])),
            ),
            id::AMBIGUOUS => update(
                &mut config.ambiguous,
                fixed(value).and_then(|[byte]| pick(byte, &Ambiguous::ALL)),
            ),
            id::REMOTE_PORT => update(
                &mut config.remote.port,
                fixed(value)
                    .map(u16::from_le_bytes)
                    .filter(|port| PORT.contains(&i64::from(*port))),
            ),
            id::REMOTE_BIND => update(&mut config.remote.bind, address(value)),
            id::REMOTE_HOSTS => update(&mut config.remote.hosts, hosts(value)),
            id::FONT_FEATURES => update(&mut config.font_features, features(value)),
            id::CONTROL_SCOPE => update(
                &mut config.control_scope,
                fixed(value).and_then(|[byte]| pick(byte, &Scope::ALL)),
            ),
            id::CHANGE => {
                if let Some(change) = change(value)
                    && !config.changes.iter().any(|kept| kept.key == change.key)
                {
                    config.changes.push(change);
                }
            }
            _ => {}
        }
    }
    config.keys = stored.settle();
    config
}

fn released(bytes: &[u8]) -> Option<Config> {
    let (magic, rest) = bytes.split_first_chunk::<8>()?;
    let (names, switches): (&[&str], usize) = match magic {
        b"DARTEL\x00\x04" => (&FIRST_ACTIONS, 0),
        b"DARTEL\x00\x0b" => (&RELEASED_ACTIONS[..32], 2),
        b"DARTEL\x00\x0d" => (&RELEASED_ACTIONS, 3),
        _ => return None,
    };
    let (font_size, rest) = rest.split_first_chunk::<8>()?;
    let (padding, rest) = rest.split_first_chunk::<8>()?;
    let (columns, rest) = rest.split_first_chunk::<2>()?;
    let (lines, rest) = rest.split_first_chunk::<2>()?;
    let (scrollback, rest) = rest.split_first_chunk::<4>()?;
    let (colors, rest) = rest.split_first_chunk::<57>()?;
    let (codes, rest) = rest.split_at_checked(2 * names.len())?;
    let (switches, rest) = rest.split_at_checked(switches)?;
    let (font_fallback, family) = fallback(rest)?;
    let pairs = codes.as_chunks::<2>().0;
    let mut stored = Stored::new();
    for (index, (name, pair)) in names.iter().zip(pairs).enumerate() {
        if *pair != [0, 0] && (pairs[..index].contains(pair) || decoded(*pair).is_none()) {
            return None;
        }
        if let Some(action) = named(name.as_bytes()) {
            stored.take(action, *pair);
        }
    }
    let base = Config::upgraded();
    let [foreground, background, cursor, ansi @ ..] = rgbs::<19>(colors);
    let config = Config {
        language: switches
            .first()
            .map_or(Some(base.language), |&byte| pick(byte, &Language::ALL))?,
        control: switches
            .get(1)
            .map_or(Some(base.control), |&byte| pick(byte, &[false, true]))?,
        control_scope: base.control_scope,
        clipboard_read: switches.get(2).map_or(Some(base.clipboard_read), |&byte| {
            pick(byte, &[false, true])
        })?,
        paste: base.paste,
        option_as_meta: base.option_as_meta,
        font_family: match str::from_utf8(family).ok()? {
            "" => base.font_family,
            family => family.to_owned(),
        },
        font_fallback,
        font_size: f64::from_le_bytes(*font_size),
        columns: u16::from_le_bytes(*columns),
        lines: u16::from_le_bytes(*lines),
        padding: f64::from_le_bytes(*padding),
        scrollback: u32::from_le_bytes(*scrollback),
        program: base.program,
        arguments: base.arguments,
        directory: base.directory,
        cell_height: base.cell_height,
        cell_width: base.cell_width,
        ligatures: base.ligatures,
        font_features: base.font_features,
        ambiguous: base.ambiguous,
        hold: base.hold,
        foreground,
        background,
        cursor,
        ansi,
        cursor_shape: base.cursor_shape,
        cursor_blink: base.cursor_blink,
        selection_background: base.selection_background,
        selection_foreground: base.selection_foreground,
        mouse: base.mouse,
        remote: base.remote,
        keys: stored.settle(),
        changes: Vec::new(),
    };
    (FONT_SIZE.contains(&config.font_size)
        && PADDING.contains(&config.padding)
        && COLUMNS.contains(&i64::from(config.columns))
        && LINES.contains(&i64::from(config.lines))
        && SCROLLBACK.contains(&i64::from(config.scrollback)))
    .then_some(config)
}

pub(crate) fn outdated(bytes: &[u8]) -> bool {
    !bytes.starts_with(HEADER)
}

impl Config {
    #[must_use]
    pub fn upgraded() -> Config {
        Config {
            cursor_shape: CursorShape::Block,
            cursor_blink: false,
            selection_background: SELECTION,
            selection_foreground: None,
            hold: Hold::Never,
            mouse: Mouse {
                hide_while_typing: false,
            },
            paste: Paste { confirm: false },
            ..Config::default()
        }
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = HEADER.to_vec();
        record(&mut bytes, id::LANGUAGE, |value| {
            value.push(self.language as u8);
        });
        record(&mut bytes, id::CONTROL, |value| {
            value.push(u8::from(self.control));
        });
        record(&mut bytes, id::CLIPBOARD_READ, |value| {
            value.push(u8::from(self.clipboard_read));
        });
        record(&mut bytes, id::FONT_FAMILY, |value| {
            value.extend_from_slice(self.font_family.as_bytes());
        });
        record(&mut bytes, id::FONT_FALLBACK, |value| {
            value.push(self.font_fallback.len() as u8);
            for name in &self.font_fallback {
                value.push(name.len() as u8);
                value.extend_from_slice(name.as_bytes());
            }
        });
        record(&mut bytes, id::FONT_SIZE, |value| {
            value.extend_from_slice(&self.font_size.to_le_bytes());
        });
        record(&mut bytes, id::COLUMNS, |value| {
            value.extend_from_slice(&self.columns.to_le_bytes());
        });
        record(&mut bytes, id::LINES, |value| {
            value.extend_from_slice(&self.lines.to_le_bytes());
        });
        record(&mut bytes, id::PADDING, |value| {
            value.extend_from_slice(&self.padding.to_le_bytes());
        });
        record(&mut bytes, id::SCROLLBACK, |value| {
            value.extend_from_slice(&self.scrollback.to_le_bytes());
        });
        for (number, rgb) in [
            (id::FOREGROUND, self.foreground),
            (id::BACKGROUND, self.background),
            (id::CURSOR, self.cursor),
        ] {
            record(&mut bytes, number, |value| {
                value.extend_from_slice(&[rgb.r, rgb.g, rgb.b]);
            });
        }
        record(&mut bytes, id::ANSI, |value| {
            for rgb in &self.ansi {
                value.extend_from_slice(&[rgb.r, rgb.g, rgb.b]);
            }
        });
        record(&mut bytes, id::OPTION_AS_META, |value| {
            value.push(self.option_as_meta as u8);
        });
        record(&mut bytes, id::CURSOR_SHAPE, |value| {
            value.push(self.cursor_shape as u8);
        });
        record(&mut bytes, id::CURSOR_BLINK, |value| {
            value.push(u8::from(self.cursor_blink));
        });
        record(&mut bytes, id::SELECTION_BACKGROUND, |value| {
            value.extend_from_slice(&[
                self.selection_background.r,
                self.selection_background.g,
                self.selection_background.b,
            ]);
        });
        record(&mut bytes, id::SELECTION_FOREGROUND, |value| {
            if let Some(rgb) = self.selection_foreground {
                value.extend_from_slice(&[rgb.r, rgb.g, rgb.b]);
            }
        });
        record(&mut bytes, id::HIDE_WHILE_TYPING, |value| {
            value.push(u8::from(self.mouse.hide_while_typing));
        });
        for action in Action::ALL {
            record(&mut bytes, id::SHORTCUT, |value| {
                value.extend_from_slice(&code(self.keys.get(action)));
                value.extend_from_slice(action.name().as_bytes());
            });
        }
        record(&mut bytes, id::HOLD, |value| {
            value.push(self.hold as u8);
        });
        record(&mut bytes, id::PROGRAM, |value| {
            value.extend_from_slice(self.program.as_bytes());
        });
        record(&mut bytes, id::ARGUMENTS, |value| {
            value.push(self.arguments.len() as u8);
            for argument in &self.arguments {
                value.push(argument.len() as u8);
                value.extend_from_slice(argument.as_bytes());
            }
        });
        record(&mut bytes, id::DIRECTORY, |value| {
            value.extend_from_slice(self.directory.as_bytes());
        });
        record(&mut bytes, id::CELL_HEIGHT, |value| {
            value.extend_from_slice(&self.cell_height.to_le_bytes());
        });
        record(&mut bytes, id::CELL_WIDTH, |value| {
            value.extend_from_slice(&self.cell_width.to_le_bytes());
        });
        record(&mut bytes, id::LIGATURES, |value| {
            value.push(self.ligatures as u8);
        });
        record(&mut bytes, id::PASTE_CONFIRM, |value| {
            value.push(u8::from(self.paste.confirm));
        });
        record(&mut bytes, id::AMBIGUOUS, |value| {
            value.push(self.ambiguous as u8);
        });
        record(&mut bytes, id::REMOTE_PORT, |value| {
            value.extend_from_slice(&self.remote.port.to_le_bytes());
        });
        record(&mut bytes, id::REMOTE_BIND, |value| {
            match self.remote.bind {
                IpAddr::V4(address) => value.extend_from_slice(&address.octets()),
                IpAddr::V6(address) => value.extend_from_slice(&address.octets()),
            }
        });
        record(&mut bytes, id::REMOTE_HOSTS, |value| {
            value.push(self.remote.hosts.len() as u8);
            for host in &self.remote.hosts {
                for text in [&host.name, &host.address] {
                    value.push(text.len() as u8);
                    value.extend_from_slice(text.as_bytes());
                }
            }
        });
        record(&mut bytes, id::FONT_FEATURES, |value| {
            for feature in &self.font_features {
                value.extend_from_slice(&feature.tag);
                value.extend_from_slice(&feature.value.to_le_bytes());
            }
        });
        record(&mut bytes, id::CONTROL_SCOPE, |value| {
            value.push(self.control_scope as u8);
        });
        for change in &self.changes {
            if let Ok(length) = u8::try_from(change.key.len()) {
                record(&mut bytes, id::CHANGE, |value| {
                    value.push(length);
                    value.extend_from_slice(change.key.as_bytes());
                    value.extend_from_slice(change.before.as_bytes());
                });
            }
        }
        bytes
    }

    #[must_use]
    pub fn decode(bytes: &[u8]) -> Option<Config> {
        match bytes.strip_prefix(HEADER) {
            Some(rest) => Some(records(rest)),
            None => released(bytes),
        }
    }
}
