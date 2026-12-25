#![cfg(unix)]

pub mod remote;
pub mod wire;

use std::path::PathBuf;
use std::time::Duration;

use dartel_config::Shortcut;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opening {
    pub directory: Option<PathBuf>,
    pub near: Option<u64>,
    pub background: bool,
    pub input: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Splitting {
    pub id: u64,
    pub below: bool,
    pub background: bool,
    pub directory: Option<PathBuf>,
    pub input: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connecting {
    pub host: String,
    pub port: Option<u16>,
    pub near: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Until {
    pub text: Option<String>,
    pub idle: Option<Duration>,
    pub password: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Running {
    pub id: u64,
    pub command: Vec<u8>,
    pub timeout: Option<Duration>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Ended(Option<i32>),
    Running,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub outcome: Outcome,
    pub elapsed: Duration,
    pub cut: bool,
    pub output: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    List,
    Stats,
    Read {
        id: u64,
        lines: Option<usize>,
    },
    Output {
        id: u64,
    },
    Command {
        id: u64,
        number: u64,
    },
    Screen {
        id: u64,
    },
    Visible {
        id: u64,
    },
    Selection {
        id: Option<u64>,
    },
    Position {
        id: u64,
        lines: Option<usize>,
    },
    Since {
        id: u64,
        position: u32,
    },
    History {
        id: u64,
    },
    Screenshot {
        id: u64,
    },
    Send {
        id: u64,
        text: Vec<u8>,
    },
    Keys {
        id: u64,
        keys: Vec<Shortcut>,
    },
    Paste {
        id: u64,
        text: String,
        enter: bool,
    },
    Open(Opening),
    Split(Splitting),
    Run(Running),
    Wait {
        id: u64,
        timeout: Option<Duration>,
        until: Until,
    },
    Focus {
        id: u64,
    },
    Close {
        id: u64,
    },
    Title {
        id: u64,
        text: String,
    },
    Connect(Connecting),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    Tabs,
    Read(u64),
    Change(u64),
    Open,
}

impl Request {
    #[must_use]
    pub fn reach(&self) -> Reach {
        match *self {
            Request::List | Request::Stats | Request::Selection { id: None } => Reach::Tabs,
            Request::Read { id, .. }
            | Request::Output { id }
            | Request::Command { id, .. }
            | Request::Screen { id }
            | Request::Visible { id }
            | Request::Selection { id: Some(id) }
            | Request::Position { id, .. }
            | Request::Since { id, .. }
            | Request::History { id }
            | Request::Screenshot { id }
            | Request::Wait { id, .. } => Reach::Read(id),
            Request::Send { id, .. }
            | Request::Keys { id, .. }
            | Request::Paste { id, .. }
            | Request::Split(Splitting { id, .. })
            | Request::Run(Running { id, .. })
            | Request::Focus { id }
            | Request::Close { id }
            | Request::Title { id, .. } => Reach::Change(id),
            Request::Open(_) | Request::Connect(_) => Reach::Open,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    Success(Vec<u8>),
    Lost(Vec<u8>),
    Ended(Vec<u8>),
    Timeout(Vec<u8>),
    Report(Report),
    Failure(String),
}
