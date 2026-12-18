use std::env;
use std::error::Error;
use std::io;
use std::process::{Command, ExitCode};

use dartel_mux::{HELP, Place, SCROLLBACK, VARIABLE, alone, directory, parse, run};
use dartel_tty::Tty;

fn multiplex(words: &[&str]) -> Result<(), Box<dyn Error>> {
    let executable = env::current_exe()?;
    let place = Place {
        directory: directory(env::var_os("HOME"), env::var_os("XDG_STATE_HOME"))
            .ok_or("the home directory is unknown")?,
        scrollback: SCROLLBACK,
        executable: None,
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
    let arguments: Vec<String> = env::args_os()
        .skip(1)
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    if words.contains(&"--help") {
        print!("{}", alone(HELP));
        return ExitCode::SUCCESS;
    }
    if let Err(dartel_mux::Error::Usage) = parse(&words) {
        eprintln!("{}", alone(HELP.split("\n\n").next().unwrap_or_default()));
        return ExitCode::from(2);
    }
    match multiplex(&words) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("dartel-mux: {}", alone(&error.to_string()));
            ExitCode::FAILURE
        }
    }
}
