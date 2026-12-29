mod actions;
mod calls;
mod command_palette;
mod context_menu;
mod copy_mode;
mod draw;
mod early;
mod handler;
mod keyboard;
mod mouse;
mod panes;
mod prompt;
mod search;
mod selection;
mod shortcuts;
mod tabs;
mod view;
mod windows;

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::error::Error;
use std::io;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use dartel_config::{Action, Config, Locations, Parsed, Warning};
use dartel_mux::layout::{Arrangement, Layout};
use dartel_palette::Usage;
use dartel_pty::{Exit, Size, Starter};
use dartel_remote::client::Target;
use dartel_render::{Choice, Gpu, Graphics, Hardware, Library, Part, Preedit, Scene, TabState};
use dartel_term::{Finder, Point, Progress, Selection};
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::Modifiers;
use winit::event_loop::EventLoopProxy;
#[cfg(target_os = "macos")]
use winit::window::WindowId;
use winit::window::{CursorIcon, Window};

use self::copy_mode::CopyMode;
pub use self::draw::SYNC_TIMEOUT;
use self::draw::Settle;
pub use self::early::Early;
use self::early::First;
use crate::control::{Call, Control};
use crate::hosting::Job;
use crate::load::Frames;
use crate::reload::Reload;
use crate::session::{Session, Signal, Waker};
use crate::settings::Settings;

const BLINK: Duration = Duration::from_millis(500);
const PROGRESS_TIMEOUT: Duration = Duration::from_secs(15);
const HOLD: Duration = Duration::from_millis(500);
const MULTI_CLICK: Duration = Duration::from_millis(500);

pub struct App {
    proxy: EventLoopProxy<Signal>,
    config: Config,
    locations: Option<Locations>,
    fonts: Fonts,
    common: Rc<Common>,
    views: Vec<View>,
    settings: Option<Settings>,
    calls: Receiver<Call>,
    control: Option<Control>,
    reload: Option<Reload>,
    turn: Option<Instant>,
    #[cfg(target_os = "macos")]
    menu: Option<crate::menu::Bar>,
    #[cfg(target_os = "macos")]
    context: Option<(WindowId, ContextMenu)>,
    #[cfg(target_os = "macos")]
    secure: crate::secure::Secure,
}

struct Fonts {
    scan: Option<JoinHandle<Library>>,
    library: Option<Library>,
    unindexed: Option<Library>,
}

struct Common {
    starter: Starter,
    waker: Waker,
    first: Cell<Option<First>>,
    caller: Sender<Call>,
    pastes: Cell<u64>,
    spawned: Cell<u64>,
    socket: RefCell<Option<PathBuf>>,
    font_size: Cell<f64>,
    graphics: RefCell<Weak<Graphics>>,
    hardware: Cell<Option<JoinHandle<Option<Hardware>>>>,
}

enum Request {
    Window(Option<PathBuf>),
    Apply(Box<Config>),
    Adopt(Box<Config>),
    Zoom(f64),
    Settings,
    Host(Job),
    #[cfg(target_os = "macos")]
    Quit,
    #[cfg(target_os = "macos")]
    Menu,
    #[cfg(target_os = "macos")]
    SecureInput,
}

#[derive(Default)]
struct Search {
    query: String,
    finder: Finder,
    pastes: VecDeque<(u64, usize)>,
}

