use std::cell::RefCell;
use std::collections::VecDeque;
use std::env;
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, ErrorKind, Read, Write};
use std::ops::Range;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
use dartel_config::Action;
use dartel_config::{Ambiguous, Config, CursorShape, Hold, Locations};
use dartel_pty::{Exit, Foreground, Leader, Program, Pty, Size, Starter};
use dartel_remote::client::{self, Choice, Event, Target};
use dartel_remote::frame::{self, Entry, Frame};
use dartel_remote::transport::{ALIVE, Reader, Writer};
use dartel_term::{Modes, Seen, Stage, Term};
use dartel_vt::Parser;
use winit::event_loop::EventLoopProxy;

use crate::clipboard::{self, Job};
use crate::load::{self, Meter, Tally};
use crate::output::{Keeper, Output};

const READ_BUFFER: usize = 1 << 20;
const PACKED_ROWS: usize = 1024;
const UNSENT: u64 = u64::MAX;
const GAP: Duration = Duration::from_millis(5);
const FAILURE: Exit = Exit::Code(1);
const CLEAR: &str = "\x1b[H\x1b[2J\x1b[3J";
const HOMELESS: &str = "the home directory is unknown, so the key files have no place";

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

#[derive(Clone, Default)]
pub struct Waker(Arc<OnceLock<EventLoopProxy<Signal>>>);

impl Waker {
    pub fn connect(&self, proxy: EventLoopProxy<Signal>) {
        let _ = self.0.set(proxy);
    }

    pub fn wake(&self, id: u64) {
        if let Some(proxy) = self.0.get() {
            let _ = proxy.send_event(Signal::Wake(id));
        }
    }

    pub fn control(&self) -> bool {
        self.0.wait().send_event(Signal::Control).is_ok()
    }

