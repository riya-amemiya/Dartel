use std::error::Error;
use std::sync::Arc;
use std::time::Instant;

use dartel_config::{
    Action, COLUMNS, Config, FALLBACK_NAMES, FONT_SIZE, LINES, Language, PADDING, SCROLLBACK,
};
use dartel_render::Form;
use dartel_term::Rgb;
use egui::{
    ComboBox, Context, DragValue, FontDefinitions, Grid, OutputCommand, RichText, ScrollArea,
    TextEdit, Ui, ViewportId,
};
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, ModifiersState};
use winit::window::{Window, WindowId};

use crate::clipboard;
use crate::words::{Words, language_name, words};

const LIST_HEIGHT: f32 = 320.0;
const FIELD_WIDTH: f32 = 280.0;

pub struct Settings {
    window: Arc<Window>,
    form: Form,
    context: Context,
    state: egui_winit::State,
    config: Config,
    draft: Config,
    keys: Vec<String>,
    families: Vec<String>,
    fonts: Vec<String>,
    message: Option<String>,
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

fn pasting(key: &Key, modifiers: ModifiersState) -> bool {
    matches!(key, Key::Character(text) if text.eq_ignore_ascii_case("v"))
        && if cfg!(target_os = "macos") {
            modifiers.super_key()
        } else {
            modifiers.control_key()
        }
}

fn color(ui: &mut Ui, label: &str, rgb: &mut Rgb) {
    ui.label(label);
    let mut srgb = [rgb.r, rgb.g, rgb.b];
    ui.horizontal(|ui| {
        ui.color_edit_button_srgb(&mut srgb);
        ui.monospace(format!("#{:02X}{:02X}{:02X}", srgb[0], srgb[1], srgb[2]));
    });
    *rgb = Rgb::new(srgb[0], srgb[1], srgb[2]);
    ui.end_row();
}

fn note(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).small().weak());
}

