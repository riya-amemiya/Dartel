use std::mem;
use std::ops::RangeInclusive;
use std::time::{Duration, Instant};

use crate::layout::{Direction, Side};
use crate::mouse::{self, Mouse, Reading};

pub const REPEAT: Duration = Duration::from_millis(500);

const ESCAPE: u8 = 0x1b;
const PREFIX: u8 = 0x02;
const PREFIX_CODE: u32 = 0x62;
const SHIFT: u32 = 1;
const ALT: u32 = 2;
const CONTROL: u32 = 4;
const STEP: u16 = 1;
const STRIDE: u16 = 5;
const LOCKS: u32 = 0b1100_0000;
const RELEASE: u32 = 3;
const MODIFIER_KEYS: RangeInclusive<u32> = 57441..=57452;
const PASTE_START: &[u8] = b"200";
const PASTE_END: &[u8] = b"201";

const SHIFTED: [(char, char); 21] = [
    ('1', '!'),
    ('2', '@'),
    ('3', '#'),
    ('4', '$'),
    ('5', '%'),
    ('6', '^'),
    ('7', '&'),
    ('8', '*'),
    ('9', '('),
    ('0', ')'),
    ('-', '_'),
    ('=', '+'),
    ('[', '{'),
    (']', '}'),
    ('\\', '|'),
    (';', ':'),
    ('\'', '"'),
    (',', '<'),
    ('.', '>'),
    ('/', '?'),
    ('`', '~'),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scroll {
    Lines(isize),
    Pages(isize),
    Top,
    Bottom,
    Leave,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Send(Vec<u8>),
    Detach,
    NewWindow,
    NextWindow,
    PreviousWindow,
    Window(usize),
    Split(Side),
    NextPane,
    Move(Direction),
    Resize(Direction, u16),
    ClosePane,
    Scroll(Scroll),
    Mouse(Mouse),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Normal,
    Prefix,
    Scroll,
}

#[derive(Clone, Debug, Default)]
pub struct Keys {
    mode: Mode,
    pasting: bool,
    partial: Vec<u8>,
    repeat: Option<Instant>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    Char(char),
    Escape,
    Arrow(Direction),
    Stretch(Direction, u16),
    PageUp,
    PageDown,
    Other,
    Ignored,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Kitty {
    code: u32,
    shifted: Option<u32>,
    modifiers: u32,
    event: u32,
    text: Option<char>,
}

fn send(commands: &mut Vec<Command>, bytes: &[u8]) {
    if bytes.is_empty() {
        return;
    }
    if let Some(Command::Send(last)) = commands.last_mut() {
        last.extend_from_slice(bytes);
    } else {
        commands.push(Command::Send(bytes.to_vec()));
    }
}

fn csi(bytes: &[u8]) -> Option<(&[u8], u8, usize)> {
    let body = bytes.strip_prefix(b"\x1b[")?;
    let end = body.iter().position(|byte| (0x40..=0x7e).contains(byte))?;
    Some((&body[..end], body[end], end + 3))
}

fn number(field: &[u8]) -> Option<u32> {
    if field.is_empty() || !field.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(field).ok()?.parse().ok()
}

fn kitty(params: &[u8]) -> Option<Kitty> {
    let mut fields = params.split(|&byte| byte == b';');
    let mut key = fields.next()?.split(|&byte| byte == b':');
    let code = number(key.next()?)?;
    let shifted = key.next().and_then(number);
    let (mods, event) = fields.next().map_or((1, 1), |field| {
        let mut parts = field.split(|&byte| byte == b':');
        (
            parts.next().and_then(number).unwrap_or(1),
            parts.next().and_then(number).unwrap_or(1),
        )
    });
    let text = fields
        .next()
        .and_then(|field| field.split(|&byte| byte == b':').next())
        .and_then(number)
        .and_then(char::from_u32);
    Some(Kitty {
        code,
        shifted,
        modifiers: mods.saturating_sub(1) & !LOCKS,
        event,
        text,
    })
}

fn shifted(c: char) -> Option<char> {
    if c.is_ascii_lowercase() {
        return Some(c.to_ascii_uppercase());
    }
    SHIFTED
        .iter()
        .find(|(plain, _)| *plain == c)
        .map(|(_, shifted)| *shifted)
}

fn typed(key: Kitty) -> Key {
    if key.event == RELEASE || MODIFIER_KEYS.contains(&key.code) {
        return Key::Ignored;
    }
    let c = match key.modifiers {
        0 => key.text.or_else(|| char::from_u32(key.code)),
        SHIFT => key
            .text
            .or_else(|| key.shifted.and_then(char::from_u32))
            .or_else(|| char::from_u32(key.code).and_then(shifted)),
        CONTROL => char::from_u32(key.code)
            .filter(char::is_ascii_lowercase)
            .map(|c| char::from(c as u8 & 0x1f)),
        _ => None,
    };
    match c {
        Some('\u{1b}') => Key::Escape,
        Some(c) => Key::Char(c),
        None => Key::Other,
    }
}

fn direction(last: u8) -> Option<Direction> {
    match last {
        b'A' => Some(Direction::Up),
        b'B' => Some(Direction::Down),
        b'C' => Some(Direction::Right),
        b'D' => Some(Direction::Left),
        _ => None,
    }
}

fn arrow(direction: Direction, params: &[u8]) -> Key {
    if params.is_empty() {
        return Key::Arrow(direction);
    }
    match kitty(params).filter(|key| key.code == 1) {
        Some(key) if key.event == RELEASE => Key::Ignored,
        Some(key) => match key.modifiers {
            0 => Key::Arrow(direction),
            CONTROL => Key::Stretch(direction, STEP),
            ALT => Key::Stretch(direction, STRIDE),
            _ => Key::Other,
        },
        None => Key::Other,
    }
}

fn sequence(bytes: &[u8]) -> (Key, usize) {
    if let Some((params, last, length)) = csi(bytes) {
        if let Some(direction) = direction(last) {
            return (arrow(direction, params), length);
        }
        let key = match last {
            b'~' if params == b"5" => Key::PageUp,
            b'~' if params == b"6" => Key::PageDown,
            b'u' => kitty(params).map_or(Key::Other, typed),
            _ => Key::Other,
        };
        return (key, length);
    }
    match bytes {
        [ESCAPE, b'[', ..] => (Key::Other, bytes.len()),
        [ESCAPE, b'O', last, ..] => (direction(*last).map_or(Key::Other, Key::Arrow), 3),
        _ => (Key::Escape, 1),
    }
}

fn key(bytes: &[u8]) -> (Key, usize) {
    let Some(&first) = bytes.first() else {
        return (Key::Ignored, 0);
    };
    if first == ESCAPE {
        return sequence(bytes);
    }
    let length = match first {
        0xf0.. => 4,
        0xe0.. => 3,
        0xc0.. => 2,
        _ => 1,
    }
    .min(bytes.len());
    match std::str::from_utf8(&bytes[..length])
        .ok()
        .and_then(|text| text.chars().next())
    {
        Some(c) => (Key::Char(c), length),
        None => (Key::Other, 1),
    }
}

fn prefix_key(params: &[u8]) -> Option<Kitty> {
    kitty(params).filter(|key| key.code == PREFIX_CODE && key.modifiers == CONTROL)
}

impl Keys {
    #[must_use]
    pub fn scrolling(&self) -> bool {
        self.mode == Mode::Scroll
    }

    pub fn leave(&mut self) {
        self.mode = Mode::Normal;
    }

    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Command> {
        self.feed_at(bytes, Instant::now())
    }

    pub fn feed_at(&mut self, bytes: &[u8], now: Instant) -> Vec<Command> {
        let mut input = mem::take(&mut self.partial);
        input.extend_from_slice(bytes);
        let mut commands = Vec::new();
        let mut rest = input.as_slice();
        while !rest.is_empty() {
            rest = match mouse::read(rest) {
                Reading::Event(mouse, length) if !self.pasting => {
                    commands.extend(mouse.map(Command::Mouse));
                    &rest[length..]
                }
                Reading::Partial if !self.pasting => {
                    self.partial = rest.to_vec();
                    &[]
                }
                _ => match self.mode {
                    Mode::Normal => match self.again(rest, now, &mut commands) {
                        Some(length) => &rest[length..],
                        None => self.normal(rest, &mut commands),
                    },
                    Mode::Prefix => self.prefix(rest, now, &mut commands),
                    Mode::Scroll => self.scroll(rest, &mut commands),
                },
            };
        }
        commands
    }

    fn again(&mut self, bytes: &[u8], now: Instant, commands: &mut Vec<Command>) -> Option<usize> {
        let until = self.repeat.take().filter(|until| now <= *until)?;
        let (key, length) = key(bytes);
        self.repeat = match key {
            Key::Ignored => Some(until),
            Key::Stretch(direction, cells) => {
                commands.push(Command::Resize(direction, cells));
                Some(now + REPEAT)
            }
            _ => return None,
        };
        Some(length)
    }

    fn normal<'a>(&mut self, bytes: &'a [u8], commands: &mut Vec<Command>) -> &'a [u8] {
        let mut index = 0;
        while index < bytes.len() {
            if !self.pasting && mouse::read(&bytes[index..]) != Reading::Other {
                send(commands, &bytes[..index]);
                return &bytes[index..];
            }
            if bytes[index] == ESCAPE
                && let Some((params, last, length)) = csi(&bytes[index..])
            {
                match last {
                    b'~' if params == PASTE_START => self.pasting = true,
                    b'~' if params == PASTE_END => self.pasting = false,
                    b'u' if !self.pasting => {
                        if let Some(key) = prefix_key(params) {
                            send(commands, &bytes[..index]);
                            if key.event != RELEASE {
                                self.mode = Mode::Prefix;
                            }
                            return &bytes[index + length..];
                        }
                    }
                    _ => {}
                }
                index += length;
            } else if bytes[index] == PREFIX && !self.pasting {
                send(commands, &bytes[..index]);
                self.mode = Mode::Prefix;
                return &bytes[index + 1..];
            } else {
                index += 1;
            }
        }
        send(commands, bytes);
        &[]
    }

    fn prefix<'a>(
        &mut self,
        bytes: &'a [u8],
        now: Instant,
        commands: &mut Vec<Command>,
    ) -> &'a [u8] {
        let (key, length) = key(bytes);
        let command = match key {
            Key::Ignored => return &bytes[length..],
            Key::Char('\u{2}') => {
                send(commands, &bytes[..length]);
                None
            }
            Key::Char('d') => Some(Command::Detach),
            Key::Char('c') => Some(Command::NewWindow),
            Key::Char('n') => Some(Command::NextWindow),
            Key::Char('p') => Some(Command::PreviousWindow),
            Key::Char(digit @ '0'..='9') => digit
                .to_digit(10)
                .map(|index| Command::Window(index as usize)),
            Key::Char('%') => Some(Command::Split(Side::Right)),
            Key::Char('"') => Some(Command::Split(Side::Below)),
            Key::Char('o') => Some(Command::NextPane),
            Key::Char('x') => Some(Command::ClosePane),
            Key::Arrow(direction) => Some(Command::Move(direction)),
            Key::Stretch(direction, cells) => {
                self.repeat = Some(now + REPEAT);
                Some(Command::Resize(direction, cells))
            }
            Key::Char('[') => {
                self.mode = Mode::Scroll;
                return &bytes[length..];
            }
            _ => None,
        };
        self.mode = Mode::Normal;
        if let Some(command) = command {
            commands.push(command);
        }
        &bytes[length..]
    }

    fn scroll<'a>(&mut self, bytes: &'a [u8], commands: &mut Vec<Command>) -> &'a [u8] {
        let (key, length) = key(bytes);
        let scroll = match key {
            Key::Char('q') | Key::Escape => Some(Scroll::Leave),
            Key::Char('k') | Key::Arrow(Direction::Up) => Some(Scroll::Lines(1)),
            Key::Char('j') | Key::Arrow(Direction::Down) => Some(Scroll::Lines(-1)),
            Key::Char('b' | '\u{2}') | Key::PageUp => Some(Scroll::Pages(1)),
            Key::Char('f' | ' ' | '\u{6}') | Key::PageDown => Some(Scroll::Pages(-1)),
            Key::Char('g') => Some(Scroll::Top),
            Key::Char('G') => Some(Scroll::Bottom),
            _ => None,
        };
        if scroll == Some(Scroll::Leave) {
            self.mode = Mode::Normal;
        }
        if let Some(scroll) = scroll {
            commands.push(Command::Scroll(scroll));
        }
        &bytes[length..]
    }
}
