use std::collections::HashMap;
use std::ffi::OsString;
use std::fmt::Write as _;
use std::fs::{self, DirBuilder, Permissions};
use std::io::{self, Write};
use std::mem;
use std::net::Shutdown;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender, TrySendError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use dartel_pty::Exit;
use dartel_term::{Color, Modes, Style};

use crate::VARIABLE;
use crate::keys::{Command, Keys, Scroll};
use crate::layout::{Direction, Layout, Limits, Rect, Side};
use crate::mouse::{Act, Mouse};
use crate::pane::{Pane, Watch};
use crate::screen::{Cursor, Frame, Glyph, Outer, Painter};
use crate::wire::{self, Ending, LIMIT, Message, Take};

pub const HELLO: Duration = Duration::from_secs(10);

const FRAME: Duration = Duration::from_millis(8);
const BATCH: usize = 256;
const SENDS: usize = 16;
const RETRY: Duration = Duration::from_millis(100);
const POLL: Duration = Duration::from_millis(100);
const TITLE: usize = 24;
const VERTICAL: char = '\u{2502}';
const HORIZONTAL: char = '\u{2500}';
const BELL: u8 = 0x07;
const FOCUS: [&[u8]; 2] = [b"\x1b[I", b"\x1b[O"];
const LIMITS: Limits = Limits {
    border: 1,
    cols: 2,
    lines: 1,
};

pub(crate) enum Event {
    Hello(u64, UnixStream, Message),
    Input(u64, Vec<u8>),
    Resize(u64, u16, u16),
    Gone(u64),
    Output(u32, Vec<u8>),
    Exited(u32, Option<Exit>),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    pub scrollback: usize,
    pub shell: Option<OsString>,
    pub executable: Option<PathBuf>,
}

#[derive(Debug)]
pub struct Server {
    listener: UnixListener,
    path: PathBuf,
    settings: Settings,
}

struct Window {
    layout: Layout,
    active: u32,
}

struct Session {
    name: String,
    windows: Vec<Window>,
    active: usize,
    client: Option<u64>,
    cols: u16,
    rows: u16,
    used: u64,
    notice: Option<String>,
    moved: bool,
}

#[derive(Clone, Copy)]
enum Grip {
    Border(usize),
    Pane(u32),
}

struct Client {
    session: String,
    sender: SyncSender<Vec<u8>>,
    stream: UnixStream,
    painter: Painter,
    keys: Keys,
    grip: Option<Grip>,
    dirty: bool,
    alerts: Vec<u8>,
}

struct Waiter {
    client: u64,
    stream: UnixStream,
    pane: u32,
    watch: Watch,
    deadline: Option<Instant>,
}

struct State {
    settings: Settings,
    socket: PathBuf,
    host: String,
    events: Sender<Event>,
    sessions: Vec<Session>,
    panes: HashMap<u32, Pane>,
    clients: HashMap<u64, Client>,
    waiters: Vec<Waiter>,
    next: u32,
    clock: u64,
    writers: Vec<JoinHandle<()>>,
    ever: bool,
}

fn area(cols: u16, rows: u16) -> Rect {
    Rect {
        x: 0,
        y: 0,
        cols,
        lines: rows.saturating_sub(1),
    }
}

fn width(text: &str) -> u16 {
    text.chars()
        .map(|c| dartel_width::width(c).unwrap_or(1) as u16)
        .fold(0, u16::saturating_add)
}

fn encode(bytes: &[u8]) -> Vec<u8> {
    bytes
        .chunks(LIMIT as usize)
        .flat_map(|chunk| wire::encode(&Message::Output(chunk.to_vec())))
        .collect()
}

fn missing(name: &str) -> String {
    format!("no session is named {name}")
}

fn lined(text: String) -> String {
    if text.is_empty() { text } else { text + "\n" }
}

fn code_line(code: Option<i32>) -> String {
    lined(code.map_or_default(|code| code.to_string()))
}

fn exit_code(exit: Exit) -> i32 {
    match exit {
        Exit::Code(code) => code,
        Exit::Signal(signal) => 128 + signal,
    }
}

fn clipboard(text: &str) -> Vec<u8> {
    let mut out = b"\x1b]52;c;".to_vec();
    out.extend(hc_internal::base64::encode(text.as_bytes()));
    out.push(BELL);
    out
}

fn arrows(act: Act, modes: Modes) -> Option<Vec<u8>> {
    let Act::Wheel(lines) = act else {
        return None;
    };
    if modes.contains(Modes::ANY_MOUSE) || !modes.contains(Modes::ALTERNATE_SCROLL) {
        return None;
    }
    let key: &[u8] = match (lines > 0, modes.contains(Modes::APP_CURSOR)) {
        (true, true) => b"\x1bOA",
        (true, false) => b"\x1b[A",
        (false, true) => b"\x1bOB",
        (false, false) => b"\x1b[B",
    };
    (lines != 0).then(|| key.repeat(lines.unsigned_abs()))
}

