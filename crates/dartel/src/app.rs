use std::cell::{Cell, RefCell};
use std::cmp::Reverse;
use std::env;
use std::error::Error;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use dartel_config::{Action, Config, FONT_SIZE, Locations, Named, Shortcut};
use dartel_pty::Size;
use dartel_render::{Choice, Gpu, Library, Overlay, Picker, Scene, TabState, picker_caret};
use dartel_search::{Case, Query};
use dartel_term::{Modes, Point, Progress, Selection, Span, Target, Term};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{
    ElementState, Ime, KeyEvent, Modifiers, MouseButton, MouseScrollDelta, StartCause, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::keyboard::{Key, KeyCode, ModifiersState, NamedKey, PhysicalKey};
use winit::window::{UserAttentionType, Window, WindowAttributes, WindowId};

use crate::clipboard;
use crate::control::{Call, Control, Entry, Opening, Tabs};
use crate::input;
use crate::opener;
use crate::palette::{self, Usage};
use crate::session::{Session, Signal};
use crate::settings::Settings;
use crate::words::words;

const WHEEL_LINES: f64 = 3.0;
const SEARCH_LIMIT: usize = 10_000;
const SYNC_TIMEOUT: Duration = Duration::from_millis(150);
const BLINK: Duration = Duration::from_millis(500);
const NOTICE: Duration = Duration::from_secs(4);
const LINE_LIMIT: usize = 1000;
const PROGRESS_TIMEOUT: Duration = Duration::from_secs(15);
const MULTI_CLICK: Duration = Duration::from_millis(500);
const DRIFT: Duration = Duration::from_millis(50);
const SHIFTED: &str = "!@#$%^&*()_+{}|:\"<>?~";
const TABS: [Action; 9] = [
    Action::Tab1,
    Action::Tab2,
    Action::Tab3,
    Action::Tab4,
    Action::Tab5,
    Action::Tab6,
    Action::Tab7,
    Action::Tab8,
    Action::Tab9,
];

pub struct App {
    proxy: EventLoopProxy<Signal>,
    config: Config,
    locations: Option<Locations>,
    library: Option<JoinHandle<Library>>,
    common: Rc<Common>,
    views: Vec<View>,
    settings: Option<Settings>,
    calls: Receiver<Call>,
    caller: Sender<Call>,
    control: Option<Control>,
    #[cfg(target_os = "macos")]
    menu: Option<crate::menu::Bar>,
}

struct Common {
    spawned: Cell<u64>,
    socket: RefCell<Option<PathBuf>>,
}

enum Request {
    Window(Option<PathBuf>),
    Apply(Box<Config>),
    Settings,
}

#[derive(Default)]
struct Search {
    query: String,
    matches: Vec<Span>,
    current: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Transfer {
    Save,
    Load,
}

struct Ask {
    transfer: Transfer,
    path: String,
}

enum Source {
    Actions(Usage),
    Lines(Vec<(usize, String)>),
}

#[derive(Clone, Copy)]
enum Pick {
    Action(Action),
    Line(usize),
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

struct Tab {
    session: Session,
    title: String,
    anchor: Option<(Point, bool)>,
    selection: Option<Selection>,
    search: Option<Search>,
    held: Option<Instant>,
    mouse: bool,
    running: bool,
    attention: bool,
    progress: Option<(Progress, Instant)>,
}

fn take_progress(slot: &mut Option<(Progress, Instant)>, term: &mut Term) {
    if term.take_progress_change() {
        *slot = term.progress().map(|progress| (progress, Instant::now()));
    }
}

impl Tab {
    fn expire(&mut self) {
        if self
            .progress
            .is_some_and(|(_, since)| since.elapsed() >= PROGRESS_TIMEOUT)
        {
            self.progress = None;
        }
    }

    fn shown(&self) -> Option<Progress> {
        self.progress.map(|(progress, _)| progress)
    }

    fn state(&self) -> TabState {
        if self.attention {
            TabState::Attention
        } else if self.running {
            TabState::Running
        } else {
            TabState::Idle
        }
    }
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
    base_size: f64,
    size: PhysicalSize<u32>,
    tabs: Vec<Tab>,
    labels: Vec<String>,
    states: Vec<TabState>,
    progress: Vec<Option<Progress>>,
    active: usize,
    common: Rc<Common>,
    request: Option<Request>,
    ask: Option<Ask>,
    palette: Option<CommandPalette>,
    notice: Option<(String, Instant)>,
    modifiers: Modifiers,
    preedit: String,
    focused: bool,
    seen: Instant,
    pointer: PhysicalPosition<f64>,
    present: bool,
    wheel: f64,
    pressed: Option<u8>,
    swallowed: u8,
    reported: Option<(usize, usize)>,
    blink: Instant,
    blinking: bool,
    animation: Option<Instant>,
    drift: Option<Instant>,
    caret: Option<(usize, usize)>,
    clicks: Option<(Instant, Point, u8)>,
}

#[cfg(target_os = "macos")]
fn attributes() -> WindowAttributes {
    use winit::platform::macos::{OptionAsAlt, WindowAttributesExtMacOS};
    Window::default_attributes()
        .with_title("Dartel")
        .with_inner_size(LogicalSize::new(800.0, 520.0))
        .with_option_as_alt(OptionAsAlt::OnlyLeft)
}

#[cfg(not(target_os = "macos"))]
fn attributes() -> WindowAttributes {
    Window::default_attributes()
        .with_title("Dartel")
        .with_inner_size(LogicalSize::new(800.0, 520.0))
}

fn cell_size(scene: &Scene) -> [u16; 2] {
    [scene.metrics().width, scene.metrics().height]
        .map(|side| u16::try_from(side).unwrap_or(u16::MAX))
}

fn pty_size(scene: &Scene, size: PhysicalSize<u32>) -> Size {
    let (lines, cols) = scene.grid_size(size.width, size.height);
    let [width, height] = cell_size(scene).map(usize::from);
    let clamp = |value: usize| u16::try_from(value).unwrap_or(u16::MAX);
    Size {
        lines: clamp(lines),
        cols: clamp(cols),
        width: clamp(cols * width),
        height: clamp(lines * height),
    }
}

pub fn scan() -> io::Result<JoinHandle<Library>> {
    thread::Builder::new()
        .name("dartel-fonts".into())
        .spawn(Library::load)
}

fn scene(library: Library, config: &Config, scale: f64) -> Option<Scene> {
    Scene::new(
        library,
        &config.font_family,
        &config.font_fallback,
        (config.font_size * scale) as f32,
        (config.padding * scale).round() as i32,
    )
}

fn caption(title: &str) -> &str {
    if title.is_empty() { "Dartel" } else { title }
}

fn label(index: usize, title: &str) -> String {
    format!("{} {title}", index + 1)
}

fn overshoot(y: f64, top: i32, bottom: i32, height: u32) -> isize {
    let rows = |pixels: f64| (pixels / f64::from(height)) as isize + 1;
    if y < f64::from(top) {
        rows(f64::from(top) - y)
    } else if y >= f64::from(bottom) {
        -rows(y - f64::from(bottom))
    } else {
        0
    }
}

fn held(state: ModifiersState) -> dartel_config::Modifiers {
    [
        (state.super_key(), dartel_config::Modifiers::CMD),
        (state.control_key(), dartel_config::Modifiers::CTRL),
        (state.shift_key(), dartel_config::Modifiers::SHIFT),
        (state.alt_key(), dartel_config::Modifiers::ALT),
    ]
    .into_iter()
    .filter(|(down, _)| *down)
    .fold(dartel_config::Modifiers::NONE, |held, (_, modifier)| {
        held | modifier
    })
}

fn us_key(character: char) -> Option<KeyCode> {
    Some(match character {
        '1' | '!' => KeyCode::Digit1,
        '2' | '@' => KeyCode::Digit2,
        '3' | '#' => KeyCode::Digit3,
        '4' | '$' => KeyCode::Digit4,
        '5' | '%' => KeyCode::Digit5,
        '6' | '^' => KeyCode::Digit6,
        '7' | '&' => KeyCode::Digit7,
        '8' | '*' => KeyCode::Digit8,
        '9' | '(' => KeyCode::Digit9,
        '0' | ')' => KeyCode::Digit0,
        '-' | '_' => KeyCode::Minus,
        '=' | '+' => KeyCode::Equal,
        '[' | '{' => KeyCode::BracketLeft,
        ']' | '}' => KeyCode::BracketRight,
        '\\' | '|' => KeyCode::Backslash,
        ';' | ':' => KeyCode::Semicolon,
        '\'' | '"' => KeyCode::Quote,
        ',' | '<' => KeyCode::Comma,
        '.' | '>' => KeyCode::Period,
        '/' | '?' => KeyCode::Slash,
        '`' | '~' => KeyCode::Backquote,
        _ => return None,
    })
}

fn named(key: Named) -> NamedKey {
    match key {
        Named::Up => NamedKey::ArrowUp,
        Named::Down => NamedKey::ArrowDown,
        Named::Left => NamedKey::ArrowLeft,
        Named::Right => NamedKey::ArrowRight,
        Named::PageUp => NamedKey::PageUp,
        Named::PageDown => NamedKey::PageDown,
        Named::Home => NamedKey::Home,
        Named::End => NamedKey::End,
        Named::Enter => NamedKey::Enter,
        Named::Tab => NamedKey::Tab,
        Named::Escape => NamedKey::Escape,
        Named::Space => NamedKey::Space,
        Named::Backspace => NamedKey::Backspace,
        Named::Delete => NamedKey::Delete,
        Named::Insert => NamedKey::Insert,
        Named::F1 => NamedKey::F1,
        Named::F2 => NamedKey::F2,
        Named::F3 => NamedKey::F3,
        Named::F4 => NamedKey::F4,
        Named::F5 => NamedKey::F5,
        Named::F6 => NamedKey::F6,
        Named::F7 => NamedKey::F7,
        Named::F8 => NamedKey::F8,
        Named::F9 => NamedKey::F9,
        Named::F10 => NamedKey::F10,
        Named::F11 => NamedKey::F11,
        Named::F12 => NamedKey::F12,
    }
}

fn reach(shortcut: Shortcut, event: &KeyEvent) -> Option<bool> {
    let typed = |character: char| {
        matches!(&event.logical_key, Key::Character(text)
            if text.eq_ignore_ascii_case(character.encode_utf8(&mut [0; 4])))
    };
    match shortcut.key {
        dartel_config::Key::Named(key) => {
            (event.logical_key == Key::Named(named(key))).then_some(false)
        }
        dartel_config::Key::Character(character) if character.is_ascii_alphabetic() => {
            typed(character).then_some(false)
        }
        dartel_config::Key::Character(character) => {
            if us_key(character).is_some_and(|code| event.physical_key == PhysicalKey::Code(code)) {
                Some(true)
            } else {
                (SHIFTED.contains(character) && typed(character)).then_some(false)
            }
        }
    }
}

impl Transfer {
    fn prompt(self, config: &Config) -> &'static str {
        match self {
            Transfer::Save => words(config.language).save_to,
            Transfer::Load => words(config.language).load_from,
        }
    }
}

impl App {
    pub fn new(
        proxy: EventLoopProxy<Signal>,
        config: Config,
        locations: Option<Locations>,
        library: JoinHandle<Library>,
    ) -> App {
        let (caller, calls) = mpsc::channel();
        let mut app = App {
            proxy,
            config,
            locations,
            library: Some(library),
            common: Rc::new(Common {
                spawned: Cell::new(0),
                socket: RefCell::new(None),
            }),
            views: Vec::new(),
            settings: None,
            calls,
            caller,
            control: None,
            #[cfg(target_os = "macos")]
            menu: None,
        };
        if let Err(message) = app.steer() {
            eprintln!("dartel: {message}");
        }
        app
    }

    fn steer(&mut self) -> Result<(), String> {
        if !self.config.control {
            self.control = None;
        } else if self.control.is_none() {
            let directory = self
                .locations
                .as_ref()
                .and_then(|locations| locations.state.parent())
                .ok_or("the control socket could not be opened: the home directory is unknown")?;
            self.control = Some(
                Control::start(directory, self.caller.clone(), self.proxy.clone())
                    .map_err(|error| format!("the control socket could not be opened: {error}"))?,
            );
        }
        *self.common.socket.borrow_mut() = self
            .control
            .as_ref()
            .map(|control| control.path().to_path_buf());
        Ok(())
    }

    fn answer(&mut self) {
        while let Ok(call) = self.calls.try_recv() {
            match call {
                Call::Tabs(reply) => {
                    let _ = reply.send(self.tabs());
                }
                Call::Open(opening, reply) => {
                    let _ = reply.send(self.open_tab(opening));
                }
            }
        }
    }

    fn tabs(&self) -> Tabs {
        Tabs {
            entries: self
                .views
                .iter()
                .enumerate()
                .flat_map(|(window, view)| {
                    view.tabs.iter().enumerate().map(move |(index, tab)| Entry {
                        window: window + 1,
                        tab: index + 1,
                        active: index == view.active,
                        handle: tab.session.handle(),
                    })
                })
                .collect(),
            next: self.common.spawned.get(),
        }
    }

    fn open_tab(&mut self, opening: Opening) -> Result<u64, String> {
        let index = opening
            .near
            .and_then(|id| self.locate(id))
            .map(|(window, _)| window)
            .or_else(|| (0..self.views.len()).max_by_key(|&index| self.views[index].seen))
            .ok_or("no window is open")?;
        let view = &mut self.views[index];
        let directory = opening.directory.or_else(|| view.directory());
        view.open(directory)
            .map_err(|error| format!("a tab could not be opened: {error}"))?;
        let session = &view.tabs[view.tabs.len() - 1].session;
        if !opening.input.is_empty() {
            session.handle().send(opening.input);
        }
        Ok(session.id())
    }

    #[cfg(target_os = "macos")]
    fn install_menu(&mut self) {
        let checked = self.menu.as_ref().is_none_or(crate::menu::Bar::checked);
        match crate::menu::Bar::install(
            &self.config.keys,
            self.config.language,
            checked,
            self.proxy.clone(),
        ) {
            Ok(bar) => self.menu = Some(bar),
            Err(error) => eprintln!("dartel: the menu bar could not be built: {error}"),
        }
    }

    fn apply(&mut self, config: Config) {
        for view in &mut self.views {
            view.apply(config.clone());
        }
        if let Some(settings) = &mut self.settings {
            settings.adopt(&config);
        }
        #[cfg(target_os = "macos")]
        let relabel = config.language != self.config.language;
        self.config = config;
        #[cfg(target_os = "macos")]
        if relabel {
            self.install_menu();
        } else if let Some(menu) = &self.menu {
            menu.bind(&self.config.keys);
        }
        if let Err(message) = self.steer() {
            eprintln!("dartel: {message}");
            if let Some(settings) = &mut self.settings {
                settings.notify(message.clone());
            }
            for view in &mut self.views {
                view.notify(message.clone());
            }
        }
    }

    fn adopt(&mut self, config: Config) {
        if let Some(locations) = &self.locations
            && let Err(error) = dartel_config::keep(&config, &locations.state)
            && let Some(settings) = &mut self.settings
        {
            settings.notify(format!("settings were not kept: {error}"));
        }
        self.apply(config);
    }

    fn open_settings(&mut self, event_loop: &ActiveEventLoop, index: usize) {
        if let Some(settings) = &self.settings {
            settings.focus();
            return;
        }
        let view = &mut self.views[index];
        match Settings::new(
            event_loop,
            self.config.clone(),
            view.scene.families(),
            view.scene.interface_fonts(),
        ) {
            Ok(settings) => self.settings = Some(settings),
            Err(error) => view.notify(format!("the settings window could not be opened: {error}")),
        }
    }

    fn view(
        &mut self,
        event_loop: &ActiveEventLoop,
        directory: Option<PathBuf>,
    ) -> Result<View, Box<dyn Error>> {
        View::new(
            event_loop,
            self.proxy.clone(),
            self.config.clone(),
            self.locations.clone(),
            self.library.take().map_or_else(scan, Ok)?,
            Rc::clone(&self.common),
            directory,
        )
    }

    fn locate(&self, id: u64) -> Option<(usize, usize)> {
        self.views.iter().enumerate().find_map(|(window, view)| {
            view.tabs
                .iter()
                .position(|tab| tab.session.id() == id)
                .map(|tab| (window, tab))
        })
    }

    fn serve(&mut self, event_loop: &ActiveEventLoop, index: usize, request: Request) {
        match request {
            Request::Window(directory) => match self.view(event_loop, directory) {
                Ok(view) => self.views.push(view),
                Err(error) => {
                    self.views[index].notify(format!("a window could not be opened: {error}"));
                }
            },
            Request::Apply(config) => self.apply(*config),
            Request::Settings => self.open_settings(event_loop, index),
        }
    }

    fn finish(&mut self, event_loop: &ActiveEventLoop, index: usize) {
        if self.views[index].tabs.is_empty() {
            self.views.remove(index);
            if self.views.is_empty() {
                self.control = None;
                event_loop.exit();
            }
        }
    }

    fn signal(
        &mut self,
        event_loop: &ActiveEventLoop,
        id: u64,
        deliver: impl FnOnce(&mut View, usize),
    ) {
        if let Some((window, tab)) = self.locate(id) {
            deliver(&mut self.views[window], tab);
            self.finish(event_loop, window);
        }
    }

    #[cfg(target_os = "macos")]
    fn command(&mut self, event_loop: &ActiveEventLoop, action: Action) {
        if let Some(settings) = &mut self.settings
            && settings.focused()
        {
            match action {
                Action::Paste => return settings.paste(),
                Action::Copy => return settings.copy(),
                Action::CloseTab => {
                    self.settings = None;
                    return;
                }
                Action::Settings => return,
                _ => {}
            }
        }
        let Some(index) = self
            .views
            .iter()
            .position(|view| view.focused)
            .or(self.views.len().checked_sub(1))
        else {
            return;
        };
        self.views[index].perform(action);
        if let Some(request) = self.views[index].request.take() {
            self.serve(event_loop, index, request);
        }
        self.finish(event_loop, index);
    }
}

impl View {
    fn new(
        event_loop: &ActiveEventLoop,
        proxy: EventLoopProxy<Signal>,
        config: Config,
        locations: Option<Locations>,
        library: JoinHandle<Library>,
        common: Rc<Common>,
        directory: Option<PathBuf>,
    ) -> Result<View, Box<dyn Error>> {
        let window = Arc::new(event_loop.create_window(attributes())?);
        window.set_ime_allowed(true);
        let scale = window.scale_factor();
        let scene = scene(
            library
                .join()
                .map_err(|_| "the system fonts could not be read")?,
            &config,
            scale,
        )
        .ok_or("no usable font was found")?;
        let padding = (config.padding * scale).round() as u32;
        let size = window
            .request_inner_size(PhysicalSize::new(
                u32::from(config.columns) * scene.metrics().width + 2 * padding,
                u32::from(config.lines) * scene.metrics().height + 2 * padding,
            ))
            .unwrap_or_else(|| window.inner_size());
        let mut gpu = Gpu::new(Arc::clone(&window))?;
        gpu.resize(size.width, size.height);
        let mut view = View {
            window,
            gpu,
            scene,
            proxy,
            base_size: config.font_size,
            config,
            locations,
            home: env::var_os("HOME").map(PathBuf::from),
            host: dartel_pty::host_name(),
            size,
            tabs: Vec::new(),
            labels: Vec::new(),
            states: Vec::new(),
            progress: Vec::new(),
            active: 0,
            common,
            request: None,
            ask: None,
            palette: None,
            notice: None,
            modifiers: Modifiers::default(),
            preedit: String::new(),
            focused: true,
            seen: Instant::now(),
            pointer: PhysicalPosition::new(0.0, 0.0),
            present: false,
            wheel: 0.0,
            pressed: None,
            swallowed: 0,
            reported: None,
            blink: Instant::now(),
            blinking: false,
            animation: None,
            drift: None,
            caret: None,
            clicks: None,
        };
        view.open(directory)?;
        Ok(view)
    }

    fn session(&self) -> &Session {
        &self.tabs[self.active].session
    }

    fn directory(&self) -> Option<PathBuf> {
        let term = self.tabs.get(self.active)?.session.term();
        term.directory()
            .filter(|(host, _)| {
                host.is_empty() || *host == "localhost" || host.eq_ignore_ascii_case(&self.host)
            })
            .map(|(_, path)| PathBuf::from(path))
    }

    fn open(&mut self, directory: Option<PathBuf>) -> io::Result<()> {
        self.scene.show_tabs(!self.tabs.is_empty());
        let socket = self.common.socket.borrow().clone();
        let opened = Session::spawn(
            self.common.spawned.get(),
            pty_size(&self.scene, self.size),
            cell_size(&self.scene),
            directory,
            socket.as_deref(),
            &self.config,
            self.proxy.clone(),
        )
        .map(|session| {
            self.leave();
            self.common.spawned.set(self.common.spawned.get() + 1);
            self.tabs.push(Tab {
                session,
                title: String::new(),
                anchor: None,
                selection: None,
                search: None,
                held: None,
                mouse: true,
                running: false,
                attention: false,
                progress: None,
            });
            self.select(self.tabs.len() - 1);
        });
        if !self.tabs.is_empty() {
            self.arrange();
        }
        opened
    }

    fn leave(&self) {
        if let Some(tab) = self.tabs.get(self.active)
            && self.focused
            && tab.session.term().modes().contains(Modes::FOCUS)
        {
            tab.session.send(b"\x1b[O".to_vec());
        }
    }

    fn select(&mut self, index: usize) {
        self.active = index;
        self.scene.invalidate();
        self.preedit.clear();
        self.pressed = None;
        self.reported = None;
        self.caret = None;
        self.blink = Instant::now();
        let tab = &mut self.tabs[index];
        tab.attention &= !self.focused;
        if let Some(state) = self.states.get_mut(index) {
            *state = tab.state();
        }
        self.window.set_title(caption(&tab.title));
        if self.focused && tab.session.term().modes().contains(Modes::FOCUS) {
            tab.session.send(b"\x1b[I".to_vec());
        }
        self.find();
    }

    fn arrange(&mut self) {
        self.scene.show_tabs(self.tabs.len() > 1);
        self.scene.balance(self.size.height);
        let size = pty_size(&self.scene, self.size);
        for tab in &mut self.tabs {
            tab.session.resize(size, cell_size(&self.scene));
            tab.anchor = None;
            tab.selection = None;
        }
        self.labels = self
            .tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| label(index, &tab.title))
            .collect();
        self.states = self.tabs.iter().map(Tab::state).collect();
        self.progress = self.tabs.iter().map(Tab::shown).collect();
        self.find();
    }

    fn wake(&mut self, index: usize) {
        if index == self.active {
            self.window.request_redraw();
            return;
        }
        let tab = &mut self.tabs[index];
        let (clipboard, bell) = {
            let mut term = tab.session.frame();
            if term.take_title_change() {
                term.title().clone_into(&mut tab.title);
                self.labels[index] = label(index, &tab.title);
                self.window.request_redraw();
            }
            tab.running = term.running();
            take_progress(&mut tab.progress, &mut term);
            (term.take_clipboard(), term.take_bell())
        };
        tab.attention |= bell;
        if self.states[index] != tab.state() || self.progress[index] != tab.shown() {
            self.states[index] = tab.state();
            self.progress[index] = tab.shown();
            self.window.request_redraw();
        }
        self.deliver(clipboard, bell);
    }

    fn cycle(&mut self, forward: bool) {
        let count = self.tabs.len();
        if count > 1 {
            self.leave();
            self.select((self.active + if forward { 1 } else { count - 1 }) % count);
        }
    }

    fn close(&mut self, index: usize) {
        self.tabs.remove(index).session.close();
        if self.tabs.is_empty() {
            return;
        }
        if index == self.active {
            self.select(index.min(self.tabs.len() - 1));
        } else if index < self.active {
            self.active -= 1;
        }
        self.arrange();
    }

    fn zoom(&mut self, size: f64) {
        self.config.font_size = size.clamp(*FONT_SIZE.start(), *FONT_SIZE.end());
        self.caret = None;
        self.rescale(self.window.scale_factor());
    }

    fn jump(&self, forward: bool) {
        let mut term = self.session().term();
        let first = term.grid().history() - term.display_offset();
        let prompt = if forward {
            term.prompt_after(first)
        } else {
            term.prompt_before(first)
        };
        if forward || prompt.is_some() {
            let delta = prompt.map_or(0, |line| term.grid().history().saturating_sub(line))
                as isize
                - term.display_offset() as isize;
            term.scroll_display(delta);
        }
        self.window.request_redraw();
    }

    fn copy_output(&self) {
        let output = {
            let term = self.session().term();
            term.focused_command()
                .and_then(|command| term.output_of(command))
                .map(|span| term.text(span))
        };
        if let Some(text) = output {
            clipboard::write(text.trim_end());
        }
    }

    fn filter_output(&mut self) {
        let lines: Option<Vec<(usize, String)>> = {
            let term = self.session().term();
            term.focused_command()
                .and_then(|command| term.output_of(command))
                .map(|span| {
                    (span.start.line..=span.end.line)
                        .map(|line| {
                            (
                                line,
                                term.text(Span {
                                    start: Point { line, column: 0 },
                                    end: Point {
                                        line,
                                        column: term.cols() - 1,
                                    },
                                }),
                            )
                        })
                        .collect()
                })
        };
        match lines {
            Some(lines) => {
                self.palette = Some(CommandPalette::new(Source::Lines(lines)));
                self.ask = None;
                self.tabs[self.active].search = None;
                self.refilter();
            }
            None => self.notify(words(self.config.language).no_output.to_owned()),
        }
    }

    fn rerun(&mut self) {
        let words = words(self.config.language);
        let command = {
            let term = self.session().term();
            if term.running() || term.modes().contains(Modes::ALTERNATE) {
                Err(words.busy)
            } else {
                term.focused_command()
                    .and_then(|command| term.command_line(command))
                    .map(str::to_owned)
                    .ok_or(words.unknown_command)
            }
        };
        match command {
            Ok(text) => {
                self.session().term().reset_display();
                self.type_text(&text);
                self.session().send(b"\r".to_vec());
                self.window.request_redraw();
            }
            Err(message) => self.notify(message.to_owned()),
        }
    }

    fn show_line(&mut self, line: usize) {
        let cols = {
            let mut term = self.session().term();
            let delta = (term.grid().history() + term.lines() / 2)
                .saturating_sub(line)
                .min(term.grid().history()) as isize
                - term.display_offset() as isize;
            term.scroll_display(delta);
            term.cols()
        };
        self.tabs[self.active].selection = Some(Selection::Stream(Span {
            start: Point { line, column: 0 },
            end: Point {
                line,
                column: cols - 1,
            },
        }));
        self.window.request_redraw();
    }

    fn follow(&self) {
        let point = self.pointed();
        let target = self.session().term().target_at(point);
        match target {
            Some(Target::Url(url)) => opener::url(&url),
            Some(Target::Path(path)) => {
                opener::path(&path, self.directory().as_deref(), self.home.as_deref());
            }
            None => {}
        }
    }

    fn click(&mut self) {
        let point = self.pointed();
        let count = match self.clicks {
            Some((at, last, count)) if at.elapsed() < MULTI_CLICK && last == point && count < 3 => {
                count + 1
            }
            _ => 1,
        };
        self.clicks = Some((Instant::now(), point, count));
        let block = self.blocking();
        let tab = &mut self.tabs[self.active];
        tab.selection = match count {
            2 => tab.session.term().word_at(point).map(Selection::Stream),
            3 => Some(Selection::Stream(tab.session.term().line_at(point))),
            _ => None,
        };
        tab.anchor = (count == 1).then_some((point, block));
        self.window.request_redraw();
    }

    fn commanding(&self) -> bool {
        let state = self.modifiers.state();
        if cfg!(target_os = "macos") {
            state.super_key()
        } else {
            state.control_key() && state.shift_key()
        }
    }

    fn blocking(&self) -> bool {
        self.modifiers.state().alt_key()
    }

    fn resize(&mut self, size: PhysicalSize<u32>) {
        if size.width == 0 || size.height == 0 {
            return;
        }
        self.size = size;
        self.gpu.resize(size.width, size.height);
        self.arrange();
    }

    fn rescale(&mut self, scale: f64) {
        self.scene.rescale(
            (self.config.font_size * scale) as f32,
            (self.config.padding * scale).round() as i32,
        );
        self.resize(self.window.inner_size());
    }

    fn notify(&mut self, message: String) {
        self.notice = Some((message, Instant::now()));
        self.window.request_redraw();
    }

    fn deliver(&self, clipboard: Option<String>, bell: bool) {
        if let Some(text) = clipboard {
            clipboard::write(&text);
        }
        if bell && !self.focused {
            self.window
                .request_user_attention(Some(UserAttentionType::Informational));
        }
    }

    fn redraw(&mut self) {
        if self
            .notice
            .as_ref()
            .is_some_and(|(_, since)| since.elapsed() >= NOTICE)
        {
            self.notice = None;
        }
        for (shown, tab) in self.progress.iter_mut().zip(&mut self.tabs) {
            tab.expire();
            *shown = tab.shown();
        }
        let link = (self.present && self.commanding())
            .then(|| self.hovered())
            .flatten();
        let tab = &mut self.tabs[self.active];
        let banner = match (&self.ask, &tab.search, &self.notice) {
            (Some(ask), _, _) => Some(format!(
                "{}{}{}",
                ask.transfer.prompt(&self.config),
                ask.path,
                self.preedit
            )),
            (None, Some(search), _) => Some(format!(
                "{}{}{}  {}/{}",
                words(self.config.language).find,
                search.query,
                self.preedit,
                (search.current + 1).min(search.matches.len()),
                search.matches.len()
            )),
            (None, None, Some((message, _))) => Some(message.clone()),
            (None, None, None) => None,
        };
        let query = self
            .palette
            .as_ref()
            .map(|palette| format!("{}{}", palette.query, self.preedit));
        let (clear, clipboard, bell, caret) =
            {
                let mut term = tab.session.frame();
                if term.modes().contains(Modes::SYNC_UPDATE)
                    && tab.held.get_or_insert_with(Instant::now).elapsed() < SYNC_TIMEOUT
                {
                    return;
                }
                tab.held = None;
                if term.take_title_change() {
                    term.title().clone_into(&mut tab.title);
                    self.labels[self.active] = label(self.active, &tab.title);
                    self.window.set_title(caption(&tab.title));
                }
                self.blinking = self.focused && term.cursor().blinking && term.cursor().visible;
                self.animation = term.animate(Instant::now());
                let bell = term.take_bell();
                tab.running = term.running();
                tab.attention |= bell && !self.focused;
                take_progress(&mut tab.progress, &mut term);
                self.states[self.active] = tab.state();
                self.progress[self.active] = tab.shown();
                let sticky = term.sticky_line().map(|line| {
                    term.text(Span {
                        start: Point { line, column: 0 },
                        end: Point {
                            line,
                            column: term.cols() - 1,
                        },
                    })
                });
                self.scene.compose(
                    &term,
                    &Overlay {
                        focused: self.focused,
                        caret: self.ask.is_none()
                            && tab.search.is_none()
                            && query.is_none()
                            && (!self.blinking
                                || (self.blink.elapsed().as_millis() / BLINK.as_millis())
                                    .is_multiple_of(2)),
                        preedit: if query.is_some() { "" } else { &self.preedit },
                        selection: tab.selection,
                        matches: tab
                            .search
                            .as_ref()
                            .map_or(&[], |search| search.matches.as_slice()),
                        current: tab
                            .search
                            .as_ref()
                            .and_then(|search| search.matches.get(search.current).copied()),
                        link,
                        banner: banner.as_deref(),
                        tabs: &self.labels,
                        states: &self.states,
                        progress: &self.progress,
                        active: self.active,
                        width: self.size.width,
                        picker: self.palette.as_ref().zip(query.as_deref()).map(
                            |(palette, query)| Picker {
                                query,
                                choices: &palette.choices,
                                selected: palette.selected,
                            },
                        ),
                        sticky: sticky.as_deref(),
                    },
                );
                term.reset_damage();
                (
                    term.palette().background,
                    term.take_clipboard(),
                    bell,
                    query
                        .as_deref()
                        .map_or((term.cursor().line, term.cursor().column), |query| {
                            (0, picker_caret(term.cols(), query))
                        }),
                )
            };
        self.deliver(clipboard, bell);
        if self.caret != Some(caret) {
            self.caret = Some(caret);
            let origin = self.scene.cell_origin(caret.0, caret.1);
            self.window.set_ime_cursor_area(
                PhysicalPosition::new(origin.0, origin.1),
                PhysicalSize::new(self.scene.metrics().width, self.scene.metrics().height),
            );
        }
        self.scene.flush(&self.gpu);
        self.window.pre_present_notify();
        if !self.gpu.draw(
            self.scene.quads(),
            self.scene.layers(),
            [
                f64::from(clear.r) / 255.0,
                f64::from(clear.g) / 255.0,
                f64::from(clear.b) / 255.0,
            ],
        ) {
            self.window.request_redraw();
        }
    }

    fn deadline(&self) -> Option<Instant> {
        [
            self.tabs[self.active]
                .held
                .map(|since| since + SYNC_TIMEOUT),
            self.blinking.then(|| {
                self.blink
                    + BLINK * (self.blink.elapsed().as_millis() / BLINK.as_millis() + 1) as u32
            }),
            self.notice.as_ref().map(|(_, since)| *since + NOTICE),
            self.animation,
            self.drift,
        ]
        .into_iter()
        .flatten()
        .chain(
            self.tabs
                .iter()
                .filter_map(|tab| tab.progress.map(|(_, since)| since + PROGRESS_TIMEOUT)),
        )
        .min()
    }

    fn focus(&mut self, focused: bool) {
        self.focused = focused;
        self.blink = Instant::now();
        if focused {
            self.seen = self.blink;
        }
        let tab = &mut self.tabs[self.active];
        tab.attention &= !focused;
        self.states[self.active] = tab.state();
        if self.session().term().modes().contains(Modes::FOCUS) {
            self.session()
                .send(if focused { b"\x1b[I" } else { b"\x1b[O" }.to_vec());
        }
        self.window.request_redraw();
    }

    fn pointed(&self) -> Point {
        let (line, column) = self.scene.cell_at(self.pointer.x, self.pointer.y);
        let term = self.session().term();
        Point {
            line: term.grid().history() - term.display_offset() + line.min(term.lines() - 1),
            column: column.min(term.cols() - 1),
        }
    }

    fn hovered(&self) -> Option<Span> {
        let point = self.pointed();
        let (target, span) = self.session().term().link_at(point)?;
        match target {
            Target::Url(_) => Some(span),
            Target::Path(path) => {
                opener::resolve(&path, self.directory().as_deref(), self.home.as_deref())
                    .map(|_| span)
            }
        }
    }

    fn modify(&mut self, modifiers: Modifiers) {
        let before = self.commanding();
        self.modifiers = modifiers;
        if self.present && before != self.commanding() {
            self.window.request_redraw();
        }
    }

    fn leave_window(&mut self) {
        self.present = false;
        if self.commanding() {
            self.window.request_redraw();
        }
    }

    fn reporting(&self) -> Option<Modes> {
        Some(self.session().term().modes()).filter(|modes| {
            self.tabs[self.active].mouse
                && modes.contains(Modes::ANY_MOUSE)
                && !self.modifiers.state().shift_key()
        })
    }

    fn report(&self, modes: Modes, button: u8, released: bool) {
        let (line, column) = {
            let (line, column) = self.scene.cell_at(self.pointer.x, self.pointer.y);
            let term = self.session().term();
            (line.min(term.lines() - 1), column.min(term.cols() - 1))
        };
        let state = self.modifiers.state();
        let code = button
            + 4 * u8::from(state.shift_key())
            + 8 * u8::from(state.alt_key())
            + 16 * u8::from(state.control_key());
        if modes.contains(Modes::MOUSE_SGR) {
            self.session().send(
                format!(
                    "\x1b[<{code};{};{}{}",
                    column + 1,
                    line + 1,
                    if released { 'm' } else { 'M' }
                )
                .into_bytes(),
            );
        } else if line < 223 && column < 223 {
            self.session().send(vec![
                0x1B,
                b'[',
                b'M',
                32 + if released { code | 3 } else { code },
                33 + column as u8,
                33 + line as u8,
            ]);
        }
    }

    fn press(&mut self, button: MouseButton, state: ElementState) {
        let code = match button {
            MouseButton::Left => 0,
            MouseButton::Middle => 1,
            MouseButton::Right => 2,
            _ => return,
        };
        if state == ElementState::Pressed && self.scene.over_tabs(self.pointer.y) {
            self.swallowed |= 1 << code;
            if let Some(index) = self
                .scene
                .tab_at(self.pointer.x, self.tabs.len(), self.size.width)
                && button == MouseButton::Left
                && index != self.active
            {
                self.leave();
                self.select(index);
            }
            return;
        }
        let swallowed = self.swallowed & (1 << code) != 0;
        self.swallowed &= !(1 << code);
        if swallowed && state == ElementState::Released {
            return;
        }
        if button == MouseButton::Left && state == ElementState::Pressed && self.commanding() {
            self.swallowed |= 1;
            self.follow();
            return;
        }
        if let Some(modes) = self.reporting() {
            self.pressed = (state == ElementState::Pressed).then_some(code);
            self.report(modes, code, state == ElementState::Released);
        } else if button == MouseButton::Left && state == ElementState::Pressed {
            self.click();
        } else if button == MouseButton::Left {
            self.tabs[self.active].anchor = None;
        }
    }

    fn point(&mut self, position: PhysicalPosition<f64>) {
        self.pointer = position;
        self.present = true;
        if self.commanding() {
            self.window.request_redraw();
        }
        if let Some(modes) = self.reporting() {
            let cell = self.scene.cell_at(position.x, position.y);
            if self.reported != Some(cell) {
                self.reported = Some(cell);
                match self.pressed {
                    Some(code)
                        if modes.contains(Modes::MOUSE_DRAG)
                            || modes.contains(Modes::MOUSE_MOTION) =>
                    {
                        self.report(modes, code + 32, false);
                    }
                    None if modes.contains(Modes::MOUSE_MOTION) => self.report(modes, 35, false),
                    _ => {}
                }
            }
            return;
        }
        if let Some((anchor, block)) = self.tabs[self.active].anchor {
            self.extend(anchor, block);
            if self.drift.is_none() {
                self.glide();
            }
        }
    }

    fn extend(&mut self, anchor: Point, block: bool) {
        let head = self.pointed();
        let selection = (anchor != head).then(|| {
            if block {
                Selection::Block(Span::block(anchor, head))
            } else {
                Selection::Stream(Span {
                    start: anchor.min(head),
                    end: anchor.max(head),
                })
            }
        });
        if selection != self.tabs[self.active].selection {
            self.tabs[self.active].selection = selection;
            self.window.request_redraw();
        }
    }

    fn glide(&mut self) {
        let Some((anchor, block)) = self.tabs[self.active].anchor else {
            self.drift = None;
            return;
        };
        let lines = self.session().term().lines();
        let rows = overshoot(
            self.pointer.y,
            self.scene.cell_origin(0, 0).1,
            self.scene.cell_origin(lines, 0).1,
            self.scene.metrics().height,
        );
        let moved = rows != 0 && {
            let mut term = self.session().term();
            let offset = term.display_offset();
            term.scroll_display(rows);
            term.display_offset() != offset
        };
        self.drift = moved.then(|| Instant::now() + DRIFT);
        if moved {
            self.extend(anchor, block);
            self.window.request_redraw();
        }
    }

    fn scroll(&mut self, lines: isize) {
        let mut term = self.session().term();
        if !term.modes().contains(Modes::ALTERNATE) {
            term.scroll_display(lines);
            self.window.request_redraw();
        } else if term.modes().contains(Modes::ALTERNATE_SCROLL) {
            let key: &[u8] = match (lines > 0, term.modes().contains(Modes::APP_CURSOR)) {
                (true, true) => b"\x1bOA",
                (true, false) => b"\x1b[A",
                (false, true) => b"\x1bOB",
                (false, false) => b"\x1b[B",
            };
            self.session().send(key.repeat(lines.unsigned_abs()));
        }
    }

    fn wheel(&mut self, delta: MouseScrollDelta) {
        self.wheel += match delta {
            MouseScrollDelta::LineDelta(_, lines) => f64::from(lines) * WHEEL_LINES,
            MouseScrollDelta::PixelDelta(position) => {
                position.y / f64::from(self.scene.metrics().height)
            }
        };
        let lines = self.wheel.trunc() as isize;
        self.wheel -= lines as f64;
        if lines == 0 {
            return;
        }
        match self.reporting() {
            Some(modes) => {
                for _ in 0..lines.unsigned_abs() {
                    self.report(modes, if lines > 0 { 64 } else { 65 }, false);
                }
            }
            None => self.scroll(lines),
        }
    }

    fn paste(&self) {
        if let Some(text) = clipboard::read() {
            self.type_text(&text);
        }
    }

    fn type_text(&self, text: &str) {
        self.session().send(
            if self
                .session()
                .term()
                .modes()
                .contains(Modes::BRACKETED_PASTE)
            {
                format!("\x1b[200~{}\x1b[201~", text.replace('\x1b', ""))
            } else {
                text.replace("\r\n", "\r").replace('\n', "\r")
            }
            .into_bytes(),
        );
    }

    fn copy(&self) {
        if let Some(selection) = self.tabs[self.active].selection {
            let text = match selection {
                Selection::Stream(span) => self.session().term().text(span),
                Selection::Block(span) => self.session().term().block_text(span),
            };
            clipboard::write(&text);
        }
    }

    fn find(&mut self) {
        let tab = &mut self.tabs[self.active];
        if let Some(search) = &mut tab.search {
            search.matches = Query::regex(&search.query, Case::Smart)
                .or_else(|_| Query::literal(&search.query, Case::Smart))
                .map_or_default(|query| tab.session.term().search(&query, SEARCH_LIMIT));
            search.current = search.matches.len().saturating_sub(1);
        }
        self.reveal();
    }

    fn step(&mut self, forward: bool) {
        if let Some(search) = &mut self.tabs[self.active].search
            && !search.matches.is_empty()
        {
            search.current = (search.current + if forward { 1 } else { search.matches.len() - 1 })
                % search.matches.len();
        }
        self.reveal();
    }

    fn reveal(&mut self) {
        let tab = &self.tabs[self.active];
        if let Some(span) = tab
            .search
            .as_ref()
            .and_then(|search| search.matches.get(search.current))
        {
            let mut term = tab.session.term();
            let first = term.grid().history() - term.display_offset();
            if !(first..first + term.lines() - 1).contains(&span.start.line) {
                let delta = term
                    .grid()
                    .history()
                    .saturating_sub(span.start.line.saturating_sub(term.lines() / 2))
                    as isize
                    - term.display_offset() as isize;
                term.scroll_display(delta);
            }
        }
        self.window.request_redraw();
    }

    fn search_key(&mut self, event: &KeyEvent) {
        match (&event.logical_key, &mut self.tabs[self.active].search) {
            (Key::Named(NamedKey::Escape), search) => {
                *search = None;
                self.window.request_redraw();
            }
            (Key::Named(NamedKey::Enter), _) => self.step(self.modifiers.state().shift_key()),
            (Key::Named(NamedKey::Backspace), Some(search)) => {
                search.query.pop();
                self.find();
            }
            (_, Some(search)) => {
                if let Some(text) = event
                    .text
                    .as_deref()
                    .filter(|text| !text.chars().any(char::is_control))
                {
                    search.query.push_str(text);
                    self.find();
                }
            }
            (_, None) => {}
        }
    }

    fn prompt(&mut self, transfer: Transfer) {
        self.ask = Some(Ask {
            transfer,
            path: self
                .locations
                .as_ref()
                .map_or_default(|locations| locations.file.to_string_lossy().into_owned()),
        });
        self.window.request_redraw();
    }

    fn ask_key(&mut self, event: &KeyEvent) {
        match (&event.logical_key, &mut self.ask) {
            (Key::Named(NamedKey::Escape), ask) => *ask = None,
            (Key::Named(NamedKey::Enter), ask) => {
                if let Some(ask) = ask.take() {
                    self.transfer(&ask);
                }
            }
            (Key::Named(NamedKey::Backspace), Some(ask)) => {
                ask.path.pop();
            }
            (_, Some(ask)) => {
                if let Some(text) = event
                    .text
                    .as_deref()
                    .filter(|text| !text.chars().any(char::is_control))
                {
                    ask.path.push_str(text);
                }
            }
            (_, None) => {}
        }
        self.window.request_redraw();
    }

    fn transfer(&mut self, ask: &Ask) {
        let path = dartel_config::expand(&ask.path, self.home.as_deref());
        let words = words(self.config.language);
        let message = match (ask.transfer, &self.locations) {
            (Transfer::Save, _) => match dartel_config::save(&self.config, &path) {
                Ok(()) => format!("{}{}{}", words.saved[0], path.display(), words.saved[1]),
                Err(error) => format!("settings were not saved: {error}"),
            },
            (Transfer::Load, Some(locations)) => {
                match dartel_config::load(&path, &locations.state) {
                    Ok(config) => {
                        self.request = Some(Request::Apply(Box::new(config)));
                        format!("{}{}{}", words.loaded[0], path.display(), words.loaded[1])
                    }
                    Err(error) => format!("settings were not loaded: {error}"),
                }
            }
            (Transfer::Load, None) => {
                "settings were not loaded: the home directory is unknown".to_owned()
            }
        };
        self.notify(message);
    }

    fn apply(&mut self, mut config: Config) {
        let size = config.font_size;
        if size.to_bits() == self.base_size.to_bits() {
            config.font_size = self.config.font_size;
        }
        let scale = self.window.scale_factor();
        if config.font_family != self.config.font_family
            || config.font_fallback != self.config.font_fallback
        {
            if let Some(scene) = scene(Library::load(), &config, scale) {
                self.scene = scene;
            }
        } else if config.font_size.to_bits() != self.config.font_size.to_bits()
            || config.padding.to_bits() != self.config.padding.to_bits()
        {
            self.scene.rescale(
                (config.font_size * scale) as f32,
                (config.padding * scale).round() as i32,
            );
        }
        for tab in &self.tabs {
            tab.session.term().set_palette(config.palette());
        }
        self.base_size = size;
        self.config = config;
        self.caret = None;
        self.arrange();
    }

    fn action(&self, event: &KeyEvent) -> Option<Action> {
        let held = held(self.modifiers.state());
        Action::ALL
            .into_iter()
            .filter_map(|action| {
                let shortcut = self.config.keys.get(action)?;
                let physical = held
                    .contains(shortcut.modifiers)
                    .then(|| reach(shortcut, event))??;
                Some((Reverse(shortcut.modifiers.count()), !physical, action))
            })
            .min_by_key(|(count, logical, _)| (*count, *logical))
            .map(|(_, _, action)| action)
    }

    fn shortcut(&mut self, event: &KeyEvent) -> bool {
        let Some(action) = self.action(event) else {
            return self.modifiers.state().super_key();
        };
        self.perform(action);
        true
    }

    fn perform(&mut self, action: Action) {
        match action {
            Action::Paste => self.paste(),
            Action::Copy => self.copy(),
            Action::CopyOutput => self.copy_output(),
            Action::Search => {
                self.ask = None;
                self.tabs[self.active].search = Some(Search::default());
                self.window.request_redraw();
            }
            Action::PreviousPrompt => self.jump(false),
            Action::NextPrompt => self.jump(true),
            Action::NewTab => {
                if let Err(error) = self.open(self.directory()) {
                    self.notify(format!("a tab could not be opened: {error}"));
                }
            }
            Action::CloseTab => self.close(self.active),
            Action::NewWindow => self.request = Some(Request::Window(self.directory())),
            Action::PreviousTab => self.cycle(false),
            Action::NextTab => self.cycle(true),
            Action::Tab1
            | Action::Tab2
            | Action::Tab3
            | Action::Tab4
            | Action::Tab5
            | Action::Tab6
            | Action::Tab7
            | Action::Tab8
            | Action::Tab9 => {
                if let Some(index) = TABS.iter().position(|tab| *tab == action)
                    && index < self.tabs.len()
                    && index != self.active
                {
                    self.leave();
                    self.select(index);
                }
            }
            Action::ZoomIn => self.zoom(self.config.font_size + 1.0),
            Action::ZoomOut => self.zoom(self.config.font_size - 1.0),
            Action::ZoomReset => self.zoom(self.base_size),
            Action::SaveSettings => self.prompt(Transfer::Save),
            Action::LoadSettings => self.prompt(Transfer::Load),
            Action::PageUp => {
                let page = self.session().term().lines() as isize;
                self.scroll(page);
            }
            Action::PageDown => {
                let page = self.session().term().lines() as isize;
                self.scroll(-page);
            }
            Action::MouseReporting => {
                let tab = &mut self.tabs[self.active];
                tab.mouse = !tab.mouse;
                let words = words(self.config.language);
                let state = if tab.mouse {
                    words.mouse_on
                } else {
                    words.mouse_off
                };
                self.notify(state.to_owned());
            }
            Action::Settings => self.request = Some(Request::Settings),
            Action::CommandPalette => {
                self.palette = match self.palette {
                    Some(_) => None,
                    None => Some(CommandPalette::new(Source::Actions(
                        self.usage_file()
                            .map_or_else(Usage::default, |file| Usage::load(&file)),
                    ))),
                };
                self.ask = None;
                self.tabs[self.active].search = None;
                self.refilter();
            }
            Action::FilterOutput => {
                if self.palette.take().is_none() {
                    self.filter_output();
                }
                self.window.request_redraw();
            }
            Action::RerunCommand => self.rerun(),
        }
    }

    fn usage_file(&self) -> Option<PathBuf> {
        self.locations
            .as_ref()
            .map(|locations| locations.state.with_file_name("palette.txt"))
    }

    fn refilter(&mut self) {
        let words = words(self.config.language);
        if let Some(palette) = &mut self.palette {
            (palette.picks, palette.choices) = match &palette.source {
                Source::Actions(usage) => usage
                    .choices(&palette.query, |action| words.actions[action as usize])
                    .into_iter()
                    .map(|action| {
                        (
                            Pick::Action(action),
                            Choice {
                                text: words.actions[action as usize].to_owned(),
                                hint: self
                                    .config
                                    .keys
                                    .get(action)
                                    .map_or_else(String::new, |shortcut| shortcut.to_string()),
                            },
                        )
                    })
                    .unzip(),
                Source::Lines(lines) => palette::lines(&palette.query, lines, LINE_LIMIT)
                    .into_iter()
                    .map(|index| {
                        (
                            Pick::Line(lines[index].0),
                            Choice {
                                text: lines[index].1.clone(),
                                hint: (index + 1).to_string(),
                            },
                        )
                    })
                    .unzip(),
            };
            palette.selected = 0;
        }
        self.window.request_redraw();
    }

    fn palette_key(&mut self, event: &KeyEvent) {
        let Some(palette) = &mut self.palette else {
            return;
        };
        let count = palette.picks.len().max(1);
        match &event.logical_key {
            Key::Named(NamedKey::Escape) => self.palette = None,
            Key::Named(NamedKey::Enter) => {
                if let Some(mut palette) = self.palette.take() {
                    match (palette.picks.get(palette.selected), &mut palette.source) {
                        (Some(&Pick::Action(action)), Source::Actions(usage)) => {
                            usage.record(action);
                            if let Some(file) = self.usage_file() {
                                usage.save(&file);
                            }
                            self.perform(action);
                        }
                        (Some(&Pick::Line(line)), _) => self.show_line(line),
                        _ => {}
                    }
                }
            }
            Key::Named(NamedKey::ArrowUp) => {
                palette.selected = (palette.selected + count - 1) % count;
            }
            Key::Named(NamedKey::ArrowDown) => palette.selected = (palette.selected + 1) % count,
            Key::Named(NamedKey::Backspace) => {
                palette.query.pop();
                self.refilter();
            }
            _ => {
                if let Some(text) = event
                    .text
                    .as_deref()
                    .filter(|text| !text.chars().any(char::is_control))
                {
                    palette.query.push_str(text);
                    self.refilter();
                }
            }
        }
        self.window.request_redraw();
    }

    fn key(&mut self, event: &KeyEvent) {
        let pressed = event.state == ElementState::Pressed;
        if pressed && (self.shortcut(event) || !self.preedit.is_empty()) {
            return;
        }
        if pressed && self.palette.is_some() {
            self.palette_key(event);
            return;
        }
        if pressed && self.ask.is_some() {
            self.ask_key(event);
            return;
        }
        if pressed && self.tabs[self.active].search.is_some() {
            self.search_key(event);
            return;
        }
        if !pressed
            && (self.commanding()
                || self.action(event).is_some()
                || self.modifiers.state().super_key()
                || self.palette.is_some()
                || self.ask.is_some()
                || self.tabs[self.active].search.is_some()
                || !self.preedit.is_empty())
        {
            return;
        }
        let (modes, keyboard, scrolled) = {
            let term = self.session().term();
            (term.modes(), term.keyboard(), term.display_offset() > 0)
        };
        if let Some(bytes) = input::encode(event, self.modifiers, modes, keyboard) {
            if pressed {
                let hidden = self.blinking
                    && !(self.blink.elapsed().as_millis() / BLINK.as_millis()).is_multiple_of(2);
                self.blink = Instant::now();
                if scrolled {
                    self.session().term().reset_display();
                }
                if self.tabs[self.active].selection.take().is_some() || scrolled || hidden {
                    self.window.request_redraw();
                }
            }
            self.session().send(bytes);
        }
    }

    fn enter(&mut self, text: &str) -> bool {
        if let Some(palette) = &mut self.palette {
            palette.query.push_str(text);
            self.refilter();
            return true;
        }
        match (&mut self.ask, &mut self.tabs[self.active].search) {
            (Some(ask), _) => ask.path.push_str(text),
            (None, Some(search)) => {
                search.query.push_str(text);
                self.find();
            }
            (None, None) => return false,
        }
        true
    }

    fn ime(&mut self, ime: Ime) {
        match ime {
            Ime::Preedit(text, _) => self.preedit = text,
            Ime::Commit(text) => {
                self.preedit.clear();
                if !self.enter(&text) {
                    self.session().send(text.into_bytes());
                }
            }
            Ime::Enabled | Ime::Disabled => self.preedit.clear(),
        }
        self.window.request_redraw();
    }

    fn drop_file(&mut self, path: &Path) {
        if !self.enter(&path.to_string_lossy()) {
            self.type_text(&input::dropped(path));
        }
        self.window.request_redraw();
    }
}

impl ApplicationHandler<Signal> for App {
    fn new_events(&mut self, _event_loop: &ActiveEventLoop, cause: StartCause) {
        if matches!(cause, StartCause::ResumeTimeReached { .. }) {
            for view in &mut self.views {
                if view.drift.is_some_and(|due| due <= Instant::now()) {
                    view.glide();
                }
                if view.deadline().is_some() {
                    view.animation = None;
                    view.window.request_redraw();
                }
            }
            if let Some(settings) = &mut self.settings
                && settings
                    .deadline()
                    .is_some_and(|deadline| deadline <= Instant::now())
            {
                settings.wake();
            }
        }
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if !self.views.is_empty() {
            return;
        }
        match self.view(event_loop, None) {
            Ok(view) => self.views.push(view),
            Err(error) => {
                eprintln!("dartel: {error}");
                event_loop.exit();
            }
        }
        #[cfg(target_os = "macos")]
        self.install_menu();
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, signal: Signal) {
        match signal {
            Signal::Wake(id) => self.signal(event_loop, id, View::wake),
            Signal::Exit(id) => self.signal(event_loop, id, View::close),
            Signal::Control => self.answer(),
            #[cfg(target_os = "macos")]
            Signal::Menu(action) => self.command(event_loop, action),
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if let Some(settings) = &mut self.settings
            && settings.id() == id
        {
            if matches!(event, WindowEvent::CloseRequested) {
                self.settings = None;
            } else if let Some(config) = settings.event(&event) {
                self.adopt(config);
            }
            return;
        }
        let Some(index) = self.views.iter().position(|view| view.window.id() == id) else {
            return;
        };
        let view = &mut self.views[index];
        match event {
            WindowEvent::CloseRequested => {
                for tab in view.tabs.drain(..) {
                    tab.session.close();
                }
            }
            WindowEvent::Resized(size) => view.resize(size),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => view.rescale(scale_factor),
            WindowEvent::RedrawRequested => view.redraw(),
            WindowEvent::Focused(focused) => view.focus(focused),
            WindowEvent::ModifiersChanged(modifiers) => view.modify(modifiers),
            WindowEvent::KeyboardInput { event, .. } => {
                view.key(&event);
                if let Some(request) = view.request.take() {
                    self.serve(event_loop, index, request);
                }
            }
            WindowEvent::Ime(ime) => view.ime(ime),
            WindowEvent::DroppedFile(path) => view.drop_file(&path),
            WindowEvent::MouseWheel { delta, .. } => view.wheel(delta),
            WindowEvent::CursorMoved { position, .. } => view.point(position),
            WindowEvent::CursorLeft { .. } => view.leave_window(),
            WindowEvent::MouseInput { state, button, .. } => view.press(button, state),
            _ => {}
        }
        self.finish(event_loop, index);
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        #[cfg(target_os = "macos")]
        if let Some(menu) = &mut self.menu
            && let Some(view) = self.views.iter().find(|view| view.focused)
        {
            menu.check(view.tabs[view.active].mouse);
        }
        event_loop.set_control_flow(
            self.views
                .iter()
                .filter_map(View::deadline)
                .chain(self.settings.as_ref().and_then(Settings::deadline))
                .min()
                .map_or(ControlFlow::Wait, ControlFlow::WaitUntil),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::overshoot;

    #[test]
    fn pointer_inside_the_text_scrolls_nothing() {
        assert_eq!(overshoot(10.0, 10, 110, 20), 0);
        assert_eq!(overshoot(109.5, 10, 110, 20), 0);
    }

    #[test]
    fn pointer_above_the_text_scrolls_up_one_row_per_line_height() {
        assert_eq!(overshoot(9.5, 10, 110, 20), 1);
        assert_eq!(overshoot(-10.0, 10, 110, 20), 2);
        assert_eq!(overshoot(-50.0, 10, 110, 20), 4);
    }

    #[test]
    fn pointer_below_the_text_scrolls_down_one_row_per_line_height() {
        assert_eq!(overshoot(110.0, 10, 110, 20), -1);
        assert_eq!(overshoot(130.0, 10, 110, 20), -2);
        assert_eq!(overshoot(175.0, 10, 110, 20), -4);
    }
}