impl Settings {
    pub fn new(
        event_loop: &ActiveEventLoop,
        config: Config,
        families: Vec<(String, bool)>,
        fonts: FontDefinitions,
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
            draft: config.clone(),
            config,
            families: families
                .iter()
                .filter(|(_, monospaced)| *monospaced)
                .map(|(name, _)| name.clone())
                .collect(),
            fonts: families.into_iter().map(|(name, _)| name).collect(),
            message: None,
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
            self.draft.clone()
        })
    }

    fn ui(&mut self, ui: &mut Ui) {
        let words = words(self.config.language);
        if let Some(message) = &self.message {
            egui::Panel::bottom("message").show(ui, |ui| {
                ui.add_space(4.0);
                ui.colored_label(ui.visuals().error_fg_color, message);
                ui.add_space(4.0);
            });
        }
        egui::CentralPanel::default_margins().show(ui, |ui| {
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                self.general(ui, words);
                self.font(ui, words);
                self.window_section(ui, words);
                self.colors(ui, words);
                self.shortcuts(ui, words);
            });
        });
    }

    fn general(&mut self, ui: &mut Ui, words: &Words) {
        ui.heading(words.general);
        Grid::new("general").num_columns(2).show(ui, |ui| {
            ui.label(words.language);
            ComboBox::from_id_salt("language")
                .selected_text(language_name(self.draft.language))
                .show_ui(ui, |ui| {
                    for language in Language::ALL {
                        ui.selectable_value(
                            &mut self.draft.language,
                            language,
                            language_name(language),
                        );
                    }
                });
            ui.end_row();
            ui.label(words.control);
            ui.checkbox(&mut self.draft.control, words.enabled);
            ui.end_row();
            ui.label("");
            note(ui, words.control_note);
            ui.end_row();
        });
        ui.add_space(12.0);
    }

    fn font(&mut self, ui: &mut Ui, words: &Words) {
        ui.heading(words.font);
        Grid::new("font").num_columns(2).show(ui, |ui| {
            ui.label(words.family);
            ComboBox::from_id_salt("family")
                .selected_text(self.draft.font_family.as_str())
                .width(FIELD_WIDTH)
                .height(LIST_HEIGHT)
                .show_ui(ui, |ui| {
                    for name in &self.families {
                        ui.selectable_value(&mut self.draft.font_family, name.clone(), name);
                    }
                });
            ui.end_row();
            ui.label(words.size);
            ui.add(
                DragValue::new(&mut self.draft.font_size)
                    .range(FONT_SIZE)
                    .speed(0.25)
                    .max_decimals(1),
            );
            ui.end_row();
            ui.label(words.fallback);
            ui.vertical(|ui| self.fallback(ui, words));
            ui.end_row();
        });
        ui.add_space(12.0);
    }

    fn fallback(&mut self, ui: &mut Ui, words: &Words) {
        let count = self.draft.font_fallback.len();
        let mut moved = None;
        let mut removed = None;
        for (index, name) in self.draft.font_fallback.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(index > 0, egui::Button::new("\u{2191}").small())
                    .clicked()
                {
                    moved = Some(index - 1);
                }
                if ui
                    .add_enabled(index + 1 < count, egui::Button::new("\u{2193}").small())
                    .clicked()
                {
                    moved = Some(index);
                }
                if ui.small_button(words.remove).clicked() {
                    removed = Some(index);
                }
                ui.label(name);
            });
        }
        if let Some(index) = moved {
            self.draft.font_fallback.swap(index, index + 1);
        }
        if let Some(index) = removed {
            self.draft.font_fallback.remove(index);
        }
        let mut added = None;
        ui.add_enabled_ui(count < FALLBACK_NAMES, |ui| {
            ComboBox::from_id_salt("fallback")
                .selected_text(words.add)
                .width(FIELD_WIDTH)
                .height(LIST_HEIGHT)
                .show_ui(ui, |ui| {
                    for name in self
                        .fonts
                        .iter()
                        .filter(|name| !self.draft.font_fallback.contains(name))
                    {
                        if ui.selectable_label(false, name).clicked() {
                            added = Some(name.clone());
                        }
                    }
                });
        });
        if let Some(name) = added {
            self.draft.font_fallback.push(name);
        }
    }

    fn window_section(&mut self, ui: &mut Ui, words: &Words) {
        ui.heading(words.window);
        Grid::new("window").num_columns(2).show(ui, |ui| {
            ui.label(words.columns);
            ui.add(DragValue::new(&mut self.draft.columns).range(COLUMNS));
            ui.end_row();
            ui.label(words.lines);
            ui.add(DragValue::new(&mut self.draft.lines).range(LINES));
            ui.end_row();
            ui.label("");
            note(ui, words.new_windows);
            ui.end_row();
            ui.label(words.padding);
            ui.add(
                DragValue::new(&mut self.draft.padding)
                    .range(PADDING)
                    .speed(0.25)
                    .max_decimals(1),
            );
            ui.end_row();
            ui.label(words.scrollback);
            ui.add(
                DragValue::new(&mut self.draft.scrollback)
                    .range(SCROLLBACK)
                    .speed(100.0),
            );
            ui.end_row();
            ui.label("");
            note(ui, words.new_tabs);
            ui.end_row();
        });
        ui.add_space(12.0);
    }

    fn colors(&mut self, ui: &mut Ui, words: &Words) {
        ui.heading(words.colors);
        Grid::new("colors").num_columns(2).show(ui, |ui| {
            color(ui, words.foreground, &mut self.draft.foreground);
            color(ui, words.background, &mut self.draft.background);
            color(ui, words.cursor, &mut self.draft.cursor);
            for (group, offset) in [(words.normal, 0), (words.bright, 8)] {
                for (shade, name) in words.shades.iter().enumerate() {
                    color(
                        ui,
                        &format!("{group} {name}"),
                        &mut self.draft.ansi[offset + shade],
                    );
                }
            }
        });
        ui.add_space(12.0);
    }

    fn shortcuts(&mut self, ui: &mut Ui, words: &Words) {
        ui.heading(words.shortcuts);
        note(ui, words.shortcut_hint);
        Grid::new("shortcuts").num_columns(2).show(ui, |ui| {
            for (index, action) in Action::ALL.into_iter().enumerate() {
                ui.label(words.actions[index]);
                let response =
                    ui.add(TextEdit::singleline(&mut self.keys[index]).desired_width(FIELD_WIDTH));
                if response.lost_focus() {
                    match self
                        .draft
                        .with(&format!("keys.{}", action.name()), &self.keys[index])
                    {
                        Ok(config) => {
                            self.draft = config;
                            self.message = None;
                        }
                        Err(error) => self.message = Some(error.message),
                    }
                    self.keys[index] = self
                        .draft
                        .keys
                        .get(action)
                        .map_or_default(|shortcut| shortcut.to_string());
                }
                ui.end_row();
            }
        });
    }
}
