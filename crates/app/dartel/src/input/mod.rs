mod kitty;
mod legacy;

use std::path::Path;

use dartel_config::Meta;
use dartel_keys::{self as keys, Encoded};
use dartel_term::Modes;
use winit::event::{ElementState, KeyEvent, Modifiers};
use winit::keyboard::Key;

use kitty::stroke;
use legacy::{character, named};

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

    use super::dropped;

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
