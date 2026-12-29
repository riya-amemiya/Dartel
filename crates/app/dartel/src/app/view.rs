use std::collections::VecDeque;
use std::env;
use std::error::Error;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use dartel_config::{Config, Ligatures, Locations, Meta};
use dartel_mux::layout::Arrangement;
use dartel_render::{Atlas, Chosen, Gpu, Graphics, Library, Preedit, Scene, Setup};
use dartel_term::Modes;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::Modifiers;
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::window::{CursorIcon, UserAttentionType, Window, WindowAttributes};

use super::tabs::Place;
use super::{Common, Fonts, Hiding, Pane, View};
use crate::session::{Session, Signal, ambiguous, style_cursor};

#[cfg(target_os = "macos")]
fn option_as_alt(meta: Meta) -> winit::platform::macos::OptionAsAlt {
    use winit::platform::macos::OptionAsAlt;
    match meta {
        Meta::Left => OptionAsAlt::OnlyLeft,
        Meta::Right => OptionAsAlt::OnlyRight,
        Meta::Both => OptionAsAlt::Both,
        Meta::Neither => OptionAsAlt::None,
    }
}

#[cfg(target_os = "macos")]
fn attributes(meta: Meta) -> WindowAttributes {
    use winit::platform::macos::WindowAttributesExtMacOS;
    Window::default_attributes()
        .with_title("Dartel")
        .with_inner_size(LogicalSize::new(800.0, 520.0))
        .with_option_as_alt(option_as_alt(meta))
}

#[cfg(not(target_os = "macos"))]
fn attributes(_: Meta) -> WindowAttributes {
    Window::default_attributes()
        .with_title("Dartel")
        .with_inner_size(LogicalSize::new(800.0, 520.0))
}

fn cell(config: &Config, scale: f64) -> [i32; 2] {
    [config.cell_width, config.cell_height].map(|pixels| (f64::from(pixels) * scale).round() as i32)
}

fn scene(atlas: Atlas, library: Library, config: &Config, size: f64, scale: f64) -> Option<Scene> {
    let features: Vec<Chosen> = config
        .font_features
        .iter()
        .map(|feature| (feature.tag, feature.value))
        .collect();
    let mut scene = Scene::new(
        library,
        Setup {
            family: &config.font_family,
            fallback: &config.font_fallback,
            features: &features,
            ligatures: config.ligatures == Ligatures::On,
        },
        (size * scale) as f32,
        (config.padding * scale).round() as i32,
        cell(config, scale),
    )?;
    scene.set_atlas(atlas);
    Some(scene)
}

