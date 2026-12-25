use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process;
use std::thread;
use std::time::{Duration, Instant};

use hc_internal::base64;

use crate::{Error, Window, Wire, compose};

pub const WORTHWHILE: usize = 64 << 10;
pub const SMALLEST: usize = 16 << 10;
pub const PATIENCE: Duration = Duration::from_millis(200);
const TICK: Duration = Duration::from_micros(100);

#[derive(Debug)]
enum Probe {
    Unsent,
    Sent(PathBuf, Instant),
    Taken(bool),
}

#[derive(Debug)]
pub struct Spool<W> {
    directory: PathBuf,
    terminal: W,
    bytes: Vec<u8>,
    count: u32,
    probe: Probe,
}

fn gone(path: &Path) -> bool {
    fs::symlink_metadata(path).is_err_and(|error| error.kind() == ErrorKind::NotFound)
}

fn point(bytes: &mut Vec<u8>, keys: &str, path: &Path) {
    let _ = write!(bytes, "\x1b_G{keys},t=t;");
    bytes.extend_from_slice(&base64::encode(path.as_os_str().as_bytes()));
    bytes.extend_from_slice(b"\x1b\\");
}

impl<W: Write> Spool<W> {
    #[must_use]
    pub fn new(directory: PathBuf, terminal: W) -> Spool<W> {
        Spool {
            directory,
            terminal,
            bytes: Vec::new(),
            count: 0,
            probe: Probe::Unsent,
        }
    }

    pub fn show(&mut self, data: &[u8], window: Option<Window>) -> Result<(), Error> {
        compose(data, window, self)?;
        self.flush()
    }

    fn flush(&mut self) -> Result<(), Error> {
        self.terminal
            .write_all(&self.bytes)
            .and_then(|()| self.terminal.flush())
            .map_err(|error| Error::Output(error.kind()))?;
        self.bytes.clear();
        Ok(())
    }

    fn keep(&mut self, payload: &[u8]) -> Option<PathBuf> {
        let path = self.directory.join(format!(
            "dartel-tty-graphics-protocol-{}-{}",
            process::id(),
            self.count
        ));
        self.count += 1;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .ok()?;
        if file.write_all(payload).is_err() {
            let _ = fs::remove_file(&path);
            return None;
        }
        Some(path)
    }

    fn hand(&mut self, keys: &str, path: &Path) -> Result<(), Error> {
        point(&mut self.bytes, keys, path);
        self.flush().inspect_err(|_| {
            let _ = fs::remove_file(path);
        })
    }

    fn taken(&mut self) -> bool {
        if let Probe::Sent(path, start) = &self.probe {
            while !gone(path) && start.elapsed() < PATIENCE {
                thread::sleep(TICK);
            }
            let taken = gone(path);
            if !taken {
                let _ = fs::remove_file(path);
            }
            self.probe = Probe::Taken(taken);
        }
        matches!(self.probe, Probe::Taken(true))
    }
}

impl<W: Write> Wire for Spool<W> {
    fn announce(&mut self, size: usize, count: usize) -> Result<(), Error> {
        if size < SMALLEST
            || size.saturating_mul(count) < WORTHWHILE
            || !matches!(self.probe, Probe::Unsent)
        {
            return Ok(());
        }
        self.probe = Probe::Taken(false);
        if let Some(path) = self.keep(&[0; 3]) {
            self.hand("a=q,q=2,f=24,s=1,v=1", &path)?;
            self.probe = Probe::Sent(path, Instant::now());
        }
        Ok(())
    }

    fn text(&mut self, text: &[u8]) {
        self.bytes.extend_from_slice(text);
    }

    fn transmit(&mut self, keys: &str, payload: &[u8]) -> Result<(), Error> {
        if payload.len() >= SMALLEST
            && self.taken()
            && let Some(path) = self.keep(payload)
        {
            return self.hand(keys, &path);
        }
        self.bytes.transmit(keys, payload)?;
        self.flush()
    }
}

impl<W> Drop for Spool<W> {
    fn drop(&mut self) {
        if let Probe::Sent(path, _) = &self.probe {
            let _ = fs::remove_file(path);
        }
    }
}
