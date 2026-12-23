use dartel_search::{Case, Query};
use dartel_term::{
    Ambiguous, Finder, Point, PromptClick, Selection, Span, Target, Term, path_candidate,
};
use dartel_vt::Parser;

fn fed(lines: usize, cols: usize, input: &str) -> Term {
    let mut term = Term::new(lines, cols, 100);
    Parser::new().advance(&mut term, input.as_bytes());
    term
}

fn feed(term: &mut Term, input: &str) {
    Parser::new().advance(term, input.as_bytes());
}

fn finder(term: &Term, text: &str) -> Finder {
    let mut finder = Finder::default();
    term.follow(&mut finder);
    finder.set_query(Some(Query::literal(text, Case::Smart).unwrap()));
    finder
}

fn found(term: &Term, finder: &mut Finder, limit: usize) -> Vec<Span> {
    term.follow(finder);
    finder.scan(limit);
    finder.spans(term, 0..term.grid().total())
}

fn widened(lines: usize, cols: usize, input: &str) -> Term {
    let mut term = Term::new(lines, cols, 100);
    term.set_ambiguous(Ambiguous::Wide);
    Parser::new().advance(&mut term, input.as_bytes());
    term
}

fn span(start: (usize, usize), end: (usize, usize)) -> Span {
    Span {
        start: Point {
            line: start.0,
            column: start.1,
        },
        end: Point {
            line: end.0,
            column: end.1,
        },
    }
}

#[test]
fn term_search_reports_screen_positions() {
    let term = fed(3, 10, "foo bar\r\nBar foo");
    assert_eq!(
        term.search(&Query::literal("bar", Case::Smart).unwrap(), usize::MAX),
        [span((0, 4), (0, 6)), span((1, 0), (1, 2))]
    );
}

#[test]
fn term_search_covers_history_lines() {
    let term = fed(2, 10, "first\r\nsecond\r\nthird\r\nfourth");
    assert_eq!(
        term.search(&Query::literal("first", Case::Smart).unwrap(), usize::MAX),
        [span((0, 0), (0, 4))]
    );
    assert_eq!(
        term.search(&Query::literal("fourth", Case::Smart).unwrap(), usize::MAX),
        [span((3, 0), (3, 5))]
    );
}

#[test]
fn term_search_follows_wrapped_rows() {
    let term = fed(3, 5, "abcdefgh\r\ndefg");
    assert_eq!(
        term.search(&Query::literal("defg", Case::Smart).unwrap(), usize::MAX),
        [span((0, 3), (1, 1)), span((2, 0), (2, 3))]
    );
}

#[test]
fn term_search_does_not_join_unwrapped_rows() {
    let term = fed(3, 5, "abc\r\ndef");
    assert_eq!(
        term.search(&Query::literal("cd", Case::Smart).unwrap(), usize::MAX),
        []
    );
}

#[test]
fn term_search_maps_wide_and_combined_cells_to_columns() {
    let term = fed(2, 12, "\u{3042}\u{3044}x\u{3046}e\u{0301}y");
    assert_eq!(
        term.search(&Query::literal("x", Case::Smart).unwrap(), usize::MAX),
        [span((0, 4), (0, 4))]
    );
    assert_eq!(
        term.search(
            &Query::literal("\u{3044}", Case::Smart).unwrap(),
            usize::MAX
        ),
        [span((0, 2), (0, 2))]
    );
    assert_eq!(
        term.search(&Query::literal("y", Case::Smart).unwrap(), usize::MAX),
        [span((0, 8), (0, 8))]
    );
    assert_eq!(
        term.search(
            &Query::literal("e\u{0301}", Case::Smart).unwrap(),
            usize::MAX
        ),
        [span((0, 7), (0, 7))]
    );
}

#[test]
fn term_search_maps_wide_ambiguous_characters_to_columns() {
    let term = widened(1, 10, "\u{25CB}x\u{2605}y");
    assert_eq!(
        term.search(&Query::literal("x", Case::Smart).unwrap(), usize::MAX),
        [span((0, 2), (0, 2))]
    );
    assert_eq!(
        term.search(
            &Query::literal("\u{2605}", Case::Smart).unwrap(),
            usize::MAX
        ),
        [span((0, 3), (0, 3))]
    );
    assert_eq!(
        term.search(&Query::literal("y", Case::Smart).unwrap(), usize::MAX),
        [span((0, 5), (0, 5))]
    );
}

#[test]
fn text_of_wide_ambiguous_characters_has_no_spacer() {
    let term = widened(1, 10, "\u{25CB}x\u{2605}y");
    assert_eq!(term.text(span((0, 0), (0, 9))), "\u{25CB}x\u{2605}y");
}

#[test]
fn term_search_treats_skipped_cells_as_spaces() {
    let term = fed(1, 10, "a\x1b[1;4Hb");
    assert_eq!(
        term.search(&Query::literal("a  b", Case::Smart).unwrap(), usize::MAX),
        [span((0, 0), (0, 3))]
    );
}

#[test]
fn term_search_keeps_the_newest_matches_up_to_the_limit() {
    let term = fed(2, 10, "aaa\r\na");
    assert_eq!(
        term.search(&Query::literal("a", Case::Smart).unwrap(), 2),
        [span((0, 2), (0, 2)), span((1, 0), (1, 0))]
    );
}

#[test]
fn finder_finds_matches_in_lines_added_after_the_first_scan() {
    let mut term = fed(2, 10, "foo\r\nbar");
    let mut finder = finder(&term, "foo");
    assert_eq!(
        found(&term, &mut finder, usize::MAX),
        [span((0, 0), (0, 2))]
    );
    feed(&mut term, "\r\nfoo\r\nbaz");
    assert_eq!(
        found(&term, &mut finder, usize::MAX),
        [span((0, 0), (0, 2)), span((2, 0), (2, 2))]
    );
}

