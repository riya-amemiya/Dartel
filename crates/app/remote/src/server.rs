use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Write};
use std::mem;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use dartel_pty::{Exit, Foreground, Leader, Pty, Size, Starter};
use dartel_term::Term;
use dartel_vt::Parser;

use crate::frame::{self, Entry, Frame, LIMIT};
use crate::keys::{Authorized, Identity, PublicKey};
use crate::transport::{self, Channel, Writer};

pub const HANDSHAKES: usize = 16;

const READ_BUFFER: usize = 65514;

#[derive(Clone, Debug)]
pub struct Settings {
    pub authorized: PathBuf,
    pub scrollback: usize,
    pub shell: Option<PathBuf>,
    pub starter: Starter,
    pub handshakes: usize,
    pub alive: Duration,
    pub silence: Duration,
}

pub struct Server {
    listener: TcpListener,
    host: Arc<Host>,
}

#[derive(Clone, Debug)]
pub struct Stopper {
    stopped: Arc<AtomicBool>,
    address: SocketAddr,
}

struct Host {
    identity: Identity,
    settings: Settings,
    stopped: Arc<AtomicBool>,
    pending: AtomicUsize,
    connections: AtomicU64,
    table: Arc<Mutex<Table>>,
    streams: Mutex<HashMap<u64, TcpStream>>,
}

#[derive(Default)]
struct Table {
    next: u64,
    closed: bool,
    sessions: BTreeMap<u64, Arc<Session>>,
}

struct Session {
    id: u64,
    pty: Mutex<Pty>,
    foreground: Foreground,
    input: Sender<Vec<u8>>,
    screen: Mutex<Screen>,
}

struct Screen {
    term: Term,
    guest: Option<Arc<Link>>,
    ended: bool,
}

struct Link {
    id: u64,
    writer: Mutex<Writer>,
    stream: TcpStream,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn size(cols: u16, rows: u16) -> Size {
    Size {
        lines: rows,
        cols,
        width: 0,
        height: 0,
    }
}

fn loopback(address: SocketAddr) -> SocketAddr {
    match address.ip() {
        IpAddr::V4(ip) if ip.is_unspecified() => (Ipv4Addr::LOCALHOST, address.port()).into(),
        IpAddr::V6(ip) if ip.is_unspecified() => (Ipv6Addr::LOCALHOST, address.port()).into(),
        _ => address,
    }
}

fn status(exit: Option<Exit>) -> i32 {
    match exit {
        Some(Exit::Code(code)) => code,
        Some(Exit::Signal(signal)) => 128 + signal,
        None => -1,
    }
}

impl Server {
    #[must_use]
    pub fn new(listener: TcpListener, identity: Identity, settings: Settings) -> Server {
        Server {
            listener,
            host: Arc::new(Host {
                identity,
                settings,
                stopped: Arc::new(AtomicBool::new(false)),
                pending: AtomicUsize::new(0),
                connections: AtomicU64::new(0),
                table: Arc::default(),
                streams: Mutex::default(),
            }),
        }
    }

    pub fn stopper(&self) -> io::Result<Stopper> {
        Ok(Stopper {
            stopped: Arc::clone(&self.host.stopped),
            address: loopback(self.listener.local_addr()?),
        })
    }

    pub fn run(self) -> io::Result<()> {
        self.host.settings.starter.prepare_first();
        let result = self.serve();
        self.host.shutdown();
        result
    }

