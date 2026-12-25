#![cfg(unix)]

mod starter;

use std::env;
use std::ffi::{OsStr, OsString};
use std::fs::{File, OpenOptions};
use std::io::{self, ErrorKind};
use std::os::fd::AsFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus};

use rustix::io::{Errno, FdFlags, fcntl_setfd};
use rustix::process::{
    Pid, Signal, WaitId, WaitIdOptions, ioctl_tiocsctty, kill_process, kill_process_group, setsid,
    waitid,
};
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
use rustix::stdio::stdin;
use rustix::system::uname;
use rustix::termios::{
    InputModes, LocalModes, OptionalActions, Winsize, tcgetattr, tcgetpgrp, tcgetwinsize,
    tcsetattr, tcsetwinsize,
};

pub use starter::{HELPER, MODE, Starter, start};

#[cfg(target_os = "macos")]
const DEFAULT_SHELL: &str = "/bin/zsh";
#[cfg(not(target_os = "macos"))]
const DEFAULT_SHELL: &str = "/bin/sh";

#[cfg(target_os = "macos")]
const FALLBACK_LANG: Option<&str> = Some("en_US.UTF-8");
#[cfg(not(target_os = "macos"))]
const FALLBACK_LANG: Option<&str> = None;

const LOCALE_VARIABLES: [&str; 3] = ["LC_ALL", "LC_CTYPE", "LANG"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub lines: u16,
    pub cols: u16,
    pub width: u16,
    pub height: u16,
}

impl From<Size> for Winsize {
    fn from(size: Size) -> Winsize {
        Winsize {
            ws_row: size.lines,
            ws_col: size.cols,
            ws_xpixel: size.width,
            ws_ypixel: size.height,
        }
    }
}

impl From<Winsize> for Size {
    fn from(size: Winsize) -> Size {
        Size {
            lines: size.ws_row,
            cols: size.ws_col,
            width: size.ws_xpixel,
            height: size.ws_ypixel,
        }
    }
}

impl Size {
    pub fn of(terminal: impl AsFd) -> io::Result<Size> {
        Ok(tcgetwinsize(terminal)?.into())
    }

    pub fn apply(self, terminal: impl AsFd) -> io::Result<()> {
        Ok(tcsetwinsize(terminal, self.into())?)
    }
}

#[derive(Debug)]
pub struct Pty {
    master: File,
    child: Child,
}

#[derive(Debug)]
pub struct Foreground {
    master: File,
    shell: Pid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    Code(i32),
    Signal(i32),
}

