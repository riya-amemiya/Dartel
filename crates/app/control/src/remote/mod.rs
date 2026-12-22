mod connection;
mod help;
mod parse;

use std::env;
use std::ffi::{OsStr, OsString};
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use dartel_config::Locations;

use crate::{Reply, Request};
use connection::{exchange, socket};
use parse::parse;

pub const COMMANDS: [&str; 9] = [
    "list", "read", "send", "open", "wait", "focus", "close", "title", "connect",
];

#[derive(Debug, PartialEq, Eq)]
struct Command {
    socket: Option<PathBuf>,
    request: Request,
}

#[derive(Default)]
struct Options<'a> {
    socket: Option<&'a OsStr>,
    lines: Option<&'a OsStr>,
    since: Option<&'a OsStr>,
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

fn print(payload: &[u8], code: ExitCode) -> ExitCode {
    match io::stdout().write_all(payload) {
        Ok(()) => code,
        Err(error) => {
            eprintln!("dartel: {error}");
            ExitCode::FAILURE
        }
    }
}

pub fn run(arguments: &[OsString]) -> ExitCode {
    if let Some(text) = parse::help(arguments) {
        return print(text.as_bytes(), ExitCode::SUCCESS);
    }
    let reply = parse(arguments, env::var_os("DARTEL_SESSION").as_deref()).and_then(|command| {
        exchange(
            &socket(
                command.socket,
                env::var_os("DARTEL_SOCKET"),
                Locations::from_env().as_ref(),
            )?,
            &command.request,
        )
    });
    match reply {
        Ok(Reply::Success(payload)) => print(&payload, ExitCode::SUCCESS),
        Ok(Reply::Lost(payload)) => {
            eprintln!(
                "dartel: warning: lines written after that position left the scrollback before this read"
            );
            print(&payload, ExitCode::SUCCESS)
        }
        Ok(Reply::Timeout(payload)) => print(&payload, ExitCode::from(2)),
        Ok(Reply::Ended(payload)) => print(&payload, ExitCode::from(3)),
        Ok(Reply::Failure(message)) | Err(message) => {
            eprintln!("dartel: {message}");
            ExitCode::FAILURE
        }
    }
}