#[test]
fn finder_moves_matches_up_when_a_full_history_drops_lines() {
    let mut term = Term::new(2, 10, 3);
    feed(&mut term, "a1\r\nfoo\r\nb\r\nc");
    let mut finder = finder(&term, "foo");
    assert_eq!(
        found(&term, &mut finder, usize::MAX),
        [span((1, 0), (1, 2))]
    );
    feed(&mut term, "\r\nd\r\ne");
    term.follow(&mut finder);
    assert_eq!(finder.line(), Some(0));
    assert_eq!(
        found(&term, &mut finder, usize::MAX),
        [span((0, 0), (0, 2))]
    );
}

#[test]
fn finder_drops_the_matches_of_lines_that_leave_the_history() {
    let mut term = Term::new(2, 10, 3);
    feed(&mut term, "a1\r\nfoo\r\nb\r\nc");
    let mut finder = finder(&term, "a1");
    assert_eq!(found(&term, &mut finder, usize::MAX).len(), 1);
    feed(&mut term, "\r\nd\r\ne");
    term.follow(&mut finder);
    assert!(finder.is_empty());
}

#[test]
fn finder_rereads_every_line_after_output_goes_around_the_whole_grid() {
    let mut term = Term::new(2, 10, 3);
    feed(&mut term, "1\r\n2\r\n3\r\n4\r\n5");
    let mut finder = finder(&term, "x");
    assert_eq!(found(&term, &mut finder, usize::MAX), []);
    feed(&mut term, "\r\nx\r\n7\r\n8\r\n9\r\n0");
    assert_eq!(
        found(&term, &mut finder, usize::MAX),
        [span((0, 0), (0, 0))]
    );
}

#[test]
fn finder_drops_matches_of_screen_rows_that_change() {
    let mut term = fed(3, 10, "foo");
    let mut finder = finder(&term, "foo");
    assert_eq!(found(&term, &mut finder, usize::MAX).len(), 1);
    feed(&mut term, "\rbar");
    assert_eq!(found(&term, &mut finder, usize::MAX), []);
    feed(&mut term, "\r\nfoo");
    assert_eq!(
        found(&term, &mut finder, usize::MAX),
        [span((1, 0), (1, 2))]
    );
}

#[test]
fn finder_keeps_a_match_over_a_wrapped_row_that_enters_the_history() {
    let mut term = fed(2, 5, "abcdefgh");
    let mut finder = finder(&term, "defg");
    assert_eq!(
        found(&term, &mut finder, usize::MAX),
        [span((0, 3), (1, 1))]
    );
    feed(&mut term, "\r\n\r\n");
    assert_eq!(
        found(&term, &mut finder, usize::MAX),
        [span((0, 3), (1, 1))]
    );
}

fn numbered(lines: usize) -> Term {
    let mut term = Term::new(2, 10, 100);
    feed(&mut term, &vec!["a"; lines].join("\r\n"));
    term
}

fn searched(term: &Term, text: &str, limit: usize) -> Finder {
    let mut finder = finder(term, text);
    finder.scan(limit);
    finder
}

#[test]
fn finder_starts_at_the_newest_match() {
    let finder = searched(&numbered(5), "a", 2);
    assert_eq!(finder.line(), Some(4));
    assert_eq!((finder.position(), finder.len()), (2, 2));
    assert!(finder.partial());
    assert!(!finder.pending(2));
}

#[test]
fn finder_is_whole_when_every_line_was_scanned() {
    let finder = searched(&numbered(3), "a", 9);
    assert_eq!((finder.position(), finder.len()), (3, 3));
    assert!(!finder.partial());
}

#[test]
fn finder_without_a_query_is_whole_and_has_no_match() {
    let mut finder = Finder::default();
    numbered(3).follow(&mut finder);
    finder.scan(9);
    assert!(!finder.partial());
    assert_eq!(finder.position(), 0);
    assert_eq!(finder.line(), None);
}

#[test]
fn finder_steps_past_the_limit_to_every_older_match() {
    let mut finder = searched(&numbered(5), "a", 2);
    let lines: Vec<_> = (0..5)
        .map(|_| {
            finder.step(false, 2);
            finder.line()
        })
        .collect();
    assert_eq!(lines, [3, 2, 1, 0, 4].map(Some));
}

#[test]
fn finder_steps_from_the_newest_match_to_the_oldest_and_on() {
    let mut finder = searched(&numbered(5), "a", 2);
    let lines: Vec<_> = (0..5)
        .map(|_| {
            finder.step(true, 2);
            finder.line()
        })
        .collect();
    assert_eq!(lines, [0, 1, 2, 3, 4].map(Some));
}

#[test]
fn finder_steps_back_from_the_oldest_match_to_the_newest() {
    let mut finder = searched(&numbered(5), "a", 2);
    finder.step(true, 2);
    assert_eq!(finder.line(), Some(0));
    finder.step(false, 2);
    assert_eq!(finder.line(), Some(4));
}

#[test]
fn finder_stays_on_its_only_match() {
    let mut finder = searched(&fed(2, 10, "foo"), "foo", 2);
    finder.step(true, 2);
    assert_eq!(finder.line(), Some(0));
    finder.step(false, 2);
    assert_eq!(finder.line(), Some(0));
}

#[test]
fn finder_without_a_match_has_no_step() {
    let mut finder = searched(&numbered(3), "x", 2);
    finder.step(false, 2);
    assert_eq!(finder.line(), None);
}

#[test]
fn finder_steps_to_older_matches_of_the_line_that_the_limit_cuts() {
    let term = fed(1, 10, "aaaa");
    let mut finder = searched(&term, "a", 2);
    finder.step(false, 2);
    finder.step(false, 2);
    assert_eq!(finder.marks(&term, 0..1).0, Some(span((0, 1), (0, 1))));
    assert_eq!(finder.len(), 4);
}

