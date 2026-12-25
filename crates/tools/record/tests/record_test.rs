#![cfg(unix)]

use std::env;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;
use std::process::{self, ExitStatus};
use std::thread;
use std::time::{Duration, Instant};

use dartel_pty::{HELPER, Starter, start};
use dartel_record::{
    Error, Kind, Pace, RECORD_HELP, REPLAY_HELP, Replay, captured, command, exit_code, read,
    record, replay, replay_options,
};
use dartel_tty::Tty;
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
use rustix::termios::{LocalModes, Termios, Winsize, tcgetattr, tcsetwinsize};

#[cfg(target_os = "macos")]
const DEFAULT_SHELL: &str = "/bin/zsh";
#[cfg(not(target_os = "macos"))]
const DEFAULT_SHELL: &str = "/bin/sh";

fn pair() -> (File, File) {
    let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
    grantpt(&master).unwrap();
    unlockpt(&master).unwrap();
    let slave = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(OpenptFlags::NOCTTY.bits() as i32)
        .open(OsStr::from_bytes(
            ptsname(&master, Vec::new()).unwrap().as_bytes(),
        ))
        .unwrap();
    (File::from(master), slave)
}

fn modes(attributes: &Termios) -> String {
    format!(
        "{:?} {:?} {:?} {:?}",
        attributes.input_modes,
        attributes.output_modes,
        attributes.control_modes,
        attributes.local_modes.difference(LocalModes::PENDIN)
    )
}

fn scratch(name: &str) -> PathBuf {
    let directory = env::temp_dir().join(format!("dartel-record-test-{}", process::id()));
    fs::create_dir_all(&directory).unwrap();
    let file = directory.join(name);
    fs::remove_file(&file).ok();
    file
}

fn words(words: &[&str]) -> Vec<OsString> {
    words.iter().map(OsString::from).collect()
}

fn read_until(master: &mut File, needle: &[u8]) -> Vec<u8> {
    let mut output = Vec::new();
    let mut buffer = [0; 4096];
    while !output.windows(needle.len()).any(|window| window == needle) {
        match master.read(&mut buffer) {
            Ok(count) if count > 0 => output.extend_from_slice(&buffer[..count]),
            _ => break,
        }
    }
    output
}

fn starter() -> Starter {
    Starter::new(
        "/bin/sh",
        [
            OsString::from("-c"),
            "exec \"$0\" --exact starts_the_program_of_another_test -- \"$@\" >/dev/null".into(),
            env::current_exe().unwrap().into_os_string(),
            HELPER.into(),
        ],
    )
}

struct Recorded {
    code: u8,
    shown: Vec<u8>,
    file: String,
    before: String,
    after: String,
}

