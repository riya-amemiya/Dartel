use std::fmt;
use std::io::{self, ErrorKind, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use snow::error::InitStage;
use snow::{Builder, HandshakeState, StatelessTransportState};

use crate::keys::{Identity, PublicKey, SecretKey};

pub const PATTERN: &str = "Noise_XX_25519_ChaChaPoly_BLAKE2s";
pub const PROLOGUE: &[u8] = b"dartel-remote 1";
pub const DEADLINE: Duration = Duration::from_secs(10);
pub const ALIVE: Duration = Duration::from_secs(5);
pub const SILENCE: Duration = Duration::from_secs(15);
pub const MESSAGE: usize = 65535;
pub const TAG: usize = 16;
pub const PLAIN: usize = MESSAGE - TAG;

const KEY: usize = 32;
const FIRST: usize = KEY;
const SECOND: usize = KEY + KEY + TAG + TAG;
const THIRD: usize = KEY + TAG + TAG;
const VERDICT: usize = 1 + TAG;
const ACCEPTED: u8 = 1;
const REFUSED: u8 = 0;

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Noise(snow::Error),
    Timeout,
    Closed,
    Oversized(usize),
    Malformed,
    Unverified,
    Refused,
    Unauthorized(PublicKey),
    Truncated,
    Decrypt,
    Broken,
    Exhausted,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(error) => error.fmt(formatter),
            Error::Noise(error) => write!(formatter, "the Noise protocol failed: {error}"),
            Error::Timeout => formatter.write_str("the peer did not finish the handshake in time"),
            Error::Closed => formatter.write_str("the peer closed the connection during the handshake"),
            Error::Oversized(length) => write!(
                formatter,
                "the handshake message of {length} bytes is longer than its step"
            ),
            Error::Malformed => formatter.write_str("the peer sent a malformed handshake message"),
            Error::Unverified => formatter.write_str(
                "the handshake of the peer does not verify, so it speaks another version of the protocol or the bytes were changed",
            ),
            Error::Refused => formatter.write_str("the host does not authorize this key"),
            Error::Unauthorized(key) => write!(formatter, "the key {key} is not authorized"),
            Error::Truncated => formatter.write_str("the stream ended inside a message"),
            Error::Decrypt => formatter.write_str("a message does not decrypt"),
            Error::Broken => formatter.write_str("the channel failed before and cannot be used"),
            Error::Exhausted => formatter.write_str("the nonces of the channel are used up"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Error {
        Error::Io(error)
    }
}

impl From<snow::Error> for Error {
    fn from(error: snow::Error) -> Error {
        Error::Noise(error)
    }
}

impl From<Error> for io::Error {
    fn from(error: Error) -> io::Error {
        match error {
            Error::Io(error) => error,
            error => io::Error::new(ErrorKind::InvalidData, error),
        }
    }
}

fn key(bytes: &[u8]) -> Result<[u8; KEY], Error> {
    bytes
        .try_into()
        .map_err(|_| Error::Noise(InitStage::ValidateKeyLengths.into()))
}

impl Identity {
    pub fn generate() -> Result<Identity, Error> {
        let pair = Builder::new(PATTERN.parse()?).generate_keypair()?;
        Ok(Identity {
            secret: SecretKey(key(&pair.private)?),
            public: PublicKey(key(&pair.public)?),
        })
    }
}

fn left(end: Instant) -> io::Result<Duration> {
    end.checked_duration_since(Instant::now())
        .filter(|left| !left.is_zero())
        .ok_or_else(|| io::Error::from(ErrorKind::TimedOut))
}

fn fill(stream: &mut TcpStream, buffer: &mut [u8], end: Option<Instant>) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buffer.len() {
        if let Some(end) = end {
            stream.set_read_timeout(Some(left(end)?))?;
        }
        match stream.read(&mut buffer[filled..]) {
            Ok(0) => break,
            Ok(count) => filled += count,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(filled)
}

fn incoming(
    stream: &mut TcpStream,
    buffer: &mut [u8],
    end: Option<Instant>,
) -> Result<Option<usize>, Error> {
    let mut length = [0; 2];
    match fill(stream, &mut length, end)? {
        0 => return Ok(None),
        1 => return Err(Error::Truncated),
        _ => {}
    }
    let length = usize::from(u16::from_le_bytes(length));
    if length > buffer.len() {
        return Err(Error::Oversized(length));
    }
    if fill(stream, &mut buffer[..length], end)? < length {
        return Err(Error::Truncated);
    }
    Ok(Some(length))
}

fn framed(message: &mut [u8], length: usize) -> &[u8] {
    message[..2].copy_from_slice(&(length as u16).to_le_bytes());
    &message[..2 + length]
}

fn interrupted(error: io::Error) -> Error {
    match error.kind() {
        ErrorKind::WouldBlock | ErrorKind::TimedOut => Error::Timeout,
        ErrorKind::UnexpectedEof
        | ErrorKind::ConnectionReset
        | ErrorKind::ConnectionAborted
        | ErrorKind::BrokenPipe => Error::Closed,
        _ => Error::Io(error),
    }
}

fn exact(stream: &mut TcpStream, buffer: &mut [u8], end: Instant) -> Result<(), Error> {
    match incoming(stream, buffer, Some(end)) {
        Ok(Some(length)) if length == buffer.len() => Ok(()),
        Ok(Some(_)) => Err(Error::Malformed),
        Ok(None) | Err(Error::Truncated) => Err(Error::Closed),
        Err(Error::Io(error)) => Err(interrupted(error)),
        Err(error) => Err(error),
    }
}

fn outgoing(stream: &mut TcpStream, message: &[u8], end: Instant) -> Result<(), Error> {
    stream
        .set_write_timeout(Some(left(end).map_err(interrupted)?))
        .map_err(interrupted)?;
    stream.write_all(message).map_err(interrupted)
}

fn send(stream: &mut TcpStream, noise: &mut HandshakeState, end: Instant) -> Result<(), Error> {
    let mut message = [0; 2 + SECOND];
    let length = noise.write_message(&[], &mut message[2..])?;
    outgoing(stream, framed(&mut message, length), end)
}

fn receive(
    stream: &mut TcpStream,
    noise: &mut HandshakeState,
    size: usize,
    end: Instant,
) -> Result<(), Error> {
    let mut message = [0; SECOND];
    exact(stream, &mut message[..size], end)?;
    noise
        .read_message(&message[..size], &mut [])
        .map_err(|_| Error::Unverified)?;
    Ok(())
}

fn builder(secret: &SecretKey) -> Result<Builder<'_>, Error> {
    Ok(Builder::new(PATTERN.parse()?)
        .prologue(PROLOGUE)?
        .local_private_key(&secret.0)?)
}

fn remote(state: &StatelessTransportState) -> Result<PublicKey, Error> {
    state
        .get_remote_static()
        .and_then(|remote| remote.try_into().ok())
        .map(PublicKey)
        .ok_or(Error::Malformed)
}

fn verdict(
    stream: &mut TcpStream,
    state: &StatelessTransportState,
    end: Instant,
) -> Result<u8, Error> {
    let mut message = [0; VERDICT];
    exact(stream, &mut message, end)?;
    let mut verdict = [0];
    state
        .read_message(0, &message, &mut verdict)
        .map_err(|_| Error::Unverified)?;
    Ok(verdict[0])
}

pub fn connect(stream: TcpStream, identity: &Identity) -> Result<(Channel, PublicKey), Error> {
    connect_within(stream, identity, DEADLINE)
}

pub fn connect_within(
    mut stream: TcpStream,
    identity: &Identity,
    deadline: Duration,
) -> Result<(Channel, PublicKey), Error> {
    let end = Instant::now() + deadline;
    let mut noise = builder(&identity.secret)?.build_initiator()?;
    send(&mut stream, &mut noise, end)?;
    receive(&mut stream, &mut noise, SECOND, end)?;
    send(&mut stream, &mut noise, end)?;
    let state = noise.into_stateless_transport_mode()?;
    let host = remote(&state)?;
    match verdict(&mut stream, &state, end)? {
        ACCEPTED => Ok((Channel::open(stream, state, 0, 1)?, host)),
        REFUSED => Err(Error::Refused),
        _ => Err(Error::Malformed),
    }
}

pub fn accept(
    stream: TcpStream,
    identity: &Identity,
    allowed: impl FnOnce(&PublicKey) -> bool,
) -> Result<(Channel, PublicKey), Error> {
    accept_within(stream, identity, allowed, DEADLINE)
}

pub fn accept_within(
    mut stream: TcpStream,
    identity: &Identity,
    allowed: impl FnOnce(&PublicKey) -> bool,
    deadline: Duration,
) -> Result<(Channel, PublicKey), Error> {
    let end = Instant::now() + deadline;
    let mut noise = builder(&identity.secret)?.build_responder()?;
    receive(&mut stream, &mut noise, FIRST, end)?;
    send(&mut stream, &mut noise, end)?;
    receive(&mut stream, &mut noise, THIRD, end)?;
    let state = noise.into_stateless_transport_mode()?;
    let guest = remote(&state)?;
    let accepted = allowed(&guest);
    let mut message = [0; 2 + VERDICT];
    let length = state.write_message(
        0,
        &[if accepted { ACCEPTED } else { REFUSED }],
        &mut message[2..],
    )?;
    outgoing(&mut stream, framed(&mut message, length), end)?;
    if accepted {
        Ok((Channel::open(stream, state, 1, 0)?, guest))
    } else {
        Err(Error::Unauthorized(guest))
    }
}

struct Shared {
    state: StatelessTransportState,
    broken: AtomicBool,
}

impl Shared {
    fn usable(&self) -> Result<(), Error> {
        if self.broken.load(Ordering::Acquire) {
            Err(Error::Broken)
        } else {
            Ok(())
        }
    }

    fn fail(&self, error: Error) -> Error {
        self.broken.store(true, Ordering::Release);
        error
    }
}

pub struct Channel {
    reader: TcpStream,
    writer: TcpStream,
    shared: Arc<Shared>,
    sent: u64,
    received: u64,
}

pub struct Reader {
    stream: TcpStream,
    shared: Arc<Shared>,
    nonce: u64,
    message: Box<[u8]>,
    plain: Box<[u8]>,
    start: usize,
    end: usize,
}

pub struct Writer {
    stream: TcpStream,
    shared: Arc<Shared>,
    nonce: u64,
    pending: Vec<u8>,
    message: Box<[u8]>,
}

impl Channel {
    fn open(
        stream: TcpStream,
        state: StatelessTransportState,
        sent: u64,
        received: u64,
    ) -> Result<Channel, Error> {
        stream.set_read_timeout(None)?;
        stream.set_write_timeout(None)?;
        Ok(Channel {
            writer: stream.try_clone()?,
            reader: stream,
            shared: Arc::new(Shared {
                state,
                broken: AtomicBool::new(false),
            }),
            sent,
            received,
        })
    }

    #[must_use]
    pub fn split(self) -> (Reader, Writer) {
        (
            Reader {
                stream: self.reader,
                shared: Arc::clone(&self.shared),
                nonce: self.received,
                message: vec![0; MESSAGE].into_boxed_slice(),
                plain: vec![0; MESSAGE].into_boxed_slice(),
                start: 0,
                end: 0,
            },
            Writer {
                stream: self.writer,
                shared: self.shared,
                nonce: self.sent,
                pending: Vec::with_capacity(PLAIN),
                message: vec![0; 2 + MESSAGE].into_boxed_slice(),
            },
        )
    }
}

impl Reader {
    fn receive(&mut self) -> Result<bool, Error> {
        let Some(length) = incoming(&mut self.stream, &mut self.message, None)? else {
            return Ok(false);
        };
        if self.nonce == u64::MAX {
            return Err(Error::Exhausted);
        }
        self.end = self
            .shared
            .state
            .read_message(self.nonce, &self.message[..length], &mut self.plain)
            .map_err(|_| Error::Decrypt)?;
        self.start = 0;
        self.nonce += 1;
        Ok(true)
    }
}

impl Read for Reader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.shared.usable()?;
        if buffer.is_empty() {
            return Ok(0);
        }
        while self.start == self.end {
            if !self.receive().map_err(|error| self.shared.fail(error))? {
                return Ok(0);
            }
        }
        let count = buffer.len().min(self.end - self.start);
        buffer[..count].copy_from_slice(&self.plain[self.start..self.start + count]);
        self.start += count;
        Ok(count)
    }
}