#[test]
fn finder_stays_on_its_match_while_newer_ones_arrive() {
    let mut term = numbered(3);
    let mut finder = searched(&term, "a", 9);
    feed(&mut term, "\r\na\r\na");
    term.follow(&mut finder);
    finder.scan(9);
    assert_eq!(finder.line(), Some(2));
    assert_eq!((finder.position(), finder.len()), (3, 5));
}

#[test]
fn finder_leaves_new_text_unscanned_while_enough_newer_matches_are_known() {
    let mut term = numbered(2);
    let mut finder = searched(&term, "a", 2);
    feed(&mut term, "\r\na\r\na\r\na");
    term.follow(&mut finder);
    assert!(finder.pending(2));
    finder.scan(2);
    assert_eq!(finder.len(), 3);
    assert!(!finder.pending(2));
    assert!(finder.partial());
    finder.step(true, 2);
    finder.step(true, 2);
    assert_eq!(finder.line(), Some(3));
}

#[test]
fn finder_starts_at_the_newest_of_the_first_matches_to_arrive() {
    let mut term = fed(2, 10, "x\r\ny");
    let mut finder = searched(&term, "a", 2);
    assert!(finder.is_empty());
    feed(&mut term, "\r\na\r\na\r\na");
    term.follow(&mut finder);
    finder.scan(2);
    assert_eq!(finder.line(), Some(4));
    assert_eq!(finder.len(), 2);
    assert!(finder.partial());
}

#[test]
fn finder_stays_on_its_match_when_a_row_above_it_changes_its_length() {
    let mut term = fed(3, 10, "foo 9\r\nfoo\r\nend");
    let mut finder = searched(&term, "foo", 9);
    assert_eq!(finder.line(), Some(1));
    feed(&mut term, "\x1b[1;1Hfoo 100");
    term.follow(&mut finder);
    assert_eq!(finder.line(), Some(1));
    finder.scan(9);
    assert_eq!(finder.line(), Some(1));
    assert_eq!((finder.position(), finder.len()), (2, 2));
}

#[test]
fn finder_goes_to_an_older_match_when_the_row_of_its_match_changes() {
    let mut term = fed(3, 10, "foo\r\nbar\r\nfoo");
    let mut finder = searched(&term, "foo", 9);
    assert_eq!(finder.line(), Some(2));
    feed(&mut term, "\rbaz");
    term.follow(&mut finder);
    finder.scan(9);
    assert_eq!(finder.line(), Some(0));
}

#[test]
fn finder_goes_to_the_oldest_match_left_when_the_line_of_its_match_leaves() {
    let mut term = Term::new(2, 10, 3);
    feed(&mut term, "a\r\na\r\nb\r\na\r\nb");
    let mut finder = searched(&term, "a", 9);
    finder.step(true, 9);
    assert_eq!(finder.line(), Some(0));
    feed(&mut term, "\r\nb\r\nb");
    term.follow(&mut finder);
    finder.scan(9);
    assert_eq!(finder.line(), Some(1));
    assert_eq!((finder.position(), finder.len()), (1, 1));
}

#[test]
fn finder_keeps_the_newest_matches_up_to_the_limit_as_lines_leave() {
    let mut term = Term::new(2, 10, 3);
    feed(&mut term, "a\r\na\r\na\r\na\r\na");
    let mut finder = finder(&term, "a");
    assert_eq!(
        found(&term, &mut finder, 2),
        [span((3, 0), (3, 0)), span((4, 0), (4, 0))]
    );
    feed(&mut term, "\r\nb");
    assert_eq!(
        found(&term, &mut finder, 2),
        [span((2, 0), (2, 0)), span((3, 0), (3, 0))]
    );
    assert!(!finder.pending(2));
}

#[test]
fn marks_cover_the_matches_of_lines_older_than_the_scanned_ones() {
    let term = numbered(6);
    let finder = searched(&term, "a", 2);
    assert_eq!(
        finder.marks(&term, 1..3),
        (None, vec![span((1, 0), (1, 0)), span((2, 0), (2, 0))])
    );
    assert_eq!(
        finder.marks(&term, 4..6),
        (
            Some(span((5, 0), (5, 0))),
            vec![span((4, 0), (4, 0)), span((5, 0), (5, 0))]
        )
    );
}

#[test]
fn marks_cover_a_match_that_starts_above_the_asked_lines() {
    let term = fed(4, 5, "abcdefgh\r\na\r\na");
    let mut finder = Finder::default();
    term.follow(&mut finder);
    finder.set_query(Some(Query::regex("defg|a", Case::Smart).unwrap()));
    finder.scan(1);
    assert_eq!(
        finder.marks(&term, 1..2),
        (None, vec![span((0, 3), (1, 1))])
    );
}

#[test]
fn marks_cover_lines_that_arrived_after_the_last_scan() {
    let mut term = numbered(2);
    let mut finder = searched(&term, "a", 9);
    feed(&mut term, "\r\na");
    term.follow(&mut finder);
    assert_eq!(
        finder.marks(&term, 1..3),
        (
            Some(span((1, 0), (1, 0))),
            vec![span((1, 0), (1, 0)), span((2, 0), (2, 0))]
        )
    );
}

#[test]
fn finder_reads_the_reflowed_rows_after_a_resize() {
    let mut term = fed(2, 10, "foo bar");
    let mut finder = finder(&term, "bar");
    assert_eq!(
        found(&term, &mut finder, usize::MAX),
        [span((0, 4), (0, 6))]
    );
    term.resize(2, 5);
    assert_eq!(
        found(&term, &mut finder, usize::MAX),
        [span((0, 4), (1, 1))]
    );
}

