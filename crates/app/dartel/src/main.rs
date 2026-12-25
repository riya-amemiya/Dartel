mod app;
mod clipboard;
mod control;
mod crash;
mod help;
mod hosting;
mod input;
mod load;
#[cfg(target_os = "macos")]
mod menu;
mod opener;
mod output;
mod processes;
mod reload;
#[cfg(target_os = "macos")]
mod secure;
mod session;
mod settings;
mod skill;
mod words;

use std::env;
use std::error::Error;
use std::ffi::OsString;
use std::fmt::Display;
use std::fs;
use std::io::{self, IsTerminal, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use dartel_config::{Config, Locations, Parsed};
use dartel_control::remote;
use dartel_icat::{Spool, Window};
use dartel_mux::Outcome;
use dartel_pty::Starter;
use dartel_remote::autostart;
use dartel_remote::serve::{self, Action, Refusal};
use winit::event_loop::EventLoop;

use app::{App, Early};
use session::Signal;

const USAGE: &str = "usage: dartel
       dartel config save [FILE]
       dartel config load [FILE]
       dartel shell zsh | bash | fish
       dartel icat FILE...
       dartel show-key [--kitty]
       dartel record FILE [COMMAND...]
       dartel replay FILE [--speed N] [--idle SECONDS]
       dartel clipboard copy | paste
       dartel grep [-i] [-F] [--] PATTERN [PATH...]
       dartel mux [new [NAME]]
       dartel mux attach [NAME]
       dartel mux list | kill NAME
       dartel mux open [--name NAME] [--cwd DIR] [COMMAND...]
       dartel mux read NAME [--lines N | --output]
       dartel mux send NAME [--enter] TEXT...
       dartel mux wait NAME [--timeout SECONDS]
       dartel find [OPTIONS] [PATTERN] [PATH...]
       dartel key
       dartel serve [--foreground]
       dartel serve stop | install
       dartel serve allow KEY [NAME]
       dartel list [--socket PATH]
       dartel stats [--socket PATH]
       dartel read ID [--lines N] [--position] [--socket PATH]
       dartel read ID --since POSITION [--socket PATH]
       dartel read ID [--output | --command N | --json | --visible] [--socket PATH]
       dartel read [ID] --selection [--socket PATH]
       dartel history ID [--socket PATH]
       dartel screenshot ID FILE [--socket PATH]
       dartel send ID [--keys | --paste] [--enter] [--socket PATH] TEXT...
       dartel open [--background] [--cwd DIR] [--socket PATH] [COMMAND...]
       dartel split ID [--below] [--background] [--cwd DIR] [--socket PATH]
                    [COMMAND...]
       dartel run ID [--timeout SECONDS] [--socket PATH] COMMAND...
       dartel wait ID [--text TEXT] [--idle SECONDS] [--password] [--timeout SECONDS] [--socket PATH]
       dartel focus ID [--socket PATH]
       dartel close ID [--socket PATH]
       dartel title ID [--socket PATH] [TEXT...]
       dartel connect [--socket PATH] HOST[:PORT]";

const ZSH: &str = include_str!("../shell/dartel.zsh");
const BASH: &str = include_str!("../shell/dartel.bash");
const FISH: &str = include_str!("../shell/dartel.fish");

fn locations() -> Result<Locations, Box<dyn Error>> {
    Locations::from_env().ok_or_else(|| "the home directory is unknown".into())
}

fn run() -> Result<(), Box<dyn Error>> {
    let starter = Starter::current()?;
    Early::prepare(&starter);
    let locations = Locations::from_env();
    if let Some(locations) = &locations {
        crash::install(crash::log(locations));
    }
    let config = locations
        .as_ref()
        .map_or_default(|locations| dartel_config::active(&locations.state));
    let early = Early::start(starter, &config, locations.as_ref());
    let hardware = app::prepare().ok();
    let library = app::scan()?;
    let event_loop = EventLoop::<Signal>::with_user_event().build()?;
    let mut app = App::new(
        event_loop.create_proxy(),
        config,
        locations,
        library,
        hardware,
        early,
    );
    event_loop.run_app(&mut app)?;
    drop(app);
    clipboard::finish();
    Ok(())
}

fn save(file: Option<&OsString>) -> Result<(), Box<dyn Error>> {
    let locations = locations()?;
    let file = file.map_or(locations.file, PathBuf::from);
    let config = dartel_config::active(&locations.state);
    dartel_config::save(&config, &file)?;
    if !config.changes.is_empty() {
        match dartel_config::keep(
            &Config {
                changes: Vec::new(),
                ..config
            },
            &locations.state,
        ) {
            Ok(()) => {
                if let Some(directory) = locations.state.parent() {
                    reload::notify(directory);
                }
            }
            Err(error) => eprintln!("dartel: warning: settings were not kept: {error}"),
        }
    }
    println!("settings saved to {}", file.display());
    Ok(())
}

fn load(file: Option<&OsString>) -> Result<(), Box<dyn Error>> {
    let locations = locations()?;
    let file = file.map_or(locations.file, PathBuf::from);
    let library = app::scan()?;
    let current = dartel_config::active(&locations.state);
    let Parsed { config, warnings } =
        dartel_config::load(&file, &locations.state).map_err(|error| match error {
            dartel_config::Error::Toml(errors) => errors
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\ndartel: ")
                .into(),
            dartel_config::Error::Io(error) => Box::<dyn Error>::from(error),
        })?;
    if let Some(directory) = locations.state.parent() {
        reload::notify(directory);
    }
    let library = library
        .join()
        .map_err(|_| "the system fonts could not be read")?;
    for warning in warnings.iter().chain(&app::warnings(&config, &library)) {
        eprintln!("dartel: warning: {warning}");
    }
    for dropped in current.dropped(&config) {
        eprintln!("dartel: warning: {dropped}");
    }
    println!("settings loaded from {}", file.display());
    Ok(())
}

fn print(text: &str) -> Result<(), Box<dyn Error>> {
    io::stdout().write_all(text.as_bytes())?;
    Ok(())
}

fn icat(files: &[OsString]) -> Result<(), Box<dyn Error>> {
    let window = Window::of(io::stdout());
    let shares_files = io::stdout().is_terminal()
        && dartel_icat::shares_files(
            env::var_os("DARTEL_SESSION").as_deref(),
            env::var_os("DARTEL_BIN").as_deref(),
            env::var_os(dartel_record::VARIABLE).as_deref(),
        );
    let mut spool = shares_files.then(|| Spool::new(PathBuf::from("/tmp"), io::stdout()));
    for file in files {
        let named = |error: &dyn Display| format!("{}: {error}", Path::new(file).display());
        let data = fs::read(file).map_err(|error| named(&error))?;
        if let Some(spool) = &mut spool {
            spool.show(&data, window).map_err(|error| named(&error))?;
        } else {
            io::stdout()
                .write_all(&dartel_icat::render(&data, window).map_err(|error| named(&error))?)?;
        }
    }
    Ok(())
}

fn show_key(kitty: bool) -> Result<(), Box<dyn Error>> {
    Ok(dartel_showkey::run(
        io::stdin(),
        dartel_tty::Tty::open,
        kitty,
    )?)
}

fn record(arguments: &[OsString]) -> ExitCode {
    let starter = Starter::current().map_err(dartel_record::Error::Io);
    match starter
        .and_then(|starter| dartel_record::record(arguments, &starter, dartel_tty::Tty::open))
    {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!("dartel: {error}");
            ExitCode::FAILURE
        }
    }
}