enum Mode {
    Search(Box<Search>),
    Copy(CopyMode),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Transfer {
    Save,
    Load,
}

enum Ask {
    Path {
        transfer: Transfer,
        path: String,
    },
    Close(u64),
    Tab(u64),
    Rename {
        id: u64,
        text: String,
    },
    Load {
        path: PathBuf,
        parsed: Box<Parsed>,
        keys: Vec<String>,
    },
    Window,
    Paste {
        id: u64,
        text: String,
        lines: usize,
        after: Vec<Vec<u8>>,
    },
    Host {
        address: String,
        text: String,
    },
    #[cfg(target_os = "macos")]
    Quit,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Grip {
    Waiting(Instant),
    Holding,
    Border { index: usize, offset: i32 },
    Thumb { offset: i32, at: i32 },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hiding {
    Off,
    Armed,
    Hidden,
}

enum Source {
    Actions(Usage),
    Lines(Vec<(usize, String)>),
}

#[derive(Clone, Copy)]
enum Pick {
    Action(Action),
    Line(usize),
    Host(usize),
    Remember,
}

struct CommandPalette {
    source: Source,
    query: String,
    picks: Vec<Pick>,
    choices: Vec<Choice>,
    selected: usize,
}

impl CommandPalette {
    fn new(source: Source) -> CommandPalette {
        CommandPalette {
            source,
            query: String::new(),
            picks: Vec::new(),
            choices: Vec::new(),
            selected: 0,
        }
    }
}

enum Opening {
    Url(String),
    File(PathBuf),
}

#[derive(Clone, Copy)]
enum Entry {
    Action(Action),
    OpenLink,
    CopyLink,
}

struct ContextMenu {
    entries: Vec<Option<Entry>>,
    choices: Vec<Option<Choice>>,
    link: Option<Opening>,
    at: PhysicalPosition<f64>,
    selected: Option<usize>,
}

struct Pane {
    key: u32,
    session: Session,
    remote: Option<Target>,
    title: String,
    anchor: Option<(Point, bool)>,
    selection: Option<Selection>,
    kept: Option<(Arc<str>, Instant)>,
    mode: Option<Mode>,
    held: Option<Instant>,
    mouse: bool,
    running: bool,
    attention: bool,
    progress: Option<(Progress, Instant)>,
    exit: Option<Exit>,
    fit: (Size, [u16; 2]),
    rewrap: Option<Instant>,
    idle: Option<(Instant, u64)>,
}

struct Tab {
    panes: Vec<Pane>,
    layout: Layout,
    focus: usize,
    whole: bool,
    named: Option<String>,
}

struct Echo {
    id: u64,
    since: Option<Instant>,
}

struct View {
    window: Arc<Window>,
    gpu: Gpu,
    scene: Scene,
    proxy: EventLoopProxy<Signal>,
    config: Config,
    locations: Option<Locations>,
    home: Option<PathBuf>,
    host: String,
    size: PhysicalSize<u32>,
    resized: Option<PhysicalSize<u32>>,
    tabs: Vec<Tab>,
    labels: Vec<String>,
    states: Vec<TabState>,
    progress: Vec<Option<Progress>>,
    typed: Vec<bool>,
    active: usize,
    arrangement: Arrangement,
    common: Rc<Common>,
    request: Option<Request>,
    ask: Option<Ask>,
    palette: Option<CommandPalette>,
    popup: Option<ContextMenu>,
    notice: Option<(String, Instant)>,
    notices: VecDeque<String>,
    modifiers: Modifiers,
    preedit: Preedit,
    focused: bool,
    seen: Instant,
    pointer: PhysicalPosition<f64>,
    present: bool,
    spot: Option<(usize, bool, (usize, usize))>,
    hover: Option<Part>,
    grasped: Option<usize>,
    icon: CursorIcon,
    hiding: Hiding,
    tapped: Option<(Instant, u64)>,
    wheel: f64,
    pressed: Option<u8>,
    swallowed: u8,
    reported: Option<(usize, (usize, usize))>,
    blink: Instant,
    blinking: bool,
    animation: Option<Instant>,
    drift: Option<Instant>,
    quiet: Option<Settle>,
    echo: Option<Echo>,
    echoed: Option<Instant>,
    load: Arc<Frames>,
    grip: Option<Grip>,
    caret: Option<(i32, i32)>,
    clicks: Option<(Instant, Point, u8)>,
}

pub fn warnings(config: &Config, library: &Library) -> Vec<Warning> {
    let features: Vec<[u8; 4]> = library
        .features(&config.font_family)
        .iter()
        .map(|feature| feature.tag)
        .collect();
    config.warnings(&library.names(), &features)
}

pub fn scan() -> io::Result<JoinHandle<Library>> {
    thread::Builder::new()
        .name("dartel-fonts".into())
        .spawn(Library::load)
}

pub fn prepare() -> io::Result<JoinHandle<Option<Hardware>>> {
    thread::Builder::new()
        .name("dartel-gpu".into())
        .spawn(|| Hardware::open().ok())
}

impl Fonts {
    fn library(&mut self) -> Result<Library, Box<dyn Error>> {
        if let Some(library) = &self.library {
            return Ok(library.clone());
        }
        let library = self
            .scan
            .take()
            .map_or_else(scan, Ok)?
            .join()
            .map_err(|_| "the system fonts could not be read")?;
        self.library = Some(library.clone());
        self.unindexed = Some(library.clone());
        Ok(library)
    }

    fn index(&mut self) {
        if let Some(library) = self.unindexed.take() {
            let _ = thread::Builder::new()
                .name("dartel-coverage".into())
                .spawn(move || library.index());
        }
    }
}
