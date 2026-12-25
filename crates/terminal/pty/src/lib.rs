#![cfg(unix)]

use std::env;
use std::ffi::{OsStr, OsString};
use std::fs::{File, OpenOptions};
use std::io::{self, ErrorKind, IoSlice, IoSliceMut, Read, Write};
use std::mem::MaybeUninit;
use std::net::Shutdown;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use rustix::io::{Errno, FdFlags, fcntl_dupfd_cloexec, fcntl_setfd};
use rustix::net::{
    RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, SendAncillaryBuffer,
    SendAncillaryMessage, SendFlags, recvmsg, sendmsg,
};
use rustix::process::{
    Pid, Signal, WaitId, WaitIdOptions, ioctl_tiocsctty, kill_process, kill_process_group, setsid,
    waitid,
};
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
use rustix::stdio::{dup2_stderr, dup2_stdin, dup2_stdout, stdin};
use rustix::system::uname;
use rustix::termios::{
    InputModes, LocalModes, OptionalActions, Winsize, tcgetattr, tcgetpgrp, tcgetwinsize,
    tcsetattr, tcsetwinsize,
};

#[cfg(target_os = "macos")]
const DEFAULT_SHELL: &str = "/bin/zsh";
#[cfg(not(target_os = "macos"))]
const DEFAULT_SHELL: &str = "/bin/sh";

#[cfg(target_os = "macos")]
const FALLBACK_LANG: Option<&str> = Some("en_US.UTF-8");
#[cfg(not(target_os = "macos"))]
const FALLBACK_LANG: Option<&str> = None;

#[cfg(target_os = "macos")]
const FORKS: bool = true;
#[cfg(not(target_os = "macos"))]
const FORKS: bool = false;

const LOCALE_VARIABLES: [&str; 3] = ["LC_ALL", "LC_CTYPE", "LANG"];

pub const MODE: &str = "start-in-pty";
pub const HELPER: &str = "dartel-start";

const PAUSE: Duration = Duration::from_millis(200);
const NOTICE: &str = "notice";
const REPORT: &str = "report";
const TAKEN: &str = "+";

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
struct Waiting {
    master: File,
    child: Child,
    link: UnixStream,
    given: Vec<OsString>,
}

#[derive(Clone, Debug)]
pub struct Starter {
    helper: PathBuf,
    arguments: Vec<OsString>,
    small: Option<PathBuf>,
    waiting: Arc<Mutex<Option<Waiting>>>,
}

#[derive(Debug)]
pub struct Program {
    starter: Starter,
    first: OsString,
    pub command: Command,
}

#[cfg(target_os = "macos")]
fn own(executable: &Path) -> PathBuf {
    executable.to_path_buf()
}
#[cfg(not(target_os = "macos"))]
fn own(_: &Path) -> PathBuf {
    "/proc/self/exe".into()
}

impl Starter {
    #[must_use]
    pub fn new(
        helper: impl Into<PathBuf>,
        arguments: impl IntoIterator<Item = impl Into<OsString>>,
    ) -> Starter {
        Starter {
            helper: helper.into(),
            arguments: arguments.into_iter().map(Into::into).collect(),
            small: None,
            waiting: Arc::default(),
        }
    }

    pub fn current() -> io::Result<Starter> {
        let executable = std::path::absolute(env::current_exe()?)?;
        Ok(Starter::new(own(&executable), [MODE]).beside(&executable))
    }

    #[must_use]
    pub fn beside(self, executable: &Path) -> Starter {
        Starter {
            small: Some(executable.with_file_name(HELPER)),
            ..self
        }
    }

    #[must_use]
    pub fn helper(&self) -> Command {
        if let Some(small) = self.small.as_ref().filter(|small| small.is_file()) {
            return Command::new(small);
        }
        let mut command = Command::new(&self.helper);
        command.args(&self.arguments);
        command
    }

    pub fn prepare(&self) {
        self.keep(&[]);
    }

    pub fn prepare_first(&self) {
        if !FORKS {
            self.prepare();
        }
    }

