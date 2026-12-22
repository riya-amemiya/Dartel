use dartel_term::{Captured, InputLine, Stage, Term};
use dartel_vt::Parser;

const PROMPT: &str = "\x1b]133;A\x07$ \x1b]133;B\x07";
const ZSH_PROMPT: &str =
    "\x1b]133;A;cl=m\x07\r\x1b[0m\x1b[27m\x1b[24m\x1b[Jz> \x1b]133;B\x07\x1b[K";
const START: &str = "\r\n\x1b]133;C\x07";
const END: &str = "\x1b]133;D;0\x07";

fn feed(term: &mut Term, input: &str) {
    Parser::new().advance(term, input.as_bytes());
}

fn fed(lines: usize, cols: usize, input: &str) -> Term {
    let mut term = Term::new(lines, cols, 100);
    feed(&mut term, input);
    term
}

fn traced(lines: usize, cols: usize, input: &str) -> Term {
    let mut term = fed(lines, cols, PROMPT);
    term.trace();
    feed(&mut term, input);
    term
}

fn captured(term: &mut Term) -> Captured {
    term.take_captured().unwrap()
}

fn output(term: &mut Term) -> String {
    captured(term).output
}

#[test]
fn input_line_after_a_marked_prompt_is_empty() {
    assert_eq!(fed(3, 20, PROMPT).input_line(), InputLine::Empty);
}

#[test]
fn input_line_with_text_is_typed() {
    assert_eq!(
        fed(3, 20, &format!("{PROMPT}ls")).input_line(),
        InputLine::Typed
    );
}

#[test]
fn input_line_with_the_cursor_moved_back_to_its_start_is_typed() {
    assert_eq!(
        fed(3, 20, &format!("{PROMPT}ls\x1b[2D")).input_line(),
        InputLine::Typed
    );
}

#[test]
fn input_line_that_wraps_onto_the_next_row_is_typed() {
    assert_eq!(
        fed(3, 6, &format!("{PROMPT}echo")).input_line(),
        InputLine::Typed
    );
    assert_eq!(
        fed(3, 6, &format!("{PROMPT}echo hi")).input_line(),
        InputLine::Typed
    );
}

#[test]
fn input_line_with_a_right_prompt_is_empty() {
    assert_eq!(
        fed(3, 20, &format!("{ZSH_PROMPT}\x1b[11Cright\x1b[16D")).input_line(),
        InputLine::Empty
    );
}

#[test]
fn input_line_after_a_prompt_that_fills_its_row_is_empty() {
    assert_eq!(
        fed(3, 4, "\x1b]133;A\x07abc$\x1b]133;B\x07").input_line(),
        InputLine::Empty
    );
}

#[test]
fn input_line_without_the_end_of_a_prompt_is_unmarked() {
    assert_eq!(fed(3, 20, "$ ").input_line(), InputLine::Unmarked);
    assert_eq!(
        fed(3, 20, "\x1b]133;A\x07$ ").input_line(),
        InputLine::Unmarked
    );
}

#[test]
fn input_line_of_a_running_command_is_running() {
    assert_eq!(
        fed(3, 20, &format!("{PROMPT}x{START}")).input_line(),
        InputLine::Running
    );
}

#[test]
fn input_line_between_a_command_and_the_next_prompt_is_unmarked() {
    assert_eq!(
        fed(3, 20, &format!("{PROMPT}x{START}{END}")).input_line(),
        InputLine::Unmarked
    );
}

#[test]
fn input_line_after_a_command_without_output_is_empty() {
    assert_eq!(
        fed(3, 20, &format!("{PROMPT}x{START}{END}{PROMPT}")).input_line(),
        InputLine::Empty
    );
}

#[test]
fn input_line_of_the_alternate_screen_is_unmarked() {
    assert_eq!(
        fed(3, 20, &format!("{PROMPT}\x1b[?1049h")).input_line(),
        InputLine::Unmarked
    );
}

#[test]
fn input_line_of_a_traced_tab_is_running() {
    assert_eq!(traced(3, 20, "").input_line(), InputLine::Running);
}

#[test]
fn trace_runs_from_the_first_start_mark() {
    assert_eq!(traced(4, 20, "x").stage(), Stage::Armed);
    assert_eq!(
        traced(4, 20, &format!("x{START}out")).stage(),
        Stage::Running
    );
}

#[test]
fn trace_ends_at_the_end_mark_and_settles_at_the_next_prompt() {
    let mut term = traced(4, 20, &format!("x{START}out\r\n{END}"));
    assert_eq!(term.stage(), Stage::Ended);
    feed(&mut term, PROMPT);
    assert_eq!(term.stage(), Stage::Settled);
}