impl Exit {
    #[must_use]
    pub fn success(self) -> bool {
        self == Exit::Code(0)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Leader(Pid);

impl Leader {
    #[must_use]
    pub fn wait(self) -> Option<Exit> {
        loop {
            match waitid(
                WaitId::Pid(self.0),
                WaitIdOptions::EXITED | WaitIdOptions::NOWAIT,
            ) {
                Ok(status) => {
                    let status = status?;
                    return status
                        .exit_status()
                        .map(Exit::Code)
                        .or_else(|| status.terminating_signal().map(Exit::Signal));
                }
                Err(Errno::INTR) => {}
                Err(_) => return None,
            }
        }
    }
}

#[must_use]
pub fn start_directory(home: Option<OsString>) -> Option<PathBuf> {
    home.map(PathBuf::from).filter(|home| home.is_dir())
}

#[must_use]
pub fn missing_locale(values: &[Option<OsString>]) -> bool {
    values
        .iter()
        .all(|value| value.as_ref().is_none_or(|value| value.is_empty()))
}

#[must_use]
pub fn host_name() -> String {
    uname().nodename().to_string_lossy().into_owned()
}

#[must_use]
pub fn user_shell(value: Option<OsString>) -> OsString {
    value
        .filter(|shell| !shell.is_empty())
        .unwrap_or_else(|| DEFAULT_SHELL.into())
}

#[derive(Debug)]
pub struct Program {
    first: OsString,
    pub command: Command,
}

impl From<Command> for Program {
    fn from(command: Command) -> Program {
        Program {
            first: command.get_program().to_owned(),
            command,
        }
    }
}

#[must_use]
pub fn login_shell(
    directory: Option<PathBuf>,
    executable: Option<PathBuf>,
    session: u64,
    socket: Option<&Path>,
    lang: Option<&str>,
) -> Program {
    let shell = user_shell(env::var_os("SHELL"));
    let mut first = OsString::from("-");
    first.push(Path::new(&shell).file_name().unwrap_or(&shell));
    let mut command = Command::new(&shell);
    command.arg0(&first);
    Program {
        first,
        command: prepare(command, directory, executable, session, socket, lang),
    }
}

#[must_use]
pub fn program(
    program: &OsStr,
    directory: Option<PathBuf>,
    executable: Option<PathBuf>,
    session: u64,
    socket: Option<&Path>,
    lang: Option<&str>,
) -> Program {
    prepare(
        Command::new(program),
        directory,
        executable,
        session,
        socket,
        lang,
    )
    .into()
}

fn status(error: &io::Error) -> u8 {
    if error.kind() == ErrorKind::NotFound {
        127
    } else {
        126
    }
}

fn notice(program: &OsStr, error: &io::Error) -> String {
    format!(
        "dartel: cannot start {}: {error}",
        program.to_string_lossy()
    )
}

fn failure(program: &OsStr, error: &io::Error) -> Command {
    let mut command = Command::new("/bin/sh");
    command
        .arg("-c")
        .arg("printf '%s\\n' \"$1\" >&2; exit \"$2\"")
        .arg("dartel")
        .arg(notice(program, error))
        .arg(status(error).to_string());
    command
}

fn prepare(
    mut command: Command,
    directory: Option<PathBuf>,
    executable: Option<PathBuf>,
    session: u64,
    socket: Option<&Path>,
    lang: Option<&str>,
) -> Command {
    command
        .env("TERM", "xterm-256color")
        .env("COLORTERM", "truecolor");
    if let Some(lang) = lang
        .or_else(|| FALLBACK_LANG.filter(|_| missing_locale(&LOCALE_VARIABLES.map(env::var_os))))
    {
        command.env("LANG", lang);
    }
    match executable.filter(|executable| executable.is_absolute()) {
        Some(executable) => command.env("DARTEL_BIN", executable),
        None => command.env_remove("DARTEL_BIN"),
    };
    command.env("DARTEL_SESSION", session.to_string());
    match socket {
        Some(socket) => command.env("DARTEL_SOCKET", socket),
        None => command.env_remove("DARTEL_SOCKET"),
    };
    if let Some(directory) = start_directory(directory.map(PathBuf::into_os_string))
        .or_else(|| start_directory(env::var_os("HOME")))
    {
        command.current_dir(directory);
    }
    command
}

fn open() -> io::Result<(File, File)> {
    let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY)?;
    fcntl_setfd(&master, FdFlags::CLOEXEC)?;
    grantpt(&master)?;
    unlockpt(&master)?;
    let slave = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(OpenptFlags::NOCTTY.bits() as i32)
        .open(OsStr::from_bytes(ptsname(&master, Vec::new())?.as_bytes()))?;
    let mut attributes = tcgetattr(&slave)?;
    attributes.input_modes |= InputModes::IUTF8;
    tcsetattr(&slave, OptionalActions::Now, &attributes)?;
    Ok((File::from(master), slave))
}

fn foreground_job(master: &File, shell: Pid) -> Option<Pid> {
    tcgetpgrp(master).ok().filter(|group| *group != shell)
}

fn noncanonical(master: &File) -> bool {
    tcgetattr(master).is_ok_and(|attributes| !attributes.local_modes.contains(LocalModes::ICANON))
}

impl Pty {
    pub fn spawn(mut command: Command, size: Size) -> io::Result<Pty> {
        let (master, slave) = open()?;
        size.apply(&slave)?;
        command
            .stdin(slave.try_clone()?)
            .stdout(slave.try_clone()?)
            .stderr(slave);
        unsafe {
            command.pre_exec(|| {
                setsid()?;
                ioctl_tiocsctty(stdin())?;
                Ok(())
            });
        }
        Ok(Pty {
            child: command.spawn()?,
            master,
        })
    }

    pub fn resize(&self, size: Size) -> io::Result<()> {
        size.apply(&self.master)
    }

    pub fn reader(&self) -> io::Result<File> {
        self.master.try_clone()
    }

    pub fn writer(&self) -> io::Result<File> {
        self.master.try_clone()
    }

    pub fn foreground(&self) -> io::Result<Foreground> {
        Ok(Foreground {
            master: self.master.try_clone()?,
            shell: Pid::from_child(&self.child),
        })
    }

    #[must_use]
    pub fn leader(&self) -> Leader {
        Leader(Pid::from_child(&self.child))
    }

    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        self.child.try_wait()
    }

    pub fn wait(&mut self) -> io::Result<ExitStatus> {
        self.child.wait()
    }

    pub fn hangup(&self) -> io::Result<()> {
        let shell = Pid::from_child(&self.child);
        Ok(kill_process_group(shell, Signal::HUP).or_else(|_| kill_process(shell, Signal::HUP))?)
    }

    #[must_use]
    pub fn busy(&self) -> bool {
        self.job().is_some()
    }

    #[must_use]
    pub fn noncanonical(&self) -> bool {
        noncanonical(&self.master)
    }

    pub fn kill_job(&self) -> io::Result<()> {
        match self.job() {
            Some(job) => Ok(kill_process_group(job, Signal::KILL)?),
            None => Ok(()),
        }
    }

    fn job(&self) -> Option<Pid> {
        foreground_job(&self.master, Pid::from_child(&self.child))
    }
}

impl Foreground {
    #[must_use]
    pub fn shell(&self) -> u32 {
        self.shell.as_raw_pid().cast_unsigned()
    }

    #[must_use]
    pub fn busy(&self) -> bool {
        foreground_job(&self.master, self.shell).is_some()
    }

    #[must_use]
    pub fn noncanonical(&self) -> bool {
        noncanonical(&self.master)
    }

    #[must_use]
    pub fn hides_input(&self) -> bool {
        tcgetattr(&self.master).is_ok_and(|attributes| {
            let modes = attributes.local_modes;
            !modes.contains(LocalModes::ECHO)
                && modes.intersects(LocalModes::ICANON | LocalModes::ECHONL)
        })
    }
}
