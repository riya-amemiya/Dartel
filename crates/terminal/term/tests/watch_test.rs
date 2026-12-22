use dartel_term::Term;
use dartel_vt::Parser;

const PROMPT: &str = "\x1b]133;A\x07$ \x1b]133;B\x07";
const START: &str = "\x1b]133;C\x07";
const END: &str = "\x1b]133;D;0\x07";

fn feed(term: &mut Term, input: &str) {
    Parser::new().advance(term, input.as_bytes());
}

fn fed(lines: usize, cols: usize, history: usize, input: &str) -> Term {
    let mut term = Term::new(lines, cols, history);
    feed(&mut term, input);
    term
}

#[test]
fn text_printed_after_the_start_is_found() {
    let mut term = fed(5, 20, 100, "$ ");
    let mut seen = term.seen();
    feed(&mut term, "ready\r\n");
    assert!(term.watch(&mut seen, "ready"));
}

#[test]
fn text_on_the_screen_at_the_start_is_not_found() {
    let mut term = fed(5, 20, 100, "ready\r\n");
    let mut seen = term.seen();
    feed(&mut term, "more\r\n");
    assert!(!term.watch(&mut seen, "ready"));
}

#[test]
fn text_in_another_case_is_not_found() {
    let mut term = fed(5, 20, 100, "");
    let mut seen = term.seen();
    feed(&mut term, "Ready");
    assert!(!term.watch(&mut seen, "ready"));
}

#[test]
fn text_that_arrives_in_parts_is_found_with_its_last_part() {
    let mut term = fed(5, 20, 100, "");
    let mut seen = term.seen();
    feed(&mut term, "rea");
    assert!(!term.watch(&mut seen, "ready"));
    feed(&mut term, "dy");
    assert!(term.watch(&mut seen, "ready"));
}

#[test]
fn text_of_wide_characters_is_found() {
    let mut term = fed(5, 20, 100, "");
    let mut seen = term.seen();
    feed(&mut term, "\u{6e96}\u{5099}\u{5b8c}\u{4e86}");
    assert!(term.watch(&mut seen, "\u{5b8c}\u{4e86}"));
}

#[test]
fn text_that_wraps_onto_the_next_row_is_found() {
    let mut term = fed(5, 5, 100, "");
    let mut seen = term.seen();
    feed(&mut term, "abcdefgh");
    assert!(term.watch(&mut seen, "defg"));
}

#[test]
fn text_that_wraps_after_a_look_at_its_first_part_is_found() {
    let mut term = fed(2, 5, 100, "one\r\nabcde");
    let mut seen = term.seen();
    feed(&mut term, "fgh");
    assert!(term.watch(&mut seen, "defg"));
}

#[test]
fn text_that_scrolled_into_the_history_is_found() {
    let mut term = fed(2, 20, 100, "");
    let mut seen = term.seen();
    feed(&mut term, &format!("ready\r\n{}", "line\r\n".repeat(20)));
    assert!(term.watch(&mut seen, "ready"));
}

#[test]
fn text_that_left_the_history_before_the_look_is_not_found() {
    let mut term = fed(2, 20, 3, "");
    let mut seen = term.seen();
    feed(&mut term, &format!("ready\r\n{}", "line\r\n".repeat(20)));
    assert!(!term.watch(&mut seen, "ready"));
}

#[test]
fn old_text_that_scrolls_into_the_history_is_not_found() {
    let mut term = fed(2, 20, 100, "ready");
    let mut seen = term.seen();
    feed(&mut term, &"\r\nline".repeat(20));
    assert!(!term.watch(&mut seen, "ready"));
}

#[test]
fn old_text_is_not_found_after_the_history_dropped_rows() {
    let mut term = fed(3, 20, 2, "a\r\nb\r\nc\r\nd\r\nready");
    let mut seen = term.seen();
    feed(&mut term, "\r\ne\r\nf");
    assert!(!term.watch(&mut seen, "ready"));
}

#[test]
fn text_written_over_old_text_of_the_same_row_is_found() {
    let mut term = fed(5, 20, 100, "loading 10%");
    let mut seen = term.seen();
    feed(&mut term, "\rloading ready");
    assert!(term.watch(&mut seen, "ready"));
}

#[test]
fn text_printed_after_a_clear_is_found() {
    let mut term = fed(5, 20, 100, "one\r\ntwo\r\nthree\r\n");
    let mut seen = term.seen();
    feed(&mut term, "\x1b[H\x1b[2J\x1b[3Jready");
    assert!(term.watch(&mut seen, "ready"));
}

#[test]
fn found_text_is_not_found_again() {
    let mut term = fed(5, 20, 100, "");
    let mut seen = term.seen();
    feed(&mut term, "ready\r\n");
    assert!(term.watch(&mut seen, "ready"));
    assert!(!term.watch(&mut seen, "ready"));
}

