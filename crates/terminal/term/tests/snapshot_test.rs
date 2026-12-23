use std::time::{Duration, UNIX_EPOCH};

use dartel_term::{
    CursorView, Modes, Point, Progress, ProgressState, PromptClick, Row, Style, Term,
};
use dartel_vt::Parser;

const LIMIT: usize = 100;

type CellView = (u32, bool, bool, bool, Style, Option<String>);
type RowView = (
    Vec<CellView>,
    Vec<(u16, char)>,
    bool,
    [bool; 3],
    Option<String>,
);

fn feed(term: &mut Term, input: &[u8]) {
    Parser::new().advance(term, input);
}

fn fed(lines: usize, cols: usize, input: &str) -> Term {
    let mut term = Term::new(lines, cols, LIMIT);
    feed(&mut term, input.as_bytes());
    term
}

fn copied(source: &Term) -> Term {
    let mut copy = Term::new(source.lines(), source.cols(), LIMIT);
    feed(&mut copy, &source.snapshot());
    copy
}

fn both(source: &mut Term, copy: &mut Term, input: &str) {
    feed(source, input.as_bytes());
    feed(copy, input.as_bytes());
}

fn cells(term: &Term, row: &Row) -> Vec<CellView> {
    row.cells()
        .iter()
        .map(|cell| {
            let style = term.style(cell.style());
            (
                cell.code(),
                cell.is_wide(),
                cell.is_spacer(),
                cell.is_marked(),
                Style { link: 0, ..style },
                term.link(style.link).map(str::to_owned),
            )
        })
        .collect()
}

fn rows(term: &Term) -> Vec<RowView> {
    term.grid()
        .rows()
        .map(|line| {
            let row = line.row();
            (
                cells(term, &row),
                row.mark_entries().to_vec(),
                row.is_wrapped(),
                [row.is_prompt(), row.is_output(), row.is_failed()],
                row.command().map(str::to_owned),
            )
        })
        .collect()
}

fn text(term: &Term) -> Vec<String> {
    term.grid()
        .rows()
        .map(|line| {
            line.row()
                .cells()
                .iter()
                .filter_map(|cell| cell.ch())
                .collect()
        })
        .collect()
}

fn cursor(term: &Term) -> CursorView {
    term.cursor()
}

#[test]
fn snapshot_reproduces_the_text_of_the_screen() {
    let source = fed(4, 10, "one\r\ntwo\r\n  three");
    let copy = copied(&source);
    assert_eq!(text(&copy), ["one", "two", "  three", ""]);
    assert_eq!(rows(&copy), rows(&source));
}

#[test]
fn snapshot_reproduces_the_scrollback() {
    let source = fed(
        3,
        8,
        "line 1\r\nline 2\r\nline 3\r\nline 4\r\nline 5\r\nline 6\r\nline 7\r\nline 8\r\nline 9\r\nline 10\r\n",
    );
    let copy = copied(&source);
    assert_eq!(copy.grid().history(), 8);
    assert_eq!(rows(&copy), rows(&source));
}

#[test]
fn snapshot_fills_a_scrollback_up_to_its_limit() {
    let mut source = Term::new(2, 5, 3);
    feed(&mut source, b"1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7");
    let mut copy = Term::new(2, 5, 3);
    feed(&mut copy, &source.snapshot());
    assert_eq!(copy.grid().history(), 3);
    assert_eq!(rows(&copy), rows(&source));
}

#[test]
fn snapshot_reproduces_the_scrollback_of_a_screen_of_one_line() {
    let source = fed(1, 4, "abcdefgh\r\nij\r\n\x1b[44mk\x1b[K\x1b[0m");
    let copy = copied(&source);
    assert_eq!(rows(&copy), rows(&source));
}

#[test]
fn snapshot_reproduces_wide_characters() {
    let source = fed(2, 6, "\u{4F60}\u{597D}a\u{1F600}x\u{4E2D}");
    let copy = copied(&source);
    assert_eq!(rows(&copy), rows(&source));
}

#[test]
fn snapshot_reproduces_combining_marks() {
    let source = fed(2, 4, "e\u{301}\u{4E2D}\u{308}\u{30A}abc\u{301}");
    let copy = copied(&source);
    assert_eq!(rows(&copy), rows(&source));
}

