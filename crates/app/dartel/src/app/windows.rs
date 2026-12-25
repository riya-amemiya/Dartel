use std::cell::{Cell, RefCell};
use std::error::Error;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::thread::JoinHandle;

#[cfg(target_os = "macos")]
use dartel_config::{Action, Shortcut};
use dartel_config::{Config, FONT_SIZE, Locations};
use dartel_render::{Hardware, Library};
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};

use super::{App, Common, Early, Fonts, Request, View};
#[cfg(target_os = "macos")]
use super::{Ask, Entry};
use crate::clipboard;
use crate::control::Call;
use crate::hosting::{self, Job, Outcome};
use crate::reload::{self, Reload};
use crate::session::Signal;
use crate::settings::Settings;
use crate::words::words;

impl App {
    pub fn new(
        proxy: EventLoopProxy<Signal>,
        config: Config,
        locations: Option<Locations>,
        library: JoinHandle<Library>,
        hardware: Option<JoinHandle<Option<Hardware>>>,
        early: Early,
    ) -> App {
        early.waker.connect(proxy.clone());
        if let Some(first) = &early.first {
            early.waker.wake(first.session.id());
        }
        let mut app = App {
            proxy,
            common: Rc::new(Common {
                starter: early.starter,
                waker: early.waker,
                spawned: Cell::new(u64::from(early.first.is_some())),
                first: Cell::new(early.first),
                caller: early.caller,
                pastes: Cell::new(0),
                socket: RefCell::new(None),
                font_size: Cell::new(config.font_size),
                graphics: RefCell::new(Weak::new()),
                hardware: Cell::new(hardware),
            }),
            config,
            locations,
            fonts: Fonts {
                scan: Some(library),
                library: None,
                unindexed: None,
            },
            views: Vec::new(),
            settings: None,
            calls: early.calls,
            control: early.control,
            reload: None,
            turn: None,
            #[cfg(target_os = "macos")]
            menu: None,
            #[cfg(target_os = "macos")]
            context: None,
            #[cfg(target_os = "macos")]
            secure: crate::secure::Secure::default(),
        };
        if let Err(message) = app.steer() {
            eprintln!("dartel: {message}");
        }
        if let Some(directory) = app
            .locations
            .as_ref()
            .and_then(|locations| locations.state.parent())
        {
            match Reload::start(directory, app.proxy.clone()) {
                Ok(reload) => app.reload = Some(reload),
                Err(error) => eprintln!("dartel: the reload socket could not be opened: {error}"),
            }
        }
        app
    }

    #[cfg(target_os = "macos")]
    pub(super) fn install_menu(&mut self) {
        let checked = self.menu.as_ref().is_none_or(crate::menu::Bar::checked);
        match crate::menu::Bar::install(
            &self.config.keys,
            self.config.language,
            checked,
            self.secure.wanted(),
            self.proxy.clone(),
        ) {
            Ok(bar) => self.menu = Some(bar),
            Err(error) => eprintln!("dartel: the menu bar could not be built: {error}"),
        }
    }

