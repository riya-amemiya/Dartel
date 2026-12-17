mod connection;
mod help;
mod parse;

use std::env;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use dartel_config::Locations;
use hc_internal::args::Matches;

use crate::{Reply, Request};
use connection::{exchange, socket};
use parse::parse;

pub use parse::{CLOSE, COMMANDS, CONNECT, FOCUS, LIST, OPEN, READ, SEND, TITLE, WAIT};

#[derive(Debug, PartialEq, Eq)]
struct Command {
    socket: Option<PathBuf>,
    request: Request,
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

#[must_use]
pub fn help(command: &str) -> Option<&'static str> {
    help::text(command)
}

pub fn run(word: &str, matches: Matches) -> ExitCode {
    let reply =
        parse(word, matches, env::var_os("DARTEL_SESSION").as_deref()).and_then(|command| {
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
        Ok(Reply::Timeout(payload)) => print(&payload, ExitCode::from(2)),
        Ok(Reply::Failure(message)) | Err(message) => {
            eprintln!("dartel: {message}");
            ExitCode::FAILURE
        }
    }
}
