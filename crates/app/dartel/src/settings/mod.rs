mod sections;
mod text;
mod ui;

use std::error::Error;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use dartel_config::{Action, Config, Host, Warning};
use dartel_render::{Feature, Form, Graphics, Library, Typeface};
use dartel_term::Rgb;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{MouseButton, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::ModifiersState;
use winit::window::{CursorIcon, Window, WindowId};

use crate::words::words;
use ui::{Board, Input};

struct Model {
    config: Config,
    draft: Config,
    keys: Vec<String>,
    colors: Vec<String>,
    program: String,
    arguments: Vec<String>,
    directory: String,
    bind: String,
    hosts: Vec<Host>,
    families: Vec<String>,
    fonts: Vec<String>,
    installed: Vec<String>,
    library: Library,
    features: Vec<Feature>,
    message: Option<String>,
    typed: Vec<Warning>,
    warnings: Vec<Warning>,
    home: Option<PathBuf>,
    exported: Option<Result<PathBuf, String>>,
}

pub enum Request {
    Adopt(Box<Config>),
    Paste,
}

pub struct Settings {
    window: Arc<Window>,
    form: Form,
    board: Board,
    input: Input,
    model: Model,
    modifiers: ModifiersState,
    #[cfg(target_os = "macos")]
    focused: bool,
    deadline: Option<Instant>,
    cursor: CursorIcon,
    ime: Option<[f32; 4]>,
}

impl Model {
    fn check(&mut self) {
        self.features = self.library.features(&self.config.font_family);
        let tags: Vec<[u8; 4]> = self.features.iter().map(|feature| feature.tag).collect();
        self.warnings = self.config.warnings(&self.installed, &tags);
    }
}

fn shortcut_texts(config: &Config) -> Vec<String> {
    Action::ALL
        .iter()
        .map(|action| {
            config
                .keys
                .get(*action)
                .map_or_default(|shortcut| shortcut.to_string())
        })
        .collect()
}

fn hex(rgb: Rgb) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb.r, rgb.g, rgb.b)
}

fn color_texts(config: &Config) -> Vec<String> {
    [config.foreground, config.background, config.cursor]
        .iter()
        .chain(&config.ansi)
        .chain(&[
            config.selection_background,
            config.selection_foreground.unwrap_or(config.foreground),
        ])
        .map(|rgb| hex(*rgb))
        .collect()
}

impl Settings {
    pub fn new(
        event_loop: &ActiveEventLoop,
        graphics: &Rc<Graphics>,
        config: Config,
        families: Vec<(String, bool)>,
        library: Library,
        fonts: [Vec<Typeface>; 2],
        home: Option<PathBuf>,
    ) -> Result<Settings, Box<dyn Error>> {
        let window = Arc::new(
            event_loop.create_window(
                Window::default_attributes()
                    .with_title(words(config.language).title)
                    .with_inner_size(LogicalSize::new(560.0, 680.0)),
            )?,
        );
        let form = Form::new(Arc::clone(&window), graphics, fonts)?;
        window.request_redraw();
        let mut model = Model {
            keys: shortcut_texts(&config),
            colors: color_texts(&config),
            program: config.program.clone(),
            arguments: config.arguments.clone(),
            directory: config.directory.clone(),
            bind: config.remote.bind.to_string(),
            hosts: config.remote.hosts.clone(),
            draft: config.clone(),
            config,
            families: families
                .iter()
                .filter(|(_, monospaced)| *monospaced)
                .map(|(name, _)| name.clone())
                .collect(),
            fonts: families.into_iter().map(|(name, _)| name).collect(),
            installed: library.names(),
            library,
            features: Vec::new(),
            message: None,
            typed: Vec::new(),
            warnings: Vec::new(),
            home,
            exported: None,
        };
        model.check();
        Ok(Settings {
            window,
            form,
            board: Board::default(),
            input: Input::default(),
            model,
            modifiers: ModifiersState::empty(),
            #[cfg(target_os = "macos")]
            focused: true,
            deadline: None,
            cursor: CursorIcon::Default,
            ime: None,
        })
    }

    pub fn id(&self) -> WindowId {
        self.window.id()
    }

    #[cfg(target_os = "macos")]
    pub fn focused(&self) -> bool {
        self.focused
    }

