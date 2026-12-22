use std::ops::RangeInclusive;

use dartel_term::{Mark, Term};
use dartel_vt::Parser;

const PROMPT: &str = "\x1b]133;A\x07$ \x1b]133;B\x07";
const OUTPUT: &str = "\x1b]133;C\x07";
const DONE: &str = "\x1b]133;D;0\x07";

fn numbers(range: RangeInclusive<usize>) -> String {
    range
        .map(|number| format!("{number}\r\n"))
        .collect::<Vec<_>>()
        .concat()
}

fn lines(range: RangeInclusive<usize>) -> String {
    range
        .map(|number| format!("{number}\n"))
        .collect::<Vec<_>>()
        .concat()
}

fn followed(lines: usize, cols: usize, history: usize) -> Term {
    let mut term = Term::new(lines, cols, history);
    term.follow_output(true);
    term
}

fn marks(term: &mut Term, input: &str) -> Vec<Mark> {
    let mut parser = Parser::new();
    let mut index = 0;
    let mut marks = Vec::new();
    while index < input.len() {
        index += parser.advance_until_paused(term, &input.as_bytes()[index..]);
        marks.extend(term.take_mark());
    }
    marks
}

fn started(lines: usize, cols: usize, history: usize) -> Term {
    let mut term = followed(lines, cols, history);
    marks(&mut term, &format!("{PROMPT}run\r\n{OUTPUT}"));
    term
}

fn trimmed(text: &[u8]) -> &str {
    str::from_utf8(text).unwrap().trim_end()
}

fn replayed(term: &Term, output: &str) -> String {
    let mut text = Vec::new();
    let mut replay = term.replay(&Parser::new(), false);
    replay.advance(output.as_bytes(), &mut text);
    replay.finish(false, &mut text);
    trimmed(&text).to_owned()
}

fn cut(term: &mut Term, before: &str, after: &str) -> (String, bool, String) {
    let mut text = Vec::new();
    let mut replay = term.replay(&Parser::new(), false);
    replay.advance(before.as_bytes(), &mut text);
    replay.finish(true, &mut text);
    marks(term, before);
    term.cut_output();
    marks(term, after);
    let (joined, tail) = term.output_after_cut();
    (
        String::from_utf8(text).unwrap(),
        joined,
        tail.trim_end().to_owned(),
    )
}

#[test]
fn replay_gives_the_output_from_its_first_line() {
    assert_eq!(
        replayed(&started(3, 10, 4), &numbers(1..=40)),
        lines(1..=40).trim_end()
    );
}

#[test]
fn replay_gives_more_lines_than_it_holds_at_once() {
    assert_eq!(
        replayed(&started(3, 10, 4), &numbers(1..=9000)),
        lines(1..=9000).trim_end()
    );
}

#[test]
fn replay_leaves_out_the_text_above_the_output() {
    assert_eq!(replayed(&started(5, 10, 4), "one\r\n"), "one");
}

#[test]
fn replay_ends_at_the_prompt_that_follows_the_output() {
    assert_eq!(
        replayed(&started(5, 10, 4), &format!("one\r\n{DONE}{PROMPT}next")),
        "one"
    );
}

#[test]
fn replay_reaches_the_cursor_while_the_command_runs() {
    assert_eq!(replayed(&started(5, 10, 4), "one\r\ntwo"), "one\ntwo");
}

#[test]
fn replay_joins_the_rows_of_a_wrapped_line() {
    assert_eq!(
        replayed(&started(3, 4, 4), "abcdefghij\r\nkl\r\n"),
        "abcdefghij\nkl"
    );
}

#[test]
fn replay_holds_wide_and_combined_characters() {
    assert_eq!(
        replayed(&started(3, 10, 4), "\u{65E5}\u{672C}e\u{301}\r\n"),
        "\u{65E5}\u{672C}e\u{301}"
    );
}

#[test]
fn replay_fills_skipped_columns_with_spaces() {
    assert_eq!(replayed(&started(3, 10, 4), "a\x1b[5Cb\r\n"), "a     b");
}

