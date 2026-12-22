use dartel_term::{Fresh, Term};
use dartel_vt::Parser;

fn feed(term: &mut Term, input: &str) {
    Parser::new().advance(term, input.as_bytes());
}

fn fed(lines: usize, cols: usize, input: &str) -> Term {
    let mut term = Term::new(lines, cols, 100);
    feed(&mut term, input);
    term
}

fn text(term: &Term, position: u32) -> String {
    let fresh = term.since(position).unwrap();
    assert!(!fresh.lost);
    fresh.text
}

#[test]
fn position_without_output_after_it_has_no_new_text() {
    let mut term = fed(4, 20, "one\r\ntwo\r\n");
    let position = term.position();
    assert_eq!(text(&term, position), "");
}

#[test]
fn text_since_a_position_starts_at_the_first_line_written_after_it() {
    let mut term = fed(4, 20, "one\r\ntwo\r\n");
    let position = term.position();
    feed(&mut term, "three\r\nfour\r\n");
    assert_eq!(text(&term, position), "three\nfour");
}

#[test]
fn text_since_a_position_reaches_into_the_scrollback() {
    let mut term = fed(2, 20, "one\r\n");
    let position = term.position();
    feed(&mut term, "two\r\nthree\r\nfour\r\nfive");
    assert_eq!(text(&term, position), "two\nthree\nfour\nfive");
}

#[test]
fn each_position_keeps_its_own_place() {
    let mut term = fed(4, 20, "one\r\n");
    let first = term.position();
    feed(&mut term, "two\r\n");
    let second = term.position();
    feed(&mut term, "three\r\n");
    assert_eq!(text(&term, first), "two\nthree");
    assert_eq!(text(&term, second), "three");
}

#[test]
fn position_0_stands_before_all_output() {
    assert_eq!(text(&fed(4, 20, "one\r\ntwo"), 0), "one\ntwo");
}

#[test]
fn position_that_was_not_given_out_has_no_answer() {
    let mut term = fed(4, 20, "one");
    let position = term.position();
    assert_eq!(term.since(position + 1), None);
}

#[test]
fn unfinished_line_is_repeated_as_a_whole_once_it_grows() {
    let mut term = fed(4, 20, "one\r\n10 percent");
    let position = term.position();
    feed(&mut term, ", 20 percent");
    assert_eq!(text(&term, position), "10 percent, 20 percent");
}

#[test]
fn wrapped_line_is_repeated_from_its_first_row() {
    let mut term = fed(4, 4, "one\r\nabcdef");
    let position = term.position();
    feed(&mut term, "gh");
    assert_eq!(text(&term, position), "abcdefgh");
}

#[test]
fn line_changed_above_the_last_line_brings_the_lines_below_it() {
    let mut term = fed(4, 20, "one\r\ntwo\r\nthree");
    let position = term.position();
    feed(&mut term, "\x1b[2;1HTWO");
    assert_eq!(text(&term, position), "TWO\nthree");
}

#[test]
fn text_written_after_a_clear_is_new() {
    let mut term = fed(4, 20, "one\r\ntwo");
    let position = term.position();
    feed(&mut term, "\x1b[H\x1b[2Jthree");
    assert_eq!(text(&term, position), "three");
}

#[test]
fn erased_text_leaves_no_new_text() {
    let mut term = fed(4, 20, "one\r\ntwo");
    let position = term.position();
    feed(&mut term, "\x1b[2J");
    assert_eq!(text(&term, position), "");
}

#[test]
fn position_survives_a_change_of_the_width() {
    let mut term = fed(4, 8, "abcdefgh1\r\n");
    let position = term.position();
    feed(&mut term, "ijklmnop2\r\n");
    term.resize(4, 5);
    assert_eq!(text(&term, position), "ijklmnop2");
}

#[test]
fn resize_alone_makes_no_text_new() {
    let mut term = fed(4, 8, "abcdefgh1\r\ntwo");
    let position = term.position();
    term.resize(3, 5);
    assert_eq!(text(&term, position), "");
}

#[test]
fn position_survives_a_reset_of_the_terminal() {
    let mut term = fed(4, 20, "one\r\n");
    let position = term.position();
    feed(&mut term, "\x1bctwo");
    assert_eq!(text(&term, position), "two");
}

#[test]
fn alternate_screen_follows_the_new_lines_of_the_primary_screen() {
    let mut term = fed(4, 20, "one\r\n");
    let position = term.position();
    feed(&mut term, "two\x1b[?1049h\x1b[Hmenu");
    assert_eq!(text(&term, position), "two\nmenu");
}

#[test]
fn text_of_the_alternate_screen_is_gone_once_it_closes() {
    let mut term = fed(4, 20, "one\r\n");
    let position = term.position();
    feed(&mut term, "\x1b[?1049h\x1b[Hmenu\x1b[?1049ltwo");
    assert_eq!(text(&term, position), "two");
}

#[test]
fn unread_line_that_left_a_full_scrollback_is_lost() {
    let mut term = Term::new(2, 20, 2);
    feed(&mut term, "one\r\n");
    let position = term.position();
    feed(&mut term, "two\r\nthree\r\nfour\r\nfive\r\nsix");
    assert_eq!(
        term.since(position),
        Some(Fresh {
            text: "three\nfour\nfive\nsix".to_owned(),
            lost: true
        })
    );
}

#[test]
fn line_read_before_it_left_a_full_scrollback_is_not_lost() {
    let mut term = Term::new(2, 20, 2);
    feed(&mut term, "one\r\ntwo\r\n");
    let position = term.position();
    feed(&mut term, "three\r\nfour\r\nfive\r\nsix");
    assert_eq!(text(&term, position), "three\nfour\nfive\nsix");
}

#[test]
fn unread_line_that_a_program_erased_from_the_scrollback_is_not_lost() {
    let mut term = fed(2, 20, "");
    let position = term.position();
    feed(&mut term, "one\r\ntwo\r\nthree\r\nfour\x1b[3J");
    assert_eq!(text(&term, position), "three\nfour");
}

#[test]
fn unread_line_that_a_resize_pushed_out_of_the_scrollback_is_lost() {
    let mut term = Term::new(4, 20, 1);
    let position = term.position();
    feed(&mut term, "one\r\ntwo\r\nthree\r\nfour");
    term.resize(2, 20);
    assert_eq!(
        term.since(position),
        Some(Fresh {
            text: "two\nthree\nfour".to_owned(),
            lost: true
        })
    );
}

#[test]
fn unread_line_that_a_narrower_width_pushed_out_of_the_scrollback_is_lost() {
    let mut term = Term::new(2, 8, 2);
    let position = term.position();
    feed(&mut term, "abcdefgh\r\nijklmnop\r\nq\r\nr");
    term.resize_view(2, 4);
    term.rewrap();
    assert_eq!(
        term.since(position),
        Some(Fresh {
            text: "ijklmnop\nq\nr".to_owned(),
            lost: true
        })
    );
}