fn replay(arguments: &[OsString]) -> Result<(), Box<dyn Error>> {
    Ok(dartel_record::replay(arguments, io::stdout())?)
}

fn clipboard(copy: bool) -> Result<(), Box<dyn Error>> {
    if copy {
        dartel_clipboard::copy(io::stdin(), dartel_tty::Tty::open)?;
    } else {
        dartel_clipboard::paste(
            dartel_tty::Tty::open,
            dartel_clipboard::TIMEOUT,
            io::stdout(),
            io::stderr(),
        )?;
    }
    Ok(())
}

fn grep(arguments: &[OsString]) -> ExitCode {
    let output = if io::IsTerminal::is_terminal(&io::stdout()) {
        dartel_grep::Output::Terminal {
            host: dartel_pty::host_name(),
        }
    } else {
        dartel_grep::Output::Plain
    };
    let status = dartel_grep::run(arguments, &output, &mut io::stdout(), &mut io::stderr());
    ExitCode::from(status)
}

fn multiplex(words: &[OsString]) -> Result<Outcome, Box<dyn Error>> {
    let locations = locations()?;
    let executable = env::current_exe()?;
    let place = dartel_mux::Place {
        directory: directory()?,
        scrollback: dartel_config::active(&locations.state).scrollback as usize,
        executable: Some(executable.clone()),
        starter: Starter::current()?,
        here: env::current_dir().unwrap_or_default(),
        nested: env::var_os(dartel_mux::VARIABLE).is_some_and(|value| !value.is_empty()),
    };
    let start = || {
        let mut command = Command::new(executable);
        command.args(["mux", "server"]);
        command
    };
    Ok(dartel_mux::run(
        words,
        &place,
        start,
        dartel_tty::Tty::open,
        io::stdout(),
    )?)
}

