use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use dartel_term::{Command, Term};
use dartel_vt::Parser;

const TWO_COMMANDS: &str = concat!(
    "\x1b]133;A\x07$ \x1b]133;B\x07ls\r\n\x1b]133;C;cmdline_url=ls%20-l\x07a\r\nb\r\n",
    "\x1b]133;D;0\x07\x1b]133;A\x07$ \x1b]133;B\x07cd x\r\n\x1b]133;C;cmdline_url=cd%20x\x07",
    "no\r\n\x1b]133;D;1\x07\x1b]133;A\x07$ \x1b]133;B\x07",
);

fn feed(term: &mut Term, input: &str) {
    Parser::new().advance(term, input.as_bytes());
}

fn fed(lines: usize, cols: usize, input: &str) -> Term {
    let mut term = Term::new(lines, cols, 100);
    feed(&mut term, input);
    term
}

fn last(term: &Term) -> &Command {
    term.commands().last().unwrap()
}

fn typed(cols: usize, input: &str) -> Option<String> {
    last(&fed(6, cols, input)).line().map(str::to_owned)
}

fn output(term: &Term, number: u64) -> Option<String> {
    term.command_output(number)
        .map(|text| text.trim_end().to_owned())
}

#[test]
fn commands_are_listed_from_the_oldest_with_their_line_and_exit_code() {
    let term = fed(9, 10, TWO_COMMANDS);
    let listed: Vec<_> = term
        .commands()
        .map(|command| (command.number(), command.line(), command.status()))
        .collect();
    assert_eq!(
        listed,
        [(1, Some("ls -l"), Some(0)), (2, Some("cd x"), Some(1))]
    );
}

#[test]
fn command_runs_until_its_end_mark() {
    let mut term = fed(4, 10, "\x1b]133;C\x07");
    assert_eq!((last(&term).running(), last(&term).status()), (true, None));
    feed(&mut term, "\x1b]133;D;3\x07");
    assert_eq!(
        (last(&term).running(), last(&term).status()),
        (false, Some(3))
    );
}

#[test]
fn command_starts_at_the_time_of_its_output_mark() {
    let before = SystemTime::now();
    let term = fed(4, 10, "\x1b]133;C\x07");
    assert!((before..=SystemTime::now()).contains(&last(&term).started()));
}

#[test]
fn duration_grows_while_the_command_runs() {
    let term = fed(4, 10, "\x1b]133;C\x07");
    let first = last(&term).duration();
    thread::sleep(Duration::from_millis(5));
    assert!(last(&term).duration() >= first + Duration::from_millis(5));
}

#[test]
fn duration_stays_after_the_command_has_ended() {
    let term = fed(4, 10, "\x1b]133;C\x07\x1b]133;D;0\x07");
    let first = last(&term).duration();
    thread::sleep(Duration::from_millis(5));
    assert_eq!(last(&term).duration(), first);
}

#[test]
fn prompt_without_an_end_mark_ends_the_command_without_an_exit_code() {
    let term = fed(4, 10, "\x1b]133;C\x07x\r\n\x1b]133;A\x07");
    assert_eq!((last(&term).running(), last(&term).status()), (false, None));
}

#[test]
fn next_output_mark_ends_the_command_before_it() {
    let term = fed(4, 10, "\x1b]133;C\x07x\r\n\x1b]133;C\x07");
    let running: Vec<_> = term.commands().map(Command::running).collect();
    assert_eq!(running, [false, true]);
}

#[test]
fn end_mark_without_a_running_command_changes_no_command() {
    let term = fed(9, 10, &format!("{TWO_COMMANDS}\x1b]133;D;9\x07"));
    assert_eq!(last(&term).status(), Some(1));
}

#[test]
fn end_mark_without_a_number_leaves_the_exit_code_unknown() {
    let term = fed(4, 10, "\x1b]133;C\x07\x1b]133;D\x07");
    assert_eq!((last(&term).running(), last(&term).status()), (false, None));
}

#[test]
fn end_command_ends_the_running_command_with_the_given_exit_code() {
    let mut term = fed(4, 10, "\x1b]133;C\x07");
    term.end_command(Some(130));
    assert_eq!(
        (last(&term).running(), last(&term).status()),
        (false, Some(130))
    );
}

