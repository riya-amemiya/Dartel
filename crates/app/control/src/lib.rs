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
pub enum Request {
    List,
    Read {
        id: u64,
        lines: Option<usize>,
    },
    Output {
        id: u64,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    Success(Vec<u8>),
    Lost(Vec<u8>),
    Ended(Vec<u8>),
    Timeout(Vec<u8>),
    Failure(String),
}