fn mux(words: &[OsString]) -> ExitCode {
    if let Err(dartel_mux::Error::Usage) = dartel_mux::parse(words) {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    match multiplex(words) {
        Ok(Outcome::Done) => ExitCode::SUCCESS,
        Ok(Outcome::Expired) => ExitCode::from(2),
        Err(error) => {
            eprintln!("dartel: {error}");
            ExitCode::FAILURE
        }
    }
}

fn key() -> Result<(), Box<dyn Error>> {
    Ok(dartel_remote::identity::show(
        locations()?
            .state
            .parent()
            .ok_or("the home directory is unknown")?,
        io::stdout(),
    )?)
}

fn directory() -> Result<PathBuf, Box<dyn Error>> {
    Ok(locations()?
        .state
        .parent()
        .ok_or("the home directory is unknown")?
        .to_path_buf())
}

fn host(action: Action) -> Result<(), Box<dyn Error>> {
    match action {
        Action::Start => {
            let mut command = Command::new(env::current_exe()?);
            command.args(["serve", "--foreground"]);
            serve::start(&directory()?, command, io::stdout())?;
        }
        Action::Foreground => {
            let locations = locations()?;
            let directory = directory()?;
            let config = dartel_config::active(&locations.state);
            serve::foreground(
                &directory,
                SocketAddr::new(config.remote.bind, config.remote.port),
                serve::settings(&directory, config.scrollback as usize, Starter::current()?),
                io::stdout(),
            )?;
        }
        Action::Stop => serve::stop(&directory()?, io::stdout())?,
        Action::Allow { key, name } => serve::allow(&directory()?, &key, &name, io::stdout())?,
        Action::Install => {
            let home = env::var_os("HOME")
                .filter(|home| !home.is_empty())
                .ok_or("the home directory is unknown")?;
            let plan = autostart::plan(
                Path::new(&home),
                env::var_os("XDG_CONFIG_HOME").as_deref(),
                &env::current_exe()?,
            );
            autostart::install(
                &plan,
                |step| Command::new(step.program).args(&step.arguments).status(),
                io::stdout(),
            )?;
        }
    }
    Ok(())
}

fn hosting(words: &[&str]) -> ExitCode {
    let outcome = match serve::parse(words) {
        Ok(action) => host(action),
        Err(Refusal::Usage) => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
        Err(Refusal::Key(reason)) => Err(reason.to_string().into()),
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(io::stderr(), "dartel: {error}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let arguments: Vec<OsString> = env::args_os().skip(1).collect();
    if let [mode] = arguments.as_slice()
        && mode == dartel_pty::MODE
    {
        return ExitCode::from(dartel_pty::start());
    }
    let words: Vec<&str> = arguments
        .iter()
        .map(|argument| argument.to_str().unwrap_or_default())
        .collect();
    let outcome = match words.as_slice() {
        [] => run(),
        _ if let Some(text) = help::text(&words) => print(text),
        ["config", "save"] | ["config", "save", _] => save(arguments.get(2)),
        ["config", "load"] | ["config", "load", _] => load(arguments.get(2)),
        ["shell", "zsh"] => print(ZSH),
        ["shell", "bash"] => print(BASH),
        ["shell", "fish"] => print(FISH),
        ["icat", _, ..] => icat(&arguments[1..]),
        ["show-key"] | ["show-key", "--kitty"] => show_key(words.len() == 2),
        ["record", _, ..] => return record(&arguments[1..]),
        ["replay", _, ..] => replay(&arguments[1..]),
        ["clipboard", "copy"] => clipboard(true),
        ["clipboard", "paste"] => clipboard(false),
        ["grep", ..] => return grep(&arguments[1..]),
        ["mux", ..] => return mux(&arguments[1..]),
        ["find", ..] => return dartel_find::run(&arguments[1..]),
        ["key"] => key(),
        ["serve", rest @ ..] => return hosting(rest),
        [command, ..] if remote::COMMANDS.contains(command) => return remote::run(&arguments),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("dartel: {error}");
            ExitCode::FAILURE
        }
    }
}
