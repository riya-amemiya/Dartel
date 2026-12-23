use std::fmt;
use std::ops::BitOr;
use std::str::FromStr;

use crate::ACTIONS;
use crate::from_toml::{closest, hint};

#[cfg(target_os = "macos")]
const PRIMARY: Modifiers = Modifiers::CMD;
#[cfg(not(target_os = "macos"))]
const PRIMARY: Modifiers = Modifiers(Modifiers::CTRL.0 | Modifiers::SHIFT.0);
#[cfg(target_os = "macos")]
const FULLSCREEN: Shortcut = Shortcut {
    modifiers: Modifiers(Modifiers::CMD.0 | Modifiers::CTRL.0),
    key: Key::Character('f'),
};
#[cfg(not(target_os = "macos"))]
const FULLSCREEN: Shortcut = primary(Key::Named(Named::F11));
#[cfg(target_os = "macos")]
const SPLIT_BELOW: Shortcut = Shortcut {
    modifiers: Modifiers(Modifiers::CMD.0 | Modifiers::SHIFT.0),
    key: Key::Character('d'),
};
#[cfg(not(target_os = "macos"))]
const SPLIT_BELOW: Shortcut = primary(Key::Character('e'));
#[cfg(target_os = "macos")]
const UNSUPPORTED: [Action; 0] = [];
#[cfg(not(target_os = "macos"))]
const UNSUPPORTED: [Action; 1] = [Action::SecureInput];