#[test]
fn finder_reads_the_older_rows_again_after_a_rewrap() {
    let mut term = fed(2, 10, "foo bar\r\nx\r\ny");
    term.resize_view(2, 5);
    let mut finder = finder(&term, "bar");
    assert_eq!(
        found(&term, &mut finder, usize::MAX),
        [span((0, 4), (0, 6))]
    );
    term.rewrap();
    assert_eq!(
        found(&term, &mut finder, usize::MAX),
        [span((0, 4), (1, 1))]
    );
}

#[test]
fn finder_maps_only_the_matches_of_the_asked_lines() {
    let term = fed(3, 10, "foo\r\nbar\r\nfoo");
    let mut finder = finder(&term, "foo");
    finder.scan(usize::MAX);
    assert_eq!(finder.spans(&term, 1..3), [span((2, 0), (2, 2))]);
}

fn at(line: usize, column: usize) -> Point {
    Point { line, column }
}

#[test]
fn word_at_selects_the_word_under_the_point() {
    let term = fed(1, 20, "ls src/main.rs now");
    assert_eq!(term.word_at(at(0, 5)), Some(span((0, 3), (0, 13))));
}

#[test]
fn word_at_stops_at_separators() {
    let term = fed(1, 20, "(a,b) \"c d\"");
    assert_eq!(term.word_at(at(0, 1)), Some(span((0, 1), (0, 1))));
    assert_eq!(term.word_at(at(0, 3)), Some(span((0, 3), (0, 3))));
    assert_eq!(term.word_at(at(0, 7)), Some(span((0, 7), (0, 7))));
}

#[test]
fn word_at_is_absent_on_blanks_and_separators() {
    let term = fed(1, 10, "a (b");
    for column in [1, 2, 6] {
        assert_eq!(term.word_at(at(0, column)), None);
    }
}

#[test]
fn word_at_follows_a_wrapped_row() {
    let term = fed(3, 5, "ab cdefghij k");
    assert_eq!(term.word_at(at(1, 2)), Some(span((0, 3), (2, 0))));
}

#[test]
fn word_at_does_not_cross_a_line_break() {
    let term = fed(2, 5, "abcde\r\nfgh");
    assert_eq!(term.word_at(at(0, 2)), Some(span((0, 0), (0, 4))));
    assert_eq!(term.word_at(at(1, 0)), Some(span((1, 0), (1, 2))));
}

#[test]
fn word_at_covers_wide_characters_from_either_cell() {
    let term = fed(1, 10, "a \u{3042}\u{3044} b");
    for column in 2..=5 {
        assert_eq!(term.word_at(at(0, column)), Some(span((0, 2), (0, 5))));
    }
}

#[test]
fn word_at_covers_wide_ambiguous_characters_from_either_cell() {
    let term = widened(1, 10, "a \u{25CB}\u{2605} b");
    for column in 2..=5 {
        assert_eq!(term.word_at(at(0, column)), Some(span((0, 2), (0, 5))));
    }
}

#[test]
fn word_at_clamps_a_point_outside_the_grid() {
    let term = fed(1, 5, "abcde");
    assert_eq!(term.word_at(at(9, 9)), Some(span((0, 0), (0, 4))));
}

#[test]
fn next_word_skips_the_rest_of_the_word_and_the_separators() {
    let term = fed(1, 20, "ls  (src) now");
    assert_eq!(term.next_word(at(0, 0)), Some(at(0, 5)));
    assert_eq!(term.next_word(at(0, 5)), Some(at(0, 10)));
}

#[test]
fn next_word_starts_from_a_blank() {
    let term = fed(1, 10, "a   b");
    assert_eq!(term.next_word(at(0, 2)), Some(at(0, 4)));
}

#[test]
fn next_word_crosses_a_line_break_to_the_word_that_starts_the_next_line() {
    let term = fed(2, 5, "abcde\r\nfgh");
    assert_eq!(term.next_word(at(0, 1)), Some(at(1, 0)));
}

#[test]
fn next_word_continues_a_word_over_a_wrapped_row() {
    let term = fed(3, 5, "abcdefgh ij");
    assert_eq!(term.next_word(at(0, 1)), Some(at(1, 4)));
}

#[test]
fn next_word_starts_from_a_line_in_the_history() {
    let term = fed(2, 5, "ab\r\ncd\r\nef");
    assert_eq!(term.next_word(at(0, 0)), Some(at(1, 0)));
}

#[test]
fn next_word_skips_the_second_half_of_a_wide_character() {
    let term = fed(1, 10, "\u{3042}\u{3044} b");
    assert_eq!(term.next_word(at(0, 0)), Some(at(0, 5)));
}

#[test]
fn next_word_is_absent_after_the_last_word() {
    let term = fed(2, 10, "a b");
    assert_eq!(term.next_word(at(0, 2)), None);
}

#[test]
fn next_word_clamps_a_point_outside_the_grid() {
    let term = fed(1, 5, "a b");
    assert_eq!(term.next_word(at(9, 9)), None);
}

#[test]
fn previous_word_goes_to_the_start_of_the_word_that_holds_the_point() {
    let term = fed(1, 20, "ls src/main.rs now");
    assert_eq!(term.previous_word(at(0, 7)), Some(at(0, 3)));
}

#[test]
fn previous_word_from_the_start_of_a_word_goes_to_the_word_before() {
    let term = fed(1, 20, "ls  (src) now");
    assert_eq!(term.previous_word(at(0, 10)), Some(at(0, 5)));
    assert_eq!(term.previous_word(at(0, 5)), Some(at(0, 0)));
}

#[test]
fn previous_word_crosses_a_line_break() {
    let term = fed(2, 5, "abcde\r\nfgh");
    assert_eq!(term.previous_word(at(1, 0)), Some(at(0, 0)));
}

#[test]
fn previous_word_follows_a_wrapped_row_back_to_the_start_of_the_word() {
    let term = fed(3, 5, "ab cdefghij k");
    assert_eq!(term.previous_word(at(2, 0)), Some(at(0, 3)));
}