    fn exit(&self, id: u64) {
        let _ = self.0.wait().send_event(Signal::Exit(id));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    Exited(Exit),
    Panicked,
}

impl Ending {
    pub fn exit(self) -> Exit {
        match self {
            Ending::Exited(exit) => exit,
            Ending::Panicked => FAILURE,
        }
    }
}

#[derive(Clone)]
pub struct Viewed {
    fed: Option<u64>,
    pub seen: Seen,
}

impl Viewed {
    pub fn look(&mut self, term: &Term, fed: u64, text: &str) -> bool {
        if self.fed.replace(fed) == Some(fed) {
            self.seen = term.seen();
            false
        } else {
            term.watch(&mut self.seen, text)
        }
    }
}

pub fn exit_code(exit: Exit) -> i32 {
    match exit {
        Exit::Code(code) => code,
        Exit::Signal(signal) => 128 + signal,
    }
}

struct Shared {
    term: Mutex<Term>,
    changed: Condvar,
    awaited: AtomicBool,
    foreground: Option<Foreground>,
    frame_waiting: AtomicBool,
    wake_pending: AtomicBool,
    fed: AtomicU64,
    ended: AtomicBool,
    hold: AtomicU8,
    held: OnceLock<Ending>,
    baseline: AtomicU64,
    viewed: Mutex<Option<Viewed>>,
    opened: AtomicBool,
    typed: AtomicBool,
    output: Keeper,
    load: Meter,
}

enum Out {
    Input(Vec<u8>),
    Resize([u16; 2]),
    Detach,
}

enum Link {
    Local(Pty),
    Remote(Sender<Out>),
}

struct Keys {
    input: Sender<Vec<u8>>,
    pastes: RefCell<VecDeque<(u64, Vec<Vec<u8>>)>>,
}

pub struct Session {
    id: u64,
    shared: Arc<Shared>,
    link: Link,
    keys: Keys,
}

#[derive(Clone)]
pub struct Handle {
    id: u64,
    shared: Arc<Shared>,
    input: Sender<Vec<u8>>,
}

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

fn marks(term: &Term) -> (Stage, bool, u32) {
    (term.stage(), term.running(), term.finished())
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

fn report(term: &mut Term, text: &str) {
    let start = if term.cursor().column > 0 { "\r\n" } else { "" };
    Parser::new().advance(
        term,
        format!("\x1b(B\x0f\x1b[0m\x1b[?7h{start}\x1b[7m {text} \x1b[0m\x1b[?25l").as_bytes(),
    );
}

fn recover(term: &mut Term, write: impl Fn(&mut Term)) {
    if panic::catch_unwind(AssertUnwindSafe(|| write(term))).is_err() {
        Parser::new().advance(term, b"\x1bc");
        write(term);
    }
}

fn terminal(size: Size, cell: [u16; 2], config: &Config) -> Term {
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
    term
}

impl Keys {
    fn new(input: Sender<Vec<u8>>) -> Keys {
        Keys {
            input,
            pastes: RefCell::default(),
        }
    }

    fn send(&self, bytes: Vec<u8>) {
        if let Some((_, held)) = self.pastes.borrow_mut().back_mut() {
            held.push(bytes);
        } else {
            self.pass([bytes]);
        }
    }

    fn pass(&self, pieces: impl IntoIterator<Item = Vec<u8>>) {
        for bytes in pieces {
            let _ = self.input.send(bytes);
        }
    }

    fn wait(&self, paste: u64) {
        self.pastes.borrow_mut().push_back((paste, Vec::new()));
    }

    fn waits(&self, paste: u64) -> bool {
        self.pastes
            .borrow()
            .iter()
            .any(|(waiting, _)| *waiting == paste)
    }

    fn arrive(&self, paste: u64) -> Option<Vec<Vec<u8>>> {
        self.pastes
            .borrow_mut()
            .pop_front_if(|(waiting, _)| *waiting == paste)
            .map(|(_, held)| held)
    }
}

impl Shared {
    fn new(term: Term, foreground: Option<Foreground>) -> Shared {
        Shared {
            term: Mutex::new(term),
            changed: Condvar::new(),
            awaited: AtomicBool::new(false),
            foreground,
            frame_waiting: AtomicBool::new(false),
            wake_pending: AtomicBool::new(false),
            fed: AtomicU64::new(0),
            ended: AtomicBool::new(false),
            hold: AtomicU8::new(Hold::Never as u8),
            held: OnceLock::new(),
            baseline: AtomicU64::new(UNSENT),
            viewed: Mutex::new(None),
            opened: AtomicBool::new(false),
            typed: AtomicBool::new(false),
            output: Keeper::new(
                Locations::from_env()
                    .and_then(|locations| locations.state.parent().map(Path::to_path_buf)),
            ),
            load: Meter::default(),
        }
    }

    fn view(&self, term: &Term) -> Viewed {
        Viewed {
            fed: Some(self.fed.load(Ordering::Acquire)),
            seen: term.seen(),
        }
    }

    fn open(
        size: Size,
        cell: [u16; 2],
        config: &Config,
        foreground: Option<Foreground>,
    ) -> Arc<Shared> {
        let shared = Shared {
            hold: AtomicU8::new(config.hold as u8),
            ..Shared::new(terminal(size, cell, config), foreground)
        };
        shared.output.keep(&mut lock(&shared.term), config.control);
        Arc::new(shared)
    }

    fn running(&self, term: &Term) -> bool {
        !self.ended.load(Ordering::Acquire)
            && (term.running() || self.foreground.as_ref().is_some_and(Foreground::busy))
    }

    fn tell(&self, term: MutexGuard<'_, Term>, seen: (Stage, bool, u32)) {
        let told = self.awaited.swap(false, Ordering::AcqRel) || marks(&term) != seen;
        drop(term);
        if told {
            self.changed.notify_all();
        }
    }

    fn end(&self) {
        {
            let _term = lock(&self.term);
            self.ended.store(true, Ordering::Release);
        }
        self.changed.notify_all();
    }

    fn feed(
        &self,
        id: u64,
        parser: &mut Parser,
        bytes: &[u8],
        input: &Sender<Vec<u8>>,
        waker: &Waker,
    ) {
        let mut index = 0;
        let mut decoded = None;
        loop {
            while self.frame_waiting.load(Ordering::Acquire) {
                thread::yield_now();
            }
            let (decode, reply, copied, query) = {
                let mut term = lock(&self.term);
                let (start, from) = (index, load::now());
                let seen = marks(&term);
                if let Some(decoded) = decoded.take() {
                    term.complete(decoded);
                }
                let decode = loop {
                    let start = index;
                    index += parser.advance_until_paused(&mut *term, &bytes[start..]);
                    let decode = term.take_decode();
                    self.output.collect(&mut term, parser, &bytes[start..index]);
                    if decode.is_some() || index == bytes.len() {
                        break decode;
                    }
                };
                self.fed.fetch_add(1, Ordering::Release);
                let taken = (
                    decode,
                    term.take_reply(),
                    term.take_clipboard(),
                    term.take_clipboard_query(),
                );
                self.tell(term, seen);
                self.load.span(from, load::now(), index - start);
                taken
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
            if !self.wake_pending.swap(true, Ordering::AcqRel) {
                waker.wake(id);
            }
            let Some(decode) = decode else {
                return;
            };
            decoded = Some(decode.run());
        }
    }

    fn finish(&self, id: u64, exit: Option<Exit>, waker: &Waker) {
        lock(&self.term).end_command(exit.map(exit_code));
        if let Some(exit) = exit
            && Hold::ALL[usize::from(self.hold.load(Ordering::Acquire))].keeps(exit.success())
        {
            let _ = self.held.set(Ending::Exited(exit));
        }
        self.end();
        waker.exit(id);
    }

    fn panicked(&self, read: impl FnOnce()) -> bool {
        let panicked = panic::catch_unwind(AssertUnwindSafe(read)).is_err();
        if panicked {
            lock(&self.term).end_command(None);
            let _ = self.held.set(Ending::Panicked);
            self.end();
        }
        panicked
    }

    fn fail(&self, id: u64, text: &str, waker: &Waker) {
        while self.frame_waiting.load(Ordering::Acquire) {
            thread::yield_now();
        }
        {
            let mut term = lock(&self.term);
            term.end_command(None);
            report(&mut term, text);
        }
        self.finish(id, Some(FAILURE), waker);
    }
}

fn pump(
    id: u64,
    mut reader: File,
    leader: Leader,
    shared: &Shared,
    input: &Sender<Vec<u8>>,
    waker: &Waker,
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
        shared.feed(id, &mut parser, &buffer[..count], input, waker);
    }
    shared.finish(id, leader.wait(), waker);
}

struct Remote {
    id: u64,
    target: Target,
    size: [u16; 2],
    shared: Arc<Shared>,
    input: Sender<Vec<u8>>,
    outgoing: Receiver<Out>,
    due: Instant,
    waker: Waker,
}

fn pressed(entries: &[Entry], bytes: &[u8]) -> Option<Choice> {
    match bytes {
        [key] => client::choice(entries, *key),
        _ => None,
    }
}

fn wait(
    outgoing: &Receiver<Out>,
    due: &mut Instant,
    mut writer: impl Write,
) -> Result<Option<Out>, client::Error> {
    loop {
        let left = due.saturating_duration_since(Instant::now());
        if left.is_zero() {
            client::alive(&mut writer)?;
            *due = Instant::now() + ALIVE;
        } else {
            match outgoing.recv_timeout(left) {
                Ok(out) => return Ok(Some(out)),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Ok(None),
            }
        }
    }
}

impl Remote {
    fn show(&self, text: &str) {
        self.shared.feed(
            self.id,
            &mut Parser::new(),
            text.as_bytes(),
            &self.input,
            &self.waker,
        );
    }

    fn pick(
        &mut self,
        entries: &[Entry],
        writer: &mut Writer,
    ) -> Result<Option<Choice>, client::Error> {
        if entries.is_empty() {
            return Ok(Some(Choice::Open));
        }
        self.show(&client::menu(&self.target, entries));
        loop {
            match wait(&self.outgoing, &mut self.due, &mut *writer)? {
                Some(Out::Input(bytes)) => {
                    if let Some(choice) = pressed(entries, &bytes) {
                        self.show(CLEAR);
                        return Ok(Some(choice));
                    }
                }
                Some(Out::Resize(size)) => self.size = size,
                Some(Out::Detach) | None => return Ok(None),
            }
        }
    }

    fn kept(&mut self) -> bool {
        while let Ok(out) = self.outgoing.try_recv() {
            match out {
                Out::Input(_) => {}
                Out::Resize(size) => self.size = size,
                Out::Detach => return false,
            }
        }
        true
    }

    fn attach(&mut self, directory: &Path) -> Result<Option<(Reader, Writer)>, client::Error> {
        let (mut reader, mut writer) = client::dial(&self.target, directory)?;
        let entries = client::sessions(&mut reader, &mut writer)?;
        let Some(choice) = self.pick(&entries, &mut writer)?.filter(|_| self.kept()) else {
            return Ok(None);
        };
        let [cols, rows] = self.size;
        client::start(&mut reader, &mut writer, choice, cols, rows)?;
        Ok(Some((reader, writer)))
    }

    fn send(&mut self, mut writer: Writer) {
        while let Ok(Some(out)) = wait(&self.outgoing, &mut self.due, &mut writer) {
            let sent = match out {
                Out::Input(bytes) => frame::write(&mut writer, &Frame::Input(bytes)),
                Out::Resize(size) if size == self.size => Ok(()),
                Out::Resize(size) => {
                    self.size = size;
                    let [cols, rows] = size;
                    frame::write(&mut writer, &Frame::Resize { cols, rows })
                }
                Out::Detach => {
                    let _ = frame::write(&mut writer, &Frame::Detach);
                    let _ = writer.shutdown();
                    return;
                }
            };
            if sent.is_err() {
                return;
            }
        }
    }

    fn run(mut self, directory: Option<&Path>) {
        let Some(directory) = directory else {
            return self.shared.fail(self.id, HOMELESS, &self.waker);
        };
        match self.attach(directory) {
            Ok(Some((reader, writer))) => {
                let spawned = thread::Builder::new().name("dartel-read".into()).spawn({
                    let (id, shared, input, waker) = (
                        self.id,
                        Arc::clone(&self.shared),
                        self.input.clone(),
                        self.waker.clone(),
                    );
                    move || {
                        if shared.panicked(|| receive(id, reader, &shared, &input, &waker)) {
                            waker.exit(id);
                        }
                    }
                });
                match spawned {
                    Ok(_) => self.send(writer),
                    Err(error) => self.shared.fail(self.id, &error.to_string(), &self.waker),
                }
            }
            Ok(None) => self.shared.end(),
            Err(error) => self.shared.fail(self.id, &error.to_string(), &self.waker),
        }
    }
}

fn receive(id: u64, mut reader: Reader, shared: &Shared, input: &Sender<Vec<u8>>, waker: &Waker) {
    let mut parser = Parser::new();
    loop {
        match client::next(&mut reader) {
            Ok(Event::Output(bytes)) => shared.feed(id, &mut parser, &bytes, input, waker),
            Ok(Event::Exit(status)) => return shared.finish(id, Some(Exit::Code(status)), waker),
            Err(error) => return shared.fail(id, &error.to_string(), waker),
        }
    }
}

fn launch(
    starter: &Starter,
    directory: Option<PathBuf>,
    id: u64,
    socket: Option<&Path>,
    config: &Config,
) -> (Program, bool) {
    let home = env::var_os("HOME").map(PathBuf::from);
    let directory = directory.filter(|directory| directory.is_dir());
    let missing = directory.is_none() && config.missing_directory(home.as_deref());
    let directory = directory.or_else(|| config.start_directory(home.as_deref()));
    let executable = env::current_exe().ok();
    let lang = config.language.locale();
    let mut program = if config.program.is_empty() {
        starter.login_shell(directory, executable, id, socket, lang)
    } else {
        starter.program(
            OsStr::new(&config.program),
            directory,
            executable,
            id,
            socket,
            lang,
        )
    };
    program.command.args(&config.arguments);
    (program, missing)
}

impl Session {
    pub fn spawn(
        starter: &Starter,
        id: u64,
        (size, cell): (Size, [u16; 2]),
        directory: Option<PathBuf>,
        socket: Option<&Path>,
        config: &Config,
        waker: Waker,
    ) -> io::Result<(Session, bool)> {
        let (program, missing) = launch(starter, directory, id, socket, config);
        let pty = Pty::begin(&program, size)?;
        starter.prepare_next();
        let shared = Shared::open(size, cell, config, Some(pty.foreground()?));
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
            move || {
                if shared.panicked(|| pump(id, reader, leader, &shared, &input, &waker)) {
                    waker.exit(id);
                }
            }
        })?;
        Ok((
            Session {
                id,
                shared,
                link: Link::Local(pty),
                keys: Keys::new(input),
            },
            missing,
        ))
    }

