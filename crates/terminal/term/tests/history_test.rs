use std::fmt::Write as _;

use dartel_search::{Case, Query};
use dartel_term::{Attrs, Color, Finder, Point, Rgb, Span, Term};
use dartel_vt::Parser;

const PACKED: usize = 20_000;
const CELLS: usize = 10_000;

fn feed(term: &mut Term, input: &str) {
    Parser::new().advance(term, input.as_bytes());
}

fn fed(limit: usize, lines: usize, cols: usize, input: &str) -> Term {
    let mut term = Term::new(lines, cols, limit);
    feed(&mut term, input);
    term
}

fn packed(input: &str) -> Term {
    fed(PACKED, 2, 20, &format!("{input}\r\n\r\n"))
}

fn numbered(limit: usize, count: usize) -> Term {
    let mut input = String::new();
    for number in 0..count {
        let _ = write!(input, "line {number}\r\n");
    }
    fed(limit, 4, 20, &input)
}

fn row(term: &Term, line: usize) -> String {
    let row = term.grid().absolute(line).row();
    let mut text = String::new();
    for (column, cell) in row.cells().iter().enumerate() {
        text.extend(cell.ch());
        text.extend(row.marks(column));
    }
    text
}

fn described(term: &Term) -> Vec<String> {
    (0..term.grid().total())
        .map(|index| {
            let line = term.grid().absolute(index);
            let row = line.row();
            let cells: Vec<_> = (0..term.cols())
                .map(|column| {
                    let cell = row.cell(column);
                    (
                        cell.ch(),
                        cell.is_wide(),
                        cell.is_spacer(),
                        row.marks(column).collect::<String>(),
                        term.style(cell.style()),
                    )
                })
                .collect();
            format!(
                "{cells:?} {} {} {} {} {:?} {}",
                line.is_wrapped(),
                line.is_prompt(),
                line.is_output(),
                line.is_failed(),
                line.command(),
                line.occupied(),
            )
        })
        .collect()
}

fn text(term: &Term) -> String {
    term.text(Span {
        start: Point { line: 0, column: 0 },
        end: Point {
            line: term.grid().total() - 1,
            column: term.cols() - 1,
        },
    })
}

fn varied(count: usize) -> String {
    let mut input = String::new();
    for number in 0..count {
        let _ = match number % 9 {
            0 => write!(input, "\x1b[3{}mword {number}\x1b[m plain", number % 8),
            1 => write!(input, "\u{65E5}\u{672C}\u{8A9E} {number} \u{E9}\u{1F600}"),
            2 => write!(input, "e\u{301} and {number} in a row that wraps around"),
            3 => write!(input, "\x1b[44m\x1b[K{number}\x1b[m"),
            4 => write!(input, "\x1b]133;A\x07$ \x1b]133;B\x07run {number}"),
            5 => write!(input, "\x1b]133;C\x07output of {number}"),
            6 => write!(input, "\x1b]133;D;1\x07\x1b[10Gfar {number}"),
            7 => write!(input, "\x1b]8;;http://a/{number}\x07link\x1b]8;;\x07"),
            _ => Ok(()),
        };
        input.push_str("\r\n");
    }
    input
}

fn pack(term: &mut Term) {
    while term.pack(256) {}
}

#[test]
fn long_history_reads_the_same_as_a_short_one() {
    let input = varied(1200);
    assert_eq!(
        described(&fed(PACKED, 5, 20, &input)),
        described(&fed(CELLS, 5, 20, &input))
    );
}

#[test]
fn long_history_keeps_the_colors_and_attributes_of_a_cell() {
    let term = packed("ab\x1b[1;31;42mcd\x1b[mef");
    let row = term.grid().absolute(0).row();
    let style = term.style(row.cell(2).style());
    assert_eq!(
        (style.foreground, style.background, style.attrs),
        (Color::indexed(1), Color::indexed(2), Attrs::BOLD)
    );
    assert_eq!(row.cell(1).style(), row.cell(4).style());
}

#[test]
fn long_history_keeps_the_background_of_blank_cells() {
    let term = packed("a\x1b[44m\x1b[K\x1b[m");
    let row = term.grid().absolute(0).row();
    assert_eq!(row.cell(19).ch(), None);
    assert_eq!(
        term.style(row.cell(19).style()).background,
        Color::indexed(4)
    );
}

