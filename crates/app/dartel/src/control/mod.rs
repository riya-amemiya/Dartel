mod link;
mod wire;

use std::fs::{self, DirBuilder, Permissions};
use std::io::{self, ErrorKind};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Duration;

use winit::event_loop::EventLoopProxy;

use crate::session::{Handle, Signal};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opening {
    pub directory: Option<PathBuf>,
    pub near: Option<u64>,
    pub input: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    List,
    Read { id: u64, lines: Option<usize> },
    Output { id: u64 },
    Send { id: u64, text: Vec<u8> },
    Open(Opening),
    Wait { id: u64, timeout: Option<Duration> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    Success(Vec<u8>),
    Timeout(Vec<u8>),
    Failure(String),
}

pub struct Entry {
    pub window: usize,
    pub tab: usize,
    pub active: bool,
    pub handle: Handle,
}

pub struct Tabs {
    pub entries: Vec<Entry>,
    pub next: u64,
}

pub enum Call {
    Tabs(Sender<Tabs>),
    Open(Opening, Sender<Result<u64, String>>),
}

pub struct Control {
    path: PathBuf,
    stopped: Arc<AtomicBool>,
}

#[derive(Clone)]
struct Link {
    calls: Sender<Call>,
    proxy: EventLoopProxy<Signal>,
    stopped: Arc<AtomicBool>,
}

impl Control {
    pub fn start(
        directory: &Path,
        calls: Sender<Call>,
        proxy: EventLoopProxy<Signal>,
    ) -> io::Result<Control> {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(directory)?;
        let path = directory.join(format!("control-{}.sock", process::id()));
        if let Err(error) = fs::remove_file(&path)
            && error.kind() != ErrorKind::NotFound
        {
            return Err(error);
        }
        let listener = UnixListener::bind(&path).map_err(|error| {
            io::Error::new(error.kind(), format!("{}: {error}", path.display()))
        })?;
        let control = Control {
            path,
            stopped: Arc::new(AtomicBool::new(false)),
        };
        fs::set_permissions(&control.path, Permissions::from_mode(0o600))?;
        let link = Link {
            calls,
            proxy,
            stopped: Arc::clone(&control.stopped),
        };
        thread::Builder::new()
            .name("dartel-control".into())
            .spawn(move || link.listen(&listener))?;
        Ok(control)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Control {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Release);
        let _ = UnixStream::connect(&self.path);
        let _ = fs::remove_file(&self.path);
    }
}