#[test]
fn next_text_is_searched_after_the_found_text() {
    let mut term = fed(5, 20, 100, "");
    let mut seen = term.seen();
    feed(&mut term, "one ready\r\ntwo listening\r\n");
    assert!(term.watch(&mut seen, "ready"));
    assert!(term.watch(&mut seen, "listening"));
}

#[test]
fn text_before_the_found_text_is_not_searched_again() {
    let mut term = fed(5, 20, 100, "");
    let mut seen = term.seen();
    feed(&mut term, "ready, listening\r\n");
    assert!(term.watch(&mut seen, "listening"));
    assert!(!term.watch(&mut seen, "ready"));
}

#[test]
fn each_copy_of_a_text_is_found_once() {
    let mut term = fed(5, 20, 100, "");
    let mut seen = term.seen();
    feed(&mut term, "ready ready\r\n");
    assert!(term.watch(&mut seen, "ready"));
    assert!(term.watch(&mut seen, "ready"));
    assert!(!term.watch(&mut seen, "ready"));
}

#[test]
fn old_text_below_the_found_text_stays_old() {
    let mut term = fed(5, 20, 100, "one\r\ntwo\r\nthree");
    let mut seen = term.seen();
    feed(&mut term, "\x1b[Hready");
    assert!(term.watch(&mut seen, "ready"));
    assert!(!term.watch(&mut seen, "three"));
}

#[test]
fn text_on_the_alternate_screen_is_found() {
    let mut term = fed(5, 20, 100, "$ ");
    let mut seen = term.seen();
    feed(&mut term, "\x1b[?1049hready");
    assert!(term.watch(&mut seen, "ready"));
}

#[test]
fn text_found_on_the_alternate_screen_is_not_found_again() {
    let mut term = fed(5, 20, 100, "$ ");
    let mut seen = term.seen();
    feed(&mut term, "\x1b[?1049hready");
    assert!(term.watch(&mut seen, "ready"));
    assert!(!term.watch(&mut seen, "ready"));
}

#[test]
fn text_of_the_main_screen_is_found_while_the_alternate_screen_is_shown() {
    let mut term = fed(5, 20, 100, "$ ");
    let mut seen = term.seen();
    feed(&mut term, "ready\r\n\x1b[?1049hmenu");
    assert!(term.watch(&mut seen, "ready"));
}

#[test]
fn old_text_is_not_found_when_the_alternate_screen_closes() {
    let mut term = fed(5, 20, 100, "ready\r\n");
    let mut seen = term.seen();
    feed(&mut term, "\x1b[?1049hmenu");
    assert!(!term.watch(&mut seen, "ready"));
    feed(&mut term, "\x1b[?1049l");
    assert!(!term.watch(&mut seen, "ready"));
}

#[test]
fn text_of_a_command_line_before_it_runs_is_not_found() {
    let mut term = fed(5, 20, 100, PROMPT);
    let mut seen = term.seen();
    feed(&mut term, "echo ready");
    assert!(!term.watch(&mut seen, "ready"));
}

#[test]
fn text_of_a_running_command_line_is_not_found() {
    let mut term = fed(5, 20, 100, PROMPT);
    let mut seen = term.seen();
    feed(&mut term, &format!("echo ready\r\n{START}"));
    assert!(!term.watch(&mut seen, "ready"));
}

#[test]
fn output_of_a_command_with_the_text_in_its_command_line_is_found() {
    let mut term = fed(5, 20, 100, PROMPT);
    let mut seen = term.seen();
    feed(&mut term, &format!("echo ready\r\n{START}ready\r\n"));
    assert!(term.watch(&mut seen, "ready"));
}

#[test]
fn text_of_a_command_line_with_several_lines_is_not_found() {
    let mut term = fed(5, 20, 100, PROMPT);
    let mut seen = term.seen();
    feed(&mut term, &format!("echo \\\r\n> ready\r\n{START}"));
    assert!(!term.watch(&mut seen, "ready"));
}

#[test]
fn output_of_an_ended_command_is_found_after_the_next_prompt() {
    let mut term = fed(5, 20, 100, PROMPT);
    let mut seen = term.seen();
    feed(&mut term, &format!("ls\r\n{START}ready\r\n{END}{PROMPT}"));
    assert!(term.watch(&mut seen, "ready"));
}

#[test]
fn output_is_found_after_a_command_cleared_the_screen_below_its_first_row() {
    let mut term = fed(5, 20, 100, PROMPT);
    let mut seen = term.seen();
    feed(
        &mut term,
        &format!("npm start\r\n{START}\x1b[H\x1b[0Jready"),
    );
    assert!(term.watch(&mut seen, "ready"));
}