#[test]
fn previous_word_goes_to_the_first_half_of_a_wide_character() {
    let term = fed(1, 10, "a \u{3042}\u{3044} b");
    assert_eq!(term.previous_word(at(0, 7)), Some(at(0, 2)));
}

#[test]
fn previous_word_is_absent_before_the_first_word() {
    let term = fed(1, 10, "  a");
    assert_eq!(term.previous_word(at(0, 2)), None);
    assert_eq!(term.previous_word(at(0, 0)), None);
}

#[test]
fn line_at_covers_the_whole_wrapped_line() {
    let term = fed(4, 5, "x\r\nabcdefgh\r\ny");
    assert_eq!(term.line_at(at(2, 1)), span((1, 0), (2, 4)));
    assert_eq!(term.line_at(at(1, 4)), span((1, 0), (2, 4)));
    assert_eq!(term.line_at(at(0, 0)), span((0, 0), (0, 4)));
    assert_eq!(term.line_at(at(9, 0)), span((3, 0), (3, 4)));
}

#[test]
fn target_at_prefers_the_osc_8_link() {
    let term = fed(1, 20, "\x1b]8;;https://e.test/x\x07docs\x1b]8;;\x07");
    assert_eq!(
        term.target_at(at(0, 2)),
        Some(Target::Url("https://e.test/x".to_owned()))
    );
}

#[test]
fn target_at_uses_the_wide_cell_for_a_spacer() {
    let term = fed(1, 10, "\x1b]8;;mailto:a@e.test\x07\u{3042}\x1b]8;;\x07");
    assert_eq!(
        term.target_at(at(0, 1)),
        Some(Target::Url("mailto:a@e.test".to_owned()))
    );
}

#[test]
fn target_at_accepts_the_listed_link_schemes_in_any_case() {
    for uri in [
        "http://e.test",
        "HTTPS://e.test",
        "ftp://e.test",
        "File:///tmp/a",
        "mailto:a@e.test",
    ] {
        let term = fed(1, 10, &format!("\x1b]8;;{uri}\x07x\x1b]8;;\x07"));
        assert_eq!(term.target_at(at(0, 0)), Some(Target::Url(uri.to_owned())));
    }
}

#[test]
fn target_at_ignores_a_link_with_another_scheme() {
    for uri in [
        "javascript:alert(1)",
        "x-app://run",
        "ht",
        "\u{3042}\u{3044}",
    ] {
        let term = fed(1, 10, &format!("\x1b]8;;{uri}\x07x\x1b]8;;\x07"));
        assert_eq!(term.target_at(at(0, 0)), None);
    }
}

#[test]
fn target_at_finds_a_url_in_the_text() {
    let term = fed(1, 40, "see https://e.test/a?b=1, ok");
    assert_eq!(
        term.target_at(at(0, 10)),
        Some(Target::Url("https://e.test/a?b=1".to_owned()))
    );
}

#[test]
fn target_at_finds_a_url_across_a_wrapped_row() {
    let term = fed(3, 10, "https://e.test/abc/def end");
    assert_eq!(
        term.target_at(at(1, 3)),
        Some(Target::Url("https://e.test/abc/def".to_owned()))
    );
}

#[test]
fn target_at_returns_a_path_candidate_for_other_words() {
    let term = fed(1, 40, "error at src/main.rs:12:5: bad");
    assert_eq!(
        term.target_at(at(0, 12)),
        Some(Target::Path("src/main.rs".to_owned()))
    );
}

#[test]
fn target_at_is_absent_on_a_blank() {
    let term = fed(1, 10, "a b");
    assert_eq!(term.target_at(at(0, 1)), None);
    assert_eq!(term.target_at(at(0, 8)), None);
}

#[test]
fn target_at_is_absent_when_the_word_is_only_punctuation() {
    let term = fed(1, 10, "a ... b");
    assert_eq!(term.target_at(at(0, 3)), None);
}

#[test]
fn link_at_covers_the_cells_of_an_osc_8_link() {
    let term = fed(1, 20, "go \x1b]8;;https://e.test/x\x07docs\x1b]8;;\x07 now");
    assert_eq!(
        term.link_at(at(0, 4)).map(|(_, span)| span),
        Some(span((0, 3), (0, 6)))
    );
}

#[test]
fn link_at_covers_the_url_in_the_text() {
    let term = fed(1, 40, "see https://e.test/a?b=1, ok");
    assert_eq!(
        term.link_at(at(0, 10)).map(|(_, span)| span),
        Some(span((0, 4), (0, 23)))
    );
}

#[test]
fn link_at_covers_a_url_across_a_wrapped_row() {
    let term = fed(3, 10, "https://e.test/abc/def end");
    assert_eq!(
        term.link_at(at(1, 3)).map(|(_, span)| span),
        Some(span((0, 0), (2, 1)))
    );
}

#[test]
fn link_at_covers_a_url_after_a_wide_character() {
    let term = fed(1, 30, "\u{3042} https://e.test/a");
    assert_eq!(
        term.link_at(at(0, 5)).map(|(_, span)| span),
        Some(span((0, 3), (0, 18)))
    );
}

#[test]
fn link_at_covers_only_the_path_of_a_location() {
    let term = fed(1, 40, "error at src/main.rs:12:5: bad");
    assert_eq!(
        term.link_at(at(0, 12)).map(|(_, span)| span),
        Some(span((0, 9), (0, 19)))
    );
}

#[test]
fn link_at_is_absent_for_a_link_with_another_scheme() {
    let term = fed(1, 10, "\x1b]8;;x-app://run\x07x\x1b]8;;\x07");
    assert_eq!(term.link_at(at(0, 0)), None);
}

#[test]
fn path_candidate_drops_the_line_and_the_column() {
    assert_eq!(path_candidate("src/main.rs:12:5"), "src/main.rs");
    assert_eq!(path_candidate("src/main.rs:12"), "src/main.rs");
    assert_eq!(path_candidate("src/main.rs:12:5:"), "src/main.rs");
}