#[test]
fn long_history_tells_a_written_space_from_a_blank_cell() {
    let term = packed("a \x1b[C b");
    let row = term.grid().absolute(0).row();
    assert_eq!(
        [0, 1, 2, 3, 4].map(|column| row.cell(column).ch()),
        [Some('a'), Some(' '), None, Some(' '), Some('b')]
    );
}

#[test]
fn long_history_keeps_wide_characters_with_their_spacers() {
    let term = packed("a\u{65E5}\u{672C}b");
    let row = term.grid().absolute(0).row();
    assert_eq!(
        [1, 2, 3, 4, 5].map(|column| (row.cell(column).ch(), row.cell(column).is_spacer())),
        [
            (Some('\u{65E5}'), false),
            (None, true),
            (Some('\u{672C}'), false),
            (None, true),
            (Some('b'), false)
        ]
    );
}

#[test]
fn long_history_keeps_a_run_of_wide_characters_from_an_odd_column() {
    let input = format!("a{}b", "\u{65E5}\u{672C}\u{8A9E}\u{6587}".repeat(8));
    let long = fed(PACKED, 2, 80, &format!("{input}\r\n\r\n"));
    let short = fed(CELLS, 2, 80, &format!("{input}\r\n\r\n"));
    assert_eq!(described(&long), described(&short));
}

#[test]
fn long_history_keeps_characters_of_every_length_in_utf8() {
    let line = "a\u{E9}\u{7FF}\u{800}\u{FFFD}\u{1F600}\u{2000B}z";
    assert_eq!(row(&packed(line), 0), line);
}

#[test]
fn long_history_keeps_combining_marks_with_their_cells() {
    let term = packed("ae\u{301}\u{323}b\u{308}");
    let row = term.grid().absolute(0).row();
    assert_eq!(row.marks(1).collect::<String>(), "\u{301}\u{323}");
    assert_eq!(row.marks(2).collect::<String>(), "\u{308}");
}

#[test]
fn long_history_keeps_the_tiles_of_an_image() {
    let mut term = fed(PACKED, 2, 20, "\x1bPq\"1;1;8;8#1;2;0;0;0#1!8~\x1b\\");
    let shown = |term: &Term, line: usize| {
        term.grid()
            .absolute(line)
            .tiles()
            .iter()
            .map(|tile| (tile.column, tile.x, tile.y, tile.width, tile.height))
            .collect::<Vec<_>>()
    };
    let before = shown(&term, 0);
    feed(&mut term, "\r\n\r\n\r\n");
    assert_eq!(before.len(), 1);
    assert!(term.grid().history() > 0);
    assert_eq!(shown(&term, 0), before);
}

#[test]
fn long_history_drops_the_oldest_lines_at_its_limit() {
    let term = numbered(10_500, 11_000);
    assert_eq!(term.grid().history(), 10_500);
    assert_eq!(row(&term, 0), "line 497");
}

#[test]
fn scrolled_since_counts_the_lines_dropped_from_a_long_history() {
    let mut term = numbered(10_500, 11_000);
    let stamp = term.grid().stamp();
    feed(&mut term, &"\r\n".repeat(600));
    let scrolled = term.grid().scrolled_since(stamp).unwrap();
    assert_eq!((scrolled.added, scrolled.dropped), (600, 600));
}

#[test]
fn unread_line_that_left_a_long_history_is_lost() {
    let mut term = Term::new(2, 20, 10_500);
    let position = term.position();
    feed(&mut term, "first\r\n");
    feed(&mut term, &"\r\n".repeat(10_600));
    assert!(term.since(position).unwrap().lost);
}

#[test]
fn unread_line_that_a_program_erased_from_a_long_history_is_not_lost() {
    let mut term = Term::new(2, 20, PACKED);
    let position = term.position();
    feed(&mut term, "first\r\n\r\n\r\n\x1b[3Jlast");
    let fresh = term.since(position).unwrap();
    assert!(!fresh.lost);
}

#[test]
fn erasing_the_saved_lines_empties_a_long_history() {
    let mut term = numbered(PACKED, 700);
    feed(&mut term, "\x1b[3J");
    assert_eq!(term.grid().total(), 4);
    assert_eq!(row(&term, 0), "line 697");
}

#[test]
fn deleting_lines_from_the_top_keeps_them_out_of_a_long_history() {
    let mut term = fed(PACKED, 3, 20, "a\r\nb\r\nc");
    feed(&mut term, "\x1b[H\x1b[2M");
    assert_eq!(term.grid().history(), 0);
    assert_eq!(row(&term, 0), "c");
}

