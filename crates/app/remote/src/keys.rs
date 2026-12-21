use std::fmt;
use std::fs::{self, DirBuilder, OpenOptions, Permissions};
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::process;
use std::str::FromStr;

pub const IDENTITY: &str = "identity.key";
pub const AUTHORIZED: &str = "authorized-keys.txt";
pub const KNOWN: &str = "known-hosts.txt";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PublicKey(pub [u8; 32]);

#[derive(Clone, PartialEq, Eq)]
pub struct SecretKey(pub [u8; 32]);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Base64,
    Length(usize),
    Missing,
    Extra,
}

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Line { line: usize, reason: Reason },
    Duplicate(PublicKey),
    Remembered(String),
    Host(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    pub secret: SecretKey,
    pub public: PublicKey,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Guest {
    pub key: PublicKey,
    pub comment: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Authorized {
    pub guests: Vec<Guest>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Host {
    pub name: String,
    pub key: PublicKey,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Known {
    pub hosts: Vec<Host>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lookup {
    Unknown,
    Same,
    Changed(PublicKey),
}

impl fmt::Display for Reason {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Reason::Base64 => formatter.write_str("the key is not base64"),
            Reason::Length(length) => {
                write!(formatter, "the key holds {length} bytes instead of 32")
            }
            Reason::Missing => formatter.write_str("the key is missing"),
            Reason::Extra => formatter.write_str("unexpected text follows the key"),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(error) => error.fmt(formatter),
            Error::Line { line, reason } => write!(formatter, "line {line}: {reason}"),
            Error::Duplicate(key) => write!(formatter, "the key {key} is already authorized"),
            Error::Remembered(host) => write!(formatter, "the host {host} is already known"),
            Error::Host(host) => write!(
                formatter,
                "the host {host:?} is empty or holds a space or a control character"
            ),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Error {
        Error::Io(error)
    }
}

fn key(text: &str) -> Result<[u8; 32], Reason> {
    let bytes = hc_internal::base64::decode(text.as_bytes()).map_err(|_| Reason::Base64)?;
    <[u8; 32]>::try_from(bytes.as_slice()).map_err(|_| Reason::Length(bytes.len()))
}

fn encoded(bytes: &[u8; 32]) -> String {
    hc_internal::base64::encode(bytes)
        .into_iter()
        .map(char::from)
        .collect()
}

fn at(line: usize) -> impl Fn(Reason) -> Error {
    move |reason| Error::Line { line, reason }
}

fn lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.lines()
        .enumerate()
        .map(|(index, line)| (index + 1, line.trim()))
        .filter(|(_, line)| !line.is_empty() && !line.starts_with('#'))
}

impl fmt::Display for PublicKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&encoded(&self.0))
    }
}

impl FromStr for PublicKey {
    type Err = Reason;

    fn from_str(text: &str) -> Result<PublicKey, Reason> {
        key(text).map(PublicKey)
    }
}

impl fmt::Debug for SecretKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SecretKey(..)")
    }
}

impl FromStr for SecretKey {
    type Err = Reason;

    fn from_str(text: &str) -> Result<SecretKey, Reason> {
        key(text).map(SecretKey)
    }
}

impl Identity {
    pub fn parse(text: &str) -> Result<Identity, Error> {
        match lines(text).collect::<Vec<_>>().as_slice() {
            [(first, secret), (second, public)] => Ok(Identity {
                secret: secret.parse().map_err(at(*first))?,
                public: public.parse().map_err(at(*second))?,
            }),
            [_, _, (line, _), ..] => Err(at(*line)(Reason::Extra)),
            _ => Err(at(text.lines().count() + 1)(Reason::Missing)),
        }
    }

    #[must_use]
    pub fn text(&self) -> String {
        format!("{}\n{}\n", encoded(&self.secret.0), self.public)
    }
}