#[test]
fn end_command_leaves_a_command_that_has_ended_as_it_was() {
    let mut term = fed(9, 10, TWO_COMMANDS);
    term.end_command(None);
    assert_eq!(last(&term).status(), Some(1));
}

#[test]
fn marks_on_the_alternate_screen_list_no_command() {
    let term = fed(4, 10, "\x1b[?1049h\x1b]133;C\x07");
    assert_eq!(term.commands().len(), 0);
}

#[test]
fn list_drops_the_oldest_command_after_a_thousand() {
    let term = fed(4, 10, &"\x1b]133;C\x07\x1b]133;D;0\x07".repeat(1002));
    assert_eq!(term.commands().len(), 1000);
    assert_eq!(term.commands().next().unwrap().number(), 3);
}

#[test]
fn line_without_a_report_is_the_text_after_the_input_mark() {
    assert_eq!(
        typed(
            20,
            "\x1b]133;A\x07$ \x1b]133;B\x07echo a  b \r\n\x1b]133;C\x07"
        ),
        Some("echo a  b".to_owned())
    );
}

#[test]
fn line_without_a_report_joins_the_rows_that_it_wraps_over() {
    assert_eq!(
        typed(
            8,
            "\x1b]133;A\x07$ \x1b]133;B\x07echo abcdefgh\r\n\x1b]133;C\x07"
        ),
        Some("echo abcdefgh".to_owned())
    );
}

#[test]
fn line_without_a_report_keeps_the_rows_of_a_continued_command() {
    assert_eq!(
        typed(
            20,
            "\x1b]133;A\x07$ \x1b]133;B\x07echo '\r\n> x'\r\n\x1b]133;C\x07"
        ),
        Some("echo '\n> x'".to_owned())
    );
}

#[test]
fn line_without_a_report_is_read_on_the_row_of_a_command_that_printed_nothing() {
    assert_eq!(
        typed(
            20,
            "\x1b]133;A\x07$ \x1b]133;B\x07true\r\n\x1b]133;C\x07\x1b]133;D;0\x07\
             \x1b]133;A\x07$ \x1b]133;B\x07pwd\r\n\x1b]133;C\x07"
        ),
        Some("pwd".to_owned())
    );
}

#[test]
fn line_without_a_report_wraps_over_the_row_of_an_earlier_cut() {
    let mut term = fed(6, 8, "\r\n\x1b]133;C\x07a\r\n");
    term.cut_output();
    feed(
        &mut term,
        "\x1b[2J\x1b[H\x1b]133;A\x07$ \x1b]133;B\x07echo abcdefgh\r\n\x1b]133;C\x07",
    );
    assert_eq!(last(&term).line(), Some("echo abcdefgh"));
}

#[test]
fn line_without_a_report_is_unknown_without_an_input_mark() {
    assert_eq!(typed(20, "\x1b]133;A\x07$ ls\r\n\x1b]133;C\x07"), None);
}

#[test]
fn line_without_a_report_is_unknown_right_after_other_output() {
    assert_eq!(
        typed(
            20,
            "\x1b]133;A\x07$ \x1b]133;B\x07ls\r\n\x1b]133;C\x07a\r\n\x1b]133;C\x07"
        ),
        None
    );
}

#[test]
fn output_of_each_command_is_read_by_its_number() {
    let term = fed(9, 10, TWO_COMMANDS);
    assert_eq!(output(&term, 1).as_deref(), Some("a\nb"));
    assert_eq!(output(&term, 2).as_deref(), Some("no"));
}

#[test]
fn output_of_a_running_command_reaches_the_last_row() {
    let term = fed(6, 10, "\x1b]133;C\x07one\r\ntwo");
    assert_eq!(output(&term, 1).as_deref(), Some("one\ntwo"));
}

#[test]
fn output_of_a_command_that_printed_nothing_is_empty() {
    let term = fed(
        4,
        10,
        "\x1b]133;C\x07\x1b]133;D;0\x07\x1b]133;A\x07$ ls\r\n",
    );
    assert_eq!(output(&term, 1).as_deref(), Some(""));
}

