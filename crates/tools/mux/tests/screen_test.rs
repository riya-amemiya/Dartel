#![cfg(unix)]

use dartel_mux::layout::Rect;
use dartel_mux::screen::{Cursor, Frame, Glyph, Links, Outer, Painter, SPACER};
use dartel_term::{Attrs, Color, CursorShape, Modes, Rgb, Style, Term};
use dartel_vt::Parser;

const COLS: u16 = 12;
const SHOWN: &[u8] = b"\x1b[?2026h\x1b[?25l";
const DONE: &[u8] = b"\x1b[?2026l";
const FORWARDED: [Modes; 4] = [
    Modes::APP_CURSOR,
    Modes::APP_KEYPAD,
    Modes::BRACKETED_PASTE,
    Modes::FOCUS,
];

struct Screen {
    term: Term,
    parser: Parser,
}

impl Screen {
    fn new(cols: u16, lines: u16) -> Screen {
        let mut screen = Screen {
            term: Term::new(usize::from(lines), usize::from(cols), 0),
            parser: Parser::new(),
        };
        screen.feed(b"\x1b[?7l");
        screen
    }

    fn feed(&mut self, bytes: &[u8]) {
        self.parser.advance(&mut self.term, bytes);
    }

    fn rows(&self) -> Vec<String> {
        (0..self.term.lines())
            .map(|line| {
                self.term
                    .visible_row(line)
                    .cells()
                    .iter()
                    .filter(|cell| !cell.is_spacer())
                    .map(|cell| cell.ch().unwrap_or(' '))
                    .collect::<String>()
                    .trim_end()
                    .to_owned()
            })
            .collect()
    }

    fn links(&self) -> Vec<&str> {
        self.term
            .visible_row(0)
            .cells()
            .iter()
            .map(|cell| {
                self.term
                    .link(self.term.style(cell.style()).link)
                    .unwrap_or("")
            })
            .collect()
    }
}

fn linked(parts: &[(&str, &str)]) -> Frame {
    let mut pane = Screen::new(4, 1);
    for (uri, text) in parts {
        pane.feed(format!("\x1b]8;;{uri}\x1b\\{text}").as_bytes());
    }
    let mut frame = Frame::new(4, 1);
    frame.pane(rect(0, 0, 4, 1), &pane.term);
    frame
}

fn holds(bytes: &[u8], text: &str) -> bool {
    String::from_utf8_lossy(bytes).contains(text)
}

fn written(lines: &[&str]) -> Frame {
    let mut frame = Frame::new(COLS, lines.len() as u16);
    for (line, text) in (0..).zip(lines) {
        frame.text(line, 0, text, Style::default(), COLS);
    }
    frame
}

fn glyphs(frame: &Frame, line: usize) -> String {
    frame.lines[line]
        .glyphs
        .iter()
        .filter(|glyph| glyph.ch != SPACER)
        .map(|glyph| glyph.ch)
        .collect::<String>()
        .trim_end()
        .to_owned()
}

fn rect(x: u16, y: u16, cols: u16, lines: u16) -> Rect {
    Rect { x, y, cols, lines }
}

fn clears(bytes: &[u8]) -> bool {
    bytes.windows(4).any(|window| window == b"\x1b[2J")
}

#[test]
fn the_first_draw_clears_the_screen_and_writes_every_line() {
    let mut screen = Screen::new(COLS, 3);
    screen.feed(b"xxxxxxxxxxxx\r\nxxxxxxxxxxxx\r\nxxxxxxxxxxxx");
    let bytes = Painter::default().draw(written(&["hello", "", "end"]), Outer::default());
    assert!(bytes.starts_with(b"\x1b[?2026h\x1b[?25l\x1b[0m\x1b[H\x1b[2J"));
    assert!(bytes.ends_with(DONE));
    screen.feed(&bytes);
    assert_eq!(screen.rows(), ["hello", "", "end"]);
}

#[test]
fn an_unchanged_frame_sends_no_line() {
    let mut painter = Painter::default();
    painter.draw(written(&["abc"]), Outer::default());
    assert_eq!(
        painter.draw(written(&["abc"]), Outer::default()),
        [SHOWN, DONE].concat()
    );
}