    pub fn connect(
        id: u64,
        size: Size,
        cell: [u16; 2],
        target: Target,
        directory: Option<PathBuf>,
        config: &Config,
        waker: Waker,
    ) -> io::Result<Session> {
        let shared = Shared::open(size, cell, config, None);
        let (input, pending) = mpsc::channel::<Vec<u8>>();
        let (out, outgoing) = mpsc::channel();
        thread::Builder::new().name("dartel-write".into()).spawn({
            let out = out.clone();
            move || {
                for bytes in pending {
                    if out.send(Out::Input(bytes)).is_err() {
                        break;
                    }
                }
            }
        })?;
        let remote = Remote {
            id,
            target,
            size: [size.cols, size.lines],
            shared: Arc::clone(&shared),
            input: input.clone(),
            outgoing,
            due: Instant::now() + ALIVE,
            waker,
        };
        thread::Builder::new()
            .name("dartel-remote".into())
            .spawn(move || remote.run(directory.as_deref()))?;
        Ok(Session {
            id,
            shared,
            link: Link::Remote(out),
            keys: Keys::new(input),
        })
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn send(&self, bytes: Vec<u8>) {
        self.keys.send(bytes);
    }

    pub fn pass(&self, pieces: impl IntoIterator<Item = Vec<u8>>) {
        self.keys.pass(pieces);
    }

    pub fn wait(&self, paste: u64) {
        self.keys.wait(paste);
    }

    pub fn waits(&self, paste: u64) -> bool {
        self.keys.waits(paste)
    }

    pub fn arrive(&self, paste: u64) -> Option<Vec<Vec<u8>>> {
        self.keys.arrive(paste)
    }

    pub fn ended(&self) -> bool {
        self.shared.ended.load(Ordering::Acquire)
    }

    pub fn closing(&self) -> bool {
        self.ended() && self.held().is_none()
    }

    pub fn held(&self) -> Option<Ending> {
        self.shared.held.get().copied()
    }

    pub fn typed(&self) -> bool {
        self.shared.typed.load(Ordering::Acquire)
    }

    pub fn set_hold(&self, hold: Hold) {
        self.shared.hold.store(hold as u8, Ordering::Release);
    }

    pub fn report(&self, text: &str) {
        recover(&mut self.term(), |term| report(term, text));
    }

    pub fn handle(&self) -> Handle {
        Handle {
            id: self.id,
            shared: Arc::clone(&self.shared),
            input: self.keys.input.clone(),
        }
    }

    fn waited(&self) -> MutexGuard<'_, Term> {
        self.shared.frame_waiting.store(true, Ordering::Release);
        let term = lock(&self.shared.term);
        self.shared.frame_waiting.store(false, Ordering::Release);
        term
    }