#[test]
fn snapshot_reproduces_every_attribute() {
    let source = fed(
        2,
        20,
        "\x1b[1ma\x1b[0;2mb\x1b[0;3mc\x1b[0;4md\x1b[0;21me\x1b[0;4:3mf\x1b[0;4:4mg\
         \x1b[0;4:5mh\x1b[0;5mi\x1b[0;7mj\x1b[0;8mk\x1b[0;9ml\x1b[1;3;4:3;7;9mm",
    );
    let copy = copied(&source);
    assert_eq!(rows(&copy), rows(&source));
}

#[test]
fn snapshot_reproduces_every_form_of_color() {
    let source = fed(
        2,
        20,
        "\x1b[31ma\x1b[91mb\x1b[38;5;200mc\x1b[38;2;1;2;3md\x1b[0;42me\x1b[102mf\
         \x1b[48;5;17mg\x1b[48:2::4:5:6mh\x1b[0;4;58;5;9mi\x1b[58;2;7;8;9mj\
         \x1b[0;38;5;1;48;2;10;20;30;58;2;40;50;60mk",
    );
    let copy = copied(&source);
    assert_eq!(rows(&copy), rows(&source));
}

#[test]
fn snapshot_reproduces_blank_cells_with_a_background() {
    let source = fed(3, 10, "\x1b[44mab\x1b[3X\x1b[2;4H\x1b[K\x1b[0m\x1b[3;1Hz");
    let copy = copied(&source);
    assert_eq!(rows(&copy), rows(&source));
}

#[test]
fn snapshot_reproduces_the_blank_halves_of_split_wide_characters() {
    let source = fed(
        2,
        6,
        "\x1b[1;31m\u{4E2D}\x1b[0m\x1b[1;2Hx\x1b[1;5H\x1b[3;7m\u{4E2D}\x1b[0m\x1b[1;5Hy",
    );
    let copy = copied(&source);
    assert_eq!(rows(&copy), rows(&source));
}

#[test]
fn snapshot_reproduces_the_wrap_flags_of_the_scrollback() {
    let source = fed(
        3,
        5,
        "abcdefghijklmnopqrstuvwxyz\r\n\u{4E2D}\u{4E2D}\u{4E2D}\r\nend",
    );
    let copy = copied(&source);
    assert!(source.grid().absolute(0).is_wrapped());
    assert_eq!(rows(&copy), rows(&source));
}

#[test]
fn snapshot_reproduces_the_wrap_flags_of_rows_that_end_in_blank_cells() {
    let source = fed(
        6,
        4,
        "abc\x1b[44m\u{4E2D}\x1b[0m\r\nab\x1b[1m\u{4E2D}\x1b[0mc\x1b[3;3Hx\x1b[4;1H",
    );
    let copy = copied(&source);
    assert!(source.grid().row(0).is_wrapped());
    assert!(source.grid().row(2).is_wrapped());
    assert_eq!(rows(&copy), rows(&source));
}

#[test]
fn snapshot_reproduces_the_wrap_flags_of_scrollback_rows_that_end_in_blank_cells() {
    let source = fed(
        3,
        4,
        "abc\x1b[44m\u{4E2D}\x1b[0m\r\nab\x1b[1m\u{4E2D}\x1b[0mc\x1b[2;3Hx\x1b[3;1H\r\n\r\n\r\n\r\n",
    );
    let copy = copied(&source);
    assert_eq!(rows(&copy), rows(&source));
}

#[test]
fn snapshot_reproduces_styled_blank_cells_at_the_end_of_a_row_after_a_wrapped_row() {
    let source = fed(
        4,
        3,
        "xyzw\x1b[2;2H\x1b[3;7m\u{4E2D}\x1b[0m\x1b[2;2Hb\x1b[2;1H\x1b[1m\u{4E2D}\x1b[0m\x1b[2;1Ha",
    );
    let copy = copied(&source);
    assert!(source.grid().row(0).is_wrapped());
    assert_ne!(
        source.style(source.grid().row(1).cells()[2].style()),
        Style::default()
    );
    assert_eq!(rows(&copy), rows(&source));
}

