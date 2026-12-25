mod connection;
mod help;
mod parse;

use std::ffi::{OsStr, OsString};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::{env, fs};

use dartel_config::Locations;

use crate::{Outcome, Reply, Report, Request};
use connection::{exchange, follow, socket};
use parse::parse;

const FAILED: u8 = 125;
const UNFINISHED: u8 = 124;

pub const COMMANDS: [&str; 14] = [
    "list",
    "stats",
    "read",
    "history",
    "screenshot",
    "send",
    "open",
    "split",
    "run",
    "wait",
    "focus",
    "close",
    "title",
    "connect",
];

#[derive(Debug, PartialEq, Eq)]
struct Command {
    socket: Option<PathBuf>,
    request: Request,
    file: Option<PathBuf>,
}

#[derive(Default)]
struct Options<'a> {
    socket: Option<&'a OsStr>,
    lines: Option<&'a OsStr>,
    since: Option<&'a OsStr>,
    command: Option<&'a OsStr>,
    cwd: Option<&'a OsStr>,
    timeout: Option<&'a OsStr>,
    text: Option<&'a OsStr>,
    idle: Option<&'a OsStr>,
    flags: Vec<&'a str>,
    words: Vec<&'a OsStr>,
}

impl Options<'_> {
    fn has(&self, flag: &str) -> bool {
        self.flags.contains(&flag)
    }
}

fn print(payload: &[u8], code: ExitCode, failure: ExitCode) -> ExitCode {
    match io::stdout().write_all(payload) {
        Err(error) if error.kind() != ErrorKind::BrokenPipe => {
            eprintln!("dartel: {error}");
            failure
        }
        _ => code,
    }
}

fn summary(report: &Report) -> (String, u8) {
    let seconds = format!("{:.3} s", report.elapsed.as_secs_f64());
    let (line, code) = match report.outcome {
        Outcome::Ended(Some(status)) => (
            format!("exit status {status} after {seconds}"),
            u8::try_from(status).unwrap_or(u8::MAX),
        ),
        Outcome::Ended(None) => (format!("no exit status after {seconds}"), FAILED),
        Outcome::Running => (format!("still running after {seconds}"), UNFINISHED),
    };
    if report.cut {
        (
            format!("{line}, and the start of the output has left the scrollback"),
            code,
        )
    } else {
        (line, code)
    }
}

fn failure(arguments: &[OsString]) -> ExitCode {
    if arguments.first().is_some_and(|name| name == "run") {
        ExitCode::from(FAILED)
    } else {
        ExitCode::FAILURE
    }
}

fn save(path: &Path, payload: &[u8]) -> ExitCode {
    match fs::write(path, payload) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("dartel: `{}` could not be written: {error}", path.display());
            ExitCode::FAILURE
        }
    }
}

pub fn run(arguments: &[OsString]) -> ExitCode {
    if let Some(text) = parse::help(arguments) {
        return print(text.as_bytes(), ExitCode::SUCCESS, ExitCode::FAILURE);
    }
    let failure = failure(arguments);
    let reply = parse(arguments, env::var_os("DARTEL_SESSION").as_deref()).and_then(|command| {
        let path = socket(
            command.socket,
            env::var_os("DARTEL_SOCKET"),
            Locations::from_env().as_ref(),
        )?;
        let reply = if command.request == Request::Stats {
            follow(&path, &command.request, &mut io::stdout())
        } else {
            exchange(&path, &command.request)
        };
        Ok((reply?, command.file))
    });
    match reply {
        Ok((Reply::Success(payload), Some(file))) => save(&file, &payload),
        Ok((Reply::Success(payload), None)) => print(&payload, ExitCode::SUCCESS, failure),
        Ok((Reply::Lost(payload), _)) => {
            eprintln!(
                "dartel: warning: lines written after that position left the scrollback before this read"
            );
            print(&payload, ExitCode::SUCCESS, failure)
        }
        Ok((Reply::Timeout(payload), _)) => print(&payload, ExitCode::from(2), failure),
        Ok((Reply::Ended(payload), _)) => print(&payload, ExitCode::from(3), failure),
        Ok((Reply::Report(report), _)) => {
            let (line, code) = summary(&report);
            let code = print(&report.output, ExitCode::from(code), failure);
            eprintln!("dartel: {line}");
            code
        }
        Ok((Reply::Failure(message), _)) | Err(message) => {
            eprintln!("dartel: {message}");
            failure
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn summed(outcome: Outcome, cut: bool) -> (String, u8) {
        summary(&Report {
            outcome,
            elapsed: Duration::from_millis(1234),
            cut,
            output: Vec::new(),
        })
    }

    #[test]
    fn summary_of_an_ended_command_gives_its_status_and_duration() {
        assert_eq!(
            summed(Outcome::Ended(Some(3)), false),
            ("exit status 3 after 1.234 s".to_owned(), 3)
        );
    }

    #[test]
    fn status_that_fits_no_exit_status_becomes_255() {
        assert_eq!(summed(Outcome::Ended(Some(-1)), false).1, 255);
        assert_eq!(summed(Outcome::Ended(Some(256)), false).1, 255);
    }

    #[test]
    fn summary_without_a_status_exits_with_125() {
        assert_eq!(
            summed(Outcome::Ended(None), false),
            ("no exit status after 1.234 s".to_owned(), 125)
        );
    }

    #[test]
    fn summary_of_a_running_command_exits_with_124() {
        assert_eq!(
            summed(Outcome::Running, false),
            ("still running after 1.234 s".to_owned(), 124)
        );
    }

    #[test]
    fn summary_of_cut_output_says_that_its_start_is_gone() {
        assert_eq!(
            summed(Outcome::Ended(Some(0)), true).0,
            "exit status 0 after 1.234 s, and the start of the output has left the scrollback"
        );
    }

    #[test]
    fn failed_run_exits_with_125() {
        assert_eq!(failure(&[OsString::from("run")]), ExitCode::from(125));
    }

    #[test]
    fn other_failed_commands_exit_with_1() {
        assert_eq!(failure(&[OsString::from("read")]), ExitCode::FAILURE);
        assert_eq!(failure(&[]), ExitCode::FAILURE);
    }
}