    pub fn term(&self) -> MutexGuard<'_, Term> {
        let mut term = self.waited();
        term.rewrap();
        term
    }

    pub fn rewrap(&self) {
        self.waited().rewrap();
    }

    pub fn pack(&self) -> bool {
        self.frame().pack(PACKED_ROWS)
    }

    pub fn modes(&self) -> Modes {
        self.waited().modes()
    }

    pub fn slide(&self) -> u32 {
        self.waited().slide()
    }

    pub fn fed(&self) -> u64 {
        self.shared.fed.load(Ordering::Acquire)
    }

    pub fn frame(&self) -> MutexGuard<'_, Term> {
        self.shared.wake_pending.store(false, Ordering::Release);
        self.waited()
    }

    pub fn resize(&self, size: Size, cell: [u16; 2]) -> bool {
        let stale = {
            let mut term = self.waited();
            term.set_cell_size(cell[0], cell[1]);
            term.resize_view(usize::from(size.lines), usize::from(size.cols));
            term.is_stale()
        };
        match &self.link {
            Link::Local(pty) => {
                let _ = pty.resize(size);
            }
            Link::Remote(out) => {
                let _ = out.send(Out::Resize([size.cols, size.lines]));
            }
        }
        stale
    }

    pub fn running(&self, term: &Term) -> bool {
        self.shared.running(term)
    }

    pub fn keep_output(&self, term: &mut Term, on: bool) {
        self.shared.output.keep(term, on);
    }

    pub fn close(self) {
        self.keep_output(&mut self.waited(), false);
        match self.link {
            Link::Local(mut pty) => {
                if !matches!(pty.try_wait(), Ok(Some(_))) {
                    let _ = pty.kill_job();
                    let _ = pty.hangup();
                    let _ = thread::Builder::new()
                        .name("dartel-reap".into())
                        .spawn(move || pty.wait());
                }
            }
            Link::Remote(out) => {
                let _ = out.send(Out::Detach);
            }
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

    pub fn rest(&self, time: Duration, output: bool, over: impl Fn(&Term) -> bool) {
        let start = Instant::now();
        let mut armed = false;
        let mut term = self.term();
        while !self.ended() && !over(&term) {
            let left = time.saturating_sub(start.elapsed());
            if left.is_zero() {
                return;
            }
            self.shared.awaited.fetch_or(armed, Ordering::AcqRel);
            let pause = if output && !armed {
                left.min(GAP)
            } else {
                left
            };
            term = self
                .shared
                .changed
                .wait_timeout(term, pause)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
            armed = output && !armed;
        }
    }

    pub fn output(&self) -> Option<Output> {
        self.shared.output.read(&mut self.term())
    }

    pub fn running(&self, term: &Term) -> bool {
        self.shared.running(term)
    }

    pub fn send(&self, bytes: Vec<u8>) -> bool {
        if self.ended() {
            return false;
        }
        {
            let mut term = self.term();
            term.rewrap();
            self.shared
                .baseline
                .store(u64::from(term.finished()), Ordering::Release);
            *lock(&self.shared.viewed) = Some(self.shared.view(&term));
        }
        self.shared
            .typed
            .fetch_or(!bytes.is_empty(), Ordering::AcqRel);
        self.input.send(bytes).is_ok()
    }

    pub fn fed(&self) -> u64 {
        self.shared.fed.load(Ordering::Acquire)
    }

    pub fn viewed(&self, term: &Term) -> Viewed {
        lock(&self.shared.viewed)
            .get_or_insert_with(|| self.shared.view(term))
            .clone()
    }

    pub fn found(&self, seen: Seen) {
        *lock(&self.shared.viewed) = Some(Viewed { fed: None, seen });
    }

    pub fn reads_keys(&self) -> bool {
        self.shared
            .foreground
            .as_ref()
            .is_some_and(Foreground::noncanonical)
    }

    pub fn hides_input(&self) -> Option<bool> {
        self.shared.foreground.as_ref().map(Foreground::hides_input)
    }

    pub fn shell(&self) -> Option<u32> {
        self.shared.foreground.as_ref().map(Foreground::shell)
    }

    pub fn load(&self, seconds: &Range<u64>) -> Tally {
        self.shared.load.sum(seconds)
    }

    pub fn typed(&self) -> bool {
        self.shared.typed.load(Ordering::Acquire)
    }

    pub fn claim(&self) {
        self.shared.opened.store(true, Ordering::Release);
    }

    pub fn opened(&self) -> bool {
        self.shared.opened.load(Ordering::Acquire)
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

    pub fn held(&self) -> Option<Ending> {
        self.shared.held.get().copied()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::env;
    use std::ffi::OsString;
    use std::io::{self, ErrorKind, Write};
    use std::process;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{self, Receiver};
    use std::thread;
    use std::time::{Duration, Instant};

    use dartel_pty::{Exit, HELPER, Pty, Size, Starter, start};
    use dartel_remote::client::{self, Choice};
    use dartel_remote::frame::{self, Entry, Frame};
    use dartel_remote::transport::ALIVE;
    use dartel_term::Term;
    use dartel_vt::Parser;

    use super::{
        Ending, Handle, Out, Shared, exit_code, lock, marks, pressed, recover, report, wait,
    };

    const SIZE: Size = Size {
        lines: 24,
        cols: 80,
        width: 800,
        height: 480,
    };

    #[test]
    fn starts_the_program_of_another_test() {
        if env::args_os()
            .next_back()
            .is_some_and(|last| last == HELPER)
        {
            process::exit(start().into());
        }
    }

    fn starter() -> Starter {
        Starter::new(
            "/bin/sh",
            [
                OsString::from("-c"),
                "exec \"$0\" --exact session::tests::starts_the_program_of_another_test -- \"$@\" \
                 >/dev/null"
                    .into(),
                env::current_exe().unwrap().into_os_string(),
                HELPER.into(),
            ],
        )
    }

    fn shell(arguments: &[&str]) -> (Pty, Shared) {
        let mut program = starter().command("/bin/sh");
        program.command.args(arguments);
        let pty = Pty::spawn(&program, SIZE).unwrap();
        let shared = Shared::new(Term::new(24, 80, 0), Some(pty.foreground().unwrap()));
        (pty, shared)
    }

    fn remote() -> Shared {
        Shared::new(Term::new(24, 80, 0), None)
    }

    fn entry(id: u64) -> Entry {
        Entry {
            id,
            title: String::new(),
            attached: false,
            running: false,
        }
    }

    #[test]
    fn session_without_a_foreground_runs_no_command_without_marks() {
        assert!(!running(&remote()));
    }

    #[test]
    fn marks_of_a_command_count_for_a_session_without_a_foreground() {
        let shared = remote();
        Parser::new().advance(&mut *lock(&shared.term), b"\x1b]133;C\x07");
        assert!(running(&shared));
    }

    #[test]
    fn ended_session_without_a_foreground_runs_no_command() {
        let shared = remote();
        Parser::new().advance(&mut *lock(&shared.term), b"\x1b]133;C\x07");
        shared.ended.store(true, Ordering::Release);
        assert!(!running(&shared));
    }

    fn handle(shared: Shared) -> (Handle, Receiver<Vec<u8>>) {
        let (input, pending) = mpsc::channel();
        (
            Handle {
                id: 1,
                shared: Arc::new(shared),
                input,
            },
            pending,
        )
    }

    fn write(handle: &Handle, text: &str) -> u64 {
        let mut term = handle.term();
        Parser::new().advance(&mut *term, text.as_bytes());
        handle.shared.fed.fetch_add(1, Ordering::Release) + 1
    }

    fn look(handle: &Handle, fed: u64, text: &str) -> bool {
        let term = handle.term();
        let mut viewed = handle.viewed(&term);
        let found = viewed.look(&term, fed, text);
        if found {
            handle.found(viewed.seen);
        }
        found
    }

    #[test]
    fn text_on_the_screen_before_the_first_look_is_not_found() {
        let (handle, _pending) = handle(remote());
        write(&handle, "ready");
        drop(handle.viewed(&handle.term()));
        let fed = write(&handle, "\r\nmore");
        assert!(!look(&handle, fed, "ready"));
    }

    #[test]
    fn text_that_arrives_after_a_send_is_found_by_a_later_look() {
        let (handle, _pending) = handle(remote());
        assert!(handle.send(b"make\r".to_vec()));
        let fed = write(&handle, "ready");
        assert!(look(&handle, fed, "ready"));
    }

    #[test]
    fn text_before_the_last_send_is_not_found() {
        let (handle, _pending) = handle(remote());
        assert!(handle.send(b"make\r".to_vec()));
        write(&handle, "ready\r\n");
        assert!(handle.send(b"make\r".to_vec()));
        let fed = write(&handle, "more");
        assert!(!look(&handle, fed, "ready"));
    }

    #[test]
    fn look_after_a_found_text_goes_on_behind_it_without_new_output() {
        let (handle, _pending) = handle(remote());
        assert!(handle.send(b"make\r".to_vec()));
        let fed = write(&handle, "ready\r\nlistening\r\n");
        assert!(look(&handle, fed, "ready"));
        assert!(look(&handle, fed, "listening"));
    }

    #[test]
    fn resize_without_new_output_makes_no_old_text_new() {
        let (handle, _pending) = handle(remote());
        let fed = write(&handle, "ready");
        let mut viewed = handle.viewed(&handle.term());
        handle.term().resize(10, 40);
        assert!(!viewed.look(&handle.term(), fed, "ready"));
        let fed = write(&handle, "\r\nmore");
        assert!(!viewed.look(&handle.term(), fed, "ready"));
    }

    const LONG: Duration = Duration::from_secs(60);

    fn arrive(handle: &Handle, text: &str) {
        let mut term = handle.term();
        let seen = marks(&term);
        Parser::new().advance(&mut *term, text.as_bytes());
        handle.shared.tell(term, seen);
    }

    fn ends_early(
        handle: &Handle,
        output: bool,
        over: impl Fn(&Term) -> bool,
        change: impl FnOnce() + Send,
    ) -> bool {
        let start = Instant::now();
        thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_millis(50));
                change();
            });
            handle.rest(LONG, output, over);
        });
        start.elapsed() < LONG
    }

    #[test]
    fn rest_ends_with_the_mark_that_ends_a_command() {
        let (handle, _pending) = handle(remote());
        arrive(&handle, "\x1b]133;C\x07");
        assert!(ends_early(
            &handle,
            false,
            |term| !term.running(),
            || arrive(&handle, "\x1b]133;D;0\x07"),
        ));
    }

    #[test]
    fn rest_ends_with_the_session() {
        let (handle, _pending) = handle(remote());
        assert!(ends_early(
            &handle,
            false,
            |_| false,
            || handle.shared.end()
        ));
    }

    #[test]
    fn rest_that_waits_for_output_looks_again_when_some_arrives() {
        let (handle, _pending) = handle(remote());
        let prompted = AtomicBool::new(false);
        assert!(ends_early(
            &handle,
            true,
            |_| prompted.load(Ordering::Acquire),
            || {
                prompted.store(true, Ordering::Release);
                arrive(&handle, "$ ");
            },
        ));
    }

    #[test]
    fn rest_without_a_change_lasts_for_its_time() {
        let (handle, _pending) = handle(remote());
        let start = Instant::now();
        handle.rest(Duration::from_millis(20), true, |_| false);
        assert!(start.elapsed() >= Duration::from_millis(20));
    }

    #[test]
    fn steady_output_wakes_a_rest_only_a_few_times() {
        let (handle, _pending) = handle(remote());
        let looks = Cell::new(0);
        let rested = AtomicBool::new(false);
        thread::scope(|scope| {
            scope.spawn(|| {
                while !rested.load(Ordering::Acquire) {
                    arrive(&handle, "y\r\n");
                }
            });
            handle.rest(Duration::from_millis(100), true, |_| {
                looks.set(looks.get() + 1);
                false
            });
            rested.store(true, Ordering::Release);
        });
        assert!(looks.get() <= 60);
    }

    #[test]
    fn shell_that_reads_lines_reads_no_keys() {
        let (_pty, shared) = shell(&["-c", "read line"]);
        assert!(!handle(shared).0.reads_keys());
    }

    #[test]
    fn session_without_a_foreground_reads_no_keys() {
        assert!(!handle(remote()).0.reads_keys());
    }

    #[test]
    fn session_without_a_foreground_tells_nothing_about_hidden_input() {
        assert_eq!(handle(remote()).0.hides_input(), None);
    }

    #[test]
    fn shell_that_reads_a_line_with_echo_hides_no_input() {
        let (_pty, shared) = shell(&["-c", "read line"]);
        assert_eq!(handle(shared).0.hides_input(), Some(false));
    }

    #[test]
    fn text_sent_through_a_handle_marks_the_tab_as_typed_into() {
        let (handle, pending) = handle(remote());
        assert!(!handle.typed());
        assert!(handle.send(b"ls\r".to_vec()));
        assert!(handle.typed());
        assert_eq!(pending.recv(), Ok(b"ls\r".to_vec()));
    }

    #[test]
    fn empty_text_marks_no_tab() {
        let (handle, _pending) = handle(remote());
        assert!(handle.send(Vec::new()));
        assert!(!handle.typed());
    }

    #[test]
    fn empty_text_keeps_an_earlier_mark() {
        let (handle, _pending) = handle(remote());
        handle.send(b"ls".to_vec());
        handle.send(Vec::new());
        assert!(handle.typed());
    }

    #[test]
    fn text_for_an_ended_session_marks_no_tab() {
        let (handle, _pending) = handle(remote());
        handle.shared.ended.store(true, Ordering::Release);
        assert!(!handle.send(b"ls\r".to_vec()));
        assert!(!handle.typed());
    }

    #[test]
    fn claimed_tab_counts_as_opened_through_the_socket() {
        let (handle, _pending) = handle(remote());
        assert!(!handle.opened());
        handle.claim();
        assert!(handle.opened());
    }

    #[test]
    fn number_key_chooses_the_session_on_its_line() {
        assert_eq!(
            pressed(&[entry(4), entry(9)], b"2"),
            Some(Choice::Attach(9))
        );
    }

    #[test]
    fn sequence_of_a_key_with_a_digit_chooses_nothing() {
        assert_eq!(pressed(&[entry(4)], b"\x1b[1~"), None);
    }

    #[test]
    fn several_typed_digits_choose_nothing() {
        assert_eq!(pressed(&[entry(4)], b"11"), None);
    }

    fn sent(input: &mpsc::Receiver<Vec<u8>>) -> Vec<u8> {
        input.try_iter().flatten().collect()
    }

    #[test]
    fn keys_go_out_at_once_while_no_paste_waits() {
        let (sender, input) = mpsc::channel();
        super::Keys::new(sender).send(b"a".to_vec());
        assert_eq!(sent(&input), b"a");
    }

    #[test]
    fn keys_typed_after_a_paste_are_held_until_it_arrives() {
        let (sender, input) = mpsc::channel();
        let keys = super::Keys::new(sender);
        keys.wait(1);
        keys.send(b"a".to_vec());
        keys.send(b"b".to_vec());
        assert_eq!(sent(&input), b"");
        assert_eq!(keys.arrive(1), Some(vec![b"a".to_vec(), b"b".to_vec()]));
        keys.send(b"c".to_vec());
        assert_eq!(sent(&input), b"c");
    }

    #[test]
    fn keys_between_two_pastes_come_with_the_first() {
        let (sender, input) = mpsc::channel();
        let keys = super::Keys::new(sender);
        keys.wait(1);
        keys.send(b"a".to_vec());
        keys.wait(2);
        keys.send(b"b".to_vec());
        assert_eq!(keys.arrive(1), Some(vec![b"a".to_vec()]));
        keys.send(b"c".to_vec());
        assert_eq!(sent(&input), b"");
        assert_eq!(keys.arrive(2), Some(vec![b"b".to_vec(), b"c".to_vec()]));
    }

    #[test]
    fn passed_bytes_go_out_while_a_paste_waits() {
        let (sender, input) = mpsc::channel();
        let keys = super::Keys::new(sender);
        keys.wait(1);
        keys.pass([b"x".to_vec(), b"y".to_vec()]);
        assert_eq!(sent(&input), b"xy");
    }

    #[test]
    fn paste_of_another_tab_releases_no_keys() {
        let (sender, _input) = mpsc::channel();
        let keys = super::Keys::new(sender);
        keys.wait(2);
        keys.send(b"a".to_vec());
        assert_eq!(keys.arrive(1), None);
        assert!(keys.waits(2));
        assert!(!keys.waits(1));
    }

    struct Stalled;

    impl Write for Stalled {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(ErrorKind::WouldBlock.into())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn alive() -> Vec<u8> {
        let mut bytes = Vec::new();
        frame::write(&mut bytes, &Frame::Alive).unwrap();
        bytes
    }

    #[test]
    fn wait_hands_out_a_queued_out_before_the_alive_is_due() {
        let (out, outgoing) = mpsc::channel();
        out.send(Out::Resize([100, 40])).unwrap();
        let mut written = Vec::new();
        let taken = wait(&outgoing, &mut (Instant::now() + ALIVE), &mut written).unwrap();
        assert!(matches!(taken, Some(Out::Resize([100, 40]))));
        assert_eq!(written, Vec::<u8>::new());
    }

    #[test]
    fn wait_writes_alive_first_when_it_is_already_due() {
        let (out, outgoing) = mpsc::channel();
        out.send(Out::Detach).unwrap();
        let mut written = Vec::new();
        wait(&outgoing, &mut Instant::now(), &mut written).unwrap();
        assert_eq!(written, alive());
    }

    #[test]
    fn wait_writes_alive_when_nothing_arrives_before_it_is_due() {
        let (out, outgoing) = mpsc::channel();
        let sender = thread::spawn(move || {
            thread::sleep(Duration::from_millis(300));
            out.send(Out::Detach).unwrap();
        });
        let mut written = Vec::new();
        let taken = wait(
            &outgoing,
            &mut (Instant::now() + Duration::from_millis(20)),
            &mut written,
        )
        .unwrap();
        sender.join().unwrap();
        assert!(matches!(taken, Some(Out::Detach)));
        assert_eq!(written, alive());
    }

    #[test]
    fn wait_puts_the_next_alive_one_period_after_the_last() {
        let (out, outgoing) = mpsc::channel();
        out.send(Out::Detach).unwrap();
        let start = Instant::now();
        let mut due = start;
        wait(&outgoing, &mut due, Vec::new()).unwrap();
        assert!(due >= start + ALIVE);
    }

    #[test]
    fn wait_ends_when_the_channel_closes() {
        let (out, outgoing) = mpsc::channel::<Out>();
        drop(out);
        let mut written = Vec::new();
        let taken = wait(&outgoing, &mut (Instant::now() + ALIVE), &mut written).unwrap();
        assert!(taken.is_none());
        assert_eq!(written, Vec::<u8>::new());
    }

    #[test]
    fn wait_tells_a_host_that_takes_no_alive_as_silent() {
        let (_out, outgoing) = mpsc::channel::<Out>();
        assert!(matches!(
            wait(&outgoing, &mut Instant::now(), Stalled),
            Err(client::Error::Silent)
        ));
    }

    #[test]
    fn report_starts_a_new_line_after_text() {
        let mut term = Term::new(24, 80, 0);
        Parser::new().advance(&mut term, b"$ ");
        report(&mut term, "gone");
        assert_eq!(term.cursor().line, 1);
    }

    #[test]
    fn report_wraps_a_long_text_after_a_program_turned_wrapping_off() {
        let mut term = Term::new(24, 10, 0);
        Parser::new().advance(&mut term, b"\x1b[?7l");
        report(&mut term, "gone and lost");
        assert_eq!(term.cursor().line, 1);
    }

    #[test]
    fn text_that_the_terminal_takes_keeps_the_screen() {
        let mut term = Term::new(24, 80, 0);
        Parser::new().advance(&mut term, b"$ ");
        recover(&mut term, |term| report(term, "gone"));
        assert_eq!(term.cursor().line, 1);
    }

    #[test]
    fn text_that_panics_the_terminal_is_written_again_after_a_reset() {
        let mut term = Term::new(24, 80, 0);
        Parser::new().advance(&mut term, b"$ ");
        recover(&mut term, |term| {
            assert_eq!(term.cursor().column, 0);
            report(term, "gone");
        });
        assert_eq!(term.cursor().line, 0);
        assert_eq!(term.cursor().column, 6);
    }

    #[test]
    fn panic_of_the_reader_keeps_the_tab_open_whatever_the_hold_setting_is() {
        let shared = remote();
        assert!(shared.panicked(|| panic!("the reader broke")));
        assert_eq!(shared.held.get(), Some(&Ending::Panicked));
        assert!(shared.ended.load(Ordering::Acquire));
    }

    #[test]
    fn panic_under_the_lock_of_the_terminal_leaves_it_usable() {
        let shared = remote();
        shared.panicked(|| {
            let _term = lock(&shared.term);
            panic!("the reader broke");
        });
        report(&mut lock(&shared.term), "gone");
        assert_eq!(lock(&shared.term).cursor().column, 6);
    }

    #[test]
    fn panic_of_the_reader_ends_the_running_command_without_an_exit_code() {
        let shared = remote();
        Parser::new().advance(&mut *lock(&shared.term), b"\x1b]133;C;cmdline_url=ls\x07");
        shared.panicked(|| panic!("reader"));
        let term = lock(&shared.term);
        let command = term.commands().next().unwrap();
        assert_eq!((command.running(), command.status()), (false, None));
    }

    #[test]
    fn exit_code_of_a_process_that_exited_is_its_status() {
        assert_eq!(exit_code(Exit::Code(3)), 3);
    }

    #[test]
    fn exit_code_of_a_process_ended_by_a_signal_is_128_plus_the_signal() {
        assert_eq!(exit_code(Exit::Signal(9)), 137);
    }

    #[test]
    fn reader_that_returns_ends_nothing_by_itself() {
        let shared = remote();
        assert!(!shared.panicked(|| ()));
        assert_eq!(shared.held.get(), None);
        assert!(!shared.ended.load(Ordering::Acquire));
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