fn touches(active: Rect, side: Side, x: u16, y: u16) -> bool {
    let (x, y) = (u32::from(x), u32::from(y));
    let left = u32::from(active.x);
    let top = u32::from(active.y);
    let right = left + u32::from(active.cols);
    let bottom = top + u32::from(active.lines);
    match side {
        Side::Right => (top..bottom).contains(&y) && (x + 1 == left || x == right),
        Side::Below => (left..right).contains(&x) && (y + 1 == top || y == bottom),
    }
}

fn status(frame: &mut Frame, session: &Session, panes: &HashMap<u32, Pane>, right: &str) {
    let Some(line) = session.rows.checked_sub(1) else {
        return;
    };
    let style = Style {
        foreground: Color::indexed(0),
        background: Color::indexed(2),
        ..Style::default()
    };
    frame.fill(
        Rect {
            x: 0,
            y: line,
            cols: session.cols,
            lines: 1,
        },
        Glyph {
            ch: ' ',
            wide: false,
            style,
        },
    );
    let start = session.cols.saturating_sub(width(right));
    let end = start.saturating_sub(1);
    let mut at = frame.text(line, 0, &format!("[{}] ", session.name), style, end);
    for (index, window) in session.windows.iter().enumerate() {
        let title: String = panes
            .get(&window.active)
            .map_or("", Pane::title)
            .chars()
            .take(TITLE)
            .collect();
        let mark = if index == session.active { "*" } else { "" };
        at = frame.text(line, at, &format!("{index}:{title}{mark} "), style, end);
    }
    frame.text(line, start, right, style, session.cols);
}

fn compose(session: &Session, panes: &HashMap<u32, Pane>, scrolling: bool) -> (Frame, Outer) {
    let mut frame = Frame::new(session.cols, session.rows);
    let Some(window) = session.windows.get(session.active) else {
        return (frame, Outer::default());
    };
    let arrangement = window
        .layout
        .arrange(area(session.cols, session.rows), LIMITS);
    let active = arrangement.rect(window.active).unwrap_or_default();
    for (side, rect) in &arrangement.borders {
        let ch = match side {
            Side::Right => VERTICAL,
            Side::Below => HORIZONTAL,
        };
        for y in rect.y..rect.y.saturating_add(rect.lines) {
            for x in rect.x..rect.x.saturating_add(rect.cols) {
                let style = Style {
                    foreground: if touches(active, *side, x, y) {
                        Color::indexed(2)
                    } else {
                        Color::DEFAULT
                    },
                    ..Style::default()
                };
                frame.put(
                    y,
                    x,
                    Glyph {
                        ch,
                        wide: false,
                        style,
                    },
                );
            }
        }
    }
    for (id, rect) in &arrangement.panes {
        if let Some(pane) = panes.get(id) {
            frame.pane(*rect, pane.term());
        }
    }
    let term = panes.get(&window.active).map(Pane::term);
    let scrolling = scrolling || term.is_some_and(|term| term.display_offset() > 0);
    let right = match (&session.notice, term) {
        (Some(notice), _) => notice.clone(),
        (None, Some(term)) if scrolling => {
            format!("[{}/{}]", term.display_offset(), term.grid().history())
        }
        _ => String::new(),
    };
    status(&mut frame, session, panes, &right);
    let Some(term) = term else {
        return (frame, Outer::default());
    };
    let cursor = term.cursor();
    if cursor.visible && !scrolling && active.cols > 0 && usize::from(active.lines) > cursor.line {
        frame.cursor = Some(Cursor {
            line: active.y + cursor.line as u16,
            column: active.x + (cursor.column as u16).min(active.cols - 1),
            shape: cursor.shape,
            blinking: cursor.blinking,
        });
    }
    let motion = arrangement
        .panes
        .iter()
        .filter_map(|(id, _)| panes.get(id))
        .any(|pane| pane.term().modes().contains(Modes::MOUSE_MOTION));
    (
        frame,
        Outer {
            motion,
            ..Outer::of(term)
        },
    )
}

fn deliver(mut stream: &UnixStream, inbox: &Receiver<Vec<u8>>) {
    for bytes in inbox {
        if stream.write_all(&bytes).is_err() {
            break;
        }
    }
    let _ = stream.shutdown(Shutdown::Both);
}