#[test]
fn rows_of_a_long_history_return_to_a_taller_screen() {
    let mut term = numbered(PACKED, 700);
    term.resize(10, 20);
    assert_eq!(term.grid().row(0).cells().len(), 20);
    assert_eq!(row(&term, term.grid().history()), "line 691");
}

#[test]
fn long_history_rewraps_its_rows_as_a_short_one() {
    let input = varied(1200);
    let [mut long, mut short] = [PACKED, CELLS].map(|limit| fed(limit, 5, 20, &input));
    for cols in [7, 33, 20] {
        long.resize(5, cols);
        short.resize(5, cols);
        assert_eq!(described(&long), described(&short));
    }
}

#[test]
fn long_history_moves_a_wide_character_that_does_not_fit_to_the_next_row() {
    let mut term = packed("abc\u{65E5}d");
    term.resize(2, 4);
    assert_eq!(row(&term, 0), "abc");
    assert_eq!(row(&term, 1), "\u{65E5}d");
}

#[test]
fn long_history_keeps_its_limit_after_a_narrower_width() {
    let mut term = fed(10_001, 2, 20, &"0123456789\r\n".repeat(10_001));
    term.resize(2, 5);
    assert_eq!(term.grid().history(), 10_001);
}

#[test]
fn short_history_takes_new_rows_after_a_resize() {
    let mut term = numbered(CELLS, 700);
    term.resize(4, 10);
    feed(&mut term, "new\r\nrows\r\n");
    assert_eq!(term.grid().history(), 699);
    assert_eq!(row(&term, 0), "line 0");
    assert_eq!(row(&term, 700), "new");
}

#[test]
fn packing_a_short_history_keeps_its_rows() {
    let mut term = fed(CELLS, 5, 20, &varied(1200));
    let rows = described(&term);
    pack(&mut term);
    assert_eq!(described(&term), rows);
}

#[test]
fn pack_tells_whether_rows_are_left_to_pack() {
    let mut term = numbered(CELLS, 100);
    assert_eq!(
        [60, 60, 60].map(|count| term.pack(count)),
        [true, false, false]
    );
}

#[test]
fn rows_after_a_pack_push_out_the_oldest_ones_at_the_limit() {
    let [mut term, mut twin] = [CELLS, CELLS].map(|limit| numbered(limit, 11_000));
    pack(&mut term);
    for count in [300, 9_600, 600] {
        let input = varied(count);
        feed(&mut term, &input);
        feed(&mut twin, &input);
        assert_eq!(term.grid().history(), CELLS);
        assert_eq!(text(&term), text(&twin));
    }
}

#[test]
fn scrolled_since_counts_the_lines_dropped_after_a_pack() {
    let mut term = numbered(CELLS, 11_000);
    let stamp = term.grid().stamp();
    pack(&mut term);
    feed(&mut term, &"\r\n".repeat(600));
    let scrolled = term.grid().scrolled_since(stamp).unwrap();
    assert_eq!((scrolled.added, scrolled.dropped), (600, 600));
}

#[test]
fn unread_line_that_left_a_packed_short_history_is_lost() {
    let mut term = Term::new(2, 20, CELLS);
    let position = term.position();
    feed(&mut term, "first\r\n\r\n");
    pack(&mut term);
    assert!(!term.since(position).unwrap().lost);
    feed(&mut term, &"\r\n".repeat(CELLS));
    assert!(term.since(position).unwrap().lost);
}

#[test]
fn pack_reaches_the_primary_screen_under_the_alternate_one() {
    let mut term = numbered(CELLS, 700);
    let lines = text(&term);
    feed(&mut term, "\x1b[?1049h");
    assert!(term.pack(256));
    pack(&mut term);
    feed(&mut term, "\x1b[?1049l");
    assert_eq!(text(&term), lines);
}

#[test]
fn pack_leaves_rows_of_an_earlier_width_to_the_rewrap() {
    let mut term = numbered(CELLS, 700);
    term.resize_view(4, 5);
    assert!(!term.pack(256));
    assert!(term.is_stale());
}

#[test]
fn packed_short_history_rewraps_its_rows_after_a_resize() {
    let input = varied(1200);
    let [mut term, mut twin] = [CELLS, CELLS].map(|limit| fed(limit, 5, 20, &input));
    pack(&mut term);
    term.resize(9, 7);
    twin.resize(9, 7);
    assert_eq!(described(&term), described(&twin));
}

