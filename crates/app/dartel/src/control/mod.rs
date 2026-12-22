mod gate;
mod history;
mod link;
mod run;
mod wait;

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
use std::time::Instant;

use dartel_config::Scope;
use dartel_control::{Connecting, Opening, Reply, Request, Splitting};
use dartel_render::Shot;
use dartel_term::Selection;
use winit::event_loop::EventLoopProxy;
use winit::window::WindowId;

use crate::hosting::Outcome;
use crate::session::{Handle, Signal};
use gate::Gate;

pub use gate::Tabs;

#[derive(Clone)]
pub enum Picked {
    Kept(Arc<str>, Instant),
    Marked(Selection),
}

pub struct Entry {
    pub window: usize,
    pub tab: usize,
    pub active: bool,
    pub used: bool,
    pub title: Option<String>,
    pub picked: Option<Picked>,
    pub handle: Handle,
}

pub enum Snapshot {
    Drawn(Shot),
    Updating,
    TooLarge,
}

pub enum Call {
    Tabs(Sender<Tabs>),
    Screenshot(u64, bool, Sender<Result<Snapshot, u64>>),
    Open(Opening, Sender<Result<u64, String>>),
    Split(Splitting, Sender<Result<Result<u64, String>, u64>>),
    Focus(u64, Sender<Result<(), u64>>),
    Close(u64, Sender<Result<(), u64>>),
    Title(u64, String, Sender<Result<(), u64>>),
    Connect(Connecting, Sender<Result<u64, String>>),
    Hosted(WindowId, Outcome),
    Pasted(u64, Option<String>),
}

pub struct Control {
    path: PathBuf,
    gate: Gate,
    stopped: Arc<AtomicBool>,
}

#[derive(Clone)]
struct Link {
    calls: Sender<Call>,
    proxy: EventLoopProxy<Signal>,
    gate: Gate,
    stopped: Arc<AtomicBool>,
}

impl Control {
    pub fn start(
        directory: &Path,
        scope: Scope,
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
            gate: Gate::new(scope),
            stopped: Arc::new(AtomicBool::new(false)),
        };
        fs::set_permissions(&control.path, Permissions::from_mode(0o600))?;
        let link = Link {
            calls,
            proxy,
            gate: control.gate.clone(),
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

    pub fn limit(&self, scope: Scope) {
        self.gate.set(scope);
    }
}

impl Drop for Control {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Release);
        let _ = UnixStream::connect(&self.path);
        let _ = fs::remove_file(&self.path);
    }
}
