use std::env;
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread;

#[cfg(target_os = "macos")]
use dartel_config::Action;
use dartel_config::{Ambiguous, Config, CursorShape, Hold};
use dartel_pty::{Exit, Foreground, Leader, Pty, Size, failure, login_shell, program};
use dartel_term::Term;
use dartel_vt::Parser;
use winit::event_loop::EventLoopProxy;

use crate::clipboard::{self, Job};

const READ_BUFFER: usize = 1 << 20;
const UNSENT: u64 = u64::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    Wake(u64),
    Exit(u64),
    Control,
    Reload,
    #[cfg(target_os = "macos")]
    Menu(Action),
    #[cfg(target_os = "macos")]
    Quit,
    #[cfg(target_os = "macos")]
    Context(usize),
}

struct Shared {
    term: Mutex<Term>,
    foreground: Foreground,
    frame_waiting: AtomicBool,
    wake_pending: AtomicBool,
    ended: AtomicBool,
    hold: AtomicU8,
    held: OnceLock<Exit>,
    baseline: AtomicU64,
}

pub struct Session {
    id: u64,
    shared: Arc<Shared>,
    pty: Pty,
    input: Sender<Vec<u8>>,
}

#[derive(Clone)]
pub struct Handle {
    id: u64,
    shared: Arc<Shared>,
    input: Sender<Vec<u8>>,
}

fn lock(term: &Mutex<Term>) -> MutexGuard<'_, Term> {
    term.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn style_cursor(term: &mut Term, config: &Config) {
    term.set_default_cursor(
        match config.cursor_shape {
            CursorShape::Block => dartel_term::CursorShape::Block,
            CursorShape::Bar => dartel_term::CursorShape::Bar,
            CursorShape::Underline => dartel_term::CursorShape::Underline,
        },
        config.cursor_blink,
    );
}

pub fn ambiguous(config: &Config) -> dartel_term::Ambiguous {
    match config.ambiguous {
        Ambiguous::Narrow => dartel_term::Ambiguous::Narrow,
        Ambiguous::Wide => dartel_term::Ambiguous::Wide,
    }
}

impl Shared {
    fn new(term: Term, foreground: Foreground) -> Shared {
        Shared {
            term: Mutex::new(term),
            foreground,
            frame_waiting: AtomicBool::new(false),
            wake_pending: AtomicBool::new(false),
            ended: AtomicBool::new(false),
            hold: AtomicU8::new(Hold::Never as u8),
            held: OnceLock::new(),
            baseline: AtomicU64::new(UNSENT),
        }
    }

    fn running(&self, term: &Term) -> bool {
        !self.ended.load(Ordering::Acquire) && (term.running() || self.foreground.busy())
    }
}

fn pump(
    id: u64,
    mut reader: File,
    leader: Leader,
    shared: &Shared,
    input: &Sender<Vec<u8>>,
    proxy: &EventLoopProxy<Signal>,
) {
    let mut parser = Parser::new();
    let mut buffer = vec![0; READ_BUFFER];
    loop {
        let count = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => count,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        while shared.frame_waiting.load(Ordering::Acquire) {
            thread::yield_now();
        }
        let (reply, copied, query) = {
            let mut term = lock(&shared.term);
            parser.advance(&mut *term, &buffer[..count]);
            (
                term.take_reply(),
                term.take_clipboard(),
                term.take_clipboard_query(),
            )
        };
        if !reply.is_empty() {
            let _ = input.send(reply);
        }
        if let Some(text) = copied {
            clipboard::submit(Job::Write(text));
        }
        if let Some(query) = query {
            clipboard::submit(Job::Query(query, input.clone()));
        }
        if !shared.wake_pending.swap(true, Ordering::AcqRel) {
            let _ = proxy.send_event(Signal::Wake(id));
        }
    }
    if let Some(exit) = leader.wait()
        && Hold::ALL[usize::from(shared.hold.load(Ordering::Acquire))].keeps(exit.success())
    {
        let _ = shared.held.set(exit);
    }
    shared.ended.store(true, Ordering::Release);
    let _ = proxy.send_event(Signal::Exit(id));
}

fn launch(
    directory: Option<PathBuf>,
    id: u64,
    socket: Option<&Path>,
    config: &Config,
) -> (Command, bool) {
    let home = env::var_os("HOME").map(PathBuf::from);
    let directory = directory.filter(|directory| directory.is_dir());
    let missing = directory.is_none() && config.missing_directory(home.as_deref());
    let directory = directory.or_else(|| config.start_directory(home.as_deref()));
    let executable = env::current_exe().ok();
    let lang = config.language.locale();
    let mut command = if config.program.is_empty() {
        login_shell(directory, executable, id, socket, lang)
    } else {
        program(
            OsStr::new(&config.program),
            directory,
            executable,
            id,
            socket,
            lang,
        )
    };
    command.args(&config.arguments);
    (command, missing)
}

