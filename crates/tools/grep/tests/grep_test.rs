use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use dartel_grep::{HELP, Options, Output, USAGE, parse, run, search};

const MARKER: &str = "current_directory_marker";

struct Failing(ErrorKind);

impl Write for Failing {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::from(self.0))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn scratch(name: &str) -> PathBuf {
    let path = env::temp_dir().join(format!("dartel-grep-{}-{name}", std::process::id()));
    if path.exists() {
        fs::remove_dir_all(&path).unwrap();
    }
    fs::create_dir_all(&path).unwrap();
    path.canonicalize().unwrap()
}

fn arguments(words: &[&str]) -> Vec<OsString> {
    words.iter().map(OsString::from).collect()
}

fn grep(words: &[&str], output: &Output) -> (u8, String, String) {
    let mut out = Vec::new();
    let mut errors = Vec::new();
    let status = run(&arguments(words), output, &mut out, &mut errors);
    (
        status,
        String::from_utf8(out).unwrap(),
        String::from_utf8(errors).unwrap(),
    )
}

fn text(path: &Path) -> &str {
    path.to_str().unwrap()
}

fn sorted(out: &str) -> Vec<String> {
    let mut lines: Vec<String> = out.lines().map(str::to_owned).collect();
    lines.sort();
    lines
}

#[test]
fn i_option_ignores_case() {
    assert!(parse(&arguments(&["-i", "x"])).unwrap().ignore_case);
}

#[test]
fn f_option_takes_the_pattern_as_a_fixed_string() {
    assert!(parse(&arguments(&["-F", "x"])).unwrap().fixed);
}

#[test]
fn options_are_off_unless_given() {
    assert_eq!(
        parse(&arguments(&["x", "a", "b"])).unwrap(),
        Options {
            pattern: "x".to_owned(),
            paths: vec![PathBuf::from("a"), PathBuf::from("b")],
            ignore_case: false,
            fixed: false,
            help: false,
        }
    );
}

#[test]
fn help_option_asks_for_the_help_before_or_after_other_options() {
    assert!(parse(&arguments(&["--help"])).unwrap().help);
    assert!(parse(&arguments(&["-i", "--help"])).unwrap().help);
}

#[test]
fn help_after_the_pattern_is_a_path() {
    let options = parse(&arguments(&["x", "--help"])).unwrap();
    assert_eq!(
        (options.paths, options.help),
        (vec![PathBuf::from("--help")], false)
    );
}

#[test]
fn help_after_a_double_dash_is_the_pattern() {
    let options = parse(&arguments(&["--", "--help"])).unwrap();
    assert_eq!((options.pattern.as_str(), options.help), ("--help", false));
}

#[test]
fn help_is_printed_to_standard_output_with_status_zero() {
    assert_eq!(
        grep(&["--help"], &Output::Plain),
        (0, HELP.to_owned(), String::new())
    );
}

#[test]
fn help_starts_with_the_usage() {
    assert!(HELP.starts_with(&USAGE.replacen("usage", "Usage", 1)));
}

#[test]
fn help_into_a_closed_pipe_exits_quietly_with_zero() {
    let mut errors = Vec::new();
    let status = run(
        &arguments(&["--help"]),
        &Output::Plain,
        &mut Failing(ErrorKind::BrokenPipe),
        &mut errors,
    );
    assert_eq!((status, errors.is_empty()), (0, true));
}

#[test]
fn help_that_cannot_be_written_exits_with_two() {
    let mut errors = Vec::new();
    let status = run(
        &arguments(&["--help"]),
        &Output::Plain,
        &mut Failing(ErrorKind::Other),
        &mut errors,
    );
    assert_eq!(
        (
            status,
            String::from_utf8(errors)
                .unwrap()
                .starts_with("dartel grep: ")
        ),
        (2, true)
    );
}