    fn serve(&self) -> io::Result<()> {
        for stream in self.listener.incoming() {
            if self.host.stopped.load(Ordering::Acquire) {
                break;
            }
            match stream {
                Ok(stream) => self.admit(stream),
                Err(error)
                    if matches!(
                        error.kind(),
                        ErrorKind::Interrupted
                            | ErrorKind::ConnectionAborted
                            | ErrorKind::ConnectionReset
                    ) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    fn admit(&self, stream: TcpStream) {
        let host = &self.host;
        if host.pending.fetch_add(1, Ordering::AcqRel) >= host.settings.handshakes {
            host.pending.fetch_sub(1, Ordering::AcqRel);
            return;
        }
        let id = host.connections.fetch_add(1, Ordering::Relaxed);
        let Ok(spare) = stream.try_clone() else {
            host.pending.fetch_sub(1, Ordering::AcqRel);
            return;
        };
        lock(&host.streams).insert(id, spare);
        let started = thread::Builder::new().name("dartel-remote".into()).spawn({
            let host = Arc::clone(host);
            move || host.connection(id, stream)
        });
        if started.is_err() {
            lock(&host.streams).remove(&id);
            host.pending.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

impl Stopper {
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
        let _ = TcpStream::connect(self.address);
    }
}

impl Host {
    fn allows(&self, key: &PublicKey) -> bool {
        fs::read_to_string(&self.settings.authorized)
            .ok()
            .and_then(|text| Authorized::parse(&text).ok())
            .is_some_and(|authorized| authorized.contains(key))
    }

    fn connection(&self, id: u64, stream: TcpStream) {
        let accepted = transport::accept(stream, &self.identity, |key| self.allows(key));
        self.pending.fetch_sub(1, Ordering::AcqRel);
        let spare = lock(&self.streams).get(&id).map(TcpStream::try_clone);
        if let (Ok((channel, _)), Some(Ok(spare))) = (accepted, spare) {
            self.converse(id, channel, spare);
        }
        if let Some(stream) = lock(&self.streams).remove(&id) {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }

    fn converse(&self, id: u64, channel: Channel, stream: TcpStream) {
        let silence = Some(self.settings.silence);
        if stream
            .set_read_timeout(silence)
            .and_then(|()| stream.set_write_timeout(silence))
            .is_err()
        {
            return;
        }
        let (mut reader, writer) = channel.split();
        let link = Arc::new(Link {
            id,
            writer: Mutex::new(writer),
            stream,
        });
        let (_beat, quiet) = mpsc::channel::<()>();
        let keeper = thread::Builder::new()
            .name("dartel-remote-alive".into())
            .spawn({
                let link = Arc::clone(&link);
                let alive = self.settings.alive;
                move || link.keep(&quiet, alive)
            });
        if keeper.is_ok() {
            let mut current = None;
            while let Ok(request) = frame::read(&mut reader) {
                if self.handle(&link, &mut current, request).is_err() {
                    break;
                }
            }
            release(&mut current, &link);
        }
        link.close();
    }

    fn handle(
        &self,
        link: &Arc<Link>,
        current: &mut Option<Arc<Session>>,
        request: Frame,
    ) -> Result<(), frame::Error> {
        match request {
            Frame::List => link.send(&Frame::Sessions(self.entries())),
            Frame::Open { cols, rows } => {
                release(current, link);
                match self.open(size(cols, rows)) {
                    Ok(session) => attach(current, link, session, size(cols, rows)),
                    Err(error) => link.send(&Frame::Error(format!(
                        "the shell of a new session does not start: {error}"
                    ))),
                }
            }
            Frame::Attach { id, cols, rows } => {
                release(current, link);
                match self.find(id) {
                    Some(session) => attach(current, link, session, size(cols, rows)),
                    None => link.send(&missing(id)),
                }
            }
            Frame::Input(bytes) => {
                if let Some(session) = current {
                    let _ = session.input.send(bytes);
                }
                Ok(())
            }
            Frame::Resize { cols, rows } => {
                if let Some(session) = current {
                    session.resize(size(cols, rows));
                }
                Ok(())
            }
            Frame::Detach => {
                release(current, link);
                Ok(())
            }
            Frame::Alive => Ok(()),
            Frame::Kill { id } => match self.find(id) {
                Some(session) => {
                    session.hangup();
                    Ok(())
                }
                None => link.send(&missing(id)),
            },
            Frame::Sessions(_)
            | Frame::Attached { .. }
            | Frame::Snapshot(_)
            | Frame::Output(_)
            | Frame::Exit { .. }
            | Frame::Error(_) => link.send(&Frame::Error(
                "the host takes no frame that the host sends".to_owned(),
            )),
        }
    }

    fn entries(&self) -> Vec<Entry> {
        lock(&self.table)
            .sessions
            .values()
            .map(|session| session.entry())
            .collect()
    }

    fn find(&self, id: u64) -> Option<Arc<Session>> {
        lock(&self.table).sessions.get(&id).cloned()
    }

    fn open(&self, size: Size) -> io::Result<Arc<Session>> {
        let mut table = lock(&self.table);
        if table.closed {
            return Err(io::Error::other("the host is stopping"));
        }
        table.next += 1;
        let session = Session::spawn(table.next, size, &self.settings, &self.table)?;
        table.sessions.insert(session.id, Arc::clone(&session));
        Ok(session)
    }

    fn shutdown(&self) {
        let sessions = {
            let mut table = lock(&self.table);
            table.closed = true;
            mem::take(&mut table.sessions)
        };
        for stream in lock(&self.streams).values() {
            let _ = stream.shutdown(Shutdown::Both);
        }
        for session in sessions.values() {
            session.hangup();
        }
    }
}

fn missing(id: u64) -> Frame {
    Frame::Error(format!("no session has the id {id}"))
}

fn release(current: &mut Option<Arc<Session>>, link: &Link) {
    if let Some(session) = current.take() {
        session.release(link);
    }
}

fn attach(
    current: &mut Option<Arc<Session>>,
    link: &Arc<Link>,
    session: Arc<Session>,
    size: Size,
) -> Result<(), frame::Error> {
    if session.attach(link, size)? {
        *current = Some(session);
    }
    Ok(())
}

impl Link {
    fn send(&self, frame: &Frame) -> Result<(), frame::Error> {
        frame::write(&mut *lock(&self.writer), frame)
    }

    fn close(&self) {
        let _ = self.stream.shutdown(Shutdown::Both);
    }

    fn keep(&self, quiet: &Receiver<()>, alive: Duration) {
        while let Err(RecvTimeoutError::Timeout) = quiet.recv_timeout(alive) {
            if self.send(&Frame::Alive).is_err() {
                self.close();
                break;
            }
        }
    }
}

impl Session {
    fn spawn(
        id: u64,
        size: Size,
        settings: &Settings,
        table: &Arc<Mutex<Table>>,
    ) -> io::Result<Arc<Session>> {
        let program = match &settings.shell {
            Some(shell) => settings
                .starter
                .program(shell.as_os_str(), None, None, id, None, None),
            None => settings.starter.login_shell(None, None, id, None, None),
        };
        let pty = Pty::spawn(&program, size)?;
        settings.starter.prepare_next();
        let parts = pty
            .writer()
            .and_then(|writer| Ok((writer, pty.reader()?, pty.foreground()?)));
        let (mut writer, reader, foreground) = match parts {
            Ok(parts) => parts,
            Err(error) => {
                let _ = pty.hangup();
                return Err(error);
            }
        };
        let leader = pty.leader();
        let mut term = Term::new(
            usize::from(size.lines),
            usize::from(size.cols),
            settings.scrollback,
        );
        term.set_clipboard_read(false);
        let (input, pending) = mpsc::channel::<Vec<u8>>();
        let session = Arc::new(Session {
            id,
            pty: Mutex::new(pty),
            foreground,
            input,
            screen: Mutex::new(Screen {
                term,
                guest: None,
                ended: false,
            }),
        });
        let started = thread::Builder::new()
            .name("dartel-remote-write".into())
            .spawn(move || {
                for bytes in pending {
                    if writer.write_all(&bytes).is_err() {
                        break;
                    }
                }
            })
            .and_then(|_| {
                thread::Builder::new()
                    .name("dartel-remote-read".into())
                    .spawn({
                        let session = Arc::clone(&session);
                        let table = Arc::clone(table);
                        move || session.pump(reader, leader, &table)
                    })
            });
        match started {
            Ok(_) => Ok(session),
            Err(error) => {
                session.hangup();
                Err(error)
            }
        }
    }

    fn pump(&self, mut reader: File, leader: Leader, table: &Mutex<Table>) {
        let mut parser = Parser::new();
        let mut buffer = vec![0; READ_BUFFER];
        loop {
            let count = match reader.read(&mut buffer) {
                Ok(0) => break,
                Ok(count) => count,
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(_) => break,
            };
            let mut screen = lock(&self.screen);
            parser.advance(&mut screen.term, &buffer[..count]);
            let _ = screen.term.take_clipboard();
            let reply = screen.term.take_reply();
            if let Some(link) = screen.guest.clone() {
                let mut writer = lock(&link.writer);
                drop(screen);
                if frame::write(&mut *writer, &Frame::Output(buffer[..count].to_vec())).is_err() {
                    drop(writer);
                    self.release(&link);
                    link.close();
                }
            } else {
                drop(screen);
                if !reply.is_empty() {
                    let _ = self.input.send(reply);
                }
            }
        }
        let status = status(leader.wait());
        lock(table).sessions.remove(&self.id);
        let guest = {
            let mut screen = lock(&self.screen);
            screen.ended = true;
            screen.guest.take()
        };
        if let Some(link) = guest {
            let _ = link.send(&Frame::Exit { status });
        }
        let _ = lock(&self.pty).wait();
    }

    fn attach(&self, link: &Arc<Link>, size: Size) -> Result<bool, frame::Error> {
        let mut screen = lock(&self.screen);
        if screen.ended {
            link.send(&missing(self.id))?;
            return Ok(false);
        }
        if screen.guest.is_some() {
            link.send(&Frame::Error(format!(
                "the session {} already has a guest",
                self.id
            )))?;
            return Ok(false);
        }
        self.resize_locked(&mut screen, size);
        let snapshot = screen.term.snapshot();
        if snapshot.len() > LIMIT as usize {
            link.send(&Frame::Error(format!(
                "the snapshot of the session {} is longer than {LIMIT} bytes",
                self.id
            )))?;
            return Ok(false);
        }
        link.send(&Frame::Attached { id: self.id })?;
        link.send(&Frame::Snapshot(snapshot))?;
        screen.guest = Some(Arc::clone(link));
        Ok(true)
    }

    fn release(&self, link: &Link) {
        let mut screen = lock(&self.screen);
        if screen
            .guest
            .as_ref()
            .is_some_and(|guest| guest.id == link.id)
        {
            screen.guest = None;
        }
    }

    fn resize(&self, size: Size) {
        self.resize_locked(&mut lock(&self.screen), size);
    }

    fn resize_locked(&self, screen: &mut Screen, size: Size) {
        screen
            .term
            .resize(usize::from(size.lines), usize::from(size.cols));
        let _ = lock(&self.pty).resize(size);
    }

    fn hangup(&self) {
        let _ = lock(&self.pty).hangup();
    }

    fn entry(&self) -> Entry {
        let screen = lock(&self.screen);
        Entry {
            id: self.id,
            title: screen.term.title().to_owned(),
            attached: screen.guest.is_some(),
            running: screen.term.running() || self.foreground.busy(),
        }
    }
}