impl Session {
    pub fn spawn(
        id: u64,
        size: Size,
        cell: [u16; 2],
        directory: Option<PathBuf>,
        socket: Option<&Path>,
        config: &Config,
        proxy: EventLoopProxy<Signal>,
    ) -> io::Result<(Session, bool)> {
        let (command, missing) = launch(directory, id, socket, config);
        let name = command.get_program().to_owned();
        let pty = match Pty::spawn(command, size) {
            Ok(pty) => pty,
            Err(error) => Pty::spawn(failure(&name, &error), size)?,
        };
        let mut term = Term::with_palette(
            usize::from(size.lines),
            usize::from(size.cols),
            config.scrollback as usize,
            config.palette(),
        );
        term.set_cell_size(cell[0], cell[1]);
        term.set_clipboard_read(config.clipboard_read);
        term.set_ambiguous(ambiguous(config));
        style_cursor(&mut term, config);
        let shared = Arc::new(Shared {
            hold: AtomicU8::new(config.hold as u8),
            ..Shared::new(term, pty.foreground()?)
        });
        let (input, pending) = mpsc::channel::<Vec<u8>>();
        let mut writer = pty.writer()?;
        thread::Builder::new()
            .name("dartel-write".into())
            .spawn(move || {
                for bytes in pending {
                    if writer.write_all(&bytes).is_err() {
                        break;
                    }
                }
            })?;
        let reader = pty.reader()?;
        let leader = pty.leader();
        thread::Builder::new().name("dartel-read".into()).spawn({
            let shared = Arc::clone(&shared);
            let input = input.clone();
            move || pump(id, reader, leader, &shared, &input, &proxy)
        })?;
        Ok((
            Session {
                id,
                shared,
                pty,
                input,
            },
            missing,
        ))
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn send(&self, bytes: Vec<u8>) {
        let _ = self.input.send(bytes);
    }

    pub fn ended(&self) -> bool {
        self.shared.ended.load(Ordering::Acquire)
    }

    pub fn closing(&self) -> bool {
        self.ended() && self.held().is_none()
    }

    pub fn held(&self) -> Option<Exit> {
        self.shared.held.get().copied()
    }

    pub fn set_hold(&self, hold: Hold) {
        self.shared.hold.store(hold as u8, Ordering::Release);
    }

    pub fn report(&self, text: &str) {
        let mut term = self.term();
        let start = if term.cursor().column > 0 { "\r\n" } else { "" };
        Parser::new().advance(
            &mut *term,
            format!("\x1b(B\x0f\x1b[0m{start}\x1b[7m {text} \x1b[0m\x1b[?25l").as_bytes(),
        );
    }

    pub fn handle(&self) -> Handle {
        Handle {
            id: self.id,
            shared: Arc::clone(&self.shared),
            input: self.input.clone(),
        }
    }

    pub fn term(&self) -> MutexGuard<'_, Term> {
        self.shared.frame_waiting.store(true, Ordering::Release);
        let term = lock(&self.shared.term);
        self.shared.frame_waiting.store(false, Ordering::Release);
        term
    }

    pub fn frame(&self) -> MutexGuard<'_, Term> {
        self.shared.wake_pending.store(false, Ordering::Release);
        self.term()
    }

    pub fn resize(&self, size: Size, cell: [u16; 2]) {
        {
            let mut term = self.term();
            term.set_cell_size(cell[0], cell[1]);
            term.resize(usize::from(size.lines), usize::from(size.cols));
        }
        let _ = self.pty.resize(size);
    }

    pub fn running(&self, term: &Term) -> bool {
        self.shared.running(term)
    }

    pub fn close(mut self) {
        if !matches!(self.pty.try_wait(), Ok(Some(_))) {
            let _ = self.pty.kill_job();
            let _ = self.pty.hangup();
            let _ = thread::Builder::new()
                .name("dartel-reap".into())
                .spawn(move || self.pty.wait());
        }
    }
}

impl Handle {
    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn term(&self) -> MutexGuard<'_, Term> {
        lock(&self.shared.term)
    }

    pub fn running(&self, term: &Term) -> bool {
        self.shared.running(term)
    }

    pub fn send(&self, bytes: Vec<u8>) -> bool {
        if self.ended() {
            return false;
        }
        let finished = self.term().finished();
        self.shared
            .baseline
            .store(u64::from(finished), Ordering::Release);
        self.input.send(bytes).is_ok()
    }

    pub fn settled(&self, finished: u32) -> bool {
        let baseline = self.shared.baseline.load(Ordering::Acquire);
        baseline == UNSENT || baseline != u64::from(finished)
    }

    pub fn ended(&self) -> bool {
        self.shared.ended.load(Ordering::Acquire)
    }

    pub fn closing(&self) -> bool {
        self.ended() && self.held().is_none()
    }

    pub fn held(&self) -> Option<Exit> {
        self.shared.held.get().copied()
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::process::Command;
    use std::thread;
    use std::time::{Duration, Instant};

    use dartel_pty::{Pty, Size};
    use dartel_term::Term;
    use dartel_vt::Parser;

    use super::{Shared, lock};

    const SIZE: Size = Size {
        lines: 24,
        cols: 80,
        width: 800,
        height: 480,
    };

    fn shell(arguments: &[&str]) -> (Pty, Shared) {
        let mut command = Command::new("/bin/sh");
        command.args(arguments);
        let pty = Pty::spawn(command, SIZE).unwrap();
        let shared = Shared::new(Term::new(24, 80, 0), pty.foreground().unwrap());
        (pty, shared)
    }

    fn running(shared: &Shared) -> bool {
        shared.running(&lock(&shared.term))
    }

    #[test]
    fn shell_that_holds_the_terminal_without_marks_runs_no_command() {
        let (_pty, shared) = shell(&["-c", "read line"]);
        assert!(!running(&shared));
    }

    #[test]
    fn marks_of_a_command_count_while_the_shell_holds_the_terminal() {
        let (_pty, shared) = shell(&["-c", "read line"]);
        Parser::new().advance(&mut *lock(&shared.term), b"\x1b]133;C\x07");
        assert!(running(&shared));
    }

    #[test]
    fn foreground_job_counts_without_marks() {
        let (pty, shared) = shell(&["-i"]);
        pty.writer().unwrap().write_all(b"sleep 30\n").unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        while !running(&shared) {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(10));
        }
    }
}