#[test]
fn only_the_changed_columns_of_a_line_are_sent() {
    let mut screen = Screen::new(COLS, 2);
    let mut painter = Painter::default();
    screen.feed(&painter.draw(written(&["abc", "def"]), Outer::default()));
    let bytes = painter.draw(written(&["abc", "dxf"]), Outer::default());
    assert_eq!(bytes, [SHOWN, b"\x1b[2;2H\x1b[0mx", DONE].concat());
    screen.feed(&bytes);
    assert_eq!(screen.rows(), ["abc", "dxf"]);
}

#[test]
fn a_cleared_tail_is_erased_to_the_end_of_the_line() {
    let mut screen = Screen::new(COLS, 1);
    let mut painter = Painter::default();
    screen.feed(&painter.draw(written(&["hello world"]), Outer::default()));
    let bytes = painter.draw(written(&["hello"]), Outer::default());
    assert_eq!(bytes, [SHOWN, b"\x1b[1;7H\x1b[0m\x1b[K", DONE].concat());
    screen.feed(&bytes);
    assert_eq!(screen.rows(), ["hello"]);
}

#[test]
fn a_new_size_or_invalidate_clears_the_screen_again() {
    let mut painter = Painter::default();
    painter.draw(Frame::new(10, 3), Outer::default());
    assert!(clears(&painter.draw(Frame::new(12, 3), Outer::default())));
    assert!(!clears(&painter.draw(Frame::new(12, 3), Outer::default())));
    painter.invalidate();
    assert!(clears(&painter.draw(Frame::new(12, 3), Outer::default())));
}

#[test]
fn colors_and_attributes_reach_the_outer_terminal() {
    let mut attrs = Attrs::default();
    attrs.set(Attrs::BOLD, true);
    attrs.set(Attrs::ITALIC, true);
    let style = Style {
        foreground: Color::indexed(1),
        background: Color::rgb(Rgb::new(10, 20, 30)),
        underline: Color::indexed(200),
        attrs,
        ..Style::default()
    };
    let mut frame = Frame::new(4, 1);
    frame.text(0, 1, "ab", style, 4);
    let mut screen = Screen::new(4, 1);
    screen.feed(&Painter::default().draw(frame, Outer::default()));
    let row = screen.term.visible_row(0);
    let cells = row.cells();
    assert_eq!(screen.term.style(cells[0].style()), Style::default());
    assert_eq!(screen.term.style(cells[1].style()), style);
    assert_eq!(screen.term.style(cells[2].style()), style);
}

#[test]
fn a_wide_character_takes_two_columns() {
    let mut frame = Frame::new(6, 1);
    assert_eq!(frame.text(0, 0, "\u{4e2d}a", Style::default(), 6), 3);
    assert!(frame.lines[0].glyphs[0].wide);
    assert_eq!(frame.lines[0].glyphs[1].ch, SPACER);
    let mut screen = Screen::new(6, 1);
    screen.feed(&Painter::default().draw(frame, Outer::default()));
    assert_eq!(screen.rows(), ["\u{4e2d}a"]);
    assert_eq!(screen.term.visible_row(0).cells()[2].ch(), Some('a'));
}

#[test]
fn the_cursor_shows_where_and_how_the_frame_puts_it() {
    let mut frame = Frame::new(10, 3);
    frame.cursor = Some(Cursor {
        line: 1,
        column: 4,
        shape: CursorShape::Bar,
        blinking: false,
    });
    let mut screen = Screen::new(10, 3);
    screen.feed(&Painter::default().draw(frame, Outer::default()));
    let cursor = screen.term.cursor();
    assert_eq!((cursor.line, cursor.column), (1, 4));
    assert_eq!(cursor.shape, CursorShape::Bar);
    assert!(cursor.visible);
    assert!(!cursor.blinking);
}

#[test]
fn a_frame_without_a_cursor_hides_it() {
    let mut screen = Screen::new(10, 3);
    screen.feed(&Painter::default().draw(Frame::new(10, 3), Outer::default()));
    assert!(!screen.term.cursor().visible);
}

#[test]
fn outer_modes_and_keyboard_flags_are_sent_when_they_change() {
    let on = Outer {
        modes: [true; 4],
        motion: false,
        keyboard: 1,
    };
    let mut painter = Painter::default();
    let mut screen = Screen::new(10, 3);
    screen.feed(&painter.draw(Frame::new(10, 3), on));
    let modes = screen.term.modes();
    assert!(FORWARDED.iter().all(|mode| modes.contains(*mode)));
    assert_eq!(screen.term.keyboard(), 1);
    assert_eq!(painter.draw(Frame::new(10, 3), on), [SHOWN, DONE].concat());
    screen.feed(&painter.draw(Frame::new(10, 3), Outer::default()));
    let modes = screen.term.modes();
    assert!(!FORWARDED.iter().any(|mode| modes.contains(*mode)));
    assert_eq!(screen.term.keyboard(), 0);
}