impl Authorized {
    pub fn parse(text: &str) -> Result<Authorized, Error> {
        Ok(Authorized {
            guests: lines(text)
                .map(|(line, entry)| {
                    let (key, comment) =
                        entry.split_once(char::is_whitespace).unwrap_or((entry, ""));
                    Ok(Guest {
                        key: key.parse().map_err(at(line))?,
                        comment: comment.trim().to_owned(),
                    })
                })
                .collect::<Result<_, Error>>()?,
        })
    }

    #[must_use]
    pub fn contains(&self, key: &PublicKey) -> bool {
        self.guests.iter().any(|guest| guest.key == *key)
    }
}

impl Known {
    pub fn parse(text: &str) -> Result<Known, Error> {
        Ok(Known {
            hosts: lines(text)
                .map(
                    |(line, entry)| match entry.split_whitespace().collect::<Vec<_>>()[..] {
                        [name, key] => Ok(Host {
                            name: name.to_owned(),
                            key: key.parse().map_err(at(line))?,
                        }),
                        [_] => Err(at(line)(Reason::Missing)),
                        _ => Err(at(line)(Reason::Extra)),
                    },
                )
                .collect::<Result<_, Error>>()?,
        })
    }

    #[must_use]
    pub fn lookup(&self, host: &str, key: &PublicKey) -> Lookup {
        match self.hosts.iter().find(|entry| entry.name == host) {
            None => Lookup::Unknown,
            Some(entry) if entry.key == *key => Lookup::Same,
            Some(entry) => Lookup::Changed(entry.key),
        }
    }
}

fn contents(path: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn synced(path: &Path, contents: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    file.set_permissions(Permissions::from_mode(0o600))?;
    file.write_all(contents)?;
    file.sync_all()
}

fn replace(path: &Path, contents: &[u8]) -> io::Result<()> {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.tmp", process::id()));
    let temporary = path.with_file_name(name);
    let result = synced(&temporary, contents).and_then(|()| fs::rename(&temporary, path));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn store(directory: &Path, name: &str, contents: &[u8]) -> io::Result<()> {
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(directory)?;
    replace(&directory.join(name), contents)
}

fn appended(text: &str, line: &str) -> String {
    if text.is_empty() || text.ends_with('\n') {
        format!("{text}{line}\n")
    } else {
        format!("{text}\n{line}\n")
    }
}

pub fn read_identity(directory: &Path) -> Result<Option<Identity>, Error> {
    contents(&directory.join(IDENTITY))?
        .map(|text| Identity::parse(&text))
        .transpose()
}

pub fn write_identity(directory: &Path, identity: &Identity) -> io::Result<()> {
    store(directory, IDENTITY, identity.text().as_bytes())
}

pub fn read_authorized(directory: &Path) -> Result<Authorized, Error> {
    Authorized::parse(&contents(&directory.join(AUTHORIZED))?.unwrap_or_default())
}

pub fn authorize(directory: &Path, key: &PublicKey, comment: &str) -> Result<(), Error> {
    let text = contents(&directory.join(AUTHORIZED))?.unwrap_or_default();
    if Authorized::parse(&text)?.contains(key) {
        return Err(Error::Duplicate(*key));
    }
    let comment: String = comment
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let line = match comment.trim() {
        "" => key.to_string(),
        comment => format!("{key} {comment}"),
    };
    Ok(store(
        directory,
        AUTHORIZED,
        appended(&text, &line).as_bytes(),
    )?)
}

pub fn read_known(directory: &Path) -> Result<Known, Error> {
    Known::parse(&contents(&directory.join(KNOWN))?.unwrap_or_default())
}

pub fn remember(directory: &Path, host: &str, key: &PublicKey) -> Result<(), Error> {
    if host.is_empty()
        || host.starts_with('#')
        || host.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(Error::Host(host.to_owned()));
    }
    let text = contents(&directory.join(KNOWN))?.unwrap_or_default();
    if Known::parse(&text)?
        .hosts
        .iter()
        .any(|entry| entry.name == host)
    {
        return Err(Error::Remembered(host.to_owned()));
    }
    Ok(store(
        directory,
        KNOWN,
        appended(&text, &format!("{host} {key}")).as_bytes(),
    )?)
}