impl View {
    pub(super) fn new(
        event_loop: &ActiveEventLoop,
        proxy: EventLoopProxy<Signal>,
        config: Config,
        locations: Option<Locations>,
        fonts: &mut Fonts,
        common: Rc<Common>,
        directory: Option<PathBuf>,
    ) -> Result<View, Box<dyn Error>> {
        let window = Arc::new(event_loop.create_window(attributes(config.option_as_meta))?);
        window.set_ime_allowed(true);
        let scale = window.scale_factor();
        let shared = common.graphics.borrow().upgrade().or_else(|| {
            let hardware = common.hardware.take()?.join().ok()??;
            Some(Rc::new(Graphics::from(hardware)))
        });
        let mut gpu = Gpu::new(Arc::clone(&window), shared.as_ref())?;
        common.graphics.replace(Rc::downgrade(gpu.graphics()));
        let scene = scene(
            gpu.graphics().atlas(),
            fonts.library()?,
            &config,
            common.font_size.get(),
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
        gpu.resize(size.width, size.height);
        let settled = scene.grid_size(size.width, size.height)
            == (config.lines.into(), config.columns.into());
        let mut view = View {
            window,
            gpu,
            scene,
            proxy,
            config,
            locations,
            home: env::var_os("HOME").map(PathBuf::from),
            host: dartel_pty::host_name(),
            size,
            resized: (!settled).then_some(size),
            tabs: Vec::new(),
            labels: Vec::new(),
            states: Vec::new(),
            progress: Vec::new(),
            typed: Vec::new(),
            active: 0,
            arrangement: Arrangement::default(),
            common,
            request: None,
            ask: None,
            palette: None,
            popup: None,
            notice: None,
            notices: VecDeque::new(),
            modifiers: Modifiers::default(),
            preedit: Preedit::default(),
            focused: true,
            seen: Instant::now(),
            pointer: PhysicalPosition::new(0.0, 0.0),
            present: false,
            spot: None,
            hover: None,
            grasped: None,
            icon: CursorIcon::Default,
            hiding: Hiding::Off,
            tapped: None,
            wheel: 0.0,
            pressed: None,
            swallowed: 0,
            reported: None,
            blink: Instant::now(),
            blinking: false,
            animation: None,
            drift: None,
            quiet: None,
            echo: None,
            echoed: None,
            load: Arc::default(),
            grip: None,
            caret: None,
            clicks: None,
        };
        view.arm(view.config.mouse.hide_while_typing);
        view.scene.set_selection(
            view.config.selection_background,
            view.config.selection_foreground,
        );
        view.open(directory, Place::Beside)?;
        Ok(view)
    }

    pub(super) fn session(&self) -> &Session {
        &self.pane().session
    }

    pub(super) fn located(&self, pane: &Pane) -> Option<PathBuf> {
        let term = pane.session.term();
        term.directory()
            .filter(|(host, _)| {
                host.is_empty() || *host == "localhost" || host.eq_ignore_ascii_case(&self.host)
            })
            .map(|(_, path)| PathBuf::from(path))
    }

    pub(super) fn directory(&self) -> Option<PathBuf> {
        self.located(self.tabs.get(self.active)?.pane())
    }

    pub(super) fn zoom(&mut self) {
        self.caret = None;
        self.rescale(self.window.scale_factor());
    }

    pub(super) fn resize(&mut self, size: PhysicalSize<u32>) {
        if size.width == 0 || size.height == 0 {
            return;
        }
        self.resized = Some(size);
        self.window.request_redraw();
    }

    pub(super) fn reshape(&mut self) {
        if let Some(size) = self.resized.take() {
            self.size = size;
            self.gpu.resize(size.width, size.height);
            self.arrange();
        }
    }

    pub(super) fn rescale(&mut self, scale: f64) {
        self.scene.rescale(
            (self.common.font_size.get() * scale) as f32,
            (self.config.padding * scale).round() as i32,
            cell(&self.config, scale),
        );
        self.resize(self.window.inner_size());
    }

    pub(super) fn notify(&mut self, message: String) {
        self.notify_each(vec![message]);
    }

    pub(super) fn notify_each(&mut self, messages: Vec<String>) {
        self.notices = messages.into();
        self.notice = self
            .notices
            .pop_front()
            .map(|message| (message, Instant::now()));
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
            self.popup = None;
        }
        self.focused = focused;
        self.blink = Instant::now();
        if focused {
            self.seen = self.blink;
        }
        self.heed();
        if self.session().modes().contains(Modes::FOCUS) {
            self.session()
                .send(if focused { b"\x1b[I" } else { b"\x1b[O" }.to_vec());
        }
        self.window.request_redraw();
    }

    pub(super) fn apply(&mut self, config: Config) {
        let size = self.common.font_size.get();
        let scale = self.window.scale_factor();
        let (lines, cols) = self.scene.grid_size(self.size.width, self.size.height);
        let refit = cell(&config, scale) != cell(&self.config, scale);
        if config.font_family != self.config.font_family
            || config.font_fallback != self.config.font_fallback
            || config.font_features != self.config.font_features
            || config.ligatures != self.config.ligatures
        {
            if let Some(scene) = scene(
                self.gpu.graphics().atlas(),
                self.scene.library(),
                &config,
                size,
                scale,
            ) {
                self.scene = scene;
            }
        } else if refit
            || config.font_size.to_bits() != self.config.font_size.to_bits()
            || config.padding.to_bits() != self.config.padding.to_bits()
        {
            self.scene.rescale(
                (size * scale) as f32,
                (config.padding * scale).round() as i32,
                cell(&config, scale),
            );
        }
        self.scene
            .set_selection(config.selection_background, config.selection_foreground);
        for pane in self.tabs.iter().flat_map(|tab| &tab.panes) {
            pane.session.set_hold(config.hold);
            let mut term = pane.session.term();
            term.set_palette(config.palette());
            term.set_clipboard_read(config.clipboard_read);
            pane.session.keep_output(&mut term, config.control);
            term.set_ambiguous(ambiguous(&config));
            style_cursor(&mut term, &config);
        }
        #[cfg(target_os = "macos")]
        if config.option_as_meta != self.config.option_as_meta {
            use winit::platform::macos::WindowExtMacOS;
            self.window
                .set_option_as_alt(option_as_alt(config.option_as_meta));
        }
        self.arm(config.mouse.hide_while_typing);
        self.config = config;
        self.caret = None;
        self.arrange();
        if refit && self.window.fullscreen().is_none() && !self.window.is_maximized() {
            let [width, height] = self.scene.window_size(cols, lines);
            if let Some(size) = self
                .window
                .request_inner_size(PhysicalSize::new(width, height))
            {
                self.resize(size);
            }
        }
        self.retitle(self.active);
    }
}
