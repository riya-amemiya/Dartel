use std::env;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{self, IoSlice, IoSliceMut, Read, Write};
use std::mem::MaybeUninit;
use std::net::Shutdown;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use rustix::io::{Errno, fcntl_dupfd_cloexec};
use rustix::net::{
    RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, SendAncillaryBuffer,
    SendAncillaryMessage, SendFlags, recvmsg, sendmsg,
};
use rustix::process::{ioctl_tiocsctty, setsid};
use rustix::stdio::{dup2_stderr, dup2_stdin, dup2_stdout, stdin};

use crate::{Program, Pty, Size, failure, notice, open, status};

#[cfg(target_os = "macos")]
const COLD_HELPER: bool = false;
#[cfg(not(target_os = "macos"))]
const COLD_HELPER: bool = true;

pub const MODE: &str = "start-in-pty";
pub const HELPER: &str = "dartel-start";

const PAUSE: Duration = Duration::from_millis(200);
const NOTICE: &str = "notice";
const REPORT: &str = "report";
const TAKEN: &str = "+";

impl Program {
    fn request(&self, answer: &str) -> Option<Vec<u8>> {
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
                return None;
            }
            bytes.extend_from_slice(field.as_bytes());
            bytes.push(0);
        }
        Some(bytes)
    }
}

#[derive(Debug)]
struct Waiting {
    master: File,
    child: Child,
    link: UnixStream,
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

#[derive(Clone, Debug)]
pub struct Starter {
    helper: PathBuf,
    arguments: Vec<OsString>,
    small: Option<PathBuf>,
    waiting: Arc<Mutex<Option<Waiting>>>,
    used: Arc<AtomicBool>,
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
            used: Arc::default(),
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

    fn small(&self) -> Option<Command> {
        self.small
            .as_ref()
            .filter(|small| small.is_file())
            .map(Command::new)
    }

    #[must_use]
    pub fn helper(&self) -> Command {
        self.small().unwrap_or_else(|| {
            let mut command = Command::new(&self.helper);
            command.args(&self.arguments);
            command
        })
    }

    pub fn prepare(&self) {
        if self.waiting().is_some() {
            return;
        }
        let Ok(waiting) = raise(self.helper()) else {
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

    pub fn spawn(&self, program: Program, size: Size) -> io::Result<Pty> {
        self.hand(&program, REPORT, size)
            .and_then(answer)
            .unwrap_or_else(|| Pty::spawn(program.command, size))
    }

    pub fn begin(&self, program: Program, size: Size) -> io::Result<Pty> {
        if let Some((pty, _)) = self.hand(&program, NOTICE, size) {
            return Ok(pty);
        }
        let name = program.command.get_program().to_owned();
        Pty::spawn(program.command, size).or_else(|error| Pty::spawn(failure(&name, &error), size))
    }

    fn waiting(&self) -> MutexGuard<'_, Option<Waiting>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn hand(&self, program: &Program, answer: &str, size: Size) -> Option<(Pty, UnixStream)> {
        let cold = self.used.swap(true, Ordering::Relaxed) && COLD_HELPER;
        let request = program.request(answer)?;
        let waiting = self.waiting().take();
        waiting
            .and_then(|waiting| waiting.hand(&request, size))
            .or_else(|| {
                let mut helper = self.small().filter(|_| cold)?;
                change(&mut helper, &program.command);
                raise(helper).ok()?.hand(&request, size)
            })
    }
}

fn raise(mut helper: Command) -> io::Result<Waiting> {
    let (link, end) = UnixStream::pair()?;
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
            })
        }
        Err(error) => {
            let _ = child.kill().and_then(|()| child.wait());
            Err(error)
        }
    }
}

fn change(command: &mut Command, program: &Command) {
    for (key, value) in program.get_envs() {
        match value {
            Some(value) => command.env(key, value),
            None => command.env_remove(key),
        };
    }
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
    change(&mut shell, command);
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