    fn keep(&self, variables: &[(&OsStr, Option<&OsStr>)]) {
        if self.waiting().is_some() {
            return;
        }
        let Ok(waiting) = self.raise(variables) else {
            return;
        };
        let other = self.waiting().replace(waiting);
        if let Some(other) = other {
            other.dismiss();
        }
    }

    pub fn prepare_next(&self) {
        let starter = self.clone();
        let _ = thread::Builder::new()
            .name("dartel-start".into())
            .spawn(move || {
                thread::sleep(PAUSE);
                starter.prepare();
            });
    }

    #[must_use]
    pub fn command(&self, program: impl Into<OsString>) -> Program {
        let name = program.into();
        self.named(name.clone(), &name)
    }

    #[must_use]
    pub fn login_shell(
        &self,
        directory: Option<PathBuf>,
        executable: Option<PathBuf>,
        session: u64,
        socket: Option<&Path>,
        lang: Option<&str>,
    ) -> Program {
        let shell = user_shell(env::var_os("SHELL"));
        let mut login = OsString::from("-");
        login.push(Path::new(&shell).file_name().unwrap_or(&shell));
        furnish(
            self.named(login, &shell),
            directory,
            executable,
            session,
            socket,
            lang,
        )
    }

    #[must_use]
    pub fn program(
        &self,
        program: &OsStr,
        directory: Option<PathBuf>,
        executable: Option<PathBuf>,
        session: u64,
        socket: Option<&Path>,
        lang: Option<&str>,
    ) -> Program {
        furnish(
            self.command(program),
            directory,
            executable,
            session,
            socket,
            lang,
        )
    }

    fn named(&self, first: OsString, name: &OsStr) -> Program {
        Program {
            starter: self.clone(),
            first,
            command: Command::new(name),
        }
    }

    fn waiting(&self) -> MutexGuard<'_, Option<Waiting>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn raise(&self, variables: &[(&OsStr, Option<&OsStr>)]) -> io::Result<Waiting> {
        let (link, end) = UnixStream::pair()?;
        let mut helper = self.helper();
        change(&mut helper, variables.iter().copied());
        let mut child = helper
            .stdin(OwnedFd::from(end))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        match open() {
            Ok((master, slave)) => {
                let _ = pass(&link, &slave);
                Ok(Waiting {
                    master,
                    child,
                    link,
                    given: variables.iter().map(|(key, _)| (*key).into()).collect(),
                })
            }
            Err(error) => {
                let _ = child.kill().and_then(|()| child.wait());
                Err(error)
            }
        }
    }
}

impl Waiting {
    fn hand(mut self, request: &[u8], size: Size) -> Option<(Pty, UnixStream)> {
        let handed = size
            .apply(&self.master)
            .and_then(|()| self.link.write_all(request))
            .and_then(|()| self.link.shutdown(Shutdown::Write));
        if handed.is_err() {
            self.dismiss();
            return None;
        }
        Some((
            Pty {
                master: self.master,
                child: self.child,
            },
            self.link,
        ))
    }

    fn dismiss(mut self) {
        let _ = self.child.kill().and_then(|()| self.child.wait());
    }
}

impl Program {
    pub fn prepare(&self) {
        self.starter.keep(&self.variables());
    }

    pub fn prepare_first(&self) {
        if !FORKS {
            self.prepare();
        }
    }

    fn variables(&self) -> Vec<(&OsStr, Option<&OsStr>)> {
        self.command.get_envs().collect()
    }

    fn raise(&self) -> io::Result<Waiting> {
        self.starter.raise(&self.variables())
    }

    fn request(&self, answer: &str) -> io::Result<Vec<u8>> {
        let directory = self.command.get_current_dir().map(Path::as_os_str);
        let mut fields: Vec<OsString> = vec![answer.into(), directory.unwrap_or_default().into()];
        fields.extend(self.command.get_envs().map(|(key, value)| {
            let mut variable = key.to_owned();
            if let Some(value) = value {
                variable.push("=");
                variable.push(value);
            }
            variable
        }));
        fields.push(OsString::new());
        fields.push(self.first.clone());
        fields.push(self.command.get_program().into());
        fields.extend(self.command.get_args().map(OsStr::to_owned));
        let mut bytes = Vec::new();
        for field in &fields {
            if field.as_bytes().contains(&0) {
                return Err(ErrorKind::InvalidInput.into());
            }
            bytes.extend_from_slice(field.as_bytes());
            bytes.push(0);
        }
        Ok(bytes)
    }

