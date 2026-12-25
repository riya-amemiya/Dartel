use std::env;
use std::error::Error;
use std::ffi::OsString;
use std::io;
use std::process::{Command, ExitCode};

use dartel_mux::{HELP, Outcome, Place, SCROLLBACK, VARIABLE, alone, directory, help, parse, run};
use dartel_pty::{MODE, Starter};
use dartel_tty::Tty;

fn multiplex(words: &[OsString]) -> Result<Outcome, Box<dyn Error>> {
    let executable = env::current_exe()?;
    let place = Place {
        directory: directory(env::var_os("HOME"), env::var_os("XDG_STATE_HOME"))
            .ok_or("the home directory is unknown")?,
        scrollback: SCROLLBACK,
        executable: None,
        starter: Starter::current()?,
        here: env::current_dir().unwrap_or_default(),
        nested: env::var_os(VARIABLE).is_some_and(|value| !value.is_empty()),
    };
    let start = || {
        let mut command = Command::new(executable);
        command.arg("server");
        command
    };
    Ok(run(words, &place, start, Tty::open, io::stdout())?)
}

fn main() -> ExitCode {
    let words: Vec<OsString> = env::args_os().skip(1).collect();
    if let [mode] = words.as_slice()
        && mode == MODE
    {
        return ExitCode::from(dartel_pty::start());
    }
    if let Some(text) = help(&words) {
        print!("{}", alone(text));
        return ExitCode::SUCCESS;
    }
    if let Err(dartel_mux::Error::Usage) = parse(&words) {
        eprintln!("{}", alone(HELP.split("\n\n").next().unwrap_or_default()));
        return ExitCode::from(2);
    }
    match multiplex(&words) {
        Ok(Outcome::Done) => ExitCode::SUCCESS,
        Ok(Outcome::Expired) => ExitCode::from(2),
        Err(error) => {
            eprintln!("dartel-mux: {}", alone(&error.to_string()));
            ExitCode::FAILURE
        }
    }
}
