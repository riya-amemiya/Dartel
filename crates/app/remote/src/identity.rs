use std::fmt;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::keys::{self, IDENTITY, Identity, read_identity, write_identity};
use crate::transport;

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

fn identity(directory: &Path) -> Result<Identity, Error> {
    match read_identity(directory).map_err(|error| Error::Read(directory.join(IDENTITY), error))? {
        Some(identity) => Ok(identity),
        None => Identity::generate()
            .map_err(Error::Generate)
            .and_then(|identity| {
                write_identity(directory, &identity)
                    .map(|()| identity)
                    .map_err(|error| Error::Write(directory.join(IDENTITY), error))
            }),
    }
}

pub fn show(directory: &Path, mut output: impl Write) -> Result<(), Error> {
    writeln!(output, "{}", identity(directory)?.public)
        .and_then(|()| output.flush())
        .map_err(Error::Output)
}