#[test]
fn snapshot_reproduces_the_wrap_flag_of_the_bottom_row() {
    let source = fed(3, 4, "\x1b[1;2r\x1b[3;1Habcdef\x1b[r");
    let copy = copied(&source);
    assert!(source.grid().row(2).is_wrapped());
    assert_eq!(rows(&copy), rows(&source));
}

#[test]
fn snapshot_reflows_like_the_source_after_a_resize() {
    let mut source = fed(4, 10, "0123456789abcdefghij\u{4E2D}\r\nxy");
    let mut copy = copied(&source);
    source.resize(4, 6);
    copy.resize(4, 6);
    assert_eq!(rows(&copy), rows(&source));
    assert_eq!(cursor(&copy), cursor(&source));
}

#[test]
fn snapshot_restores_the_primary_screen_under_the_alternate_screen() {
    let mut source = fed(3, 10, "primary\r\n\x1b[?1049h\x1b[31malt\x1b[2;2Hx");
    let mut copy = copied(&source);
    assert!(copy.modes().contains(Modes::ALTERNATE));
    assert_eq!(rows(&copy), rows(&source));
    both(&mut source, &mut copy, "\x1b[?1049l");
    assert_eq!(text(&copy), ["primary", "", ""]);
    assert_eq!(rows(&copy), rows(&source));
    assert_eq!(cursor(&copy), cursor(&source));
}

#[test]
fn snapshot_keeps_the_content_of_an_inactive_alternate_screen() {
    let mut source = fed(3, 10, "\x1b[?47hold\x1b[?47lmain");
    let mut copy = copied(&source);
    assert!(!copy.modes().contains(Modes::ALTERNATE));
    assert_eq!(rows(&copy), rows(&source));
    both(&mut source, &mut copy, "\x1b[?47h");
    assert_eq!(text(&copy), ["old", "", ""]);
    assert_eq!(rows(&copy), rows(&source));
}

#[test]
fn snapshot_reproduces_the_cursor_position() {
    let source = fed(4, 10, "abc\x1b[3;5H");
    assert_eq!(cursor(&copied(&source)), cursor(&source));
}

#[test]
fn snapshot_reproduces_the_cursor_shape_and_visibility() {
    let source = fed(4, 10, "\x1b[5 q\x1b[?25l");
    let copy = copied(&source);
    assert_eq!(cursor(&copy), cursor(&source));
    assert!(!cursor(&copy).visible);
}

#[test]
fn snapshot_reproduces_a_pending_wrap() {
    let mut source = fed(3, 4, "abcd");
    let mut copy = copied(&source);
    both(&mut source, &mut copy, "e");
    assert_eq!(text(&copy), ["abcd", "e", ""]);
    assert_eq!(rows(&copy), rows(&source));
    assert_eq!(cursor(&copy), cursor(&source));
}

#[test]
fn snapshot_reproduces_a_pending_wrap_after_a_wide_character() {
    let mut source = fed(3, 4, "ab\u{4E2D}");
    let mut copy = copied(&source);
    both(&mut source, &mut copy, "e");
    assert_eq!(rows(&copy), rows(&source));
    assert_eq!(cursor(&copy), cursor(&source));
}

#[test]
fn snapshot_keeps_the_last_cell_under_a_restored_pending_wrap_without_autowrap() {
    let source = fed(3, 5, "abcde\u{301}\x1b7\x1b[?7l\x1b8");
    let copy = copied(&source);
    assert_eq!(source.grid().row(0).mark_entries(), [(4, '\u{301}')]);
    assert_eq!(rows(&copy), rows(&source));
}

#[test]
fn snapshot_keeps_the_grid_when_origin_mode_leaves_the_cursor_above_the_region() {
    let source = fed(3, 4, "\x1b[?6habcd\x1b7\x1b[2;3r\x1b8");
    let copy = copied(&source);
    assert!(source.modes().contains(Modes::ORIGIN));
    assert_eq!(cursor(&source).line, 0);
    assert_eq!(rows(&copy), rows(&source));
}

#[test]
fn snapshot_reproduces_the_pen() {
    let mut source = fed(
        3,
        10,
        "a\x1b[1;4:3;38;2;9;8;7;58;5;3m\x1b]8;;https://example.com\x1b\\",
    );
    let mut copy = copied(&source);
    both(&mut source, &mut copy, "z\x1b[5X");
    assert_eq!(rows(&copy), rows(&source));
}