#[test]
fn double_dash_ends_the_options() {
    let options = parse(&arguments(&["--", "-i", "-F"])).unwrap();
    assert_eq!(
        (options.pattern.as_str(), options.paths, options.ignore_case),
        ("-i", vec![PathBuf::from("-F")], false)
    );
}

#[test]
fn lone_dash_is_a_pattern() {
    assert_eq!(parse(&arguments(&["-"])).unwrap().pattern, "-");
}

#[test]
fn no_path_leaves_the_path_list_empty() {
    assert_eq!(
        parse(&arguments(&["x"])).unwrap().paths,
        Vec::<PathBuf>::new()
    );
}

#[test]
fn unknown_option_exits_with_two_and_prints_the_usage() {
    let (status, out, errors) = grep(&["-x", "pattern"], &Output::Plain);
    assert_eq!(
        (status, out.as_str(), errors),
        (2, "", format!("dartel grep: unknown option -x\n{USAGE}\n"))
    );
}

#[test]
fn two_letters_in_one_word_are_an_unknown_option() {
    let (status, _, errors) = grep(&["-iF", "pattern"], &Output::Plain);
    assert_eq!(
        (status, errors),
        (2, format!("dartel grep: unknown option -iF\n{USAGE}\n"))
    );
}

#[test]
fn help_with_a_value_is_an_unknown_option() {
    let (status, _, errors) = grep(&["--help=x"], &Output::Plain);
    assert_eq!(
        (status, errors),
        (
            2,
            format!("dartel grep: unknown option --help=x\n{USAGE}\n")
        )
    );
}

#[test]
fn missing_pattern_exits_with_two() {
    let (status, _, errors) = grep(&["-i"], &Output::Plain);
    assert_eq!(
        (status, errors),
        (2, format!("dartel grep: no pattern was given\n{USAGE}\n"))
    );
}

#[cfg(unix)]
#[test]
fn pattern_that_is_not_utf8_exits_with_two() {
    use std::os::unix::ffi::OsStringExt;
    let mut out = Vec::new();
    let mut errors = Vec::new();
    let status = run(
        &[OsString::from_vec(vec![0xFF])],
        &Output::Plain,
        &mut out,
        &mut errors,
    );
    assert_eq!(
        (status, String::from_utf8(errors).unwrap()),
        (
            2,
            format!("dartel grep: the pattern is not UTF-8\n{USAGE}\n")
        )
    );
}

#[test]
fn matching_line_prints_the_path_and_the_line_number() {
    let dir = scratch("plain");
    fs::write(dir.join("a.txt"), "one\nneedle here\nthree\n").unwrap();
    let (status, out, _) = grep(&["needle", text(&dir)], &Output::Plain);
    assert_eq!(
        (status, out),
        (0, format!("{}/a.txt:2:needle here\n", text(&dir)))
    );
}

#[test]
fn plain_output_carries_no_escape_sequence() {
    let dir = scratch("escape");
    fs::write(dir.join("a.txt"), "needle\n").unwrap();
    let (_, out, _) = grep(&["needle", text(&dir)], &Output::Plain);
    assert!(!out.contains('\u{1b}'));
}

#[test]
fn terminal_output_links_the_path_to_the_file_with_the_host() {
    let dir = scratch("link");
    fs::write(dir.join("a.txt"), "needle\n").unwrap();
    let host = Output::Terminal {
        host: "box".to_owned(),
    };
    let (_, out, _) = grep(&["needle", text(&dir)], &host);
    assert!(out.starts_with(&format!("\u{1b}]8;;file://box{}/a.txt\u{1b}\\", text(&dir))));
}

#[test]
fn terminal_output_closes_the_link_before_the_line() {
    let dir = scratch("close");
    fs::write(dir.join("a.txt"), "needle\n").unwrap();
    let host = Output::Terminal {
        host: "box".to_owned(),
    };
    let (_, out, _) = grep(&["needle", text(&dir)], &host);
    assert!(out.contains("\u{1b}]8;;\u{1b}\\:"));
}

