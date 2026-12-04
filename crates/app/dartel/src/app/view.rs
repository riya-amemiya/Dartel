use std::env;
use std::error::Error;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Instant;

use dartel_config::{Config, FONT_SIZE, Locations};
use dartel_render::{Gpu, Library, Scene};
use dartel_term::Modes;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::Modifiers;
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::window::{CursorIcon, UserAttentionType, Window, WindowAttributes};

use super::{Common, View};
use crate::session::{Session, Signal};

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

fn scene(library: Library, config: &Config, scale: f64) -> Option<Scene> {
    Scene::new(
        library,
        &config.font_family,
        &config.font_fallback,
        (config.font_size * scale) as f32,
        (config.padding * scale).round() as i32,
    )
}

impl View {
    pub(super) fn new(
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
            spot: None,
            hover: None,
            icon: CursorIcon::Default,
            tapped: None,
            wheel: 0.0,
            pressed: None,
            swallowed: 0,
            reported: None,
            blink: Instant::now(),
            blinking: false,
            animation: None,
            drift: None,
            grip: None,
            caret: None,
            clicks: None,
        };
        view.open(directory)?;
        Ok(view)
    }

    pub(super) fn session(&self) -> &Session {
        &self.tabs[self.active].session
    }

    pub(super) fn directory(&self) -> Option<PathBuf> {
        let term = self.tabs.get(self.active)?.session.term();
        term.directory()
            .filter(|(host, _)| {
                host.is_empty() || *host == "localhost" || host.eq_ignore_ascii_case(&self.host)
            })
            .map(|(_, path)| PathBuf::from(path))
    }

    pub(super) fn zoom(&mut self, size: f64) {
        self.config.font_size = size.clamp(*FONT_SIZE.start(), *FONT_SIZE.end());
        self.caret = None;
        self.rescale(self.window.scale_factor());
    }

    pub(super) fn resize(&mut self, size: PhysicalSize<u32>) {
        if size.width == 0 || size.height == 0 {
            return;
        }
        self.size = size;
        self.gpu.resize(size.width, size.height);
        self.arrange();
    }

    pub(super) fn rescale(&mut self, scale: f64) {
        self.scene.rescale(
            (self.config.font_size * scale) as f32,
            (self.config.padding * scale).round() as i32,
        );
        self.resize(self.window.inner_size());
    }

    pub(super) fn notify(&mut self, message: String) {
        self.notice = Some((message, Instant::now()));
        self.window.request_redraw();
    }

    pub(super) fn deliver(&self, bell: bool) {
        if bell && !self.focused {
            self.window
                .request_user_attention(Some(UserAttentionType::Informational));
        }
    }

    pub(super) fn focus(&mut self, focused: bool) {
        if !focused {
            self.loosen();
        }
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

    pub(super) fn apply(&mut self, mut config: Config) {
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
            let mut term = tab.session.term();
            term.set_palette(config.palette());
            term.set_clipboard_read(config.clipboard_read);
        }
        self.base_size = size;
        self.config = config;
        self.caret = None;
        self.arrange();
    }
}