#[test]
fn replay_shows_a_line_as_it_was_written_last() {
    assert_eq!(
        replayed(&started(3, 10, 4), "10%\r50%\r100%\r\ndone\r\n"),
        "100%\ndone"
    );
}

#[test]
fn replay_leaves_out_the_text_of_the_alternate_screen() {
    assert_eq!(
        replayed(
            &started(3, 10, 4),
            "one\r\n\x1b[?1049heditor\x1b[?1049ltwo\r\n"
        ),
        "one\ntwo"
    );
}

#[test]
fn replay_inside_the_alternate_screen_gives_the_text_of_the_main_screen() {
    assert_eq!(
        replayed(&started(3, 10, 4), "one\r\ntwo\r\n\x1b[?1049heditor"),
        "one\ntwo"
    );
}

#[test]
fn replay_follows_a_new_width() {
    let mut text = Vec::new();
    let mut replay = started(3, 4, 4).replay(&Parser::new(), false);
    replay.advance(b"one\r\n", &mut text);
    replay.resize(3, 20);
    replay.advance(b"\x1b[10Gwide\r\n", &mut text);
    replay.finish(false, &mut text);
    assert_eq!(trimmed(&text), "one\n         wide");
}

#[test]
fn replay_goes_on_in_the_middle_of_a_sequence() {
    let mut term = started(3, 10, 4);
    let mut parser = Parser::new();
    parser.advance(&mut term, b"\x1b[3");
    let mut text = Vec::new();
    let mut replay = term.replay(&parser, false);
    replay.advance(b"1mred\r\n", &mut text);
    replay.finish(false, &mut text);
    assert_eq!(trimmed(&text), "red");
}

#[test]
fn replay_with_the_history_gives_what_follows_an_erased_scrollback() {
    let mut term = started(3, 10, 40);
    marks(&mut term, &numbers(1..=20));
    assert_eq!(
        marks(&mut term, &format!("\x1b[3J{}", numbers(21..=30))),
        [Mark::Clear]
    );
    let mut text = Vec::new();
    let mut replay = term.replay(&Parser::new(), true);
    replay.advance(b"31\r\n", &mut text);
    replay.finish(false, &mut text);
    assert_eq!(trimmed(&text), lines(19..=31).trim_end());
}

#[test]
fn replay_with_the_history_gives_the_rows_it_starts_with() {
    let mut term = started(3, 10, 40);
    marks(
        &mut term,
        &format!("\x1b[H\x1b[2J\x1b[3J{}", numbers(1..=20)),
    );
    let mut text = Vec::new();
    term.replay(&Parser::new(), true).finish(false, &mut text);
    assert_eq!(trimmed(&text), lines(1..=20).trim_end());
}

#[test]
fn marks_tell_the_start_and_the_end_of_an_output() {
    assert_eq!(
        marks(
            &mut followed(5, 10, 4),
            &format!("{PROMPT}run\r\n{OUTPUT}one\r\n{DONE}{PROMPT}")
        ),
        [Mark::End, Mark::Start, Mark::End]
    );
}

#[test]
fn marks_are_absent_unless_they_are_turned_on() {
    assert_eq!(
        marks(
            &mut Term::new(5, 10, 4),
            &format!("{PROMPT}{OUTPUT}\x1b[3J\x1bc")
        ),
        []
    );
}

#[test]
fn mark_is_dropped_when_marks_are_turned_off() {
    let mut term = followed(5, 10, 4);
    Parser::new().advance_until_paused(&mut term, OUTPUT.as_bytes());
    term.follow_output(false);
    assert_eq!(term.take_mark(), None);
}

#[test]
fn full_reset_is_marked_and_keeps_the_marks_on() {
    let mut term = followed(5, 10, 4);
    assert_eq!(marks(&mut term, &format!("\x1bc{OUTPUT}")), [Mark::Start]);
    assert_eq!(marks(&mut term, "\x1bc"), [Mark::Reset]);
}