fn listen(id: u64, stream: &UnixStream, events: &Sender<Event>) {
    let hello = stream
        .set_read_timeout(Some(HELLO))
        .and_then(|()| wire::read(stream))
        .and_then(|message| {
            stream.set_read_timeout(None)?;
            Ok((stream.try_clone()?, message))
        });
    let Ok((writer, message)) = hello else {
        return;
    };
    if events.send(Event::Hello(id, writer, message)).is_err() {
        return;
    }
    loop {
        let event = match wire::read(stream) {
            Ok(Message::Input(bytes)) => Event::Input(id, bytes),
            Ok(Message::Resize { cols, rows }) => Event::Resize(id, cols, rows),
            Ok(_) => continue,
            Err(_) => break,
        };
        if events.send(event).is_err() {
            return;
        }
    }
    let _ = events.send(Event::Gone(id));
}

fn accept(listener: &UnixListener, events: &Sender<Event>, stopped: &AtomicBool) {
    for (id, stream) in (1..).zip(listener.incoming()) {
        if stopped.load(Ordering::Acquire) {
            return;
        }
        let Ok(stream) = stream else {
            thread::sleep(RETRY);
            continue;
        };
        let events = events.clone();
        let _ = thread::Builder::new()
            .name("dartel-mux-client".into())
            .spawn(move || listen(id, &stream, &events));
    }
}

impl Server {
    pub fn bind(path: &Path, settings: Settings) -> io::Result<Server> {
        if let Some(directory) = path.parent() {
            DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(directory)?;
            fs::set_permissions(directory, Permissions::from_mode(0o700))?;
        }
        let listener = UnixListener::bind(path)?;
        fs::set_permissions(path, Permissions::from_mode(0o600))?;
        Ok(Server {
            listener,
            path: path.to_path_buf(),
            settings,
        })
    }

    pub fn run(self) -> io::Result<()> {
        let Server {
            listener,
            path,
            settings,
        } = self;
        let (events, inbox) = mpsc::channel();
        let stopped = Arc::new(AtomicBool::new(false));
        let accepting = {
            let events = events.clone();
            let stopped = Arc::clone(&stopped);
            thread::Builder::new()
                .name("dartel-mux-accept".into())
                .spawn(move || accept(&listener, &events, &stopped))
        };
        if let Err(error) = accepting {
            let _ = fs::remove_file(&path);
            return Err(error);
        }
        let mut state = State {
            settings,
            socket: path.clone(),
            host: dartel_pty::host_name(),
            events,
            sessions: Vec::new(),
            panes: HashMap::new(),
            clients: HashMap::new(),
            waiters: Vec::new(),
            next: 0,
            clock: 0,
            writers: Vec::new(),
            ever: false,
        };
        state.serve(&inbox);
        stopped.store(true, Ordering::Release);
        let _ = UnixStream::connect(&path);
        let _ = fs::remove_file(&path);
        state.finish();
        Ok(())
    }
}

