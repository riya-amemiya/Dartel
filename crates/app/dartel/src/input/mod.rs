mod kitty;
mod legacy;
mod press;

use std::path::Path;

use dartel_config::{Meta, Named};
use dartel_keys::{self as keys, Encoded};
use dartel_term::Modes;
use winit::event::{ElementState, KeyEvent, Modifiers};
use winit::keyboard::Key;

use kitty::stroke;
use legacy::{character, named};
pub use press::{named_key, press};

const SHELL_SPECIAL: &str = " \t\\'\"`$&|;<>()[]{}*?!#~^";

#[cfg(target_os = "macos")]
fn held(modifiers: Modifiers, meta: Meta) -> bool {
    use winit::keyboard::ModifiersKeyState::Pressed;
    match meta {
        Meta::Left => modifiers.lalt_state() == Pressed,
        Meta::Right => modifiers.ralt_state() == Pressed,
        Meta::Both => modifiers.state().alt_key(),
        Meta::Neither => false,
    }
}

#[cfg(not(target_os = "macos"))]
fn held(modifiers: Modifiers, _: Meta) -> bool {
    modifiers.state().alt_key()
}

pub fn encode(
    event: &KeyEvent,
    modifiers: Modifiers,
    meta: Meta,
    modes: Modes,
    keyboard: u8,
) -> Option<Vec<u8>> {
    let alt = held(modifiers, meta);
    if keyboard != 0
        && let Some(stroke) = stroke(event, modifiers, alt)
    {
        match keys::encode(&stroke, keyboard) {
            Encoded::Bytes(bytes) => return Some(bytes),
            Encoded::Nothing => return None,
            Encoded::Legacy => {}
        }
    }
    if event.state == ElementState::Released {
        return None;
    }
    match &event.logical_key {
        Key::Named(key) => {
            named(*key, modifiers, alt, modes).or_else(|| character(event, modifiers, alt))
        }
        _ => character(event, modifiers, alt),
    }
}

pub fn arrows(steps: isize, modes: Modes, keyboard: u8) -> Vec<u8> {
    let key = if steps < 0 { Named::Left } else { Named::Right };
    press(key.into(), modes, keyboard)
        .unwrap_or_default()
        .repeat(steps.unsigned_abs())
}

pub fn pasted(text: &str, modes: Modes) -> Vec<u8> {
    if modes.contains(Modes::BRACKETED_PASTE) {
        format!("\x1b[200~{}\x1b[201~", text.replace('\x1b', ""))
    } else {
        text.replace("\r\n", "\r").replace('\n', "\r")
    }
    .into_bytes()
}

pub fn dropped(path: &Path) -> String {
    path.to_string_lossy()
        .chars()
        .flat_map(|character| {
            SHELL_SPECIAL
                .contains(character)
                .then_some('\\')
                .into_iter()
                .chain([character])
        })
        .chain([' '])
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use dartel_keys::{ALL_KEYS, DISAMBIGUATE, EVENT_TYPES};
    use dartel_term::Modes;

    use super::{arrows, dropped, pasted};

    #[test]
    fn arrows_to_the_right_repeat_the_right_arrow() {
        assert_eq!(arrows(3, Modes::default(), 0), b"\x1b[C\x1b[C\x1b[C");
    }

    #[test]
    fn arrows_to_the_left_repeat_the_left_arrow() {
        assert_eq!(arrows(-2, Modes::default(), 0), b"\x1b[D\x1b[D");
    }

    #[test]
    fn arrows_follow_application_cursor_keys() {
        assert_eq!(arrows(-1, Modes::APP_CURSOR, 0), b"\x1bOD");
    }

    #[test]
    fn arrows_under_the_kitty_keyboard_protocol_use_csi_whatever_the_cursor_mode() {
        assert_eq!(arrows(2, Modes::APP_CURSOR, DISAMBIGUATE), b"\x1b[C\x1b[C");
        assert_eq!(arrows(-1, Modes::default(), ALL_KEYS), b"\x1b[D");
    }

    #[test]
    fn arrows_send_a_release_when_the_program_asks_for_event_types() {
        assert_eq!(
            arrows(1, Modes::default(), DISAMBIGUATE | EVENT_TYPES),
            b"\x1b[C\x1b[1;1:3C"
        );
    }

    #[test]
    fn paste_without_bracketed_paste_ends_lines_with_carriage_returns() {
        assert_eq!(pasted("a\r\nb\nc", Modes::default()), b"a\rb\rc");
    }

    #[test]
    fn bracketed_paste_wraps_the_text_without_its_escapes() {
        assert_eq!(
            pasted("a\nb\x1b[201~", Modes::BRACKETED_PASTE),
            b"\x1b[200~a\nb[201~\x1b[201~"
        );
    }

    #[test]
    fn dropped_path_ends_with_a_space() {
        assert_eq!(dropped(Path::new("/tmp/shot.png")), "/tmp/shot.png ");
    }

    #[test]
    fn dropped_path_escapes_spaces_and_tabs() {
        assert_eq!(
            dropped(Path::new("/tmp/my shot\t1.png")),
            "/tmp/my\\ shot\\\t1.png "
        );
    }

    #[test]
    fn dropped_path_escapes_shell_metacharacters() {
        assert_eq!(
            dropped(Path::new("/tmp/\\'\"`$&|;<>()[]{}*?!#~^")),
            "/tmp/\\\\\\'\\\"\\`\\$\\&\\|\\;\\<\\>\\(\\)\\[\\]\\{\\}\\*\\?\\!\\#\\~\\^ "
        );
    }

    #[test]
    fn dropped_path_keeps_other_characters() {
        assert_eq!(
            dropped(Path::new("/tmp/a-b_c.d,e+f=g%h@i:j/\u{753b}\u{50cf}.png")),
            "/tmp/a-b_c.d,e+f=g%h@i:j/\u{753b}\u{50cf}.png "
        );
    }
}