#[test]
fn path_candidate_drops_trailing_punctuation() {
    assert_eq!(path_candidate("notes.txt."), "notes.txt");
    assert_eq!(path_candidate("notes.txt,"), "notes.txt");
}

#[test]
fn path_candidate_keeps_other_colons() {
    assert_eq!(path_candidate("a:b"), "a:b");
    assert_eq!(path_candidate("a:1:2:3"), "a:1");
    assert_eq!(path_candidate("plain"), "plain");
}

#[test]
fn block_text_joins_the_columns_of_each_row_with_line_breaks() {
    let term = fed(3, 10, "abcdef\r\nghijkl\r\nmnopqr");
    assert_eq!(
        term.block_text(Span::block(at(0, 1), at(2, 3))),
        "bcd\nhij\nnop"
    );
}

#[test]
fn selected_text_follows_the_kind_of_the_selection() {
    let term = fed(2, 10, "abcde\r\nfghij");
    let corners = Span::block(at(0, 1), at(1, 2));
    assert_eq!(term.selected(Selection::Stream(corners)), "bcde\nfgh");
    assert_eq!(term.selected(Selection::Block(corners)), "bc\ngh");
}

#[test]
fn block_text_accepts_the_corners_in_reverse_order() {
    let term = fed(3, 10, "abcdef\r\nghijkl\r\nmnopqr");
    assert_eq!(
        term.block_text(Span::block(at(2, 3), at(0, 1))),
        "bcd\nhij\nnop"
    );
}

#[test]
fn block_text_takes_a_wide_character_split_by_the_left_edge() {
    let term = fed(1, 10, "a\u{3042}b");
    assert_eq!(
        term.block_text(Span::block(at(0, 2), at(0, 3))),
        "\u{3042}b"
    );
}

#[test]
fn block_text_takes_a_wide_character_split_by_the_right_edge() {
    let term = fed(1, 10, "a\u{3042}b");
    assert_eq!(
        term.block_text(Span::block(at(0, 0), at(0, 1))),
        "a\u{3042}"
    );
}

#[test]
fn block_columns_widen_over_wide_characters_split_by_either_edge() {
    let term = fed(1, 10, "a\u{3042}b\u{3044}");
    assert_eq!(term.block_columns(0, Span::block(at(0, 2), at(0, 4))), 1..6);
}

#[test]
fn block_text_keeps_combining_marks_with_their_cell() {
    let term = fed(1, 10, "ae\u{0301}x");
    assert_eq!(
        term.block_text(Span::block(at(0, 1), at(0, 1))),
        "e\u{0301}"
    );
}

#[test]
fn block_text_drops_the_blank_cells_after_the_end_of_a_row() {
    let term = fed(2, 10, "abcdef\r\nab");
    assert_eq!(term.block_text(Span::block(at(0, 1), at(1, 4))), "bcde\nb");
}

#[test]
fn block_text_reads_history_rows() {
    let term = fed(2, 10, "first\r\nsecond\r\nthird");
    assert_eq!(term.block_text(Span::block(at(0, 0), at(1, 2))), "fir\nsec");
}

#[test]
fn block_text_breaks_a_wrapped_row_at_the_rectangle() {
    let term = fed(2, 5, "abcdefgh");
    assert_eq!(term.block_text(Span::block(at(0, 1), at(1, 2))), "bc\ngh");
}

#[test]
fn prompt_before_and_after_find_the_nearest_prompt_rows() {
    let term = fed(
        6,
        10,
        "\x1b]133;A\x07p1\r\nout\r\n\x1b]133;A\x07p2\r\nout\r\n\x1b]133;A\x07p3",
    );
    assert_eq!(term.prompt_before(4), Some(2));
    assert_eq!(term.prompt_before(3), Some(2));
    assert_eq!(term.prompt_before(0), None);
    assert_eq!(term.prompt_before(99), Some(4));
    assert_eq!(term.prompt_after(0), Some(2));
    assert_eq!(term.prompt_after(2), Some(4));
    assert_eq!(term.prompt_after(4), None);
}

#[test]
fn last_output_spans_the_rows_between_the_output_mark_and_the_next_prompt() {
    let term = fed(
        6,
        10,
        "\x1b]133;A\x07$ ls\r\n\x1b]133;C\x07one\r\ntwo\r\n\x1b]133;D;0\x07\x1b]133;A\x07$ ",
    );
    assert_eq!(term.last_output(), Some(span((1, 0), (2, 9))));
    assert_eq!(term.text(span((1, 0), (2, 9))), "one\ntwo");
}

#[test]
fn last_output_reaches_the_cursor_while_a_command_runs() {
    let term = fed(6, 10, "\x1b]133;A\x07$ ls\r\n\x1b]133;C\x07one\r\ntw");
    assert_eq!(term.last_output(), Some(span((1, 0), (2, 9))));
}

#[test]
fn last_output_is_absent_without_an_output_mark() {
    assert_eq!(fed(2, 10, "\x1b]133;A\x07$ ").last_output(), None);
}

const TWO_COMMANDS: &str = concat!(
    "\x1b]133;A\x07$ ls\r\n\x1b]133;C;cmdline_url=ls\x07a\r\nb\r\nc\r\n\x1b]133;D;0\x07",
    "\x1b]133;A\x07$ pwd\r\n\x1b]133;C;cmdline_url=pwd\x07/tmp\r\n\x1b]133;D;0\x07",
    "\x1b]133;A\x07$ ",
);

fn scrolled(lines: usize, offset: isize) -> Term {
    let mut term = fed(lines, 10, TWO_COMMANDS);
    term.scroll_display(offset);
    term
}