impl Writer {
    fn send(&mut self) -> Result<(), Error> {
        if self.nonce == u64::MAX {
            return Err(Error::Exhausted);
        }
        let length =
            self.shared
                .state
                .write_message(self.nonce, &self.pending, &mut self.message[2..])?;
        self.nonce += 1;
        self.pending.clear();
        self.stream.write_all(framed(&mut self.message, length))?;
        Ok(())
    }

    pub fn shutdown(&mut self) -> io::Result<()> {
        self.flush()?;
        self.stream.shutdown(Shutdown::Write)
    }
}

impl Write for Writer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.shared.usable()?;
        if self.pending.len() == PLAIN {
            self.send().map_err(|error| self.shared.fail(error))?;
        }
        let count = bytes.len().min(PLAIN - self.pending.len());
        self.pending.extend_from_slice(&bytes[..count]);
        Ok(count)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.shared.usable()?;
        if !self.pending.is_empty() {
            self.send().map_err(|error| self.shared.fail(error))?;
        }
        self.stream.flush()
    }
}

impl fmt::Debug for Channel {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Channel").finish_non_exhaustive()
    }
}

impl fmt::Debug for Reader {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Reader").finish_non_exhaustive()
    }
}

impl fmt::Debug for Writer {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Writer").finish_non_exhaustive()
    }
}