#[test]
fn outer_of_reads_the_modes_and_keyboard_flags_of_a_pane() {
    let mut pane = Screen::new(10, 3);
    pane.feed(b"\x1b[?1h\x1b[?2004h\x1b[?1003h\x1b[=5;1u");
    assert_eq!(
        Outer::of(&pane.term),
        Outer {
            modes: [true, false, true, false],
            motion: true,
            keyboard: 5,
        }
    );
}

#[test]
fn the_outer_terminal_reports_buttons_and_drags() {
    let mut screen = Screen::new(10, 3);
    screen.feed(&Painter::default().draw(Frame::new(10, 3), Outer::default()));
    let modes = screen.term.modes();
    assert!(modes.contains(Modes::MOUSE_DRAG));
    assert!(modes.contains(Modes::MOUSE_SGR));
    assert!(!modes.contains(Modes::MOUSE_MOTION));
}

#[test]
fn the_outer_terminal_reports_every_motion_only_while_a_pane_wants_it() {
    let motion = Outer {
        motion: true,
        ..Outer::default()
    };
    let mut painter = Painter::default();
    let mut screen = Screen::new(10, 3);
    screen.feed(&painter.draw(Frame::new(10, 3), motion));
    assert!(screen.term.modes().contains(Modes::MOUSE_MOTION));
    assert!(screen.term.modes().contains(Modes::MOUSE_SGR));
    assert_eq!(
        painter.draw(Frame::new(10, 3), motion),
        [SHOWN, DONE].concat()
    );
    screen.feed(&painter.draw(Frame::new(10, 3), Outer::default()));
    assert!(!screen.term.modes().contains(Modes::MOUSE_MOTION));
    assert!(screen.term.modes().contains(Modes::MOUSE_DRAG));
}

#[test]
fn a_link_of_a_pane_reaches_the_outer_terminal() {
    let mut screen = Screen::new(4, 1);
    screen.feed(&Painter::default().draw(
        linked(&[("https://a.example/?q=1;2", "ab"), ("", "cd")]),
        Outer::default(),
    ));
    assert_eq!(screen.rows(), ["abcd"]);
    assert_eq!(
        screen.links(),
        [
            "https://a.example/?q=1;2",
            "https://a.example/?q=1;2",
            "",
            ""
        ]
    );
}

#[test]
fn a_link_at_the_end_of_a_frame_is_closed() {
    let mut screen = Screen::new(4, 1);
    screen
        .feed(&Painter::default().draw(linked(&[("https://a.example", "abcd")]), Outer::default()));
    screen.feed(b"\x1b[Hx");
    assert_eq!(screen.links()[0], "");
}

#[test]
fn an_unchanged_link_is_not_sent_again() {
    let parts = [("https://a.example", "ab")];
    let mut painter = Painter::default();
    painter.draw(linked(&parts), Outer::default());
    assert_eq!(
        painter.draw(linked(&parts), Outer::default()),
        [SHOWN, DONE].concat()
    );
}

#[test]
fn a_link_that_another_one_precedes_is_not_sent_again() {
    let mut painter = Painter::default();
    let mut screen = Screen::new(4, 1);
    screen.feed(&painter.draw(
        linked(&[("", "ab"), ("https://a.example", "cd")]),
        Outer::default(),
    ));
    let bytes = painter.draw(
        linked(&[("https://b.example", "ab"), ("https://a.example", "cd")]),
        Outer::default(),
    );
    assert!(holds(&bytes, "https://b.example"));
    assert!(!holds(&bytes, "https://a.example"));
    screen.feed(&bytes);
    assert_eq!(
        screen.links(),
        [
            "https://b.example",
            "https://b.example",
            "https://a.example",
            "https://a.example"
        ]
    );
}

#[test]
fn a_new_target_under_the_same_text_is_sent() {
    let mut painter = Painter::default();
    let mut screen = Screen::new(4, 1);
    for uri in ["https://a.example", "https://b.example", ""] {
        screen.feed(&painter.draw(linked(&[(uri, "abcd")]), Outer::default()));
        assert_eq!(screen.links(), [uri; 4]);
    }
}

