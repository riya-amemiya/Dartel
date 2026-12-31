use std::env;
use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::toml;
use crate::{Config, Parsed};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for LineError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for LineError {}

impl From<toml::Error> for LineError {
    fn from(error: toml::Error) -> LineError {
        LineError {
            line: error.line(),
            message: error.message().to_owned(),
        }
    }
}

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Toml(Vec<LineError>),
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(error) => error.fmt(formatter),
            Error::Toml(errors) => {
                for (index, error) in errors.iter().enumerate() {
                    if index > 0 {
                        formatter.write_str("; ")?;
                    }
                    error.fmt(formatter)?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Error {
        Error::Io(error)
    }
}

impl From<Vec<LineError>> for Error {
    fn from(errors: Vec<LineError>) -> Error {
        Error::Toml(errors)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Locations {
    pub file: PathBuf,
    pub state: PathBuf,
}

impl Locations {
    #[must_use]
    pub fn resolve(
        home: Option<OsString>,
        config_home: Option<OsString>,
        state_home: Option<OsString>,
    ) -> Option<Locations> {
        let home = home.filter(|home| !home.is_empty()).map(PathBuf::from);
        let base = |explicit: Option<OsString>, fallback: &str| {
            explicit
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .or_else(|| home.as_ref().map(|home| home.join(fallback)))
        };
        Some(Locations {
            file: base(config_home, ".config")?.join("dartel/dartel.toml"),
            state: base(state_home, ".local/state")?.join("dartel/settings.bin"),
        })
    }

    #[must_use]
    pub fn from_env() -> Option<Locations> {
        Locations::resolve(
            env::var_os("HOME"),
            env::var_os("XDG_CONFIG_HOME"),
            env::var_os("XDG_STATE_HOME"),
        )
    }
}

#[must_use]
pub fn expand(text: &str, home: Option<&Path>) -> PathBuf {
    match (text.strip_prefix('~'), home) {
        (Some(""), Some(home)) => home.to_path_buf(),
        (Some(rest), Some(home)) if rest.starts_with('/') => home.join(&rest[1..]),
        _ => PathBuf::from(text),
    }
}

fn write(path: &Path, contents: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, contents)
}

fn synced(path: &Path, contents: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = fs::File::create(path)?;
    io::Write::write_all(&mut file, contents)?;
    file.sync_all()
}

fn replace(path: &Path, contents: &[u8]) -> io::Result<()> {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.tmp", std::process::id()));
    let temporary = path.with_file_name(name);
    let result = synced(&temporary, contents).and_then(|()| fs::rename(&temporary, path));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

#[must_use]
pub fn active(state: &Path) -> Config {
    let bytes = fs::read(state).unwrap_or_default();
    let config = Config::decode(&bytes);
    if let Some(config) = &config
        && crate::state::outdated(&bytes)
    {
        let _ = keep(config, state);
    }
    config.unwrap_or_default()
}

pub fn save(config: &Config, file: &Path) -> io::Result<()> {
    write(file, config.to_toml().as_bytes())
}

pub fn keep(config: &Config, state: &Path) -> io::Result<()> {
    replace(state, &config.encode())
}

pub fn read(file: &Path) -> Result<Parsed, Error> {
    Ok(Config::from_toml(&fs::read_to_string(file)?)?)
}

pub fn load(file: &Path, state: &Path) -> Result<Parsed, Error> {
    let parsed = read(file)?;
    keep(&parsed.config, state)?;
    Ok(parsed)
}
