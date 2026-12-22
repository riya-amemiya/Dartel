#![cfg(unix)]

use dartel_mux::layout::Rect;
use dartel_mux::mouse::{self, Act, Mouse, Reading};
use dartel_term::{Modes, Term};
use dartel_vt::Parser;

const AREA: Rect = Rect {
    x: 20,
    y: 5,
    cols: 10,
    lines: 4,
};

fn mouse(code: u8, x: u16, y: u16) -> Mouse {
    Mouse {
        code,
        x,
        y,
        released: false,
    }
}

fn release(code: u8, x: u16, y: u16) -> Mouse {
    Mouse {
        released: true,
        ..mouse(code, x, y)
    }
}

fn modes(sequences: &[u8]) -> Modes {
    let mut term = Term::new(2, 10, 0);
    Parser::new().advance(&mut term, sequences);
    term.modes()
}

#[test]
fn a_press_is_read_with_positions_that_start_at_zero() {
    assert_eq!(
        mouse::read(b"\x1b[<0;12;3Mrest"),
        Reading::Event(Some(mouse(0, 11, 2)), 10)
    );
}

#[test]
fn a_lowercase_final_byte_is_a_release() {
    assert_eq!(
        mouse::read(b"\x1b[<2;1;1m"),
        Reading::Event(Some(release(2, 0, 0)), 9)
    );
}

#[test]
fn a_report_with_wrong_fields_is_read_as_no_mouse() {
    let reports: [&[u8]; 7] = [
        b"\x1b[<M",
        b"\x1b[<0;1M",
        b"\x1b[<0;0;1M",
        b"\x1b[<0;1;0M",
        b"\x1b[<256;1;1M",
        b"\x1b[<0;65536;1M",
        b"\x1b[<0;1;1;1M",
    ];
    for report in reports {
        assert_eq!(
            mouse::read(report),
            Reading::Event(None, report.len()),
            "{report:?}"
        );
    }
}

#[test]
fn a_report_without_its_final_byte_is_partial() {
    assert_eq!(mouse::read(b"\x1b[<"), Reading::Partial);
    assert_eq!(mouse::read(b"\x1b[<0;12;"), Reading::Partial);
}

#[test]
fn other_bytes_are_no_report() {
    assert_eq!(mouse::read(b""), Reading::Other);
    assert_eq!(mouse::read(b"\x1b[A"), Reading::Other);
    assert_eq!(mouse::read(b"\x1b[<0;1;1u"), Reading::Other);
    assert_eq!(
        mouse::read(&[b"\x1b[<".as_slice(), &[b'1'; 32]].concat()),
        Reading::Other
    );
}

#[test]
fn the_code_tells_what_the_mouse_did() {
    let acts = [
        (mouse(0, 0, 0), Act::Press),
        (mouse(2, 0, 0), Act::Press),
        (mouse(128, 0, 0), Act::Press),
        (release(0, 0, 0), Act::Release),
        (mouse(32, 0, 0), Act::Drag),
        (mouse(34, 0, 0), Act::Drag),
        (mouse(35, 0, 0), Act::Move),
        (mouse(64, 0, 0), Act::Wheel(1)),
        (mouse(65, 0, 0), Act::Wheel(-1)),
        (mouse(66, 0, 0), Act::Wheel(0)),
    ];
    for (mouse, act) in acts {
        assert_eq!(mouse.act(), act, "{mouse:?}");
    }
}

#[test]
fn only_the_first_button_is_the_left_one() {
    assert!(mouse(0, 0, 0).left());
    assert!(mouse(4, 0, 0).left());
    for code in [1, 2, 64, 128] {
        assert!(!mouse(code, 0, 0).left(), "{code}");
    }
}

#[test]
fn a_program_wants_the_reports_of_its_mouse_mode() {
    let reports = [
        mouse(0, 0, 0),
        release(0, 0, 0),
        mouse(64, 0, 0),
        mouse(32, 0, 0),
        mouse(35, 0, 0),
    ];
    let wanted: [(&[u8], [bool; 5]); 4] = [
        (b"", [false; 5]),
        (b"\x1b[?1000h", [true, true, true, false, false]),
        (b"\x1b[?1002h", [true, true, true, true, false]),
        (b"\x1b[?1003h", [true; 5]),
    ];
    for (sequence, expected) in wanted {
        assert_eq!(
            reports.map(|mouse| mouse.wanted(modes(sequence))),
            expected,
            "{sequence:?}"
        );
    }
}

#[test]
fn a_report_counts_from_the_corner_of_the_pane() {
    let modes = modes(b"\x1b[?1000h\x1b[?1006h");
    assert_eq!(
        mouse(0, 22, 6).report(AREA, modes),
        Some(b"\x1b[<0;3;2M".to_vec())
    );
    assert_eq!(
        release(0, 20, 5).report(AREA, modes),
        Some(b"\x1b[<0;1;1m".to_vec())
    );
}

#[test]
fn a_report_from_outside_the_pane_stays_at_its_edge() {
    let modes = modes(b"\x1b[?1002h\x1b[?1006h");
    assert_eq!(
        mouse(32, 3, 1).report(AREA, modes),
        Some(b"\x1b[<32;1;1M".to_vec())
    );
    assert_eq!(
        mouse(32, 90, 40).report(AREA, modes),
        Some(b"\x1b[<32;10;4M".to_vec())
    );
}

#[test]
fn a_program_without_sgr_reports_gets_the_older_encoding() {
    let modes = modes(b"\x1b[?1000h");
    assert_eq!(
        mouse(0, 22, 6).report(AREA, modes),
        Some(b"\x1b[M\x20\x23\x22".to_vec())
    );
    assert_eq!(
        release(0, 22, 6).report(AREA, modes),
        Some(b"\x1b[M\x23\x23\x22".to_vec())
    );
}

#[test]
fn the_older_encoding_leaves_out_what_it_cannot_hold() {
    let modes = modes(b"\x1b[?1000h");
    let wide = Rect {
        x: 0,
        y: 0,
        cols: 300,
        lines: 300,
    };
    assert_eq!(
        mouse(0, 222, 222).report(wide, modes),
        Some(b"\x1b[M\x20\xff\xff".to_vec())
    );
    assert_eq!(mouse(0, 223, 0).report(wide, modes), None);
    assert_eq!(mouse(0, 0, 223).report(wide, modes), None);
    assert_eq!(mouse(224, 0, 0).report(wide, modes), None);
}

#[test]
fn a_program_without_a_mouse_mode_gets_no_report() {
    assert_eq!(mouse(0, 22, 6).report(AREA, modes(b"\x1b[?1006h")), None);
}