#[test]
fn output_ends_at_the_output_mark_of_the_next_command() {
    let term = fed(6, 10, "\x1b]133;C\x07a\r\n\x1b]133;C\x07b\r\n");
    assert_eq!(output(&term, 1).as_deref(), Some("a"));
}

#[test]
fn output_is_read_from_the_primary_screen_while_the_alternate_one_is_shown() {
    let term = fed(9, 10, &format!("{TWO_COMMANDS}\x1b[?1049hfull"));
    assert_eq!(output(&term, 1).as_deref(), Some("a\nb"));
}

#[test]
fn output_is_found_after_a_reflow() {
    let mut term = fed(9, 10, "\x1b]133;C\x07abcdef\r\n\x1b]133;A\x07$ ");
    term.resize(9, 4);
    assert_eq!(output(&term, 1).as_deref(), Some("abcdef"));
}

#[test]
fn output_whose_first_row_left_the_scrollback_is_gone() {
    let mut term = Term::new(2, 10, 1);
    feed(&mut term, "\x1b]133;C\x07a\r\nb\r\nc\r\nd");
    assert_eq!(output(&term, 1), None);
    assert_eq!(term.commands().len(), 1);
}

#[test]
fn erased_output_is_gone() {
    let term = fed(9, 10, &format!("{TWO_COMMANDS}\x1b[2J"));
    assert_eq!(output(&term, 1), None);
}

#[test]
fn output_of_an_unknown_number_is_absent() {
    let term = fed(9, 10, TWO_COMMANDS);
    assert_eq!(output(&term, 0), None);
    assert_eq!(output(&term, 3), None);
}

#[test]
fn reset_keeps_the_commands_and_drops_their_output() {
    let term = fed(9, 10, &format!("{TWO_COMMANDS}\x1bc"));
    assert_eq!(term.commands().len(), 2);
    assert_eq!(output(&term, 1), None);
}

#[test]
fn history_mark_restores_a_command() {
    let term = fed(4, 10, "\x1b]133;H;5;1500;2500;7;0;a%3Bb\x07");
    let command = last(&term);
    assert_eq!(
        (
            command.number(),
            command.started(),
            command.duration(),
            command.status(),
            command.running(),
            command.line()
        ),
        (
            5,
            UNIX_EPOCH + Duration::from_millis(1500),
            Duration::from_millis(2500),
            Some(7),
            false,
            Some("a;b")
        )
    );
}

#[test]
fn history_mark_is_ignored_while_a_command_runs() {
    let term = fed(4, 10, "\x1b]133;C\x07\x1b]133;H;5;0;0;0;0;x\x07");
    assert_eq!(term.commands().len(), 1);
}

#[test]
fn history_mark_with_a_number_already_given_is_ignored() {
    let term = fed(9, 10, &format!("{TWO_COMMANDS}\x1b]133;H;2;0;0;0;0;x\x07"));
    assert_eq!(last(&term).line(), Some("cd x"));
}

#[test]
fn history_mark_with_a_field_that_is_not_a_number_is_ignored() {
    for fields in ["", "1", "x;0;0;0;0;", "1;x;0;0;0;", "1;0;x;0;0;"] {
        let term = fed(4, 10, &format!("\x1b]133;H;{fields}\x07"));
        assert_eq!(term.commands().len(), 0);
    }
}

#[test]
fn history_mark_with_the_highest_number_keeps_the_next_command() {
    let term = fed(
        4,
        10,
        &format!("\x1b]133;H;{};0;0;0;0;x\x07\x1b]133;C\x07", u64::MAX),
    );
    assert!(last(&term).running());
}

#[test]
fn numbered_output_mark_lists_no_command() {
    let term = fed(4, 10, "\x1b]133;C;number=4\x07a");
    assert_eq!(term.commands().len(), 0);
    assert_eq!(output(&term, 4).as_deref(), Some("a"));
}

#[test]
fn numbered_output_mark_lists_a_command_while_another_one_runs() {
    let term = fed(4, 10, "\x1b]133;C\x07\x1b]133;C;number=9\x07");
    assert_eq!(last(&term).number(), 2);
}
