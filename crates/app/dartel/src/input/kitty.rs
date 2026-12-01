use dartel_keys::{self as keys, ALT, Action, CTRL, Keypad, SHIFT, SUPER, Side, Stroke};
use winit::event::{ElementState, KeyEvent, Modifiers};
use winit::keyboard::{Key, KeyCode, KeyLocation, NamedKey, PhysicalKey};
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;

use super::meta;

const LAYOUT: [(KeyCode, char); 47] = [
    (KeyCode::KeyA, 'a'),
    (KeyCode::KeyB, 'b'),
    (KeyCode::KeyC, 'c'),
    (KeyCode::KeyD, 'd'),
    (KeyCode::KeyE, 'e'),
    (KeyCode::KeyF, 'f'),
    (KeyCode::KeyG, 'g'),
    (KeyCode::KeyH, 'h'),
    (KeyCode::KeyI, 'i'),
    (KeyCode::KeyJ, 'j'),
    (KeyCode::KeyK, 'k'),
    (KeyCode::KeyL, 'l'),
    (KeyCode::KeyM, 'm'),
    (KeyCode::KeyN, 'n'),
    (KeyCode::KeyO, 'o'),
    (KeyCode::KeyP, 'p'),
    (KeyCode::KeyQ, 'q'),
    (KeyCode::KeyR, 'r'),
    (KeyCode::KeyS, 's'),
    (KeyCode::KeyT, 't'),
    (KeyCode::KeyU, 'u'),
    (KeyCode::KeyV, 'v'),
    (KeyCode::KeyW, 'w'),
    (KeyCode::KeyX, 'x'),
    (KeyCode::KeyY, 'y'),
    (KeyCode::KeyZ, 'z'),
    (KeyCode::Digit0, '0'),
    (KeyCode::Digit1, '1'),
    (KeyCode::Digit2, '2'),
    (KeyCode::Digit3, '3'),
    (KeyCode::Digit4, '4'),
    (KeyCode::Digit5, '5'),
    (KeyCode::Digit6, '6'),
    (KeyCode::Digit7, '7'),
    (KeyCode::Digit8, '8'),
    (KeyCode::Digit9, '9'),
    (KeyCode::Minus, '-'),
    (KeyCode::Equal, '='),
    (KeyCode::BracketLeft, '['),
    (KeyCode::BracketRight, ']'),
    (KeyCode::Backslash, '\\'),
    (KeyCode::Semicolon, ';'),
    (KeyCode::Quote, '\''),
    (KeyCode::Comma, ','),
    (KeyCode::Period, '.'),
    (KeyCode::Slash, '/'),
    (KeyCode::Backquote, '`'),
];

fn single(text: &str) -> Option<char> {
    let mut chars = text.chars();
    chars.next().filter(|_| chars.next().is_none())
}

fn side(location: KeyLocation) -> Side {
    if location == KeyLocation::Right {
        Side::Right
    } else {
        Side::Left
    }
}

fn keypad(key: &Key) -> Option<Keypad> {
    Some(match key {
        Key::Named(NamedKey::Enter) => Keypad::Enter,
        Key::Named(NamedKey::ArrowLeft) => Keypad::Left,
        Key::Named(NamedKey::ArrowRight) => Keypad::Right,
        Key::Named(NamedKey::ArrowUp) => Keypad::Up,
        Key::Named(NamedKey::ArrowDown) => Keypad::Down,
        Key::Named(NamedKey::PageUp) => Keypad::PageUp,
        Key::Named(NamedKey::PageDown) => Keypad::PageDown,
        Key::Named(NamedKey::Home) => Keypad::Home,
        Key::Named(NamedKey::End) => Keypad::End,
        Key::Named(NamedKey::Insert) => Keypad::Insert,
        Key::Named(NamedKey::Delete) => Keypad::Delete,
        Key::Named(NamedKey::Clear) => Keypad::Begin,
        Key::Character(text) => match single(text)? {
            digit @ '0'..='9' => Keypad::Digit(digit as u8 - b'0'),
            '.' => Keypad::Decimal,
            '/' => Keypad::Divide,
            '*' => Keypad::Multiply,
            '-' => Keypad::Subtract,
            '+' => Keypad::Add,
            '=' => Keypad::Equal,
            ',' => Keypad::Separator,
            _ => return None,
        },
        _ => return None,
    })
}