    fn fork(&self, size: Size) -> io::Result<Pty> {
        let (master, slave) = open()?;
        size.apply(&slave)?;
        let mut command = Command::new(self.command.get_program());
        command.arg0(&self.first).args(self.command.get_args());
        change(&mut command, self.command.get_envs());
        if let Some(directory) = self.command.get_current_dir() {
            command.current_dir(directory);
        }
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

    fn hand(&self, request: &[u8], size: Size) -> Option<(Pty, UnixStream)> {
        let waiting = self.starter.waiting().take()?;
        if waiting
            .given
            .iter()
            .all(|given| self.command.get_envs().any(|(key, _)| key == given))
        {
            return waiting.hand(request, size);
        }
        waiting.dismiss();
        None
    }
}

fn change<'a>(
    command: &mut Command,
    variables: impl IntoIterator<Item = (&'a OsStr, Option<&'a OsStr>)>,
) {
    for (key, value) in variables {
        match value {
            Some(value) => command.env(key, value),
            None => command.env_remove(key),
        };
    }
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

fn failure(program: &Program, error: &io::Error) -> Command {
    let mut name = program.command.get_program().to_owned();
    if !FORKS {
        name.push(" through ");
        name.push(program.starter.helper().get_program());
    }
    let mut command = Command::new("/bin/sh");
    command
        .arg("-c")
        .arg("printf '%s\\n' \"$1\" >&2; exit \"$2\"")
        .arg("dartel")
        .arg(notice(&name, error))
        .arg(status(error).to_string());
    command
}

fn pass(link: &UnixStream, terminal: &File) -> rustix::io::Result<usize> {
    let files = [terminal.as_fd()];
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut control = SendAncillaryBuffer::new(&mut space);
    control.push(SendAncillaryMessage::ScmRights(&files));
    sendmsg(
        link,
        &[IoSlice::new(&[0])],
        &mut control,
        SendFlags::empty(),
    )
}

fn receive(link: &UnixStream) -> Option<OwnedFd> {
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut control = RecvAncillaryBuffer::new(&mut space);
    recvmsg(
        link,
        &mut [IoSliceMut::new(&mut [0])],
        &mut control,
        RecvFlags::empty(),
    )
    .ok()?;
    control.drain().find_map(|message| match message {
        RecvAncillaryMessage::ScmRights(mut files) => files.next(),
        _ => None,
    })
}

fn enter(terminal: &OwnedFd) -> rustix::io::Result<()> {
    setsid()?;
    ioctl_tiocsctty(terminal)?;
    dup2_stdin(terminal)?;
    dup2_stdout(terminal)?;
    dup2_stderr(terminal)
}

fn asked(request: &[u8]) -> Option<(bool, Command)> {
    let mut fields = request
        .strip_suffix(&[0])?
        .split(|byte| *byte == 0)
        .map(OsStr::from_bytes);
    let report = fields.next()? == REPORT;
    let directory = fields.next()?;
    let variables: Vec<&OsStr> = fields
        .by_ref()
        .take_while(|field| !field.is_empty())
        .collect();
    let first = fields.next()?;
    let mut command = Command::new(fields.next()?);
    command.arg0(first).args(fields);
    if !directory.is_empty() {
        command.current_dir(directory);
    }
    for variable in variables {
        let mut halves = variable.as_bytes().splitn(2, |byte| *byte == b'=');
        let key = OsStr::from_bytes(halves.next()?);
        let value = halves.next().map(OsStr::from_bytes);
        if env::var_os(key).as_deref() == value {
            continue;
        }
        match value {
            Some(value) => command.env(key, value),
            None => command.env_remove(key),
        };
    }
    Some((report, command))
}

fn through_shell(command: &Command) -> Command {
    let mut shell = Command::new("/bin/sh");
    shell
        .arg("-c")
        .arg("exec \"$0\" \"$@\"")
        .arg(command.get_program())
        .args(command.get_args());
    change(&mut shell, command.get_envs());
    shell
}

fn become_program(command: &mut Command) -> io::Error {
    let error = command.exec();
    if error.raw_os_error() == Some(Errno::NOEXEC.raw_os_error()) {
        through_shell(command).exec()
    } else {
        error
    }
}

#[must_use]
pub fn start() -> u8 {
    let Ok(mut link) = fcntl_dupfd_cloexec(stdin(), 3).map(UnixStream::from) else {
        return 126;
    };
    let Some(terminal) = receive(&link) else {
        return 0;
    };
    let entered = enter(&terminal);
    drop(terminal);
    let mut request = Vec::with_capacity(4096);
    if link.read_to_end(&mut request).is_err() {
        return 126;
    }
    let Some((report, mut command)) = asked(&request) else {
        return 0;
    };
    if report {
        let _ = link.write_all(TAKEN.as_bytes());
    }
    let error = match entered {
        Ok(()) => become_program(&mut command),
        Err(error) => error.into(),
    };
    let _ = match error.raw_os_error() {
        Some(code) if report => write!(link, "{code}"),
        _ if report => write!(link, "{error}"),
        _ => writeln!(io::stderr(), "{}", notice(command.get_program(), &error)),
    };
    status(&error)
}

fn furnish(
    mut program: Program,
    directory: Option<PathBuf>,
    executable: Option<PathBuf>,
    session: u64,
    socket: Option<&Path>,
    lang: Option<&str>,
) -> Program {
    let command = &mut program.command;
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
    program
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

fn answer((mut pty, mut link): (Pty, UnixStream)) -> Option<io::Result<Pty>> {
    let mut report = String::new();
    let _ = link.read_to_string(&mut report);
    let Some(reason) = report.strip_prefix(TAKEN) else {
        let _ = pty.child.kill().and_then(|()| pty.child.wait());
        return None;
    };
    if reason.is_empty() {
        return Some(Ok(pty));
    }
    let _ = pty.child.wait();
    Some(Err(reason.parse().map_or_else(
        |_| io::Error::other(reason),
        io::Error::from_raw_os_error,
    )))
}

fn foreground_job(master: &File, shell: Pid) -> Option<Pid> {
    tcgetpgrp(master).ok().filter(|group| *group != shell)
}

fn noncanonical(master: &File) -> bool {
    tcgetattr(master).is_ok_and(|attributes| !attributes.local_modes.contains(LocalModes::ICANON))
}

impl Pty {
    pub fn spawn(program: &Program, size: Size) -> io::Result<Pty> {
        let request = program.request(REPORT)?;
        if let Some(outcome) = program.hand(&request, size).and_then(answer) {
            return outcome;
        }
        if FORKS {
            return program.fork(size);
        }
        program
            .raise()?
            .hand(&request, size)
            .and_then(answer)
            .unwrap_or_else(|| Err(io::Error::other("the helper started no program")))
    }

    pub fn begin(program: &Program, size: Size) -> io::Result<Pty> {
        let request = program.request(NOTICE)?;
        if let Some((pty, _)) = program.hand(&request, size) {
            return Ok(pty);
        }
        let started = if FORKS {
            program.fork(size)
        } else {
            program.raise().and_then(|waiting| {
                waiting
                    .hand(&request, size)
                    .map(|(pty, _)| pty)
                    .ok_or_else(|| ErrorKind::BrokenPipe.into())
            })
        };
        let error = match started {
            Ok(pty) => return Ok(pty),
            Err(error) => error,
        };
        let (master, slave) = open()?;
        let child = failure(program, &error)
            .stdin(slave.try_clone()?)
            .stderr(slave)
            .spawn()?;
        Ok(Pty { master, child })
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