#[test]
fn snapshot_reproduces_the_saved_cursor() {
    let mut source = fed(4, 10, "\x1b[2;3H\x1b[4m\x1b(0\x1b7\x1b[0m\x1b(B\x1b[H");
    let mut copy = copied(&source);
    both(&mut source, &mut copy, "\x1b8qx");
    assert_eq!(rows(&copy), rows(&source));
    assert_eq!(cursor(&copy), cursor(&source));
}

#[test]
fn snapshot_reproduces_a_saved_pending_wrap() {
    let mut source = fed(3, 4, "abcd\x1b7\x1b[3;1H");
    let mut copy = copied(&source);
    both(&mut source, &mut copy, "\x1b8e");
    assert_eq!(rows(&copy), rows(&source));
    assert_eq!(cursor(&copy), cursor(&source));
}

#[test]
fn snapshot_reproduces_the_saved_cursor_of_each_screen() {
    let mut source = fed(4, 10, "\x1b[2;2H\x1b7\x1b[?1047h\x1b[3;4H\x1b7\x1b[H");
    let mut copy = copied(&source);
    both(&mut source, &mut copy, "\x1b8");
    assert_eq!(cursor(&copy), cursor(&source));
    both(&mut source, &mut copy, "\x1b[?1047l\x1b8");
    assert_eq!(cursor(&copy), cursor(&source));
}

#[test]
fn snapshot_reproduces_the_modes() {
    let source = fed(
        4,
        10,
        "\x1b[?1h\x1b=\x1b[?5h\x1b[?12h\x1b[?1000h\x1b[?1002h\x1b[?1003h\x1b[?1004h\
         \x1b[?1005h\x1b[?1006h\x1b[?1007l\x1b[?2004h\x1b[4h\x1b[20h\x1b[?7l",
    );
    assert_eq!(copied(&source).modes(), source.modes());
}

#[test]
fn snapshot_reproduces_grapheme_mode() {
    let source = fed(4, 10, "\x1b[?2027h");
    assert!(copied(&source).modes().contains(Modes::GRAPHEME));
}

#[test]
fn snapshot_reproduces_grapheme_clusters_next_to_cells_written_without_them() {
    let source = fed(
        3,
        10,
        "\x1b[?2027h\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}\u{1F1EF}\u{1F1F5}\u{2764}\u{FE0F}\
         1\u{FE0F}\u{20E3}\x1b[?2027l\u{1F468}\u{200D}\u{1F469}\u{1F1EF}\u{1F1F5}",
    );
    let copy = copied(&source);
    assert_eq!(rows(&copy), rows(&source));
    assert_eq!(copy.modes(), source.modes());
}

#[test]
fn snapshot_leaves_synchronized_update_off() {
    let source = fed(4, 10, "\x1b[?2026h");
    assert!(!copied(&source).modes().contains(Modes::SYNC_UPDATE));
}

#[test]
fn snapshot_reproduces_the_scroll_region() {
    let mut source = fed(5, 10, "a\r\nb\r\nc\r\nd\r\ne\x1b[2;4r");
    let mut copy = copied(&source);
    both(&mut source, &mut copy, "\x1b[4;1H\n\nx");
    assert_eq!(text(&copy), ["a", "d", "", "x", "e"]);
    assert_eq!(rows(&copy), rows(&source));
}

#[test]
fn snapshot_reproduces_origin_mode() {
    let mut source = fed(5, 10, "\x1b[2;4r\x1b[?6h\x1b[2;3H");
    let mut copy = copied(&source);
    assert_eq!(cursor(&copy), cursor(&source));
    both(&mut source, &mut copy, "\x1b[Hx");
    assert_eq!(rows(&copy), rows(&source));
}

#[test]
fn snapshot_reproduces_tab_stops() {
    let mut source = fed(2, 20, "\x1b[3g\x1b[4G\x1bH\x1b[13G\x1bH\r");
    let mut copy = copied(&source);
    both(&mut source, &mut copy, "\tx\ty");
    assert_eq!(rows(&copy), rows(&source));
}