const ACTION_NAMES: [&str; ACTIONS] = [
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
    "fullscreen",
    "secure-input",
    "start-host",
    "stop-host",
    "split-right",
    "split-below",
    "focus-left",
    "focus-right",
    "focus-up",
    "focus-down",
    "enlarge-pane",
    "equalize-panes",
    "border-left",
    "border-right",
    "border-up",
    "border-down",
    "swap-left",
    "swap-right",
    "swap-up",
    "swap-down",
    "pane-to-new-tab",
    "pane-to-previous-tab",
    "pane-to-next-tab",
];
pub(crate) const MODIFIER_NAMES: [(&str, Modifiers); 4] = [
    ("cmd", Modifiers::CMD),
    ("ctrl", Modifiers::CTRL),
    ("shift", Modifiers::SHIFT),
    ("alt", Modifiers::ALT),
];
pub(crate) const KEY_NAMES: [(&str, Named); 27] = [
    ("up", Named::Up),
    ("down", Named::Down),
    ("left", Named::Left),
    ("right", Named::Right),
    ("pageup", Named::PageUp),
    ("pagedown", Named::PageDown),
    ("home", Named::Home),
    ("end", Named::End),
    ("enter", Named::Enter),
    ("tab", Named::Tab),
    ("escape", Named::Escape),
    ("space", Named::Space),
    ("backspace", Named::Backspace),
    ("delete", Named::Delete),
    ("insert", Named::Insert),
    ("f1", Named::F1),
    ("f2", Named::F2),
    ("f3", Named::F3),
    ("f4", Named::F4),
    ("f5", Named::F5),
    ("f6", Named::F6),
    ("f7", Named::F7),
    ("f8", Named::F8),
    ("f9", Named::F9),
    ("f10", Named::F10),
    ("f11", Named::F11),
    ("f12", Named::F12),
];
const TYPING: [Named; 6] = [
    Named::Enter,
    Named::Tab,
    Named::Space,
    Named::Backspace,
    Named::Delete,
    Named::Escape,
];
const HELD: Modifiers = Modifiers(Modifiers::CMD.0 | Modifiers::CTRL.0 | Modifiers::ALT.0);
const NAMED_BASE: u8 = 0x80;
const DEFAULT_KEYS: [Option<Shortcut>; ACTIONS] = [
    Some(primary(Key::Character('v'))),
    Some(primary(Key::Character('c'))),
    Some(primary(Key::Character('o'))),
    Some(primary(Key::Character('f'))),
    Some(primary(Key::Named(Named::Up))),
    Some(primary(Key::Named(Named::Down))),
    Some(primary(Key::Character('t'))),
    Some(primary(Key::Character('w'))),
    Some(primary(Key::Character('n'))),
    Some(primary(Key::Named(Named::Left))),
    Some(primary(Key::Named(Named::Right))),
    Some(primary(Key::Character('1'))),
    Some(primary(Key::Character('2'))),
    Some(primary(Key::Character('3'))),
    Some(primary(Key::Character('4'))),
    Some(primary(Key::Character('5'))),
    Some(primary(Key::Character('6'))),
    Some(primary(Key::Character('7'))),
    Some(primary(Key::Character('8'))),
    Some(primary(Key::Character('9'))),
    Some(primary(Key::Character('+'))),
    Some(primary(Key::Character('-'))),
    Some(primary(Key::Character('0'))),
    Some(primary(Key::Character('s'))),
    Some(primary(Key::Character('l'))),
    Some(Shortcut {
        modifiers: Modifiers::SHIFT,
        key: Key::Named(Named::PageUp),
    }),
    Some(Shortcut {
        modifiers: Modifiers::SHIFT,
        key: Key::Named(Named::PageDown),
    }),
    Some(primary(Key::Character('r'))),
    Some(primary(Key::Character(','))),
    Some(Shortcut {
        modifiers: Modifiers(PRIMARY.0 | Modifiers::SHIFT.0),
        key: Key::Character('p'),
    }),
    None,
    None,
    Some(Shortcut {
        modifiers: Modifiers(PRIMARY.0 | Modifiers::SHIFT.0),
        key: Key::Character('x'),
    }),
    Some(FULLSCREEN),
    None,
    None,
    None,
    Some(primary(Key::Character('d'))),
    Some(SPLIT_BELOW),
    Some(toward(Named::Left)),
    Some(toward(Named::Right)),
    Some(toward(Named::Up)),
    Some(toward(Named::Down)),
    Some(Shortcut {
        modifiers: Modifiers(PRIMARY.0 | Modifiers::SHIFT.0),
        key: Key::Named(Named::Enter),
    }),
    Some(border(Key::Character('+'))),
    Some(border(Key::Named(Named::Left))),
    Some(border(Key::Named(Named::Right))),
    Some(border(Key::Named(Named::Up))),
    Some(border(Key::Named(Named::Down))),
    Some(exchange(Named::Left)),
    Some(exchange(Named::Right)),
    Some(exchange(Named::Up)),
    Some(exchange(Named::Down)),
    None,
    None,
    None,
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Modifiers(u8);

impl Modifiers {
    pub const NONE: Modifiers = Modifiers(0);
    pub const CMD: Modifiers = Modifiers(1);
    pub const CTRL: Modifiers = Modifiers(2);
    pub const SHIFT: Modifiers = Modifiers(4);
    pub const ALT: Modifiers = Modifiers(8);

    #[must_use]
    pub const fn contains(self, other: Modifiers) -> bool {
        self.0 & other.0 == other.0
    }

    #[must_use]
    pub const fn count(self) -> u32 {
        self.0.count_ones()
    }
}

impl BitOr for Modifiers {
    type Output = Modifiers;

    fn bitor(self, other: Modifiers) -> Modifiers {
        Modifiers(self.0 | other.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Named {
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Home,
    End,
    Enter,
    Tab,
    Escape,
    Space,
    Backspace,
    Delete,
    Insert,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Character(char),
    Named(Named),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Shortcut {
    pub modifiers: Modifiers,
    pub key: Key,
}

impl fmt::Display for Shortcut {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (name, modifier) in MODIFIER_NAMES {
            if self.modifiers.contains(modifier) {
                write!(formatter, "{name}+")?;
            }
        }
        match self.key {
            Key::Character(character) => write!(formatter, "{character}"),
            Key::Named(named) => formatter.write_str(KEY_NAMES[named as usize].0),
        }
    }
}

impl From<Named> for Shortcut {
    fn from(named: Named) -> Shortcut {
        Shortcut {
            modifiers: Modifiers::NONE,
            key: Key::Named(named),
        }
    }
}

impl FromStr for Shortcut {
    type Err = String;

    fn from_str(text: &str) -> Result<Shortcut, String> {
        let shortcut = chord(text).map_err(|fault| match fault {
            Fault::Shape => format!("`{text}` is not a key such as ctrl+c"),
            Fault::Modifier(name) => format!(
                "`{name}` in `{text}` is not cmd, ctrl, shift, or alt{}",
                hint(closest(name, MODIFIER_NAMES.map(|(known, _)| known)))
            ),
            Fault::Key(name) => format!(
                "`{name}` is not the name of a key{}",
                hint(closest(name, KEY_NAMES.map(|(known, _)| known)))
            ),
        })?;
        Ok(match text.as_bytes() {
            [letter] if letter.is_ascii_uppercase() => Shortcut {
                modifiers: Modifiers::SHIFT,
                ..shortcut
            },
            _ => shortcut,
        })
    }
}

impl Shortcut {
    pub(crate) fn typing(self) -> bool {
        self.modifiers.0 & HELD.0 == 0
            && match self.key {
                Key::Character(_) => true,
                Key::Named(named) => TYPING.contains(&named),
            }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Paste,
    Copy,
    CopyOutput,
    Search,
    PreviousPrompt,
    NextPrompt,
    NewTab,
    CloseTab,
    NewWindow,
    PreviousTab,
    NextTab,
    Tab1,
    Tab2,
    Tab3,
    Tab4,
    Tab5,
    Tab6,
    Tab7,
    Tab8,
    Tab9,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    SaveSettings,
    LoadSettings,
    PageUp,
    PageDown,
    MouseReporting,
    Settings,
    CommandPalette,
    FilterOutput,
    RerunCommand,
    CopyMode,
    Fullscreen,
    SecureInput,
    StartHost,
    StopHost,
    SplitRight,
    SplitBelow,
    FocusLeft,
    FocusRight,
    FocusUp,
    FocusDown,
    EnlargePane,
    EqualizePanes,
    BorderLeft,
    BorderRight,
    BorderUp,
    BorderDown,
    SwapLeft,
    SwapRight,
    SwapUp,
    SwapDown,
    PaneToNewTab,
    PaneToPreviousTab,
    PaneToNextTab,
}

impl Action {
    pub const ALL: [Action; ACTIONS] = [
        Action::Paste,
        Action::Copy,
        Action::CopyOutput,
        Action::Search,
        Action::PreviousPrompt,
        Action::NextPrompt,
        Action::NewTab,
        Action::CloseTab,
        Action::NewWindow,
        Action::PreviousTab,
        Action::NextTab,
        Action::Tab1,
        Action::Tab2,
        Action::Tab3,
        Action::Tab4,
        Action::Tab5,
        Action::Tab6,
        Action::Tab7,
        Action::Tab8,
        Action::Tab9,
        Action::ZoomIn,
        Action::ZoomOut,
        Action::ZoomReset,
        Action::SaveSettings,
        Action::LoadSettings,
        Action::PageUp,
        Action::PageDown,
        Action::MouseReporting,
        Action::Settings,
        Action::CommandPalette,
        Action::FilterOutput,
        Action::RerunCommand,
        Action::CopyMode,
        Action::Fullscreen,
        Action::SecureInput,
        Action::StartHost,
        Action::StopHost,
        Action::SplitRight,
        Action::SplitBelow,
        Action::FocusLeft,
        Action::FocusRight,
        Action::FocusUp,
        Action::FocusDown,
        Action::EnlargePane,
        Action::EqualizePanes,
        Action::BorderLeft,
        Action::BorderRight,
        Action::BorderUp,
        Action::BorderDown,
        Action::SwapLeft,
        Action::SwapRight,
        Action::SwapUp,
        Action::SwapDown,
        Action::PaneToNewTab,
        Action::PaneToPreviousTab,
        Action::PaneToNextTab,
    ];

    #[must_use]
    pub fn name(self) -> &'static str {
        ACTION_NAMES[self as usize]
    }

    #[must_use]
    pub fn supported(self) -> bool {
        !UNSUPPORTED.contains(&self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keys(pub(crate) [Option<Shortcut>; ACTIONS]);

impl Default for Keys {
    fn default() -> Keys {
        Keys(DEFAULT_KEYS)
    }
}

impl Keys {
    #[must_use]
    pub fn get(&self, action: Action) -> Option<Shortcut> {
        self.0[action as usize]
    }

    pub fn set(&mut self, action: Action, shortcut: Option<Shortcut>) {
        self.0[action as usize] = shortcut;
    }

    pub(crate) fn holder(&self, action: Action) -> Option<Action> {
        let shortcut = self.get(action)?;
        Action::ALL
            .into_iter()
            .find(|other| *other != action && self.get(*other) == Some(shortcut))
    }
}

pub(crate) enum Fault<'t> {
    Shape,
    Modifier(&'t str),
    Key(&'t str),
}

const fn primary(key: Key) -> Shortcut {
    Shortcut {
        modifiers: PRIMARY,
        key,
    }
}

const fn toward(arrow: Named) -> Shortcut {
    Shortcut {
        modifiers: Modifiers(PRIMARY.0 | Modifiers::ALT.0),
        key: Key::Named(arrow),
    }
}

const fn border(key: Key) -> Shortcut {
    Shortcut {
        modifiers: Modifiers(PRIMARY.0 | Modifiers::CMD.0 | Modifiers::CTRL.0),
        key,
    }
}

const fn exchange(arrow: Named) -> Shortcut {
    Shortcut {
        modifiers: Modifiers(PRIMARY.0 | Modifiers::CMD.0 | Modifiers::SHIFT.0 | Modifiers::ALT.0),
        key: Key::Named(arrow),
    }
}

pub(crate) fn chord(text: &str) -> Result<Shortcut, Fault<'_>> {
    let (head, name) = match text.rsplit_once('+') {
        None => (None, text),
        Some(("", "")) => (None, "+"),
        Some((head, "")) => (Some(head.strip_suffix('+').ok_or(Fault::Shape)?), "+"),
        Some((head, name)) => (Some(head), name),
    };
    let modifiers = head.map_or(Ok(Modifiers::NONE), |head| {
        head.split('+')
            .try_fold(Modifiers::NONE, |modifiers, part| {
                MODIFIER_NAMES
                    .iter()
                    .find(|(modifier, _)| part.eq_ignore_ascii_case(modifier))
                    .map(|(_, modifier)| modifiers | *modifier)
                    .ok_or(Fault::Modifier(part))
            })
    })?;
    let mut characters = name.chars();
    let key = match (characters.next(), characters.next()) {
        (Some(character), None) if character.is_ascii_graphic() => {
            Key::Character(character.to_ascii_lowercase())
        }
        _ => KEY_NAMES
            .iter()
            .find(|(known, _)| name.eq_ignore_ascii_case(known))
            .map(|(_, named)| Key::Named(*named))
            .ok_or(Fault::Key(name))?,
    };
    Ok(Shortcut { modifiers, key })
}

pub(crate) fn code(shortcut: Option<Shortcut>) -> [u8; 2] {
    shortcut.map_or([0, 0], |shortcut| {
        [
            shortcut.modifiers.0,
            match shortcut.key {
                Key::Character(character) => character as u8,
                Key::Named(named) => NAMED_BASE + named as u8,
            },
        ]
    })
}

pub(crate) fn decoded([modifiers, key]: [u8; 2]) -> Option<Shortcut> {
    let key = match key {
        0x21..=0x7E if !key.is_ascii_uppercase() => Key::Character(char::from(key)),
        NAMED_BASE.. => Key::Named(KEY_NAMES.get(usize::from(key - NAMED_BASE))?.1),
        _ => return None,
    };
    (modifiers < 16).then_some(Shortcut {
        modifiers: Modifiers(modifiers),
        key,
    })
}