#[test]
fn capture_holds_the_output_and_the_status() {
    let mut term = traced(
        5,
        20,
        &format!("x{START}one\r\ntwo\r\n\x1b]133;D;3\x07{PROMPT}"),
    );
    let captured = captured(&mut term);
    assert_eq!(captured.output, "one\ntwo\n");
    assert_eq!(captured.status, Some(3));
    assert!(!captured.cut);
}

#[test]
fn capture_leaves_the_trace_idle() {
    let mut term = traced(4, 20, &format!("x{START}{END}{PROMPT}"));
    captured(&mut term);
    assert_eq!(term.stage(), Stage::Idle);
    assert_eq!(term.take_captured(), None);
}

#[test]
fn capture_of_a_command_without_output_is_empty() {
    assert_eq!(
        output(&mut traced(4, 20, &format!("x{START}{END}{PROMPT}"))),
        ""
    );
}

#[test]
fn command_that_runs_after_the_next_prompt_does_not_replace_the_capture() {
    let mut term = traced(
        9,
        20,
        &format!("x{START}one\r\n{END}{PROMPT}y{START}two\r\n\x1b]133;D;1\x07{PROMPT}"),
    );
    let captured = captured(&mut term);
    assert_eq!(captured.output, "one\n");
    assert_eq!(captured.status, Some(0));
}

#[test]
fn start_mark_of_each_line_of_a_paste_keeps_the_first_start() {
    let mut term = traced(
        9,
        20,
        &format!(
            "echo a\r\necho b\r\n\x1b]133;C\x07a\r\n\x1b]133;C\x07b\r\n\x1b]133;D;0\x07{PROMPT}"
        ),
    );
    assert_eq!(output(&mut term), "a\nb\n");
}

#[test]
fn start_mark_before_the_next_prompt_resumes_the_command() {
    let mut term = traced(
        9,
        20,
        &format!("x{START}a\r\n{END}\x1b]133;A\x07\x1b]133;C\x07b\r\n\x1b]133;D;4\x07{PROMPT}"),
    );
    let captured = captured(&mut term);
    assert_eq!(captured.output, "a\nb\n");
    assert_eq!(captured.status, Some(4));
}

#[test]
fn prompt_without_an_end_mark_ends_the_command_without_a_status() {
    let mut term = traced(4, 20, &format!("sh{START}hello\r\n{PROMPT}"));
    assert_eq!(term.stage(), Stage::Settled);
    let captured = captured(&mut term);
    assert_eq!(captured.output, "hello\n");
    assert_eq!(captured.status, None);
}

#[test]
fn prompt_on_a_later_row_without_a_start_mark_misses_the_command() {
    let term = traced(4, 20, &format!("echo )\r\nparse error\r\n{PROMPT}"));
    assert_eq!(term.stage(), Stage::Missed);
}

#[test]
fn prompt_that_scrolls_the_screen_without_a_start_mark_misses_the_command() {
    let term = traced(1, 20, &format!("echo )\r\n{PROMPT}"));
    assert_eq!(term.stage(), Stage::Missed);
}

#[test]
fn prompt_drawn_again_on_its_row_keeps_waiting_for_the_command() {
    let mut term = traced(4, 20, &format!("\r{PROMPT}x"));
    assert_eq!(term.stage(), Stage::Armed);
    assert_eq!(term.take_captured(), None);
}

#[test]
fn untraced_tab_captures_nothing() {
    let mut term = traced(4, 20, &format!("x{START}"));
    term.untrace();
    feed(&mut term, &format!("out\r\n{END}{PROMPT}"));
    assert_eq!(term.stage(), Stage::Idle);
}

#[test]
fn capture_of_a_running_command_holds_its_output_so_far() {
    let captured = captured(&mut traced(4, 20, &format!("x{START}one\r\ntw")));
    assert_eq!(captured.output, "one\ntw");
    assert_eq!(captured.status, None);
}

#[test]
fn capture_of_a_running_full_screen_program_holds_its_screen() {
    let mut term = traced(
        3,
        20,
        &format!("vi{START}\x1b[?1049h\x1b[Htext\x1b[3Hstatus\x1b[H"),
    );
    assert_eq!(output(&mut term), "text\n\nstatus");
}

#[test]
fn capture_leaves_out_the_screen_of_a_full_screen_program_that_exited() {
    let mut term = traced(
        5,
        20,
        &format!("vi{START}\x1b[?1049h\x1b[Htext\x1b[?1049lbye\r\n{END}{PROMPT}"),
    );
    assert_eq!(output(&mut term), "bye\n");
}

#[test]
fn capture_reaches_into_the_scrollback() {
    let mut term = traced(2, 20, &format!("x{START}1\r\n2\r\n3\r\n4\r\n{END}{PROMPT}"));
    let captured = captured(&mut term);
    assert_eq!(captured.output, "1\n2\n3\n4\n");
    assert!(!captured.cut);
}