#[test]
fn snapshot_reproduces_the_character_sets() {
    let mut source = fed(2, 10, "\x1b)0\x0e");
    let mut copy = copied(&source);
    both(&mut source, &mut copy, "qx");
    assert_eq!(text(&copy), ["\u{2500}\u{2502}", ""]);
    assert_eq!(rows(&copy), rows(&source));
}

#[test]
fn snapshot_reproduces_the_kitty_keyboard_flags_of_each_screen() {
    let mut source = fed(2, 10, "\x1b[>1u\x1b[>3u\x1b[?1049h\x1b[>5u");
    let mut copy = copied(&source);
    assert_eq!(copy.keyboard(), 5);
    both(&mut source, &mut copy, "\x1b[<u");
    assert_eq!(copy.keyboard(), source.keyboard());
    both(&mut source, &mut copy, "\x1b[?1049l");
    assert_eq!(copy.keyboard(), 3);
    both(&mut source, &mut copy, "\x1b[<u");
    assert_eq!(copy.keyboard(), source.keyboard());
}

#[test]
fn snapshot_reproduces_the_title() {
    let source = fed(2, 10, "\x1b]2;a;b title\x07");
    assert_eq!(copied(&source).title(), "a;b title");
}

#[test]
fn snapshot_reproduces_the_working_directory() {
    let source = fed(2, 10, "\x1b]7;file://host/tmp/a%20b%25c;d\x07");
    assert_eq!(copied(&source).directory(), Some(("host", "/tmp/a b%c;d")));
}

#[test]
fn snapshot_reproduces_hyperlinks() {
    let source = fed(
        2,
        30,
        "\x1b]8;;https://a.example\x1b\\one\x1b]8;;\x1b\\ \x1b]8;id=x;https://b.example\x1b\\two",
    );
    let copy = copied(&source);
    assert_eq!(rows(&copy), rows(&source));
}

#[test]
fn snapshot_reproduces_palette_changes() {
    let source = fed(
        2,
        10,
        "\x1b]4;1;rgb:12/34/56;200;#abcdef\x07\x1b]10;#010203\x07\x1b]11;rgb:0/0/0\x07\x1b]12;#123456\x07",
    );
    assert_eq!(copied(&source).palette(), source.palette());
}

#[test]
fn snapshot_reproduces_shell_marks() {
    let source = fed(
        3,
        20,
        "\x1b]133;A\x07$ false\r\n\x1b]133;C;cmdline_url=false%3B%20x\x07\x1b]133;D;1\x07\
         \x1b]133;A\x07$ ls\r\n\x1b]133;C\x07out\r\n\x1b]133;D;0\x07\x1b]133;A\x07$ ",
    );
    let copy = copied(&source);
    assert_eq!(rows(&copy), rows(&source));
}

#[test]
fn snapshot_reproduces_the_status_of_a_finished_command() {
    let source = fed(
        3,
        20,
        "\x1b]133;A\x07$ x\r\n\x1b]133;C\x07\x1b]133;D;3\x07\x1b]133;A\x07$ ",
    );
    let copy = copied(&source);
    assert_eq!((copy.running(), copy.last_status()), (false, Some(3)));
    assert_eq!(rows(&copy), rows(&source));
}

#[test]
fn snapshot_reproduces_a_running_command() {
    let source = fed(
        3,
        20,
        "\x1b]133;A\x07$ x\r\n\x1b]133;C\x07\x1b]133;D;1\x07\x1b]133;A\x07$ y\r\n\x1b]133;C\x07",
    );
    let copy = copied(&source);
    assert_eq!((copy.running(), copy.last_status()), (true, None));
    assert_eq!(rows(&copy), rows(&source));
}

type CommandView = (u64, Option<String>, Option<i32>, u128, bool);

fn commands(term: &Term) -> Vec<CommandView> {
    term.commands()
        .map(|command| {
            (
                command.number(),
                command.line().map(str::to_owned),
                command.status(),
                command
                    .started()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_millis(),
                command.running(),
            )
        })
        .collect()
}

const COMMANDS: &str = concat!(
    "\x1b]133;A\x07$ false\r\n\x1b]133;C;cmdline_url=false%3B%20x\x07\x1b]133;D;1\x07",
    "\x1b]133;A\x07$ ls\r\n\x1b]133;C\x07out\r\n\x1b]133;D;0\x07\x1b]133;A\x07$ y\r\n",
);