#[test]
fn output_mark_keeps_the_command_line_on_its_row() {
    assert_eq!(fed(9, 10, TWO_COMMANDS).command_line(1), Some("ls"));
}

#[test]
fn command_line_is_percent_decoded() {
    let term = fed(
        3,
        30,
        "\x1b]133;A\x07$ \r\n\x1b]133;C;cmdline_url=git%20log%20%2d%2Doneline\x07",
    );
    assert_eq!(term.command_line(1), Some("git log --oneline"));
}

#[test]
fn command_line_keeps_utf8_text() {
    let term = fed(
        3,
        30,
        "\x1b]133;A\x07$ \r\n\x1b]133;C;cmdline_url=echo%20%E3%81%82\x07",
    );
    assert_eq!(term.command_line(1), Some("echo \u{3042}"));
}

#[test]
fn output_mark_without_a_command_line_records_none() {
    assert_eq!(
        fed(3, 10, "\x1b]133;A\x07$ \r\n\x1b]133;C\x07").command_line(1),
        None
    );
}

#[test]
fn command_line_longer_than_the_limit_is_dropped() {
    let input = format!(
        "\x1b]133;A\x07$ \r\n\x1b]133;C;cmdline_url={}\x07",
        "x".repeat(4097)
    );
    assert_eq!(fed(3, 10, &input).command_line(1), None);
}

#[test]
fn erasing_the_screen_drops_the_command_line() {
    let term = fed(9, 10, &format!("{TWO_COMMANDS}\x1b[2J"));
    assert_eq!(term.command_line(1), None);
}

#[test]
fn command_line_moves_with_its_row_on_a_reflow() {
    let mut term = fed(9, 10, TWO_COMMANDS);
    term.resize(9, 4);
    assert_eq!(term.command_line(1), Some("ls"));
}

#[test]
fn focused_command_at_the_bottom_is_the_latest_one() {
    assert_eq!(fed(9, 10, TWO_COMMANDS).focused_command(), Some(5));
}

#[test]
fn focused_command_follows_the_prompt_at_the_top_of_a_scrolled_view() {
    assert_eq!(scrolled(3, 4).focused_command(), Some(1));
}

#[test]
fn focused_command_follows_the_output_at_the_top_of_a_scrolled_view() {
    assert_eq!(scrolled(3, 2).focused_command(), Some(1));
}

#[test]
fn focused_command_moves_to_the_next_block_at_its_prompt() {
    assert_eq!(scrolled(2, 1).focused_command(), Some(5));
}

#[test]
fn focused_command_moves_to_the_next_block_while_the_top_cuts_the_output() {
    let mut term = scrolled(2, 2);
    assert_eq!(term.focused_command(), Some(1));
    term.scroll_pixels(-1);
    assert_eq!(term.focused_command(), Some(5));
}

#[test]
fn output_of_spans_the_rows_until_the_next_prompt() {
    let term = fed(9, 10, TWO_COMMANDS);
    assert_eq!(term.output_of(1), Some(span((1, 0), (3, 9))));
}

#[test]
fn sticky_line_is_the_command_line_while_its_output_fills_the_top() {
    assert_eq!(scrolled(3, 2).sticky_line(), Some(0));
}

#[test]
fn sticky_line_is_the_command_line_while_the_top_cuts_it() {
    let mut term = scrolled(3, 4);
    term.scroll_pixels(-1);
    assert_eq!(term.sticky_line(), Some(0));
}

#[test]
fn sticky_line_is_absent_while_the_command_line_is_visible() {
    assert_eq!(scrolled(3, 4).sticky_line(), None);
}

#[test]
fn sticky_line_is_absent_at_the_bottom() {
    assert_eq!(fed(3, 10, TWO_COMMANDS).sticky_line(), None);
}

#[test]
fn tail_spans_the_last_lines_up_to_the_last_row_with_text() {
    let term = fed(4, 10, "one\r\ntwo\r\nthree");
    assert_eq!(term.tail(2), Some(span((1, 0), (2, 9))));
    assert_eq!(term.text(span((1, 0), (2, 9))), "two\nthree");
}

#[test]
fn tail_leaves_out_blank_lines_at_the_bottom_of_the_screen() {
    let term = fed(4, 10, "one\r\n\r\n\x1b[2K\r\n");
    assert_eq!(term.tail(4), Some(span((0, 0), (0, 9))));
}

#[test]
fn tail_reaches_into_the_scrollback() {
    let term = fed(2, 10, "one\r\ntwo\r\nthree\r\nfour");
    assert_eq!(term.tail(3), Some(span((1, 0), (3, 9))));
}

#[test]
fn tail_stops_at_the_first_row() {
    let term = fed(4, 10, "one\r\ntwo");
    assert_eq!(term.tail(10), Some(span((0, 0), (1, 9))));
}

#[test]
fn tail_keeps_a_blank_line_between_rows_with_text() {
    let term = fed(4, 10, "one\r\n\r\nthree");
    assert_eq!(term.text(term.tail(4).unwrap()), "one\n\nthree");
}

#[test]
fn tail_is_absent_for_a_blank_terminal() {
    assert_eq!(fed(4, 10, "\r\n\r\n").tail(4), None);
}

#[test]
fn tail_is_absent_for_zero_lines() {
    assert_eq!(fed(4, 10, "one").tail(0), None);
}

#[test]
fn last_output_is_absent_when_the_command_printed_nothing() {
    let term = fed(
        4,
        10,
        "\x1b]133;A\x07$ cd\r\n\x1b]133;C\x07\x1b]133;D;0\x07\x1b]133;A\x07$ ",
    );
    assert_eq!(term.last_output(), None);
}

#[test]
fn word_at_is_absent_past_the_cells_of_a_line_in_the_history() {
    let term = fed(2, 10, "ab\r\ncd\r\nef");
    assert_eq!(term.word_at(at(0, 6)), None);
}