#[test]
fn full_reset_outweighs_an_erased_scrollback_after_it() {
    assert_eq!(
        marks(&mut followed(5, 10, 4), "\x1bc\x1b[3J"),
        [Mark::Reset]
    );
}

#[test]
fn output_that_ends_right_after_an_erased_scrollback_is_marked_as_a_reset() {
    assert_eq!(
        marks(&mut followed(5, 10, 4), &format!("\x1b[3J{PROMPT}")),
        [Mark::Reset]
    );
}

#[test]
fn erasing_the_scrollback_of_the_alternate_screen_is_not_marked() {
    assert_eq!(marks(&mut followed(5, 10, 4), "\x1b[?1049h\x1b[3J"), []);
}

#[test]
fn parser_that_does_not_stop_at_marks_reads_on_past_them() {
    let mut term = followed(5, 10, 4);
    Parser::new().advance(&mut term, format!("{OUTPUT}one\r\n{PROMPT}").as_bytes());
    assert_eq!(term.take_mark(), None);
    assert_eq!(
        term.last_output().map(|span| term.text(span)),
        Some("one".to_owned())
    );
}

#[test]
fn cut_output_goes_on_in_the_scrollback_without_a_gap() {
    let (head, joined, tail) = cut(
        &mut started(3, 10, 40),
        &numbers(1..=20),
        &format!("{}{DONE}{PROMPT}", numbers(21..=30)),
    );
    assert!(joined);
    assert_eq!(head + &tail, lines(1..=30).trim_end());
}

#[test]
fn cut_inside_a_wrapped_line_joins_its_rows() {
    let (head, joined, tail) = cut(
        &mut started(2, 4, 40),
        "one\r\ntwo\r\nabcdefghijkl",
        "mnop\r\nend\r\n",
    );
    assert!(joined);
    assert_eq!(head, "one\ntwo\n");
    assert_eq!(tail, "abcdefghijklmnop\nend");
}

#[test]
fn cut_survives_an_erased_screen() {
    let (head, joined, tail) = cut(
        &mut started(3, 10, 40),
        &numbers(1..=20),
        "\x1b[H\x1b[2Jafter\r\n",
    );
    assert!(joined);
    assert_eq!(head + &tail, format!("{}after", lines(1..=18)));
}

#[test]
fn cut_that_left_the_scrollback_is_told_from_one_that_did_not() {
    let (head, joined, tail) = cut(&mut started(3, 10, 4), &numbers(1..=20), &numbers(21..=40));
    assert!(!joined);
    assert_eq!(head, lines(1..=18));
    assert_eq!(tail, lines(35..=40).trim_end());
}

#[test]
fn cut_while_the_output_starts_on_the_screen_leaves_its_text_to_the_screen() {
    let (head, joined, tail) = cut(&mut started(5, 10, 40), "one\r\n", "two\r\n");
    assert!(joined);
    assert_eq!(head, "");
    assert_eq!(tail, "one\ntwo");
}

#[test]
fn cut_inside_the_alternate_screen_joins_the_main_screen() {
    let (head, joined, tail) = cut(
        &mut started(3, 10, 40),
        &format!("{}\x1b[?1049heditor", numbers(1..=20)),
        "\x1b[?1049l21\r\n",
    );
    assert!(joined);
    assert_eq!(head + &tail, lines(1..=21).trim_end());
}

#[test]
fn cut_survives_a_new_width() {
    let mut term = started(3, 10, 40);
    let (head, ..) = cut(&mut term, &numbers(1..=20), "");
    term.resize(3, 4);
    term.rewrap();
    marks(&mut term, "21\r\n");
    let (joined, tail) = term.output_after_cut();
    assert!(joined);
    assert_eq!(head + &tail, lines(1..=21));
}

#[test]
fn later_cut_replaces_the_earlier_one() {
    let mut term = started(3, 10, 40);
    cut(&mut term, &numbers(1..=5), "");
    let (.., tail) = cut(&mut term, &numbers(6..=20), "21\r\n");
    assert_eq!(tail, lines(19..=21).trim_end());
}