fn recorded(name: &str, script: &str) -> Recorded {
    let (mut master, slave) = pair();
    tcsetwinsize(
        &master,
        Winsize {
            ws_row: 24,
            ws_col: 80,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    let before = modes(&tcgetattr(&slave).unwrap());
    let file = scratch(name);
    let arguments = vec![
        file.clone().into_os_string(),
        "/bin/sh".into(),
        "-c".into(),
        script.into(),
    ];
    let terminal = slave.try_clone().unwrap();
    let worker = thread::spawn(move || record(&arguments, &starter(), || Tty::new(terminal)));
    let shown = read_until(&mut master, b"recording saved to ");
    let code = worker.join().unwrap().unwrap();
    Recorded {
        code,
        shown,
        file: fs::read_to_string(&file).unwrap(),
        before,
        after: modes(&tcgetattr(&slave).unwrap()),
    }
}

#[test]
fn starts_the_program_of_another_test() {
    if env::args_os()
        .next_back()
        .is_some_and(|last| last == HELPER)
    {
        process::exit(start().into());
    }
}

#[test]
fn exit_code_is_the_code_of_a_process_that_exited() {
    assert_eq!(exit_code(ExitStatus::from_raw(3 << 8)), 3);
}

#[test]
fn exit_code_of_a_process_ended_by_a_signal_adds_128() {
    assert_eq!(exit_code(ExitStatus::from_raw(9)), 137);
}

#[test]
fn exit_code_of_a_stopped_process_is_one() {
    assert_eq!(exit_code(ExitStatus::from_raw(0x137f)), 1);
}

#[test]
fn captured_variables_keep_shell_and_term() {
    assert_eq!(
        captured([Some("/bin/zsh".into()), Some("xterm-256color".into())]),
        [
            ("SHELL".to_owned(), "/bin/zsh".to_owned()),
            ("TERM".to_owned(), "xterm-256color".to_owned())
        ]
    );
}

#[test]
fn missing_variable_is_left_out() {
    assert_eq!(
        captured([None, Some("dumb".into())]),
        [("TERM".to_owned(), "dumb".to_owned())]
    );
}

#[test]
fn variable_that_is_not_utf8_is_captured_with_replacement_characters() {
    assert_eq!(
        captured([Some(OsString::from_vec(b"/bin/\xff".to_vec())), None]),
        [("SHELL".to_owned(), "/bin/\u{fffd}".to_owned())]
    );
}

#[test]
fn command_words_name_the_program_and_its_arguments() {
    let command = command(
        &starter(),
        &words(&["vim", "-u", "NONE"]),
        Some("/bin/zsh".into()),
    )
    .command;
    assert_eq!(command.get_program(), "vim");
    assert_eq!(command.get_args().collect::<Vec<_>>(), ["-u", "NONE"]);
}

#[test]
fn command_without_words_is_the_shell_of_the_user() {
    let command = command(&starter(), &[], Some("/usr/bin/fish".into())).command;
    assert_eq!(command.get_program(), "/usr/bin/fish");
    assert_eq!(command.get_args().count(), 0);
}

#[test]
fn command_without_words_or_a_shell_is_the_default_shell() {
    let command = command(&starter(), &[], None).command;
    assert_eq!(command.get_program(), DEFAULT_SHELL);
}

#[test]
fn command_tells_its_programs_that_the_output_is_recorded() {
    let command = command(&starter(), &[], None).command;
    assert_eq!(
        command.get_envs().collect::<Vec<_>>(),
        [(OsStr::new("DARTEL_RECORD"), Some(OsStr::new("1")))]
    );
}

#[test]
fn replay_options_take_the_file() {
    assert_eq!(
        replay_options(&words(&["demo.cast"])).unwrap(),
        Some(Replay {
            file: "demo.cast".into(),
            pace: Pace::default(),
        })
    );
}

#[test]
fn replay_options_take_the_speed() {
    assert_eq!(
        replay_options(&words(&["demo.cast", "--speed", "4"]))
            .unwrap()
            .unwrap()
            .pace
            .speed,
        4.0
    );
}

#[test]
fn replay_options_take_the_idle_limit() {
    assert_eq!(
        replay_options(&words(&["--idle", "0.5", "demo.cast"]))
            .unwrap()
            .unwrap()
            .pace
            .idle,
        Some(Duration::from_millis(500))
    );
}

#[test]
fn replay_options_take_an_idle_limit_of_zero() {
    assert_eq!(
        replay_options(&words(&["demo.cast", "--idle", "0"]))
            .unwrap()
            .unwrap()
            .pace
            .idle,
        Some(Duration::ZERO)
    );
}

#[test]
fn replay_options_take_a_file_that_is_not_utf8() {
    let file = OsString::from_vec(b"demo-\xff.cast".to_vec());
    assert_eq!(
        replay_options(std::slice::from_ref(&file))
            .unwrap()
            .unwrap()
            .file,
        PathBuf::from(file)
    );
}

#[test]
fn replay_options_ask_for_the_help_before_or_after_the_file() {
    for arguments in [
        ["--help"].as_slice(),
        &["demo.cast", "--help"],
        &["--speed", "2", "--help", "demo.cast"],
    ] {
        assert_eq!(replay_options(&words(arguments)).unwrap(), None);
    }
}

#[test]
fn replay_with_help_writes_the_help() {
    let mut output = Vec::new();
    replay(&words(&["--help"]), &mut output).unwrap();
    assert_eq!(output, REPLAY_HELP.as_bytes());
}

#[test]
fn helps_start_with_their_usage() {
    assert!(RECORD_HELP.starts_with("Usage: dartel record FILE "));
    assert!(REPLAY_HELP.starts_with("Usage: dartel replay FILE "));
}

fn usage(arguments: &[&str]) -> String {
    match replay_options(&words(arguments)) {
        Err(Error::Usage(message)) => message,
        other => panic!("not refused: {other:?}"),
    }
}

#[test]
fn replay_options_refuse_a_speed_without_a_value() {
    assert_eq!(usage(&["demo.cast", "--speed"]), "`--speed` needs a value");
}

#[test]
fn replay_options_refuse_an_idle_limit_without_a_value() {
    assert_eq!(usage(&["demo.cast", "--idle"]), "`--idle` needs a value");
}

#[test]
fn replay_options_refuse_a_speed_that_is_not_a_number() {
    assert_eq!(
        usage(&["demo.cast", "--speed", "fast"]),
        "`fast` is not a value of --speed"
    );
}

#[test]
fn replay_options_refuse_a_negative_idle_limit() {
    assert_eq!(
        usage(&["demo.cast", "--idle", "-1"]),
        "`-1` is not a value of --idle"
    );
}

#[test]
fn replay_options_refuse_an_infinite_speed() {
    assert_eq!(
        usage(&["demo.cast", "--speed", "inf"]),
        "`inf` is not a value of --speed"
    );
}

#[test]
fn replay_options_refuse_a_speed_of_zero() {
    assert_eq!(
        usage(&["demo.cast", "--speed", "0"]),
        "the speed is not above zero"
    );
}

#[test]
fn replay_options_refuse_an_unknown_option() {
    assert_eq!(
        usage(&["demo.cast", "--loop"]),
        "`--loop` is not an option of replay"
    );
}

#[test]
fn replay_options_refuse_a_value_joined_to_an_option() {
    assert_eq!(
        usage(&["demo.cast", "--speed=2"]),
        "`--speed=2` is not an option of replay"
    );
}

#[test]
fn replay_options_take_a_file_that_starts_with_one_dash() {
    assert_eq!(
        replay_options(&words(&["-demo.cast"]))
            .unwrap()
            .unwrap()
            .file,
        PathBuf::from("-demo.cast")
    );
}

#[test]
fn replay_options_take_a_file_after_the_end_of_the_options() {
    assert_eq!(
        replay_options(&words(&["--idle", "1", "--", "--demo.cast"])).unwrap(),
        Some(Replay {
            file: "--demo.cast".into(),
            pace: Pace {
                idle: Some(Duration::from_secs(1)),
                ..Pace::default()
            },
        })
    );
}

#[test]
fn replay_options_refuse_a_second_file() {
    assert_eq!(usage(&["a.cast", "b.cast"]), "replay takes one file");
}

#[test]
fn replay_options_refuse_no_file() {
    assert_eq!(usage(&["--speed", "2"]), "replay needs a file");
}

#[test]
fn replay_writes_the_output_of_a_recording() {
    let file = scratch("replay.cast");
    fs::write(
        &file,
        "{\"version\": 2, \"width\": 80, \"height\": 24}\n[0.0, \"o\", \"hi\\r\\n\"]\n",
    )
    .unwrap();
    let mut output = Vec::new();
    replay(&[file.into_os_string()], &mut output).unwrap();
    assert_eq!(output, b"hi\r\n");
}

#[test]
fn replay_refuses_a_damaged_recording_with_the_line_number() {
    let file = scratch("damaged.cast");
    fs::write(
        &file,
        "{\"version\": 2, \"width\": 80, \"height\": 24}\n[0.0, \"o\"]\n",
    )
    .unwrap();
    let error = replay(&[file.clone().into_os_string()], io::sink()).unwrap_err();
    assert_eq!(
        error.to_string(),
        format!(
            "{}: line 2: the event does not hold three elements",
            file.display()
        )
    );
}

#[test]
fn replay_reports_a_missing_file_with_its_name() {
    assert!(
        replay(&words(&["/nonexistent/dartel.cast"]), io::sink())
            .unwrap_err()
            .to_string()
            .starts_with("/nonexistent/dartel.cast: ")
    );
}

#[test]
fn replay_refuses_bad_options_before_reading_the_file() {
    assert!(matches!(
        replay(&words(&["/nonexistent/dartel.cast", "--speed"]), io::sink()),
        Err(Error::Usage(_))
    ));
}

#[test]
fn record_needs_a_file() {
    assert!(matches!(
        record(&[], &starter(), || panic!("the terminal was opened")),
        Err(Error::Usage(_))
    ));
}

#[test]
fn record_reports_a_terminal_that_cannot_be_opened() {
    assert!(matches!(
        record(&words(&["x.cast"]), &starter(), || Err(io::Error::other(
            "no terminal"
        ))),
        Err(Error::Terminal(_))
    ));
}

#[test]
fn record_reports_a_file_that_cannot_be_created_with_its_name() {
    let (_master, slave) = pair();
    let outcome = record(&words(&["/nonexistent/dir/x.cast"]), &starter(), || {
        Tty::new(slave)
    });
    assert!(
        outcome
            .unwrap_err()
            .to_string()
            .starts_with("/nonexistent/dir/x.cast: ")
    );
}

#[test]
fn record_refuses_an_existing_file_and_keeps_it() {
    let (_master, slave) = pair();
    let file = scratch("existing.cast");
    fs::write(&file, "keep").unwrap();
    let outcome = record(&[file.clone().into_os_string()], &starter(), || {
        Tty::new(slave)
    });
    assert!(matches!(outcome, Err(Error::Exists(_))));
    assert_eq!(fs::read_to_string(&file).unwrap(), "keep");
}

#[test]
fn record_reports_a_command_that_does_not_start() {
    let (_master, slave) = pair();
    let file = scratch("missing.cast");
    let outcome = record(
        &[file.into_os_string(), "/nonexistent/program".into()],
        &starter(),
        || Tty::new(slave),
    );
    assert!(
        outcome
            .unwrap_err()
            .to_string()
            .starts_with("/nonexistent/program: ")
    );
}

#[test]
fn record_removes_the_file_when_the_command_does_not_start() {
    let (_master, slave) = pair();
    let file = scratch("removed.cast");
    let outcome = record(
        &[file.clone().into_os_string(), "/nonexistent/program".into()],
        &starter(),
        || Tty::new(slave),
    );
    assert!(matches!(outcome, Err(Error::Start(..))));
    assert!(!file.exists());
}

#[test]
fn record_returns_the_exit_status_of_the_command() {
    assert_eq!(recorded("status.cast", "printf hi; exit 3").code, 3);
}

#[test]
fn record_shows_the_output_of_the_command() {
    assert!(
        recorded("shown.cast", "printf hello")
            .shown
            .windows(5)
            .any(|window| window == b"hello")
    );
}

#[test]
fn record_writes_the_output_of_the_command_to_the_file() {
    let file = recorded("written.cast", "printf 'hello\\n'").file;
    let recording = read(file.as_bytes()).unwrap();
    assert_eq!(
        recording
            .events
            .iter()
            .filter_map(|event| match &event.kind {
                Kind::Output(text) => Some(text.as_str()),
                _ => None,
            })
            .collect::<String>(),
        "hello\r\n"
    );
}

#[test]
fn record_sets_the_variable_of_a_recording_for_the_command() {
    assert!(
        recorded("variable.cast", "printf \"[$DARTEL_RECORD]\"")
            .shown
            .windows(3)
            .any(|window| window == b"[1]")
    );
}

#[test]
fn record_writes_the_size_of_the_terminal_in_the_header() {
    let file = recorded("size.cast", "true").file;
    assert!(file.starts_with("{\"version\": 2, \"width\": 80, \"height\": 24, \"timestamp\": "));
}

#[test]
fn record_restores_the_terminal() {
    let recorded = recorded("restored.cast", "true");
    assert_eq!(recorded.after, recorded.before);
}

#[test]
fn record_reports_a_failure_of_the_relay() {
    let (master, slave) = pair();
    let watcher = slave.try_clone().unwrap();
    let file = scratch("relay.cast");
    let arguments = vec![
        file.into_os_string(),
        "/bin/sh".into(),
        "-c".into(),
        "sleep 0.5".into(),
    ];
    let worker = thread::spawn(move || record(&arguments, &starter(), || Tty::new(slave)));
    let deadline = Instant::now() + Duration::from_secs(10);
    while tcgetattr(&watcher)
        .unwrap()
        .local_modes
        .contains(LocalModes::ICANON)
    {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(10));
    }
    drop(master);
    assert!(matches!(worker.join().unwrap(), Err(Error::Io(_))));
}

#[test]
fn record_names_the_file_when_it_ends() {
    let (mut master, slave) = pair();
    let file = scratch("named.cast");
    let arguments = vec![
        file.clone().into_os_string(),
        "/bin/sh".into(),
        "-c".into(),
        "true".into(),
    ];
    let worker = thread::spawn(move || record(&arguments, &starter(), || Tty::new(slave)));
    let line = format!("recording saved to {}\r\n", file.display());
    let shown = read_until(&mut master, line.as_bytes());
    worker.join().unwrap().unwrap();
    assert!(shown.ends_with(line.as_bytes()));
}

#[test]
fn usage_error_shows_its_message() {
    assert_eq!(
        Error::Usage("replay needs a file".into()).to_string(),
        "replay needs a file"
    );
}

#[test]
fn existing_file_error_names_the_file() {
    assert_eq!(
        Error::Exists("demo.cast".into()).to_string(),
        "demo.cast: the file exists"
    );
}

#[test]
fn terminal_error_says_the_terminal_cannot_be_opened() {
    assert_eq!(
        Error::Terminal(io::Error::other("gone")).to_string(),
        "the terminal cannot be opened: gone"
    );
}

#[test]
fn file_error_names_the_file_before_the_error() {
    assert_eq!(
        Error::File(
            "demo.cast".into(),
            Box::new(Error::Damaged {
                line: 3,
                reason: "the line is not valid JSON"
            })
        )
        .to_string(),
        "demo.cast: line 3: the line is not valid JSON"
    );
}

#[test]
fn start_error_names_the_program() {
    assert_eq!(
        Error::Start("vim".into(), io::Error::other("gone")).to_string(),
        "vim: gone"
    );
}

#[test]
fn damaged_error_names_the_line() {
    assert_eq!(
        Error::Damaged {
            line: 7,
            reason: "the line is not UTF-8"
        }
        .to_string(),
        "line 7: the line is not UTF-8"
    );
}

#[test]
fn input_output_error_shows_its_own_message() {
    assert_eq!(Error::Io(io::Error::other("gone")).to_string(), "gone");
}