impl State {
    fn serve(&mut self, inbox: &Receiver<Event>) {
        let started = Instant::now();
        let mut drawn = Instant::now();
        let mut checked = Instant::now();
        loop {
            let wait = [
                self.clients
                    .values()
                    .any(|client| client.dirty)
                    .then(|| FRAME.saturating_sub(drawn.elapsed())),
                self.sessions
                    .is_empty()
                    .then(|| HELLO.saturating_sub(started.elapsed())),
                (!self.waiters.is_empty()).then(|| POLL.saturating_sub(checked.elapsed())),
            ]
            .into_iter()
            .flatten()
            .min();
            let first = match wait.map_or_else(
                || inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
                |wait| inbox.recv_timeout(wait),
            ) {
                Ok(event) => Some(event),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            for event in first.into_iter().chain(inbox.try_iter().take(BATCH)) {
                self.handle(event);
            }
            if self.sessions.is_empty() && (self.ever || started.elapsed() >= HELLO) {
                return;
            }
            if !self.waiters.is_empty() && checked.elapsed() >= POLL {
                self.check();
                checked = Instant::now();
            }
            if drawn.elapsed() >= FRAME && self.clients.values().any(|client| client.dirty) {
                self.draw();
                drawn = Instant::now();
            }
        }
    }

    fn finish(&mut self) {
        for client in self.clients.values() {
            let _ = client.stream.set_write_timeout(Some(HELLO));
        }
        self.clients.clear();
        for writer in self.writers.drain(..) {
            let _ = writer.join();
        }
    }

    fn handle(&mut self, event: Event) {
        match event {
            Event::Hello(client, stream, message) => self.hello(client, stream, message),
            Event::Input(client, bytes) => self.input(client, &bytes),
            Event::Resize(client, cols, rows) => self.resize(client, cols, rows),
            Event::Gone(client) => self.gone(client),
            Event::Output(pane, bytes) => self.output(pane, &bytes),
            Event::Exited(pane, exit) => self.exited(pane, exit),
        }
    }

    fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    fn index(&self, name: &str) -> Option<usize> {
        self.sessions
            .iter()
            .position(|session| session.name == name)
    }

    fn locate(&self, pane: u32) -> Option<(usize, usize)> {
        self.sessions
            .iter()
            .enumerate()
            .find_map(|(index, session)| {
                session
                    .windows
                    .iter()
                    .position(|window| window.layout.contains(pane))
                    .map(|window| (index, window))
            })
    }

    fn free_name(&self) -> String {
        (0..=self.sessions.len())
            .map(|number| number.to_string())
            .find(|name| self.index(name).is_none())
            .unwrap_or_default()
    }

    fn directory(&self, index: usize) -> Option<PathBuf> {
        let session = self.sessions.get(index)?;
        let window = session.windows.get(session.active)?;
        self.panes
            .get(&window.active)?
            .term()
            .directory()
            .filter(|(host, _)| {
                host.is_empty() || *host == "localhost" || host.eq_ignore_ascii_case(&self.host)
            })
            .map(|(_, path)| PathBuf::from(path))
    }

    fn spawn(&mut self, directory: Option<PathBuf>, cols: u16, lines: u16) -> io::Result<u32> {
        let id = self.next;
        let mut command = match &self.settings.shell {
            Some(shell) => dartel_pty::program(
                shell,
                directory,
                self.settings.executable.clone(),
                0,
                None,
                None,
            ),
            None => {
                dartel_pty::login_shell(directory, self.settings.executable.clone(), 0, None, None)
            }
        };
        command
            .env_remove("DARTEL_SESSION")
            .env(VARIABLE, &self.socket);
        let pane = Pane::start(
            id,
            command,
            cols,
            lines,
            self.settings.scrollback,
            &self.events,
        )?;
        self.next += 1;
        self.panes.insert(id, pane);
        Ok(id)
    }

    fn keep(&mut self, writer: io::Result<JoinHandle<()>>) {
        self.writers.retain(|writer| !writer.is_finished());
        if let Ok(writer) = writer {
            self.writers.push(writer);
        }
    }

    fn respond(&mut self, mut stream: UnixStream, bytes: Vec<u8>) {
        let writer = thread::Builder::new()
            .name("dartel-mux-reply".into())
            .spawn(move || {
                let _ = stream.set_write_timeout(Some(HELLO));
                let _ = stream.write_all(&bytes);
                let _ = stream.shutdown(Shutdown::Both);
            });
        self.keep(writer);
    }

    fn reply(&mut self, stream: UnixStream, ending: Ending, text: String) {
        self.respond(stream, wire::encode(&Message::End { ending, text }));
    }

    fn end(&mut self, id: u64, ending: Ending, text: String) {
        self.release(id);
        if let Some(client) = self.clients.remove(&id) {
            let _ = client.stream.set_write_timeout(Some(HELLO));
            let _ = client
                .sender
                .try_send(wire::encode(&Message::End { ending, text }));
        }
    }

    fn release(&mut self, id: u64) {
        let Some(client) = self.clients.get(&id) else {
            return;
        };
        let Some(index) = self.index(&client.session) else {
            return;
        };
        let session = &mut self.sessions[index];
        if session.client == Some(id) {
            session.client = None;
        }
        for pane in session
            .windows
            .iter()
            .flat_map(|window| window.layout.panes())
        {
            if let Some(pane) = self.panes.get_mut(&pane) {
                pane.term_mut().reset_display();
            }
        }
    }

    fn gone(&mut self, id: u64) {
        self.release(id);
        self.clients.remove(&id);
        self.waiters.retain(|waiter| waiter.client != id);
    }

    fn begin(
        &mut self,
        name: String,
        directory: PathBuf,
        cols: u16,
        rows: u16,
    ) -> Result<usize, String> {
        let name = if name.is_empty() {
            self.free_name()
        } else {
            name
        };
        if self.index(&name).is_some() {
            return Err(format!("a session is already named {name}"));
        }
        let pane = self
            .spawn(Some(directory), cols, rows.saturating_sub(1))
            .map_err(|error| format!("the shell cannot start: {error}"))?;
        let used = self.tick();
        self.sessions.push(Session {
            name,
            windows: vec![Window {
                layout: Layout::Pane(pane),
                active: pane,
            }],
            active: 0,
            client: None,
            cols,
            rows,
            used,
            notice: None,
            moved: false,
        });
        self.ever = true;
        Ok(self.sessions.len() - 1)
    }

    fn reach(&mut self, name: &str) -> Result<(u32, &mut Pane), String> {
        self.index(name)
            .map(|index| &self.sessions[index])
            .and_then(|session| session.windows.get(session.active))
            .map(|window| window.active)
            .and_then(|id| Some((id, self.panes.get_mut(&id)?)))
            .ok_or_else(|| missing(name))
    }

    fn text(&mut self, name: &str, take: Take) -> Result<String, String> {
        self.reach(name)?
            .1
            .text(take)
            .map(lined)
            .ok_or_else(|| format!("session {name} has no command output"))
    }

    fn check(&mut self) {
        let now = Instant::now();
        for mut waiter in mem::take(&mut self.waiters) {
            let Some(pane) = self.panes.get_mut(&waiter.pane) else {
                self.reply(waiter.stream, Ending::Answered, String::new());
                continue;
            };
            if pane.rests(&mut waiter.watch, now) {
                let text = code_line(pane.term().last_status());
                self.reply(waiter.stream, Ending::Answered, text);
            } else if waiter.deadline.is_some_and(|deadline| deadline <= now) {
                self.respond(waiter.stream, wire::encode(&Message::Expired));
            } else {
                self.waiters.push(waiter);
            }
        }
    }

    fn dismiss(&mut self, panes: &[u32], ending: Ending, text: &str) {
        let dismissed: Vec<Waiter> = self
            .waiters
            .extract_if(.., |waiter| panes.contains(&waiter.pane))
            .collect();
        for waiter in dismissed {
            self.reply(waiter.stream, ending, text.to_owned());
        }
    }

    fn hello(&mut self, id: u64, stream: UnixStream, message: Message) {
        match message {
            Message::New {
                cols,
                rows,
                name,
                directory,
            } => match self.begin(name, directory, cols, rows) {
                Ok(index) => self.attach(id, stream, index, cols, rows),
                Err(reason) => self.reply(stream, Ending::Refused, reason),
            },
            Message::Attach { cols, rows, name } => {
                let index = if name.is_empty() {
                    self.sessions
                        .iter()
                        .enumerate()
                        .max_by_key(|(_, session)| (session.client.is_none(), session.used))
                        .map(|(index, _)| index)
                } else {
                    self.index(&name)
                };
                match index {
                    Some(index) => self.attach(id, stream, index, cols, rows),
                    None if name.is_empty() => {
                        self.reply(stream, Ending::Refused, "no session runs".to_owned());
                    }
                    None => self.reply(stream, Ending::Refused, missing(&name)),
                }
            }
            Message::List => {
                let mut text = String::new();
                for session in &self.sessions {
                    let _ = writeln!(
                        text,
                        "{}: {} {}{}",
                        session.name,
                        session.windows.len(),
                        if session.windows.len() == 1 {
                            "window"
                        } else {
                            "windows"
                        },
                        if session.client.is_some() {
                            " (attached)"
                        } else {
                            ""
                        }
                    );
                }
                self.reply(stream, Ending::Answered, text);
            }
            Message::Kill { name } => match self.index(&name) {
                Some(index) => {
                    self.kill(index);
                    self.reply(stream, Ending::Answered, String::new());
                }
                None => self.reply(stream, Ending::Refused, missing(&name)),
            },
            Message::Open {
                cols,
                rows,
                name,
                directory,
                input,
            } => match self.begin(name, directory, cols, rows) {
                Ok(index) => {
                    let name = self.sessions[index].name.clone();
                    if let Ok((_, pane)) = self.reach(&name)
                        && !input.is_empty()
                    {
                        pane.enter(input);
                    }
                    self.reply(stream, Ending::Answered, name);
                }
                Err(reason) => self.reply(stream, Ending::Refused, reason),
            },
            Message::Read { name, take } => match self.text(&name, take) {
                Ok(text) => {
                    let mut bytes = encode(text.as_bytes());
                    bytes.extend(wire::encode(&Message::End {
                        ending: Ending::Answered,
                        text: String::new(),
                    }));
                    self.respond(stream, bytes);
                }
                Err(reason) => self.reply(stream, Ending::Refused, reason),
            },
            Message::Send { name, bytes } => {
                let sent = self.reach(&name).map(|(_, pane)| pane.enter(bytes));
                match sent {
                    Ok(()) => self.reply(stream, Ending::Answered, String::new()),
                    Err(reason) => self.reply(stream, Ending::Refused, reason),
                }
            }
            Message::Wait { name, timeout } => {
                let found = self.reach(&name).map(|(id, pane)| (id, pane.watch()));
                match found {
                    Ok((pane, watch)) => {
                        self.waiters.push(Waiter {
                            client: id,
                            stream,
                            pane,
                            watch,
                            deadline: timeout.and_then(|timeout| {
                                Instant::now().checked_add(Duration::from_millis(timeout))
                            }),
                        });
                        self.check();
                    }
                    Err(reason) => self.reply(stream, Ending::Refused, reason),
                }
            }
            _ => {
                let _ = stream.shutdown(Shutdown::Both);
            }
        }
    }

    fn kill(&mut self, index: usize) {
        let session = self.sessions.remove(index);
        let text = format!("session {} was killed", session.name);
        let panes: Vec<u32> = session
            .windows
            .iter()
            .flat_map(|window| window.layout.panes())
            .collect();
        for pane in panes.iter().filter_map(|pane| self.panes.get(pane)) {
            pane.hangup();
        }
        self.dismiss(&panes, Ending::Refused, &text);
        if let Some(client) = session.client {
            self.end(client, Ending::Exited, text);
        }
    }

    fn attach(&mut self, id: u64, stream: UnixStream, index: usize, cols: u16, rows: u16) {
        if let Some(old) = self.sessions[index].client {
            let name = self.sessions[index].name.clone();
            self.end(
                old,
                Ending::Detached,
                format!("detached from session {name}"),
            );
        }
        let Ok(writer) = stream.try_clone() else {
            return;
        };
        let (sender, inbox) = mpsc::sync_channel(SENDS);
        let delivering = thread::Builder::new()
            .name("dartel-mux-send".into())
            .spawn(move || deliver(&writer, &inbox));
        if delivering.is_err() {
            return;
        }
        self.keep(delivering);
        let used = self.tick();
        let session = &mut self.sessions[index];
        session.client = Some(id);
        session.used = used;
        session.cols = cols;
        session.rows = rows;
        let name = session.name.clone();
        self.clients.insert(
            id,
            Client {
                session: name,
                sender,
                stream,
                painter: Painter::default(),
                keys: Keys::default(),
                grip: None,
                dirty: true,
                alerts: Vec::new(),
            },
        );
        self.fit(index);
    }

    fn fit(&mut self, index: usize) {
        let Some(session) = self.sessions.get(index) else {
            return;
        };
        let area = area(session.cols, session.rows);
        for window in &session.windows {
            for (pane, rect) in window.layout.arrange(area, LIMITS).panes {
                if let Some(pane) = self.panes.get_mut(&pane) {
                    pane.resize(rect.cols, rect.lines);
                }
            }
        }
        if let Some(client) = session.client.and_then(|id| self.clients.get_mut(&id)) {
            client.dirty = true;
        }
    }

    fn resize(&mut self, id: u64, cols: u16, rows: u16) {
        let Some(index) = self
            .clients
            .get(&id)
            .and_then(|client| self.index(&client.session))
        else {
            return;
        };
        let session = &mut self.sessions[index];
        if session.client != Some(id) {
            return;
        }
        session.cols = cols;
        session.rows = rows;
        self.fit(index);
    }

    fn input(&mut self, id: u64, bytes: &[u8]) {
        let Some(client) = self.clients.get_mut(&id) else {
            return;
        };
        let commands = client.keys.feed(bytes);
        let typed = commands.is_empty()
            || commands
                .iter()
                .any(|command| !matches!(command, Command::Mouse(_)));
        client.dirty |= typed;
        let name = client.session.clone();
        let Some(index) = self.index(&name) else {
            return;
        };
        if typed {
            self.sessions[index].notice = None;
        }
        for command in commands {
            let Some(client) = self.clients.get_mut(&id) else {
                return;
            };
            if !matches!(command, Command::Send(_) | Command::Mouse(_)) {
                client.grip = None;
            }
            self.command(id, index, command);
        }
    }

    fn mouse(&mut self, id: u64, index: usize, mouse: Mouse) {
        let Some(client) = self.clients.get_mut(&id) else {
            return;
        };
        let session = &mut self.sessions[index];
        let area = area(session.cols, session.rows);
        let Some(window) = session.windows.get_mut(session.active) else {
            return;
        };
        let arrangement = window.layout.arrange(area, LIMITS);
        let under = arrangement.pane_at(mouse.x, mouse.y);
        let act = mouse.act();
        if act == Act::Press {
            client.grip = under.map(Grip::Pane).or_else(|| {
                arrangement
                    .border_at(mouse.x, mouse.y)
                    .filter(|_| mouse.left())
                    .map(Grip::Border)
            });
            if let Some(pane) = under.filter(|pane| *pane != window.active) {
                if client.keys.scrolling()
                    && let Some(left) = self.panes.get_mut(&window.active)
                {
                    left.term_mut().reset_display();
                    client.keys.leave();
                }
                window.active = pane;
                client.dirty = true;
            }
        }
        let target = match (act, client.grip) {
            (Act::Move | Act::Wheel(_), _) => under,
            (_, Some(Grip::Pane(pane))) => Some(pane),
            (Act::Drag, Some(Grip::Border(border))) => {
                let to = match arrangement.borders.get(border) {
                    Some((Side::Right, _)) => mouse.x,
                    _ => mouse.y,
                };
                if window.layout.shift(border, to, area, LIMITS) {
                    session.moved = true;
                    client.dirty = true;
                }
                None
            }
            _ => None,
        };
        if act == Act::Release {
            client.grip = None;
        }
        let Some(target) = target else {
            return;
        };
        let (Some(rect), Some(pane)) = (arrangement.rect(target), self.panes.get_mut(&target))
        else {
            return;
        };
        let modes = pane.term().modes();
        let reading = client.keys.scrolling() && target == window.active;
        match act {
            Act::Wheel(lines)
                if reading || !modes.contains(Modes::ALTERNATE) && !mouse.wanted(modes) =>
            {
                pane.term_mut().scroll_display(lines);
                client.dirty = true;
            }
            _ if reading => {}
            _ => {
                if let Some(bytes) = mouse.report(rect, modes).or_else(|| arrows(act, modes)) {
                    pane.send(bytes);
                }
            }
        }
    }

    fn nudge(&mut self, index: usize, direction: Direction, cells: u16) {
        let session = &mut self.sessions[index];
        let area = area(session.cols, session.rows);
        let Some(window) = session.windows.get_mut(session.active) else {
            return;
        };
        let arrangement = window.layout.arrange(area, LIMITS);
        let side = match direction {
            Direction::Left | Direction::Right => Side::Right,
            Direction::Up | Direction::Down => Side::Below,
        };
        let Some(border) = arrangement.edge(window.active, side) else {
            return;
        };
        let start = match side {
            Side::Right => arrangement.borders[border].1.x,
            Side::Below => arrangement.borders[border].1.y,
        };
        let to = match direction {
            Direction::Left | Direction::Up => start.saturating_sub(cells),
            Direction::Right | Direction::Down => start.saturating_add(cells),
        };
        if window.layout.shift(border, to, area, LIMITS) {
            session.moved = true;
        }
    }

    fn command(&mut self, id: u64, index: usize, command: Command) {
        let session = &mut self.sessions[index];
        let count = session.windows.len();
        let Some(window) = session.windows.get_mut(session.active) else {
            return;
        };
        let active = window.active;
        match command {
            Command::Send(bytes) => {
                if let Some(pane) = self.panes.get_mut(&active) {
                    if !FOCUS.contains(&bytes.as_slice()) {
                        pane.term_mut().reset_display();
                    }
                    pane.send(bytes);
                }
            }
            Command::Mouse(mouse) => self.mouse(id, index, mouse),
            Command::Resize(direction, cells) => self.nudge(index, direction, cells),
            Command::Detach => {
                let text = format!("detached from session {}", session.name);
                self.end(id, Ending::Detached, text);
            }
            Command::NewWindow => self.open(index, None),
            Command::NextWindow => session.active = (session.active + 1) % count,
            Command::PreviousWindow => session.active = (session.active + count - 1) % count,
            Command::Window(number) => {
                if number < count {
                    session.active = number;
                }
            }
            Command::Split(side) => self.open(index, Some(side)),
            Command::NextPane => {
                let panes = window.layout.panes();
                if let Some(position) = panes.iter().position(|pane| *pane == active) {
                    window.active = panes[(position + 1) % panes.len()];
                }
            }
            Command::Move(direction) => {
                if let Some(pane) = window
                    .layout
                    .arrange(area(session.cols, session.rows), LIMITS)
                    .neighbor(active, direction)
                {
                    window.active = pane;
                }
            }
            Command::ClosePane => {
                if let Some(pane) = self.panes.get(&active) {
                    pane.hangup();
                }
            }
            Command::Scroll(scroll) => {
                if let Some(pane) = self.panes.get_mut(&active) {
                    let term = pane.term_mut();
                    let page = isize::try_from(term.lines().saturating_sub(1).max(1)).unwrap_or(1);
                    match scroll {
                        Scroll::Lines(lines) => term.scroll_display(lines),
                        Scroll::Pages(pages) => term.scroll_display(pages.saturating_mul(page)),
                        Scroll::Top => term.scroll_display(isize::MAX),
                        Scroll::Bottom | Scroll::Leave => term.reset_display(),
                    }
                }
            }
        }
    }

    fn open(&mut self, index: usize, side: Option<Side>) {
        let directory = self.directory(index);
        let session = &self.sessions[index];
        let area = area(session.cols, session.rows);
        let Some(window) = session.windows.get(session.active) else {
            return;
        };
        let rect = match side {
            Some(side) => match window.layout.arrange(area, LIMITS).rect(window.active) {
                Some(rect) if rect.fits(side, LIMITS) => rect,
                _ => {
                    self.sessions[index].notice = Some("the pane is too small to split".to_owned());
                    return;
                }
            },
            None => area,
        };
        let opened = self.spawn(directory, rect.cols, rect.lines);
        let session = &mut self.sessions[index];
        match opened {
            Ok(pane) => {
                if let Some(side) = side {
                    if let Some(window) = session.windows.get_mut(session.active) {
                        let active = window.active;
                        window.layout.split(active, side, pane);
                        window.active = pane;
                    }
                } else {
                    session.windows.push(Window {
                        layout: Layout::Pane(pane),
                        active: pane,
                    });
                    session.active = session.windows.len() - 1;
                }
                self.fit(index);
            }
            Err(error) => session.notice = Some(format!("the shell cannot start: {error}")),
        }
    }

    fn output(&mut self, id: u32, bytes: &[u8]) {
        let Some(pane) = self.panes.get_mut(&id) else {
            return;
        };
        pane.feed(bytes);
        let term = pane.term_mut();
        let bell = term.take_bell();
        let copied = term.take_clipboard();
        let titled = term.take_title_change();
        let _ = term.take_progress_change();
        let Some((index, window)) = self.locate(id) else {
            return;
        };
        let session = &self.sessions[index];
        let Some(client) = session
            .client
            .and_then(|client| self.clients.get_mut(&client))
        else {
            return;
        };
        if bell {
            client.alerts.push(BELL);
        }
        if let Some(text) = copied {
            client.alerts.extend(clipboard(&text));
        }
        if window == session.active || titled || !client.alerts.is_empty() {
            client.dirty = true;
        }
    }

    fn exited(&mut self, id: u32, exit: Option<Exit>) {
        self.dismiss(&[id], Ending::Answered, &code_line(exit.map(exit_code)));
        if let Some(pane) = self.panes.remove(&id) {
            pane.reap();
        }
        let Some((index, number)) = self.locate(id) else {
            return;
        };
        let session = &mut self.sessions[index];
        let window = &mut session.windows[number];
        let current = number == session.active && window.active == id;
        if window.layout.remove(id) {
            if window.active == id {
                window.active = window.layout.panes().first().copied().unwrap_or(id);
            }
        } else {
            session.windows.remove(number);
            if number < session.active || session.active >= session.windows.len() {
                session.active = session.active.saturating_sub(1);
            }
        }
        let client = session.client;
        if session.windows.is_empty() {
            let session = self.sessions.remove(index);
            if let Some(client) = client {
                self.end(
                    client,
                    Ending::Exited,
                    format!("session {} exited", session.name),
                );
            }
            return;
        }
        if let Some(client) = client.and_then(|client| self.clients.get_mut(&client)) {
            client.grip = None;
            if current {
                client.keys.leave();
            }
        }
        self.fit(index);
    }

    fn draw(&mut self) {
        for index in 0..self.sessions.len() {
            if mem::take(&mut self.sessions[index].moved) {
                self.fit(index);
            }
        }
        for client in self.clients.values_mut() {
            if !client.dirty {
                continue;
            }
            let Some(session) = self
                .sessions
                .iter()
                .find(|session| session.name == client.session)
            else {
                continue;
            };
            let (frame, outer) = compose(session, &self.panes, client.keys.scrolling());
            let mut bytes = mem::take(&mut client.alerts);
            bytes.extend(client.painter.draw(frame, outer));
            match client.sender.try_send(encode(&bytes)) {
                Ok(()) | Err(TrySendError::Disconnected(_)) => client.dirty = false,
                Err(TrySendError::Full(_)) => client.painter.invalidate(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use dartel_term::Term;
    use dartel_vt::Parser;

    use super::*;

    fn modes(sequences: &[u8]) -> Modes {
        let mut term = Term::new(2, 10, 0);
        Parser::new().advance(&mut term, sequences);
        term.modes()
    }

    #[test]
    fn the_wheel_becomes_one_arrow_key_for_each_line() {
        let modes = modes(b"");
        assert_eq!(arrows(Act::Wheel(1), modes), Some(b"\x1b[A".to_vec()));
        assert_eq!(
            arrows(Act::Wheel(-2), modes),
            Some(b"\x1b[B\x1b[B".to_vec())
        );
    }

    #[test]
    fn the_wheel_follows_application_cursor_keys() {
        let modes = modes(b"\x1b[?1h");
        assert_eq!(arrows(Act::Wheel(1), modes), Some(b"\x1bOA".to_vec()));
        assert_eq!(arrows(Act::Wheel(-1), modes), Some(b"\x1bOB".to_vec()));
    }

    #[test]
    fn a_sideways_wheel_and_other_acts_are_no_arrow_keys() {
        let modes = modes(b"");
        assert_eq!(arrows(Act::Wheel(0), modes), None);
        assert_eq!(arrows(Act::Press, modes), None);
    }

    #[test]
    fn a_program_that_reads_the_mouse_or_refuses_arrow_keys_gets_none() {
        assert_eq!(arrows(Act::Wheel(1), modes(b"\x1b[?1000h")), None);
        assert_eq!(arrows(Act::Wheel(1), modes(b"\x1b[?1007l")), None);
    }
}
