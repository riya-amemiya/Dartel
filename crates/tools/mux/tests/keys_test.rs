#![cfg(unix)]

use std::time::{Duration, Instant};

use dartel_mux::keys::{Command, Keys, REPEAT, Scroll};
use dartel_mux::layout::{Direction, Side};
use dartel_mux::mouse::Mouse;

const PRESS: &[u8] = b"\x1b[<0;3;2M";
const CLICK: Command = Command::Mouse(Mouse {
    code: 0,
    x: 2,
    y: 1,
    released: false,
});

fn fed(bytes: &[u8]) -> Vec<Command> {
    Keys::default().feed(bytes)
}

fn prefixed(key: &[u8]) -> Vec<Command> {
    fed(&[b"\x02".as_slice(), key].concat())
}

fn send(bytes: &[u8]) -> Command {
    Command::Send(bytes.to_vec())
}

fn scrolling() -> Keys {
    let mut keys = Keys::default();
    assert_eq!(keys.feed(b"\x02["), Vec::<Command>::new());
    assert!(keys.scrolling());
    keys
}

#[test]
fn keys_without_the_prefix_go_to_the_pane() {
    assert_eq!(fed(b"ls -l\r"), [send(b"ls -l\r")]);
}

#[test]
fn ctrl_b_and_d_detach() {
    assert_eq!(fed(b"\x02d"), [Command::Detach]);
}

#[test]
fn keys_around_a_command_go_to_the_pane_in_order() {
    assert_eq!(
        fed(b"a\x02cb"),
        [send(b"a"), Command::NewWindow, send(b"b")]
    );
}

#[test]
fn every_command_key_runs_its_command_after_the_prefix() {
    let keys: [(&[u8], Command); 16] = [
        (b"d", Command::Detach),
        (b"c", Command::NewWindow),
        (b"n", Command::NextWindow),
        (b"p", Command::PreviousWindow),
        (b"0", Command::Window(0)),
        (b"7", Command::Window(7)),
        (b"%", Command::Split(Side::Right)),
        (b"\"", Command::Split(Side::Below)),
        (b"o", Command::NextPane),
        (b"x", Command::ClosePane),
        (b"\x1b[A", Command::Move(Direction::Up)),
        (b"\x1b[B", Command::Move(Direction::Down)),
        (b"\x1b[C", Command::Move(Direction::Right)),
        (b"\x1b[D", Command::Move(Direction::Left)),
        (b"\x1b[1A", Command::Move(Direction::Up)),
        (b"\x1bOD", Command::Move(Direction::Left)),
    ];
    for (key, command) in keys {
        assert_eq!(prefixed(key), [command], "{key:?}");
    }
}

#[test]
fn ctrl_b_twice_sends_ctrl_b_to_the_pane() {
    assert_eq!(fed(b"\x02\x02"), [send(b"\x02")]);
}

#[test]
fn an_unknown_key_after_the_prefix_is_dropped() {
    let mut keys = Keys::default();
    assert_eq!(keys.feed(b"\x02z"), Vec::<Command>::new());
    assert_eq!(keys.feed(b"z"), [send(b"z")]);
}

#[test]
fn the_prefix_waits_for_the_next_read() {
    let mut keys = Keys::default();
    assert_eq!(keys.feed(b"ab\x02"), [send(b"ab")]);
    assert_eq!(keys.feed(b"d"), [Command::Detach]);
}

#[test]
fn a_kitty_ctrl_b_is_the_prefix() {
    assert_eq!(fed(b"\x1b[98;5ud"), [Command::Detach]);
    assert_eq!(fed(b"\x1b[98;5u\x1b[100u"), [Command::Detach]);
}

#[test]
fn a_kitty_release_of_ctrl_b_is_not_the_prefix() {
    assert_eq!(fed(b"\x1b[98;5:3ud"), [send(b"d")]);
}

#[test]
fn releases_after_the_prefix_are_skipped() {
    assert_eq!(
        fed(b"\x1b[98;5u\x1b[98;5:3u\x1b[100;1:3u\x1b[100u"),
        [Command::Detach]
    );
}

#[test]
fn a_kitty_shifted_key_runs_the_command_of_its_shifted_character() {
    assert_eq!(fed(b"\x02\x1b[53;2u"), [Command::Split(Side::Right)]);
    assert_eq!(fed(b"\x02\x1b[39:34;2u"), [Command::Split(Side::Below)]);
}

#[test]
fn a_kitty_modifier_key_after_the_prefix_is_skipped() {
    assert_eq!(fed(b"\x02\x1b[57441;2ux"), [Command::ClosePane]);
}

#[test]
fn ctrl_b_inside_a_bracketed_paste_goes_to_the_pane() {
    let paste: &[u8] = b"\x1b[200~a\x02b\x1b[98;5u\x1b[201~";
    let mut keys = Keys::default();
    assert_eq!(keys.feed(paste), [send(paste)]);
    assert_eq!(keys.feed(b"\x02n"), [Command::NextWindow]);
}

#[test]
fn scroll_mode_moves_by_line_and_by_page() {
    let mut keys = scrolling();
    let moves: [(&[u8], Scroll); 13] = [
        (b"k", Scroll::Lines(1)),
        (b"\x1b[A", Scroll::Lines(1)),
        (b"j", Scroll::Lines(-1)),
        (b"\x1b[B", Scroll::Lines(-1)),
        (b"b", Scroll::Pages(1)),
        (b"\x02", Scroll::Pages(1)),
        (b"\x1b[5~", Scroll::Pages(1)),
        (b"f", Scroll::Pages(-1)),
        (b" ", Scroll::Pages(-1)),
        (b"\x06", Scroll::Pages(-1)),
        (b"\x1b[6~", Scroll::Pages(-1)),
        (b"g", Scroll::Top),
        (b"G", Scroll::Bottom),
    ];
    for (key, scroll) in moves {
        assert_eq!(keys.feed(key), [Command::Scroll(scroll)], "{key:?}");
        assert!(keys.scrolling());
    }
}