fn function(key: NamedKey) -> Option<u8> {
    [
        NamedKey::F1,
        NamedKey::F2,
        NamedKey::F3,
        NamedKey::F4,
        NamedKey::F5,
        NamedKey::F6,
        NamedKey::F7,
        NamedKey::F8,
        NamedKey::F9,
        NamedKey::F10,
        NamedKey::F11,
        NamedKey::F12,
        NamedKey::F13,
        NamedKey::F14,
        NamedKey::F15,
        NamedKey::F16,
        NamedKey::F17,
        NamedKey::F18,
        NamedKey::F19,
        NamedKey::F20,
        NamedKey::F21,
        NamedKey::F22,
        NamedKey::F23,
        NamedKey::F24,
        NamedKey::F25,
        NamedKey::F26,
        NamedKey::F27,
        NamedKey::F28,
        NamedKey::F29,
        NamedKey::F30,
        NamedKey::F31,
        NamedKey::F32,
        NamedKey::F33,
        NamedKey::F34,
        NamedKey::F35,
    ]
    .iter()
    .position(|candidate| *candidate == key)
    .map(|index| index as u8 + 1)
}

fn identified(event: &KeyEvent) -> Option<keys::Key> {
    if event.location == KeyLocation::Numpad
        && let Some(key) = keypad(&event.logical_key)
    {
        return Some(keys::Key::Keypad(key));
    }
    Some(match &event.logical_key {
        Key::Named(NamedKey::Escape) => keys::Key::Escape,
        Key::Named(NamedKey::Enter) => keys::Key::Enter,
        Key::Named(NamedKey::Tab) => keys::Key::Tab,
        Key::Named(NamedKey::Backspace) => keys::Key::Backspace,
        Key::Named(NamedKey::Space) => keys::Key::Text(' '),
        Key::Named(NamedKey::Insert) => keys::Key::Insert,
        Key::Named(NamedKey::Delete) => keys::Key::Delete,
        Key::Named(NamedKey::ArrowLeft) => keys::Key::Left,
        Key::Named(NamedKey::ArrowRight) => keys::Key::Right,
        Key::Named(NamedKey::ArrowUp) => keys::Key::Up,
        Key::Named(NamedKey::ArrowDown) => keys::Key::Down,
        Key::Named(NamedKey::PageUp) => keys::Key::PageUp,
        Key::Named(NamedKey::PageDown) => keys::Key::PageDown,
        Key::Named(NamedKey::Home) => keys::Key::Home,
        Key::Named(NamedKey::End) => keys::Key::End,
        Key::Named(NamedKey::CapsLock) => keys::Key::CapsLock,
        Key::Named(NamedKey::ScrollLock) => keys::Key::ScrollLock,
        Key::Named(NamedKey::NumLock) => keys::Key::NumLock,
        Key::Named(NamedKey::PrintScreen) => keys::Key::PrintScreen,
        Key::Named(NamedKey::Pause) => keys::Key::Pause,
        Key::Named(NamedKey::ContextMenu) => keys::Key::Menu,
        Key::Named(NamedKey::Shift) => keys::Key::Shift(side(event.location)),
        Key::Named(NamedKey::Control) => keys::Key::Control(side(event.location)),
        Key::Named(NamedKey::Alt) => keys::Key::Alt(side(event.location)),
        Key::Named(NamedKey::Super) => keys::Key::Super(side(event.location)),
        Key::Named(key) => keys::Key::F(function(*key)?),
        Key::Character(_) => match event.key_without_modifiers() {
            Key::Character(text) => {
                keys::Key::Text(single(&text)?.to_lowercase().next().unwrap_or_default())
            }
            _ => return None,
        },
        _ => return None,
    })
}

pub(super) fn stroke(event: &KeyEvent, modifiers: Modifiers) -> Option<Stroke<'_>> {
    let state = modifiers.state();
    let key = identified(event)?;
    let pressed = event.state == ElementState::Pressed;
    Some(Stroke {
        key,
        shifted: match &event.logical_key {
            Key::Character(text) => single(text),
            _ => None,
        },
        base: match event.physical_key {
            PhysicalKey::Code(code) => LAYOUT
                .iter()
                .find(|(candidate, _)| *candidate == code)
                .map(|&(_, c)| c),
            PhysicalKey::Unidentified(_) => None,
        },
        text: event.text.as_deref().unwrap_or_default(),
        modifiers: [
            (SHIFT, matches!(key, keys::Key::Shift(_)), state.shift_key()),
            (ALT, matches!(key, keys::Key::Alt(_)), meta(modifiers)),
            (
                CTRL,
                matches!(key, keys::Key::Control(_)),
                state.control_key(),
            ),
            (SUPER, matches!(key, keys::Key::Super(_)), state.super_key()),
        ]
        .into_iter()
        .filter(|&(_, own, down)| down || (own && pressed))
        .fold(0, |bits, (bit, _, _)| bits | bit),
        action: match (event.state, event.repeat) {
            (ElementState::Released, _) => Action::Release,
            (ElementState::Pressed, true) => Action::Repeat,
            (ElementState::Pressed, false) => Action::Press,
        },
    })
}