#[test]
fn target_at_is_absent_past_the_cells_of_a_line_in_the_history() {
    let term = fed(2, 10, "ab\r\ncd\r\nef");
    assert_eq!(term.target_at(at(0, 6)), None);
}

const ARROWS_PROMPT: &str = "\x1b]133;A;cl=m\x07$ \x1b]133;B\x07";

#[test]
fn prompt_click_moves_left_by_the_characters_between_the_click_and_the_cursor() {
    let term = fed(2, 20, &format!("{ARROWS_PROMPT}abcdef"));
    assert_eq!(term.prompt_click(at(0, 4)), Some(PromptClick::Arrows(-4)));
}

#[test]
fn prompt_click_moves_right_by_the_characters_between_the_cursor_and_the_click() {
    let term = fed(2, 20, &format!("{ARROWS_PROMPT}abcdef\x1b[4D"));
    assert_eq!(term.prompt_click(at(0, 7)), Some(PromptClick::Arrows(3)));
}

#[test]
fn prompt_click_on_the_cursor_moves_nothing() {
    let term = fed(2, 20, &format!("{ARROWS_PROMPT}abc\x1b[D"));
    assert_eq!(term.prompt_click(at(0, 4)), None);
}

#[test]
fn prompt_click_in_the_prompt_stops_at_the_input_mark() {
    let term = fed(2, 20, &format!("{ARROWS_PROMPT}abcdef"));
    assert_eq!(term.prompt_click(at(0, 0)), Some(PromptClick::Arrows(-6)));
}

#[test]
fn prompt_click_past_the_text_stops_at_its_last_character() {
    let term = fed(2, 20, &format!("{ARROWS_PROMPT}abcdef\x1b[4D"));
    assert_eq!(term.prompt_click(at(0, 15)), Some(PromptClick::Arrows(4)));
}

#[test]
fn prompt_click_counts_a_wide_character_once() {
    let term = fed(2, 20, &format!("{ARROWS_PROMPT}a\u{3042}b"));
    assert_eq!(term.prompt_click(at(0, 3)), Some(PromptClick::Arrows(-2)));
}

#[test]
fn prompt_click_on_the_right_half_of_a_wide_character_lands_before_it() {
    let term = fed(2, 20, &format!("{ARROWS_PROMPT}a\u{3042}b"));
    assert_eq!(term.prompt_click(at(0, 4)), Some(PromptClick::Arrows(-2)));
}

#[test]
fn prompt_click_counts_the_characters_of_the_rows_that_a_line_wraps_onto() {
    let term = fed(3, 10, &format!("{ARROWS_PROMPT}abcdefghijkl"));
    assert_eq!(term.prompt_click(at(0, 4)), Some(PromptClick::Arrows(-10)));
}

#[test]
fn prompt_click_skips_the_blank_that_a_wrapped_wide_character_leaves() {
    let term = fed(3, 5, &format!("{ARROWS_PROMPT}ab\u{3042}"));
    assert_eq!(term.prompt_click(at(0, 2)), Some(PromptClick::Arrows(-3)));
}

#[test]
fn prompt_click_off_the_line_of_the_cursor_moves_nothing() {
    let term = fed(3, 20, &format!("{ARROWS_PROMPT}abc"));
    assert_eq!(term.prompt_click(at(1, 2)), None);
}

#[test]
fn prompt_click_needs_the_input_mark() {
    let term = fed(2, 20, "\x1b]133;A;cl=m\x07$ abc");
    assert_eq!(term.prompt_click(at(0, 2)), None);
}

#[test]
fn prompt_click_needs_a_prompt_mark_that_allows_clicks() {
    let term = fed(2, 20, "\x1b]133;A\x07$ \x1b]133;B\x07abc");
    assert_eq!(term.prompt_click(at(0, 2)), None);
}

#[test]
fn prompt_click_also_takes_cl_line() {
    let term = fed(2, 20, "\x1b]133;A;cl=line\x07$ \x1b]133;B\x07abc");
    assert_eq!(term.prompt_click(at(0, 2)), Some(PromptClick::Arrows(-3)));
}

#[test]
fn prompt_click_moves_nothing_while_a_command_runs() {
    let term = fed(3, 20, &format!("{ARROWS_PROMPT}abc\r\n\x1b]133;C\x07"));
    assert_eq!(term.prompt_click(at(0, 2)), None);
}

#[test]
fn prompt_click_with_click_events_reports_the_point_on_the_screen() {
    let term = fed(2, 20, "\x1b]133;A;click_events=1\x07$ abc");
    assert_eq!(
        term.prompt_click(at(0, 3)),
        Some(PromptClick::Report(at(0, 3)))
    );
}

#[test]
fn prompt_click_with_click_events_reports_rows_below_the_prompt() {
    let term = fed(3, 20, "\x1b]133;A;click_events=1\x07$ abc");
    assert_eq!(
        term.prompt_click(at(2, 5)),
        Some(PromptClick::Report(at(2, 5)))
    );
}

#[test]
fn prompt_click_with_click_events_ignores_rows_above_the_prompt() {
    let term = fed(3, 20, "out\r\n\x1b]133;A;click_events=1\x07$ abc");
    assert_eq!(term.prompt_click(at(0, 1)), None);
}

#[test]
fn prompt_click_with_click_events_counts_lines_from_the_top_of_the_screen() {
    let term = fed(2, 20, "a\r\nb\r\nc\r\n\x1b]133;A;click_events=1\x07$ abc");
    assert_eq!(
        term.prompt_click(at(3, 4)),
        Some(PromptClick::Report(at(1, 4)))
    );
}

#[test]
fn prompt_click_moves_nothing_on_the_alternate_screen() {
    let term = fed(2, 20, &format!("{ARROWS_PROMPT}abc\x1b[?1049h"));
    assert_eq!(term.prompt_click(at(0, 2)), None);
}