#[test]
fn terminal_output_colors_the_match() {
    let dir = scratch("color");
    fs::write(dir.join("a.txt"), "a needle\n").unwrap();
    let host = Output::Terminal {
        host: "box".to_owned(),
    };
    let (_, out, _) = grep(&["needle", text(&dir)], &host);
    assert!(out.contains("\u{1b}[1m\u{1b}[31mneedle\u{1b}[0m"));
}

#[test]
fn ignore_case_matches_other_case() {
    let dir = scratch("case");
    fs::write(dir.join("a.txt"), "NEEDLE\n").unwrap();
    let (status, out, _) = grep(&["-i", "needle", text(&dir)], &Output::Plain);
    assert_eq!(
        (status, out),
        (0, format!("{}/a.txt:1:NEEDLE\n", text(&dir)))
    );
}

#[test]
fn search_is_case_sensitive_without_i() {
    let dir = scratch("sensitive");
    fs::write(dir.join("a.txt"), "NEEDLE\n").unwrap();
    let (status, out, _) = grep(&["needle", text(&dir)], &Output::Plain);
    assert_eq!((status, out.as_str()), (1, ""));
}

#[test]
fn fixed_string_takes_a_dot_literally() {
    let dir = scratch("fixed");
    fs::write(dir.join("a.txt"), "abc\na.c\n").unwrap();
    let (_, out, _) = grep(&["-F", "a.c", text(&dir)], &Output::Plain);
    assert_eq!(out, format!("{}/a.txt:2:a.c\n", text(&dir)));
}

#[test]
fn pattern_is_a_regular_expression_without_f() {
    let dir = scratch("regex");
    fs::write(dir.join("a.txt"), "abc\nxyz\n").unwrap();
    let (_, out, _) = grep(&["a.c", text(&dir)], &Output::Plain);
    assert_eq!(out, format!("{}/a.txt:1:abc\n", text(&dir)));
}

#[test]
fn no_matching_line_exits_with_one() {
    let dir = scratch("none");
    fs::write(dir.join("a.txt"), "hay\n").unwrap();
    let (status, out, errors) = grep(&["needle", text(&dir)], &Output::Plain);
    assert_eq!((status, out.as_str(), errors.as_str()), (1, "", ""));
}

#[test]
fn bad_pattern_exits_with_two() {
    let dir = scratch("bad");
    let (status, out, errors) = grep(&["(", text(&dir)], &Output::Plain);
    assert_eq!(
        (status, out.as_str(), errors.starts_with("dartel grep: ")),
        (2, "", true)
    );
}

#[test]
fn missing_path_exits_with_two_and_names_the_path() {
    let dir = scratch("missing");
    let missing = dir.join("nothing");
    let (status, _, errors) = grep(&["needle", text(&missing)], &Output::Plain);
    assert_eq!(
        (
            status,
            errors.starts_with(&format!("dartel grep: {}: ", text(&missing)))
        ),
        (2, true)
    );
}

#[test]
fn missing_path_exits_with_two_even_after_a_match() {
    let dir = scratch("partial");
    fs::write(dir.join("a.txt"), "needle\n").unwrap();
    let missing = dir.join("nothing");
    let (status, out, _) = grep(&["needle", text(&dir), text(&missing)], &Output::Plain);
    assert_eq!(
        (status, out),
        (2, format!("{}/a.txt:1:needle\n", text(&dir)))
    );
}

#[cfg(target_os = "linux")]
#[test]
fn file_that_cannot_be_read_exits_with_two_and_names_the_file() {
    let (status, _, errors) = grep(&["needle", "/proc/self/mem"], &Output::Plain);
    assert_eq!(
        (status, errors.starts_with("dartel grep: /proc/self/mem: ")),
        (2, true)
    );
}