#[test]
fn scroll_mode_drops_other_keys() {
    let mut keys = scrolling();
    assert_eq!(keys.feed(b"z"), Vec::<Command>::new());
    assert!(keys.scrolling());
}

#[test]
fn q_and_escape_leave_scroll_mode() {
    for key in [b"q".as_slice(), b"\x1b"] {
        let mut keys = scrolling();
        assert_eq!(keys.feed(key), [Command::Scroll(Scroll::Leave)]);
        assert!(!keys.scrolling());
        assert_eq!(keys.feed(b"k"), [send(b"k")]);
    }
}

#[test]
fn leave_returns_to_the_pane() {
    let mut keys = scrolling();
    keys.leave();
    assert!(!keys.scrolling());
    assert_eq!(keys.feed(b"k"), [send(b"k")]);
}

#[test]
fn ctrl_and_alt_with_an_arrow_move_a_border_after_the_prefix() {
    let keys: [(&[u8], Direction, u16); 8] = [
        (b"\x1b[1;5A", Direction::Up, 1),
        (b"\x1b[1;5B", Direction::Down, 1),
        (b"\x1b[1;5C", Direction::Right, 1),
        (b"\x1b[1;5D", Direction::Left, 1),
        (b"\x1b[1;3A", Direction::Up, 5),
        (b"\x1b[1;3B", Direction::Down, 5),
        (b"\x1b[1;3C", Direction::Right, 5),
        (b"\x1b[1;3D", Direction::Left, 5),
    ];
    for (key, direction, cells) in keys {
        assert_eq!(
            prefixed(key),
            [Command::Resize(direction, cells)],
            "{key:?}"
        );
    }
}

#[test]
fn another_modifier_with_an_arrow_is_dropped_after_the_prefix() {
    assert_eq!(prefixed(b"\x1b[1;2A"), Vec::<Command>::new());
    assert_eq!(prefixed(b"\x1b[2A"), Vec::<Command>::new());
}

#[test]
fn a_release_of_an_arrow_after_the_prefix_is_skipped() {
    assert_eq!(prefixed(b"\x1b[1;5:3Cd"), [Command::Detach]);
}

#[test]
fn a_border_key_repeats_without_the_prefix() {
    let mut keys = Keys::default();
    let start = Instant::now();
    let left = [Command::Resize(Direction::Left, 1)];
    assert_eq!(keys.feed_at(b"\x02\x1b[1;5D", start), left);
    assert_eq!(keys.feed_at(b"\x1b[1;5D", start + REPEAT), left);
    assert_eq!(keys.feed_at(b"\x1b[1;5D", start + REPEAT * 2), left);
}

#[test]
fn a_release_of_a_border_key_keeps_the_repeat() {
    assert_eq!(
        fed(b"\x02\x1b[1;5D\x1b[1;5:3D\x1b[1;3D"),
        [
            Command::Resize(Direction::Left, 1),
            Command::Resize(Direction::Left, 5)
        ]
    );
}

#[test]
fn a_border_key_goes_to_the_pane_after_the_repeat_time() {
    let mut keys = Keys::default();
    let start = Instant::now();
    keys.feed_at(b"\x02\x1b[1;5D", start);
    assert_eq!(
        keys.feed_at(b"\x1b[1;5D", start + REPEAT + Duration::from_millis(1)),
        [send(b"\x1b[1;5D")]
    );
}

#[test]
fn another_key_ends_the_repeat() {
    assert_eq!(
        fed(b"\x02\x1b[1;5Da\x1b[1;5D"),
        [Command::Resize(Direction::Left, 1), send(b"a\x1b[1;5D")]
    );
}

#[test]
fn a_border_key_without_the_prefix_goes_to_the_pane() {
    assert_eq!(fed(b"\x1b[1;5D"), [send(b"\x1b[1;5D")]);
}

#[test]
fn a_mouse_report_between_keys_becomes_a_command() {
    assert_eq!(
        fed(&[b"a", PRESS, b"b"].concat()),
        [send(b"a"), CLICK, send(b"b")]
    );
}

#[test]
fn a_mouse_report_keeps_the_prefix_waiting() {
    assert_eq!(prefixed(&[PRESS, b"d"].concat()), [CLICK, Command::Detach]);
}

#[test]
fn a_mouse_report_keeps_scroll_mode() {
    let mut keys = scrolling();
    assert_eq!(keys.feed(PRESS), [CLICK]);
    assert!(keys.scrolling());
}

#[test]
fn a_mouse_report_cut_by_a_read_waits_for_its_end() {
    let mut keys = Keys::default();
    assert_eq!(keys.feed(b"a\x1b[<0;3"), [send(b"a")]);
    assert_eq!(keys.feed(b";2Mb"), [CLICK, send(b"b")]);
}

#[test]
fn a_mouse_report_with_wrong_fields_is_dropped() {
    assert_eq!(fed(b"\x1b[<0;0;0Ma"), [send(b"a")]);
}

#[test]
fn a_mouse_report_inside_a_bracketed_paste_goes_to_the_pane() {
    let paste = [b"\x1b[200~".as_slice(), PRESS, b"\x1b[<0;3"].concat();
    let mut keys = Keys::default();
    assert_eq!(keys.feed(&paste), [send(&paste)]);
    assert_eq!(keys.feed(b";2M\x1b[201~"), [send(b";2M\x1b[201~")]);
    assert_eq!(keys.feed(PRESS), [CLICK]);
}
