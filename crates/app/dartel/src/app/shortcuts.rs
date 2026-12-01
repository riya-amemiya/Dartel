use std::cmp::Reverse;

use dartel_config::{Action, Named, Shortcut};
use winit::event::KeyEvent;
use winit::keyboard::{Key, KeyCode, ModifiersState, NamedKey, PhysicalKey};

use super::View;

const SHIFTED: &str = "!@#$%^&*()_+{}|:\"<>?~";

fn held(state: ModifiersState) -> dartel_config::Modifiers {
    [
        (state.super_key(), dartel_config::Modifiers::CMD),
        (state.control_key(), dartel_config::Modifiers::CTRL),
        (state.shift_key(), dartel_config::Modifiers::SHIFT),
        (state.alt_key(), dartel_config::Modifiers::ALT),
    ]
    .into_iter()
    .filter(|(down, _)| *down)
    .fold(dartel_config::Modifiers::NONE, |held, (_, modifier)| {
        held | modifier
    })
}

fn us_key(character: char) -> Option<KeyCode> {
    Some(match character {
        '1' | '!' => KeyCode::Digit1,
        '2' | '@' => KeyCode::Digit2,
        '3' | '#' => KeyCode::Digit3,
        '4' | '$' => KeyCode::Digit4,
        '5' | '%' => KeyCode::Digit5,
        '6' | '^' => KeyCode::Digit6,
        '7' | '&' => KeyCode::Digit7,
        '8' | '*' => KeyCode::Digit8,
        '9' | '(' => KeyCode::Digit9,
        '0' | ')' => KeyCode::Digit0,
        '-' | '_' => KeyCode::Minus,
        '=' | '+' => KeyCode::Equal,
        '[' | '{' => KeyCode::BracketLeft,
        ']' | '}' => KeyCode::BracketRight,
        '\\' | '|' => KeyCode::Backslash,
        ';' | ':' => KeyCode::Semicolon,
        '\'' | '"' => KeyCode::Quote,
        ',' | '<' => KeyCode::Comma,
        '.' | '>' => KeyCode::Period,
        '/' | '?' => KeyCode::Slash,
        '`' | '~' => KeyCode::Backquote,
        _ => return None,
    })
}

fn named(key: Named) -> NamedKey {
    match key {
        Named::Up => NamedKey::ArrowUp,
        Named::Down => NamedKey::ArrowDown,
        Named::Left => NamedKey::ArrowLeft,
        Named::Right => NamedKey::ArrowRight,
        Named::PageUp => NamedKey::PageUp,
        Named::PageDown => NamedKey::PageDown,
        Named::Home => NamedKey::Home,
        Named::End => NamedKey::End,
        Named::Enter => NamedKey::Enter,
        Named::Tab => NamedKey::Tab,
        Named::Escape => NamedKey::Escape,
        Named::Space => NamedKey::Space,
        Named::Backspace => NamedKey::Backspace,
        Named::Delete => NamedKey::Delete,
        Named::Insert => NamedKey::Insert,
        Named::F1 => NamedKey::F1,
        Named::F2 => NamedKey::F2,
        Named::F3 => NamedKey::F3,
        Named::F4 => NamedKey::F4,
        Named::F5 => NamedKey::F5,
        Named::F6 => NamedKey::F6,
        Named::F7 => NamedKey::F7,
        Named::F8 => NamedKey::F8,
        Named::F9 => NamedKey::F9,
        Named::F10 => NamedKey::F10,
        Named::F11 => NamedKey::F11,
        Named::F12 => NamedKey::F12,
    }
}

fn reach(shortcut: Shortcut, event: &KeyEvent) -> Option<bool> {
    let typed = |character: char| {
        matches!(&event.logical_key, Key::Character(text)
            if text.eq_ignore_ascii_case(character.encode_utf8(&mut [0; 4])))
    };
    match shortcut.key {
        dartel_config::Key::Named(key) => {
            (event.logical_key == Key::Named(named(key))).then_some(false)
        }
        dartel_config::Key::Character(character) if character.is_ascii_alphabetic() => {
            typed(character).then_some(false)
        }
        dartel_config::Key::Character(character) => {
            if us_key(character).is_some_and(|code| event.physical_key == PhysicalKey::Code(code)) {
                Some(true)
            } else {
                (SHIFTED.contains(character) && typed(character)).then_some(false)
            }
        }
    }
}

impl View {
    pub(super) fn action(&self, event: &KeyEvent) -> Option<Action> {
        let held = held(self.modifiers.state());
        Action::ALL
            .into_iter()
            .filter_map(|action| {
                let shortcut = self.config.keys.get(action)?;
                let physical = held
                    .contains(shortcut.modifiers)
                    .then(|| reach(shortcut, event))??;
                Some((Reverse(shortcut.modifiers.count()), !physical, action))
            })
            .min_by_key(|(count, logical, _)| (*count, *logical))
            .map(|(_, _, action)| action)
    }

    pub(super) fn shortcut(&mut self, event: &KeyEvent) -> bool {
        let Some(action) = self.action(event) else {
            return self.modifiers.state().super_key();
        };
        self.perform(action);
        true
    }
}
