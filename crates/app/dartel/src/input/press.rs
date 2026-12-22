use dartel_config::{Key, Modifiers, Named, Shortcut};
use dartel_keys::{self as keys, ALT, Action, CTRL, Encoded, SHIFT, SUPER, Stroke};
use dartel_term::Modes;
use winit::keyboard::{KeyLocation, ModifiersState, NamedKey};

use super::kitty::identity;
use super::legacy::{control_code, named, prefixed};

const SYMBOLS: [(char, char); 21] = [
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

pub fn named_key(key: Named) -> NamedKey {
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

fn typed(character: char, shift: bool) -> (char, char) {
    SYMBOLS
        .into_iter()
        .find(|&(plain, shifted)| character == plain || character == shifted)
        .map_or_else(
            || {
                let upper = character.to_ascii_uppercase();
                (character, if shift { upper } else { character })
            },
            |(plain, shifted)| {
                let up = shift || character == shifted;
                (plain, if up { shifted } else { plain })
            },
        )
}

fn control(key: char, text: char) -> Option<u8> {
    match text {
        '2' | '`' => Some(0),
        '3'..='7' => Some(text as u8 - b'3' + 0x1B),
        '8' => Some(0x7F),
        '/' => Some(0x1F),
        _ => control_code(text).or_else(|| control_code(key)),
    }
}

fn legacy(shortcut: Shortcut, modes: Modes) -> Option<Vec<u8>> {
    let held = |modifier| shortcut.modifiers.contains(modifier);
    let (shift, ctrl, alt) = (
        held(Modifiers::SHIFT),
        held(Modifiers::CTRL),
        held(Modifiers::ALT),
    );
    if held(Modifiers::CMD) {
        return None;
    }
    match shortcut.key {
        Key::Named(key) => {
            let state = [
                (shift, ModifiersState::SHIFT),
                (ctrl, ModifiersState::CONTROL),
            ]
            .into_iter()
            .filter(|(down, _)| *down)
            .map(|(_, modifier)| modifier)
            .collect::<ModifiersState>();
            named(named_key(key), state.into(), alt, modes)
        }
        Key::Character(character) => {
            let (key, text) = typed(character, shift);
            if ctrl {
                control(key, text).map(|code| prefixed(alt, &[code]))
            } else {
                Some(prefixed(alt, text.to_string().as_bytes()))
            }
        }
    }
}

pub fn press(shortcut: Shortcut, modes: Modes, keyboard: u8) -> Option<Vec<u8>> {
    let held = |modifier| shortcut.modifiers.contains(modifier);
    let shift = held(Modifiers::SHIFT);
    let (key, shifted, shift) = match shortcut.key {
        Key::Named(key) => (
            identity(named_key(key), KeyLocation::Standard)?,
            (key == Named::Space).then_some(' '),
            shift,
        ),
        Key::Character(character) => {
            let (key, text) = typed(character, shift);
            (keys::Key::Text(key), Some(text), key != text)
        }
    };
    let modifiers = [
        (SHIFT, shift),
        (ALT, held(Modifiers::ALT)),
        (CTRL, held(Modifiers::CTRL)),
        (SUPER, held(Modifiers::CMD)),
    ]
    .into_iter()
    .filter(|(_, down)| *down)
    .fold(0, |bits, (bit, _)| bits | bit);
    let text = shifted
        .filter(|_| modifiers & !SHIFT == 0)
        .map_or_default(String::from);
    let encoded = |action| {
        if keyboard == 0 {
            return Encoded::Legacy;
        }
        keys::encode(
            &Stroke {
                key,
                shifted,
                base: None,
                text: &text,
                modifiers,
                action,
            },
            keyboard,
        )
    };
    let pressed = match encoded(Action::Press) {
        Encoded::Bytes(bytes) => bytes,
        Encoded::Legacy | Encoded::Nothing => legacy(shortcut, modes)?,
    };
    Some(match encoded(Action::Release) {
        Encoded::Bytes(released) => [pressed, released].concat(),
        Encoded::Legacy | Encoded::Nothing => pressed,
    })
}

#[cfg(test)]
mod tests {
    use dartel_keys::{ALL_KEYS, ALTERNATES, DISAMBIGUATE, EVENT_TYPES, TEXT};

    use super::*;

    fn sent(name: &str, modes: Modes, keyboard: u8) -> Option<Vec<u8>> {
        press(name.parse().unwrap(), modes, keyboard)
    }

    fn plain(name: &str) -> Vec<u8> {
        sent(name, Modes::default(), 0).unwrap()
    }

    fn kitty(name: &str, keyboard: u8) -> Vec<u8> {
        sent(name, Modes::default(), keyboard).unwrap()
    }

    #[test]
    fn letters_with_ctrl_are_control_characters() {
        assert_eq!(plain("ctrl+c"), b"\x03");
        assert_eq!(plain("ctrl+shift+c"), b"\x03");
    }

    #[test]
    fn symbols_with_ctrl_are_the_control_characters_of_a_keyboard() {
        for (name, code) in [
            ("ctrl+[", 0x1B),
            ("ctrl+\\", 0x1C),
            ("ctrl+]", 0x1D),
            ("ctrl+^", 0x1E),
            ("ctrl+_", 0x1F),
            ("ctrl+/", 0x1F),
            ("ctrl+@", 0),
            ("ctrl+2", 0),
            ("ctrl+6", 0x1E),
            ("ctrl+8", 0x7F),
            ("ctrl+space", 0),
        ] {
            assert_eq!(plain(name), [code], "{name}");
        }
    }

    #[test]
    fn alt_puts_an_escape_before_the_key() {
        assert_eq!(plain("alt+b"), b"\x1bb");
        assert_eq!(plain("ctrl+alt+c"), b"\x1b\x03");
        assert_eq!(plain("alt+enter"), b"\x1b\r");
    }

    #[test]
    fn shift_types_the_upper_character_of_a_us_keyboard() {
        assert_eq!(plain("shift+g"), b"G");
        assert_eq!(plain("G"), b"G");
        assert_eq!(plain("shift+1"), b"!");
        assert_eq!(plain("?"), b"?");
    }

    #[test]
    fn named_keys_have_their_sequences() {
        for (name, bytes) in [
            ("up", b"\x1b[A".as_slice()),
            ("shift+tab", b"\x1b[Z"),
            ("ctrl+right", b"\x1b[1;5C"),
            ("escape", b"\x1b"),
            ("enter", b"\r"),
            ("backspace", b"\x7f"),
            ("pagedown", b"\x1b[6~"),
            ("f1", b"\x1bOP"),
            ("f5", b"\x1b[15~"),
        ] {
            assert_eq!(plain(name), bytes, "{name}");
        }
    }

    #[test]
    fn arrows_and_home_follow_application_cursor_keys() {
        assert_eq!(sent("up", Modes::APP_CURSOR, 0).unwrap(), b"\x1bOA");
        assert_eq!(sent("home", Modes::APP_CURSOR, 0).unwrap(), b"\x1bOH");
    }

    #[test]
    fn key_without_a_legacy_sequence_sends_nothing() {
        for name in ["cmd+k", "cmd+up", "ctrl+1", "ctrl+;"] {
            assert_eq!(sent(name, Modes::default(), 0), None, "{name}");
        }
    }

    #[test]
    fn disambiguated_keys_have_their_kitty_sequences() {
        assert_eq!(kitty("ctrl+c", DISAMBIGUATE), b"\x1b[99;5u");
        assert_eq!(kitty("escape", DISAMBIGUATE), b"\x1b[27u");
        assert_eq!(kitty("shift+enter", DISAMBIGUATE), b"\x1b[13;2u");
        assert_eq!(kitty("ctrl+1", DISAMBIGUATE), b"\x1b[49;5u");
        assert_eq!(kitty("cmd+k", DISAMBIGUATE), b"\x1b[107;9u");
    }

    #[test]
    fn text_and_enter_stay_plain_while_keys_are_only_disambiguated() {
        assert_eq!(kitty("a", DISAMBIGUATE), b"a");
        assert_eq!(kitty("shift+1", DISAMBIGUATE), b"!");
        assert_eq!(kitty("enter", DISAMBIGUATE), b"\r");
    }

    #[test]
    fn symbol_with_shift_is_reported_as_its_key_on_a_us_keyboard() {
        assert_eq!(kitty("?", ALL_KEYS), b"\x1b[47;2u");
        assert_eq!(kitty("?", ALL_KEYS | ALTERNATES), b"\x1b[47:63;2u");
    }

    #[test]
    fn typed_text_is_reported_only_without_another_modifier() {
        assert_eq!(kitty("shift+g", ALL_KEYS | TEXT), b"\x1b[103;2;71u");
        assert_eq!(kitty("space", ALL_KEYS | TEXT), b"\x1b[32;;32u");
        assert_eq!(kitty("ctrl+g", ALL_KEYS | TEXT), b"\x1b[103;5u");
    }

    #[test]
    fn release_follows_the_press_when_the_program_asks_for_event_types() {
        assert_eq!(
            kitty("up", DISAMBIGUATE | EVENT_TYPES),
            b"\x1b[A\x1b[1;1:3A"
        );
        assert_eq!(
            kitty("ctrl+c", ALL_KEYS | EVENT_TYPES),
            b"\x1b[99;5u\x1b[99;5:3u"
        );
    }

    #[test]
    fn release_of_text_and_enter_is_left_out_unless_all_keys_are_reported() {
        assert_eq!(kitty("ctrl+c", DISAMBIGUATE | EVENT_TYPES), b"\x1b[99;5u");
        assert_eq!(kitty("enter", DISAMBIGUATE | EVENT_TYPES), b"\r");
    }
}