    fn apply(&mut self, config: Config) {
        if config.font_size.to_bits() != self.config.font_size.to_bits() {
            self.common.font_size.set(config.font_size);
        }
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

    pub(super) fn adopt(&mut self, config: Config) {
        let config = config.tracked(&self.config);
        if let Some(locations) = &self.locations {
            match dartel_config::keep(&config, &locations.state) {
                Ok(()) => {
                    if let Some(directory) = locations.state.parent() {
                        reload::announce(directory);
                    }
                }
                Err(error) => {
                    if let Some(settings) = &mut self.settings {
                        settings.notify(format!("settings were not kept: {error}"));
                    }
                }
            }
        }
        self.apply(config);
    }

    pub(super) fn follow(&mut self) {
        if let Some(locations) = &self.locations {
            let config = dartel_config::active(&locations.state);
            if config != self.config {
                self.apply(config);
            }
        }
    }

    fn open_settings(&mut self, event_loop: &ActiveEventLoop, index: usize) {
        if let Some(settings) = &self.settings {
            settings.focus();
            return;
        }
        let view = &mut self.views[index];
        match Settings::new(
            event_loop,
            view.gpu.graphics(),
            self.config.clone(),
            view.scene.families(),
            view.scene.library(),
            view.scene.interface_fonts(),
            view.home.clone(),
        ) {
            Ok(settings) => self.settings = Some(settings),
            Err(error) => view.notify(format!("the settings window could not be opened: {error}")),
        }
    }

    pub(super) fn paste_settings(&mut self) {
        if let Some(settings) = &mut self.settings
            && let Some(paste) = self.common.read(&self.proxy, clipboard::Job::Read)
        {
            settings.wait(paste);
        }
    }

    fn host(&mut self, index: usize, job: Job) {
        let caller = self.common.caller.clone();
        let proxy = self.proxy.clone();
        let window = self.views[index].window.id();
        let directory = self
            .locations
            .as_ref()
            .and_then(|locations| locations.state.parent())
            .map(Path::to_path_buf);
        if let Err(error) = hosting::spawn(job, directory, move |outcome| {
            let _ = caller.send(Call::Hosted(window, outcome));
            let _ = proxy.send_event(Signal::Control);
        }) {
            let view = &mut self.views[index];
            view.notify(hosting::text(
                &Outcome::Failed(job, error.to_string()),
                words(view.config.language),
            ));
        }
    }

    fn zoom(&mut self, size: f64) {
        self.common
            .font_size
            .set(size.clamp(*FONT_SIZE.start(), *FONT_SIZE.end()));
        for view in &mut self.views {
            view.zoom();
        }
    }

    pub(super) fn view(
        &mut self,
        event_loop: &ActiveEventLoop,
        directory: Option<PathBuf>,
    ) -> Result<View, Box<dyn Error>> {
        View::new(
            event_loop,
            self.proxy.clone(),
            self.config.clone(),
            self.locations.clone(),
            &mut self.fonts,
            Rc::clone(&self.common),
            directory,
        )
    }

    pub(super) fn locate(&self, id: u64) -> Option<(usize, (usize, usize))> {
        self.views
            .iter()
            .enumerate()
            .find_map(|(window, view)| view.position(id).map(|place| (window, place)))
    }

    pub(super) fn serve(&mut self, event_loop: &ActiveEventLoop, index: usize, request: Request) {
        match request {
            Request::Window(directory) => match self.view(event_loop, directory) {
                Ok(view) => self.views.push(view),
                Err(error) => {
                    self.views[index].notify(format!("a window could not be opened: {error}"));
                }
            },
            Request::Apply(config) => self.apply(*config),
            Request::Adopt(config) => self.adopt(*config),
            Request::Zoom(size) => self.zoom(size),
            Request::Settings => self.open_settings(event_loop, index),
            Request::Host(job) => self.host(index, job),
            #[cfg(target_os = "macos")]
            Request::Quit => self.exit(event_loop),
            #[cfg(target_os = "macos")]
            Request::Menu => self.pop_up(index),
            #[cfg(target_os = "macos")]
            Request::SecureInput => {
                self.secure.toggle();
                self.guard();
                if let Some(menu) = &mut self.menu {
                    menu.mark(self.secure.wanted());
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    fn pop_up(&mut self, index: usize) {
        let view = &self.views[index];
        let menu = view.context_menu();
        let items: Vec<Option<(&str, Option<Shortcut>)>> = menu
            .entries
            .iter()
            .zip(&menu.choices)
            .map(|(entry, choice)| {
                entry.zip(choice.as_ref()).map(|(entry, choice)| {
                    (
                        choice.text.as_str(),
                        match entry {
                            Entry::Action(action) => self.config.keys.get(action),
                            Entry::OpenLink | Entry::CopyLink => None,
                        },
                    )
                })
            })
            .collect();
        if crate::menu::pop_up(&view.window, &items, [menu.at.x, menu.at.y]) {
            self.context = Some((view.window.id(), menu));
        }
    }

    #[cfg(target_os = "macos")]
    pub(super) fn choose(&mut self, event_loop: &ActiveEventLoop, index: usize) {
        let Some((id, menu)) = self.context.take() else {
            return;
        };
        let Some(window) = self.views.iter().position(|view| view.window.id() == id) else {
            return;
        };
        self.views[window].choose(&menu, index);
        if let Some(request) = self.views[window].request.take() {
            self.serve(event_loop, window, request);
        }
        self.finish(event_loop, window);
    }

    #[cfg(target_os = "macos")]
    pub(super) fn guard(&mut self) {
        let active = self.views.iter().any(|view| view.focused)
            || self.settings.as_ref().is_some_and(Settings::focused);
        self.secure.follow(active);
    }

    #[cfg(target_os = "macos")]
    pub(super) fn quit(&mut self, event_loop: &ActiveEventLoop) {
        if !self.views.iter().any(View::busy) {
            return self.exit(event_loop);
        }
        let Some(index) = self
            .views
            .iter()
            .position(|view| view.focused)
            .or(self.views.len().checked_sub(1))
        else {
            return;
        };
        let view = &mut self.views[index];
        if !view.focused {
            view.window.focus_window();
        }
        view.confirm(Ask::Quit);
    }

    #[cfg(target_os = "macos")]
    fn exit(&mut self, event_loop: &ActiveEventLoop) {
        for view in &mut self.views {
            view.close_tabs();
        }
        self.views.clear();
        self.settings = None;
        self.control = None;
        self.reload = None;
        self.secure.release();
        event_loop.exit();
    }

    pub(super) fn finish(&mut self, event_loop: &ActiveEventLoop, index: usize) {
        if self
            .views
            .get(index)
            .is_some_and(|view| view.tabs.is_empty())
        {
            self.views.remove(index);
            if self.views.is_empty() {
                self.control = None;
                self.reload = None;
                #[cfg(target_os = "macos")]
                self.secure.release();
                event_loop.exit();
            }
        }
    }

    pub(super) fn signal(
        &mut self,
        event_loop: &ActiveEventLoop,
        id: u64,
        deliver: impl FnOnce(&mut View, (usize, usize)),
    ) {
        if let Some((window, place)) = self.locate(id) {
            deliver(&mut self.views[window], place);
            self.finish(event_loop, window);
        }
    }

    #[cfg(target_os = "macos")]
    pub(super) fn command(&mut self, event_loop: &ActiveEventLoop, action: Action) {
        if let Some(settings) = &mut self.settings
            && settings.focused()
        {
            match action {
                Action::Paste => return self.paste_settings(),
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