    pub fn focus(&self) {
        self.window.focus_window();
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.deadline
    }

    pub fn wake(&mut self) {
        self.deadline = None;
        self.window.request_redraw();
    }

    pub fn adopt(&mut self, config: &Config) {
        self.window.set_title(words(config.language).title);
        let model = &mut self.model;
        model.config = config.clone();
        model.draft = config.clone();
        model.keys = shortcut_texts(config);
        model.colors = color_texts(config);
        model.program.clone_from(&config.program);
        model.arguments.clone_from(&config.arguments);
        model.directory.clone_from(&config.directory);
        model.bind = config.remote.bind.to_string();
        model.hosts.clone_from(&config.remote.hosts);
        model.check();
        self.window.request_redraw();
    }

    pub fn notify(&mut self, message: String) {
        self.model.message = Some(message);
        self.window.request_redraw();
    }

    pub fn wait(&mut self, paste: u64) {
        self.input.wait(paste);
    }

    pub fn waits(&self, paste: u64) -> bool {
        self.input.waits(paste)
    }

    pub fn fill(&mut self, paste: u64, text: Option<String>) {
        self.input.fill(paste, text);
        self.window.request_redraw();
    }

    #[cfg(target_os = "macos")]
    pub fn copy(&mut self) {
        self.input.copy();
        self.window.request_redraw();
    }

    pub fn event(&mut self, event: &WindowEvent) -> Option<Request> {
        match event {
            WindowEvent::RedrawRequested => {
                return self.redraw().map(Box::new).map(Request::Adopt);
            }
            WindowEvent::Resized(size) => self.form.resize(size.width, size.height),
            #[cfg(target_os = "macos")]
            WindowEvent::Focused(focused) => self.focused = *focused,
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::KeyboardInput { event, .. } => {
                if self.input.key(event, self.modifiers) {
                    return Some(Request::Paste);
                }
            }
            WindowEvent::Ime(ime) => self.input.ime(ime),
            WindowEvent::CursorMoved { position, .. } => self
                .input
                .point(Some([position.x as f32, position.y as f32])),
            WindowEvent::CursorLeft { .. } => self.input.point(None),
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => self.input.button(*state),
            WindowEvent::MouseWheel { delta, .. } => {
                self.input.scroll(*delta, self.window.scale_factor() as f32);
            }
            WindowEvent::ThemeChanged(_) | WindowEvent::ScaleFactorChanged { .. } => {}
            _ => return None,
        }
        self.window.request_redraw();
        None
    }

    fn redraw(&mut self) -> Option<Config> {
        let theme = ui::theme(self.window.theme());
        let scale = self.window.scale_factor() as f32;
        let inner = self.window.inner_size();
        let size = [inner.width as f32, inner.height as f32];
        let input = self.input.batch();
        let model = &mut self.model;
        ui::run(
            &mut self.form,
            &mut self.board,
            &input,
            theme,
            scale,
            size,
            |ui| {
                model.ui(ui);
            },
        );
        if self.board.unsettled() {
            self.form.discard();
            ui::run(
                &mut self.form,
                &mut self.board,
                &self.input.batch(),
                theme,
                scale,
                size,
                |ui| {
                    model.ui(ui);
                },
            );
        }
        let unsettled = self.board.unsettled();
        if !self
            .form
            .present([theme.panel.r, theme.panel.g, theme.panel.b])
            || unsettled
            || self.input.ready()
        {
            self.window.request_redraw();
        }
        if self.board.cursor != self.cursor {
            self.cursor = self.board.cursor;
            self.window.set_cursor(self.cursor);
        }
        if self.board.ime != self.ime {
            if self.board.ime.is_some() != self.ime.is_some() {
                self.window.set_ime_allowed(self.board.ime.is_some());
            }
            if let Some([x, y, width, height]) = self.board.ime {
                self.window.set_ime_cursor_area(
                    PhysicalPosition::new(x, y),
                    PhysicalSize::new(width, height),
                );
            }
            self.ime = self.board.ime;
        }
        self.deadline = self.board.deadline();
        let model = &mut self.model;
        (model.draft != model.config && !self.board.dragging()).then(|| {
            model.config = model.draft.clone();
            model.check();
            model.draft.clone()
        })
    }
}
