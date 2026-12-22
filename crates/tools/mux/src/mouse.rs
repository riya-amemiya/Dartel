use dartel_term::Modes;

use crate::layout::Rect;

const START: &[u8] = b"\x1b[<";
const LONGEST: usize = 32;
const BUTTON: u8 = 3;
const MOTION: u8 = 32;
const WHEEL: u8 = 64;
const EXTRA: u8 = 128;
const LEGACY_CELLS: u16 = 223;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mouse {
    pub code: u8,
    pub x: u16,
    pub y: u16,
    pub released: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Press,
    Release,
    Drag,
    Move,
    Wheel(isize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading {
    Event(Option<Mouse>, usize),
    Partial,
    Other,
}

fn event(params: &[u8], released: bool) -> Option<Mouse> {
    let mut fields = params.split(|&byte| byte == b';').map(|field| {
        std::str::from_utf8(field)
            .ok()
            .and_then(|field| field.parse::<u16>().ok())
    });
    let mut next = || fields.next().flatten();
    let code = u8::try_from(next()?).ok()?;
    let x = next()?.checked_sub(1)?;
    let y = next()?.checked_sub(1)?;
    fields.next().is_none().then_some(Mouse {
        code,
        x,
        y,
        released,
    })
}

#[must_use]
pub fn read(bytes: &[u8]) -> Reading {
    let Some(body) = bytes.strip_prefix(START) else {
        return Reading::Other;
    };
    let end = body
        .iter()
        .position(|byte| !matches!(byte, b'0'..=b'9' | b';'));
    match end.map(|end| (end, body[end])) {
        Some((end, last @ (b'M' | b'm'))) => {
            Reading::Event(event(&body[..end], last == b'm'), START.len() + end + 1)
        }
        None if body.len() < LONGEST => Reading::Partial,
        _ => Reading::Other,
    }
}

impl Mouse {
    #[must_use]
    pub fn act(self) -> Act {
        let button = self.code & BUTTON;
        if self.code & (WHEEL | EXTRA) == WHEEL {
            Act::Wheel(match button {
                0 => 1,
                1 => -1,
                _ => 0,
            })
        } else if self.code & MOTION != 0 {
            if button == BUTTON {
                Act::Move
            } else {
                Act::Drag
            }
        } else if self.released {
            Act::Release
        } else {
            Act::Press
        }
    }

    #[must_use]
    pub fn left(self) -> bool {
        self.code & (BUTTON | WHEEL | EXTRA) == 0
    }

    #[must_use]
    pub fn wanted(self, modes: Modes) -> bool {
        match self.act() {
            Act::Press | Act::Release | Act::Wheel(_) => modes.contains(Modes::ANY_MOUSE),
            Act::Drag => modes.contains(Modes::MOUSE_DRAG) || modes.contains(Modes::MOUSE_MOTION),
            Act::Move => modes.contains(Modes::MOUSE_MOTION),
        }
    }

    #[must_use]
    pub fn report(self, area: Rect, modes: Modes) -> Option<Vec<u8>> {
        if !self.wanted(modes) {
            return None;
        }
        let within = |at: u16, start: u16, length: u16| {
            at.saturating_sub(start).min(length.saturating_sub(1))
        };
        let column = within(self.x, area.x, area.cols);
        let line = within(self.y, area.y, area.lines);
        if modes.contains(Modes::MOUSE_SGR) {
            return Some(
                format!(
                    "\x1b[<{};{};{}{}",
                    self.code,
                    u32::from(column) + 1,
                    u32::from(line) + 1,
                    if self.released { 'm' } else { 'M' }
                )
                .into_bytes(),
            );
        }
        let code = if self.released {
            self.code | BUTTON
        } else {
            self.code
        };
        (column < LEGACY_CELLS && line < LEGACY_CELLS)
            .then(|| code.checked_add(32))
            .flatten()
            .map(|code| vec![0x1b, b'[', b'M', code, 33 + column as u8, 33 + line as u8])
    }
}
