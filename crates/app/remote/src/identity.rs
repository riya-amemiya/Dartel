use std::fmt;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::keys::{self, IDENTITY, Identity, read_identity, write_identity};
use crate::transport;

#[derive(Debug)]
pub enum Load {
    Read(keys::Error),
    Generate(transport::Error),
    Write(io::Error),
}

#[derive(Debug)]
pub enum Error {
    Read(PathBuf, keys::Error),
    Generate(transport::Error),
    Write(PathBuf, io::Error),
    Output(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Read(path, error) => write!(formatter, "{}: {error}", path.display()),
            Error::Generate(error) => {
                write!(formatter, "the identity could not be generated: {error}")
            }
            Error::Write(path, error) => {
                write!(
                    formatter,
                    "{} could not be written: {error}",
                    path.display()
                )
            }
            Error::Output(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for Error {}

pub fn load(directory: &Path) -> Result<Identity, Load> {
    match read_identity(directory).map_err(Load::Read)? {
        Some(identity) => Ok(identity),
        None => Identity::generate()
            .map_err(Load::Generate)
            .and_then(|identity| {
                write_identity(directory, &identity)
                    .map(|()| identity)
                    .map_err(Load::Write)
            }),
    }
}

pub fn show(directory: &Path, mut output: impl Write) -> Result<(), Error> {
    writeln!(
        output,
        "{}",
        load(directory)
            .map_err(|error| match error {
                Load::Read(error) => Error::Read(directory.join(IDENTITY), error),
                Load::Generate(error) => Error::Generate(error),
                Load::Write(error) => Error::Write(directory.join(IDENTITY), error),
            })?
            .public
    )
    .and_then(|()| output.flush())
    .map_err(Error::Output)
}