#[test]
fn styles_of_a_long_history_outlive_a_reclaim_of_the_unused_ones() {
    let mut term = packed("\x1b[38;2;1;2;3mkept\x1b[m");
    let mut input = String::new();
    for number in 0..70_000 {
        let _ = write!(input, "\x1b[38;2;9;{};{}mx\r", number / 256, number % 256);
    }
    feed(&mut term, &input);
    let cell = term.grid().absolute(0).row().cell(0);
    assert_eq!(
        term.style(cell.style()).foreground,
        Color::rgb(Rgb::new(1, 2, 3))
    );
}

fn search(term: &Term, query: Query) -> Vec<Span> {
    let mut finder = Finder::default();
    term.follow(&mut finder);
    finder.set_query(Some(query));
    finder.scan(usize::MAX);
    finder.spans(term, 0..term.grid().total())
}

#[test]
fn search_finds_every_match_of_a_long_history() {
    let query = || Query::regex("(output of|link|wraps)", Case::Smart).unwrap();
    let input = varied(1200);
    let long = search(&fed(PACKED, 5, 20, &input), query());
    assert_eq!(long, search(&fed(CELLS, 5, 20, &input), query()));
    assert_eq!(long.len(), 400);
}

#[test]
fn search_finds_a_match_over_the_wrapped_rows_of_a_long_line() {
    let line = "0123456789".repeat(1200) + "needle";
    let term = fed(PACKED, 2, 7, &format!("{line}\r\n\r\n\r\n"));
    let start = line.len() - 6;
    assert_eq!(
        search(&term, Query::literal("needle", Case::Smart).unwrap()),
        [Span {
            start: Point {
                line: start / 7,
                column: start % 7
            },
            end: Point {
                line: (start + 5) / 7,
                column: (start + 5) % 7
            },
        }]
    );
}

#[test]
fn finder_follows_a_long_history_that_grows_past_its_limit() {
    let mut term = numbered(10_500, 10_000);
    let mut finder = Finder::default();
    term.follow(&mut finder);
    finder.set_query(Some(Query::literal("line 9", Case::Smart).unwrap()));
    finder.scan(usize::MAX);
    for number in 0..12 {
        feed(&mut term, &format!("line 9 again {number}\r\n").repeat(97));
        term.follow(&mut finder);
        finder.scan(usize::MAX);
    }
    assert_eq!(
        finder.spans(&term, 0..term.grid().total()),
        search(&term, Query::literal("line 9", Case::Smart).unwrap())
    );
}

#[test]
fn finder_keeps_its_matches_when_the_history_is_packed() {
    let mut term = numbered(CELLS, 9_000);
    let mut finder = Finder::default();
    term.follow(&mut finder);
    finder.set_query(Some(Query::literal("line 8", Case::Smart).unwrap()));
    finder.scan(usize::MAX);
    for number in 0..12 {
        term.pack(1_000);
        feed(&mut term, &format!("line 8 again {number}\r\n").repeat(97));
        term.follow(&mut finder);
        finder.scan(usize::MAX);
    }
    assert_eq!(
        finder.spans(&term, 0..term.grid().total()),
        search(&term, Query::literal("line 8", Case::Smart).unwrap())
    );
}

#[test]
fn text_of_a_long_history_joins_wrapped_rows() {
    let input = varied(1200);
    assert_eq!(
        text(&fed(PACKED, 5, 20, &input)),
        text(&fed(CELLS, 5, 20, &input))
    );
}

#[test]
fn prompt_rows_of_a_long_history_are_found() {
    let input = varied(1200);
    let [long, short] = [PACKED, CELLS].map(|limit| fed(limit, 5, 20, &input));
    let prompts = |term: &Term| {
        std::iter::successors(term.prompt_before(term.grid().total() - 1), |&line| {
            term.prompt_before(line)
        })
        .collect::<Vec<_>>()
    };
    assert_eq!(prompts(&long), prompts(&short));
    assert_eq!(prompts(&long).len(), 133);
}

#[test]
fn snapshot_of_a_long_history_rebuilds_its_rows() {
    let term = fed(PACKED, 5, 20, &varied(700));
    let mut copy = Term::new(5, 20, PACKED);
    Parser::new().advance(&mut copy, &term.snapshot());
    assert_eq!(described(&copy), described(&term));
}
