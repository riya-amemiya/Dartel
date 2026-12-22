use std::cmp::Reverse;

use dartel_config::{Action, Shortcut};
use winit::event::KeyEvent;
use winit::keyboard::{Key, KeyCode, ModifiersState, PhysicalKey};

use super::View;
use crate::input::named_key;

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

fn reach(shortcut: Shortcut, event: &KeyEvent) -> Option<bool> {
    let typed = |character: char| {
        matches!(&event.logical_key, Key::Character(text)
            if text.eq_ignore_ascii_case(character.encode_utf8(&mut [0; 4])))
    };
    match shortcut.key {
        dartel_config::Key::Named(key) => {
            (event.logical_key == Key::Named(named_key(key))).then_some(false)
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