#[test]
fn snapshot_reproduces_the_list_of_commands() {
    let source = fed(9, 20, COMMANDS);
    let copy = copied(&source);
    assert_eq!(commands(&source).len(), 2);
    assert_eq!(commands(&copy), commands(&source));
}

#[test]
fn snapshot_keeps_the_duration_of_a_finished_command() {
    let source = fed(2, 10, "\x1b]133;H;4;1000;61234;0;0;make\x07");
    let copy = copied(&source);
    assert_eq!(
        copy.commands().next().unwrap().duration(),
        Duration::from_millis(61_234)
    );
}

#[test]
fn snapshot_reproduces_a_running_command_in_the_list() {
    let mut source = fed(9, 20, COMMANDS);
    feed(&mut source, b"\x1b]133;C;cmdline_url=sleep\x07");
    let mut copy = copied(&source);
    assert_eq!(commands(&copy), commands(&source));
    both(&mut source, &mut copy, "\x1b]133;D;7\x07");
    assert_eq!(copy.commands().last().unwrap().status(), Some(7));
}

#[test]
fn snapshot_of_a_running_command_keeps_the_time_that_passed() {
    let source = fed(2, 10, "\x1b]133;H;1;1000;90000;;1;sleep\x07");
    assert!(copied(&source).commands().next().unwrap().duration() >= Duration::from_secs(90));
}

#[test]
fn snapshot_keeps_the_commands_whose_output_left_the_scrollback() {
    let mut source = Term::new(2, 20, 0);
    feed(&mut source, COMMANDS.as_bytes());
    assert_eq!(commands(&copied(&source)), commands(&source));
}

#[test]
fn snapshot_reproduces_the_output_of_each_command() {
    let source = fed(9, 20, COMMANDS);
    let copy = copied(&source);
    assert_eq!(copy.command_output(2).unwrap().trim_end(), "out");
    for number in 0..4 {
        assert_eq!(copy.command_output(number), source.command_output(number));
    }
}

#[test]
fn snapshot_gives_the_next_command_the_next_number() {
    let mut source = fed(9, 20, COMMANDS);
    let mut copy = copied(&source);
    both(&mut source, &mut copy, "\x1b]133;C\x07");
    assert_eq!(copy.commands().last().unwrap().number(), 3);
}

#[test]
fn snapshot_reproduces_the_progress() {
    let source = fed(2, 10, "\x1b]9;4;1;40\x07\x1b]9;4;3\x07");
    assert_eq!(
        copied(&source).progress(),
        Some(Progress {
            state: ProgressState::Indeterminate,
            value: 40
        })
    );
}

#[test]
fn snapshot_makes_the_receiver_send_no_reply() {
    let source = fed(
        3,
        10,
        "\x1b]133;A\x07\x1b]4;2;#102030\x07\x1b]2;t\x07\x1b[?1049h\x1b[>1u\x1b[1mx\x1b7",
    );
    let mut copy = copied(&source);
    assert_eq!(copy.take_reply(), b"");
    assert_eq!(copy.take_clipboard(), None);
    assert_eq!(copy.take_clipboard_query(), None);
}

#[test]
fn snapshot_reproduces_short_rows_of_the_scrollback() {
    let source = fed(2, 10, "a\r\n\x1b[41mbc\x1b[0m\r\n\r\nlast");
    let copy = copied(&source);
    assert_eq!(copy.grid().history(), 2);
    assert_eq!(rows(&copy), rows(&source));
}

#[test]
fn snapshot_reproduces_the_input_mark_of_a_prompt_that_takes_arrows() {
    let source = fed(2, 20, "\x1b]133;A;cl=m\x07$ \x1b]133;B\x07abc");
    assert_eq!(
        copied(&source).prompt_click(Point { line: 0, column: 2 }),
        Some(PromptClick::Arrows(-3))
    );
}

#[test]
fn snapshot_reproduces_a_prompt_that_takes_click_events() {
    let source = fed(2, 20, "\x1b]133;A;click_events=1\x07$ abc");
    assert_eq!(
        copied(&source).prompt_click(Point { line: 1, column: 4 }),
        Some(PromptClick::Report(Point { line: 1, column: 4 }))
    );
}
