mod sections;

use std::error::Error;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use dartel_config::{Action, Config, Host, Warning};
use dartel_render::Form;
use dartel_term::Rgb;
use egui::{Context, FontDefinitions, OutputCommand, ViewportId};
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, ModifiersState};
use winit::window::{Window, WindowId};

use crate::clipboard;
use crate::words::words;

pub struct Settings {
    window: Arc<Window>,
    form: Form,
    context: Context,
    state: egui_winit::State,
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
    message: Option<String>,
    typed: Vec<Warning>,
    warnings: Vec<Warning>,
    home: Option<PathBuf>,
    exported: Option<Result<PathBuf, String>>,
    modifiers: ModifiersState,
    #[cfg(target_os = "macos")]
    focused: bool,
    deadline: Option<Instant>,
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

fn pasting(key: &Key, modifiers: ModifiersState) -> bool {
    matches!(key, Key::Character(text) if text.eq_ignore_ascii_case("v"))
        && if cfg!(target_os = "macos") {
            modifiers.super_key()
        } else {
            modifiers.control_key()
        }
}

impl Settings {
    pub fn new(
        event_loop: &ActiveEventLoop,
        config: Config,
        families: Vec<(String, bool)>,
        installed: Vec<String>,
        fonts: FontDefinitions,
        home: Option<PathBuf>,
    ) -> Result<Settings, Box<dyn Error>> {
        let window = Arc::new(
            event_loop.create_window(
                Window::default_attributes()
                    .with_title(words(config.language).title)
                    .with_inner_size(LogicalSize::new(560.0, 680.0)),
            )?,
        );
        let form = Form::new(Arc::clone(&window))?;
        let context = Context::default();
        context.set_fonts(fonts);
        let state = egui_winit::State::new(
            context.clone(),
            ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            window.theme(),
            Some(form.max_texture_side()),
        );
        window.request_redraw();
        Ok(Settings {
            window,
            form,
            context,
            state,
            keys: shortcut_texts(&config),
            colors: color_texts(&config),
            warnings: config.warnings(&installed),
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
            installed,
            message: None,
            typed: Vec::new(),
            home,
            exported: None,
            modifiers: ModifiersState::empty(),
            #[cfg(target_os = "macos")]
            focused: true,
            deadline: None,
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
        self.config = config.clone();
        self.draft = config.clone();
        self.keys = shortcut_texts(config);
        self.colors = color_texts(config);
        self.warnings = config.warnings(&self.installed);
        self.program.clone_from(&config.program);
        self.arguments.clone_from(&config.arguments);
        self.directory.clone_from(&config.directory);
        self.bind = config.remote.bind.to_string();
        self.hosts.clone_from(&config.remote.hosts);
        self.window.request_redraw();
    }

    pub fn notify(&mut self, message: String) {
        self.message = Some(message);
        self.window.request_redraw();
    }

    #[cfg(target_os = "macos")]
    pub fn paste(&mut self) {
        if let Some(text) = clipboard::read() {
            self.state
                .egui_input_mut()
                .events
                .push(egui::Event::Paste(text));
            self.window.request_redraw();
        }
    }

    #[cfg(target_os = "macos")]
    pub fn copy(&mut self) {
        self.state.egui_input_mut().events.push(egui::Event::Copy);
        self.window.request_redraw();
    }

    pub fn event(&mut self, event: &WindowEvent) -> Option<Config> {
        match event {
            WindowEvent::RedrawRequested => return self.redraw(),
            WindowEvent::Resized(size) => self.form.resize(size.width, size.height),
            #[cfg(target_os = "macos")]
            WindowEvent::Focused(focused) => self.focused = *focused,
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::KeyboardInput { event, .. }
                if event.state.is_pressed() && pasting(&event.logical_key, self.modifiers) =>
            {
                if let Some(text) = clipboard::read() {
                    self.state.set_clipboard_text(text);
                }
            }
            _ => {}
        }
        if self.state.on_window_event(&self.window, event).repaint {
            self.window.request_redraw();
        }
        None
    }

    fn redraw(&mut self) -> Option<Config> {
        let input = self.state.take_egui_input(&self.window);
        let context = self.context.clone();
        let mut output = context.run_ui(input, |ui| self.ui(ui));
        for command in &output.platform_output.commands {
            if let OutputCommand::CopyText(text) = command {
                clipboard::write(text);
            }
        }
        self.state
            .handle_platform_output(&self.window, output.platform_output);
        let primitives = context.tessellate(output.shapes, output.pixels_per_point);
        if !self.form.draw(
            &mut output.textures_delta,
            &primitives,
            output.pixels_per_point,
        ) {
            self.window.request_redraw();
        }
        self.deadline = output
            .viewport_output
            .get(&ViewportId::ROOT)
            .and_then(|viewport| Instant::now().checked_add(viewport.repaint_delay));
        if self
            .deadline
            .is_some_and(|deadline| deadline <= Instant::now())
        {
            self.deadline = None;
            self.window.request_redraw();
        }
        (self.draft != self.config && context.dragged_id().is_none()).then(|| {
            self.config = self.draft.clone();
            self.warnings = self.config.warnings(&self.installed);
            self.draft.clone()
        })
    }
}