#[test]
fn every_path_given_is_searched() {
    let first = scratch("first");
    let second = scratch("second");
    fs::write(first.join("a.txt"), "needle\n").unwrap();
    fs::write(second.join("b.txt"), "needle\n").unwrap();
    let (_, out, _) = grep(&["needle", text(&first), text(&second)], &Output::Plain);
    assert_eq!(
        sorted(&out),
        vec![
            format!("{}/a.txt:1:needle", text(&first)),
            format!("{}/b.txt:1:needle", text(&second)),
        ]
    );
}

#[test]
fn lines_of_one_file_stay_together() {
    let dir = scratch("together");
    for index in 0..32 {
        fs::write(
            dir.join(format!("{index}.txt")),
            "needle\nhay\nneedle\nneedle\n",
        )
        .unwrap();
    }
    let (_, out, _) = grep(&["needle", text(&dir)], &Output::Plain);
    let files: Vec<&str> = out
        .lines()
        .map(|line| line.split(':').next().unwrap())
        .collect();
    let blocks: Vec<&[&str]> = files.chunk_by(|left, right| left == right).collect();
    assert_eq!(
        (blocks.len(), blocks.iter().all(|block| block.len() == 3)),
        (32, true)
    );
}

#[test]
fn subdirectories_are_searched() {
    let dir = scratch("nested");
    fs::create_dir_all(dir.join("inner")).unwrap();
    fs::write(dir.join("inner").join("a.txt"), "needle\n").unwrap();
    let (_, out, _) = grep(&["needle", text(&dir)], &Output::Plain);
    assert_eq!(out, format!("{}/inner/a.txt:1:needle\n", text(&dir)));
}

#[test]
fn file_named_in_an_ignore_file_is_skipped() {
    let dir = scratch("ignored");
    fs::write(dir.join(".ignore"), "skipped.txt\n").unwrap();
    fs::write(dir.join("skipped.txt"), "needle\n").unwrap();
    fs::write(dir.join("kept.txt"), "needle\n").unwrap();
    let (_, out, _) = grep(&["needle", text(&dir)], &Output::Plain);
    assert_eq!(out, format!("{}/kept.txt:1:needle\n", text(&dir)));
}

#[test]
fn binary_file_is_not_printed() {
    let dir = scratch("binary");
    fs::write(dir.join("a.bin"), b"\0\nneedle\n").unwrap();
    let (status, out, _) = grep(&["needle", text(&dir)], &Output::Plain);
    assert_eq!((status, out.as_str()), (1, ""));
}

#[test]
fn no_path_searches_the_current_directory_without_a_dot_prefix() {
    let (status, out, _) = grep(&["c[u]rrent_directory_marker"], &Output::Plain);
    assert_eq!(
        (
            status,
            out.starts_with("tests/grep_test.rs:"),
            out.contains(MARKER)
        ),
        (0, true, true)
    );
}

#[test]
fn closed_pipe_stops_the_search_quietly() {
    let dir = scratch("pipe");
    fs::write(dir.join("a.txt"), "needle\n").unwrap();
    fs::write(dir.join("b.txt"), "needle\n").unwrap();
    let mut errors = Vec::new();
    let options = parse(&arguments(&["needle", text(&dir)])).unwrap();
    let status = search(
        &options,
        &Output::Plain,
        &mut Failing(ErrorKind::BrokenPipe),
        &mut errors,
    );
    assert_eq!((status, errors.is_empty()), (0, true));
}

#[test]
fn write_error_exits_with_two_and_names_the_file() {
    let dir = scratch("write");
    fs::write(dir.join("a.txt"), "needle\n").unwrap();
    let mut errors = Vec::new();
    let options = parse(&arguments(&["needle", text(&dir)])).unwrap();
    let status = search(
        &options,
        &Output::Plain,
        &mut Failing(ErrorKind::Other),
        &mut errors,
    );
    assert_eq!(
        (
            status,
            String::from_utf8(errors)
                .unwrap()
                .starts_with(&format!("dartel grep: {}/a.txt: ", text(&dir)))
        ),
        (2, true)
    );
}