#[test]
fn capture_is_cut_once_the_start_of_the_output_left_the_scrollback() {
    let mut term = Term::new(2, 20, 3);
    feed(&mut term, PROMPT);
    term.trace();
    feed(
        &mut term,
        &format!("x{START}1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n{END}{PROMPT}"),
    );
    let captured = captured(&mut term);
    assert_eq!(captured.output, "3\n4\n5\n6\n");
    assert!(captured.cut);
}

#[test]
fn capture_after_a_cleared_screen_starts_at_its_top() {
    let mut term = traced(
        4,
        20,
        &format!("x{START}old\r\n\x1b[H\x1b[2Jnew\r\n{END}{PROMPT}"),
    );
    let captured = captured(&mut term);
    assert_eq!(captured.output, "new\n");
    assert!(!captured.cut);
}

#[test]
fn capture_after_a_cleared_screen_leaves_out_the_scrollback() {
    let mut term = fed(2, 20, "a\r\nb\r\nc\r\n");
    feed(&mut term, PROMPT);
    term.trace();
    feed(
        &mut term,
        &format!("x{START}\x1b[H\x1b[2Jnew\r\n{END}{PROMPT}"),
    );
    assert_eq!(output(&mut term), "new\n");
}

#[test]
fn capture_after_a_cleared_scrollback_starts_at_its_top() {
    let mut term = fed(2, 20, "a\r\nb\r\nc\r\n");
    feed(&mut term, PROMPT);
    term.trace();
    feed(
        &mut term,
        &format!("x{START}\x1b[H\x1b[2J\x1b[3J1\r\n2\r\n3\r\n4\r\n5\r\n{END}{PROMPT}"),
    );
    let captured = captured(&mut term);
    assert_eq!(captured.output, "1\n2\n3\n4\n5\n");
    assert!(!captured.cut);
}

#[test]
fn capture_after_an_erased_first_line_starts_at_that_line() {
    let mut term = traced(
        5,
        20,
        &format!("x{START}busy\r\x1b[2Kdone\r\nend\r\n{END}{PROMPT}"),
    );
    assert_eq!(output(&mut term), "done\nend\n");
}

#[test]
fn capture_after_a_resize_starts_at_the_start_of_the_output() {
    let mut term = traced(5, 20, &format!("x{START}one two three\r\n"));
    term.resize(5, 8);
    feed(&mut term, &format!("four\r\n{END}{PROMPT}"));
    assert_eq!(output(&mut term), "one two three\nfour\n");
}

fn narrowed() -> Term {
    let mut term = Term::new(2, 8, 3);
    feed(&mut term, PROMPT);
    term.trace();
    feed(&mut term, &format!("x{START}abcdefgh\r\nijklmnop\r\nq\r\n"));
    term.resize_view(2, 4);
    term
}

#[test]
fn capture_right_after_resize_view_is_cut_to_the_rewrapped_scrollback() {
    let mut term = narrowed();
    feed(&mut term, &format!("{END}{PROMPT}"));
    let captured = captured(&mut term);
    assert_eq!(captured.output, "efgh\nijklmnop\nq\n");
    assert!(captured.cut);
}

#[test]
fn capture_of_a_running_command_right_after_resize_view_is_cut_to_the_rewrapped_scrollback() {
    let captured = captured(&mut narrowed());
    assert_eq!(captured.output, "efgh\nijklmnop\nq\n");
    assert!(captured.cut);
}

#[test]
fn capture_after_a_reset_holds_the_text_after_it() {
    let mut term = traced(4, 20, &format!("reset{START}old\x1bcnew\r\n{END}{PROMPT}"));
    assert_eq!(output(&mut term), "new\n");
}

#[test]
fn capture_leaves_out_the_mark_of_zsh_for_a_missing_newline() {
    for mark in ['%', '#'] {
        let mut term = traced(
            5,
            10,
            &format!(
                "x{START}foo\x1b[1m\x1b[7m{mark}\x1b[27m\x1b[1m\x1b[0m         \r \r{END}{ZSH_PROMPT}"
            ),
        );
        assert_eq!(output(&mut term), "foo");
    }
}

#[test]
fn capture_leaves_out_the_mark_of_fish_for_a_missing_newline() {
    let mut term = traced(
        5,
        10,
        &format!("x{START}foo\x1b[2m\u{23ce}\x1b(B\x1b[m         \r\u{23ce} \r\x1b[K{END}{PROMPT}"),
    );
    assert_eq!(output(&mut term), "foo");
}

#[test]
fn capture_keeps_a_percent_sign_of_the_command() {
    let mut term = traced(5, 10, &format!("x{START}  now 100%\r\n{END}{PROMPT}"));
    assert_eq!(output(&mut term), "  now 100%\n");
}