#[test]
fn two_parts_of_a_link_carry_the_same_id() {
    let bytes = Painter::default().draw(
        linked(&[
            ("https://a.example", "a"),
            ("https://b.example", "b"),
            ("https://a.example", "c"),
        ]),
        Outer::default(),
    );
    let sent = String::from_utf8(bytes).unwrap();
    let ids: Vec<&str> = sent
        .split("\x1b]8;id=")
        .skip(1)
        .filter_map(|link| link.split(';').next())
        .collect();
    assert_eq!(ids.len(), 3);
    assert_eq!(ids[0], ids[2]);
    assert_ne!(ids[0], ids[1]);
}

#[test]
fn links_give_an_address_one_id() {
    let mut links = Links::default();
    assert_eq!(links.id("https://a.example"), 1);
    assert_eq!(links.id("https://b.example"), 2);
    assert_eq!(links.id("https://a.example"), 1);
    assert_eq!(links.uri(2), Some("https://b.example"));
    assert_eq!(links.uri(0), None);
    assert_eq!(links.uri(3), None);
}

#[test]
fn links_leave_out_an_empty_address_and_control_characters() {
    let mut links = Links::default();
    assert_eq!(links.id(""), 0);
    assert_eq!(links.id("https://a.example/\u{85}"), 0);
}

#[test]
fn links_stop_at_the_last_id_of_a_frame() {
    let mut links = Links::default();
    for number in 1..u16::MAX {
        assert_eq!(links.id(&number.to_string()), number);
    }
    assert_eq!(links.id("https://a.example"), 0);
}

#[test]
fn pane_copies_the_visible_rows_of_a_terminal_into_its_area() {
    let mut pane = Screen::new(5, 2);
    pane.feed(b"ab\r\ncd");
    let mut frame = Frame::new(10, 3);
    frame.pane(rect(3, 1, 5, 2), &pane.term);
    assert_eq!(glyphs(&frame, 0), "");
    assert_eq!(glyphs(&frame, 1), "   ab");
    assert_eq!(glyphs(&frame, 2), "   cd");
}

#[test]
fn pane_blanks_a_wide_character_cut_by_the_right_edge() {
    let mut pane = Screen::new(6, 1);
    pane.feed("ab\u{4e2d}".as_bytes());
    let mut frame = Frame::new(3, 1);
    frame.pane(rect(0, 0, 3, 1), &pane.term);
    assert_eq!(glyphs(&frame, 0), "ab");
    assert!(!frame.lines[0].glyphs[2].wide);
}

#[test]
fn combining_marks_travel_with_their_character() {
    let mut pane = Screen::new(4, 1);
    pane.feed("e\u{301}x".as_bytes());
    let mut frame = Frame::new(4, 1);
    frame.pane(rect(0, 0, 4, 1), &pane.term);
    assert_eq!(frame.lines[0].marks, [(0, '\u{301}')]);
    let mut screen = Screen::new(4, 1);
    screen.feed(&Painter::default().draw(frame, Outer::default()));
    let row = screen.term.visible_row(0);
    assert_eq!(row.marks(0).collect::<Vec<_>>(), ['\u{301}']);
    assert_eq!(row.cells()[1].ch(), Some('x'));
}

#[test]
fn text_stops_at_the_end_column() {
    let mut frame = Frame::new(10, 1);
    assert_eq!(frame.text(0, 0, "abcdef", Style::default(), 3), 3);
    assert_eq!(glyphs(&frame, 0), "abc");
}

#[test]
fn text_stops_before_a_wide_character_that_does_not_fit() {
    let mut frame = Frame::new(10, 1);
    assert_eq!(frame.text(0, 0, "a\u{4e2d}b", Style::default(), 2), 1);
    assert_eq!(glyphs(&frame, 0), "a");
}

#[test]
fn text_writes_a_control_character_as_a_space() {
    let mut frame = Frame::new(10, 1);
    assert_eq!(frame.text(0, 0, "a\u{7}b", Style::default(), 10), 3);
    assert_eq!(glyphs(&frame, 0), "a b");
}

#[test]
fn fill_and_put_change_only_cells_inside_the_frame() {
    let mut frame = Frame::new(3, 2);
    let glyph = Glyph {
        ch: 'x',
        ..Glyph::default()
    };
    frame.fill(rect(1, 1, 9, 9), glyph);
    frame.put(7, 7, glyph);
    assert_eq!(glyphs(&frame, 0), "");
    assert_eq!(glyphs(&frame, 1), " xx");
}
