use dartel_config::toml::Error;
use dartel_config::{
    ARGUMENTS, Action, Ambiguous, CELL, COLUMNS, Config, CursorShape, FALLBACK_NAMES, FONT_SIZE,
    HOSTS, Hold, Host, LINES, Language, Ligatures, PADDING, PORT, Parsed, SCROLLBACK, SHADES,
    Warning,
};
use dartel_term::Rgb;
use egui::{ComboBox, DragValue, Grid, RichText, ScrollArea, TextEdit, TextStyle, Ui};

use super::{Settings, hex};
use crate::skill;
use crate::words::{Words, language_name, words};

const LIST_HEIGHT: f32 = 320.0;
const FIELD_WIDTH: f32 = 280.0;
const HEX_WIDTH: f32 = 80.0;
const HOST_WIDTH: f32 = 136.0;
const SELECTION: usize = 19;
const SELECTED_TEXT: usize = 20;

fn swatch(config: &mut Config, index: usize) -> &mut Rgb {
    match index {
        0 => &mut config.foreground,
        1 => &mut config.background,
        2 => &mut config.cursor,
        SELECTION => &mut config.selection_background,
        _ => &mut config.ansi[index - 3],
    }
}

fn color(ui: &mut Ui, label: &str, rgb: &mut Rgb, text: &mut String) -> bool {
    ui.label(label);
    let typed = ui
        .horizontal(|ui| {
            let mut srgb = [rgb.r, rgb.g, rgb.b];
            if ui.color_edit_button_srgb(&mut srgb).changed() {
                *rgb = Rgb::new(srgb[0], srgb[1], srgb[2]);
                *text = hex(*rgb);
            }
            ui.add(
                TextEdit::singleline(text)
                    .font(TextStyle::Monospace)
                    .desired_width(HEX_WIDTH),
            )
            .lost_focus()
        })
        .inner;
    ui.end_row();
    typed
}

fn settle(
    draft: &mut Config,
    message: &mut Option<String>,
    typed: &mut Vec<Warning>,
    result: Result<Parsed, Error>,
) {
    match result {
        Ok(Parsed { config, warnings }) => {
            *draft = config;
            *message = None;
            *typed = warnings;
        }
        Err(error) => {
            *message = Some(error.message);
            typed.clear();
        }
    }
}

fn edit(
    draft: &mut Config,
    message: &mut Option<String>,
    typed: &mut Vec<Warning>,
    key: &str,
    value: &str,
) {
    let result = draft.with(key, value);
    settle(draft, message, typed, result);
}

fn line(ui: &mut Ui, text: &mut String) -> bool {
    ui.add(
        TextEdit::singleline(text)
            .font(TextStyle::Monospace)
            .desired_width(FIELD_WIDTH),
    )
    .lost_focus()
}

fn filled(hosts: &[Host]) -> (Vec<Host>, Vec<Host>) {
    hosts
        .iter()
        .cloned()
        .partition(|host| !host.name.is_empty() && !host.address.is_empty())
}

fn note(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).small().weak());
}

impl Settings {
    pub(super) fn ui(&mut self, ui: &mut Ui) {
        let words = words(self.config.language);
        if self.message.is_some() || !self.typed.is_empty() || !self.warnings.is_empty() {
            egui::Panel::bottom("message").show(ui, |ui| {
                ui.add_space(4.0);
                if let Some(message) = &self.message {
                    ui.colored_label(ui.visuals().error_fg_color, message);
                }
                for warning in self.typed.iter().chain(&self.warnings) {
                    ui.colored_label(ui.visuals().warn_fg_color, words.issue(&warning.issue));
                }
                ui.add_space(4.0);
            });
        }
        egui::CentralPanel::default_margins().show(ui, |ui| {
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                self.general(ui, words);
                self.font(ui, words);
                self.window_section(ui, words);
                self.cursor(ui, words);
                self.shell(ui, words);
                self.mouse(ui, words);
                self.remote(ui, words);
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
            ui.label(words.clipboard_read);
            ui.checkbox(&mut self.draft.clipboard_read, words.enabled);
            ui.end_row();
            ui.label("");
            note(ui, words.clipboard_read_note);
            ui.end_row();
            ui.label(words.confirm_paste);
            ui.checkbox(&mut self.draft.paste.confirm, words.enabled);
            ui.end_row();
            ui.label("");
            note(ui, words.confirm_paste_note);
            ui.end_row();
            #[cfg(target_os = "macos")]
            {
                ui.label(words.option_as_meta);
                ComboBox::from_id_salt("option-as-meta")
                    .selected_text(words.option_keys[self.draft.option_as_meta as usize])
                    .show_ui(ui, |ui| {
                        for (meta, name) in
                            dartel_config::Meta::ALL.into_iter().zip(words.option_keys)
                        {
                            ui.selectable_value(&mut self.draft.option_as_meta, meta, name);
                        }
                    });
                ui.end_row();
                ui.label("");
                note(ui, words.option_as_meta_note);
                ui.end_row();
            }
            ui.label(words.skill);
            ui.vertical(|ui| {
                if ui.button(words.export).clicked() {
                    self.exported = Some(skill::export(self.home.as_deref()));
                }
                match &self.exported {
                    Some(Ok(path)) => {
                        ui.label(path.display().to_string());
                    }
                    Some(Err(error)) => {
                        ui.colored_label(ui.visuals().error_fg_color, error);
                    }
                    None => {}
                }
            });
            ui.end_row();
            ui.label("");
            note(ui, words.skill_note);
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
            ui.label(words.cell_height);
            ui.add(DragValue::new(&mut self.draft.cell_height).range(CELL));
            ui.end_row();
            ui.label(words.cell_width);
            ui.add(DragValue::new(&mut self.draft.cell_width).range(CELL));
            ui.end_row();
            ui.label("");
            note(ui, words.cell_note);
            ui.end_row();
            ui.label(words.ligatures);
            let mut on = self.draft.ligatures == Ligatures::On;
            if ui.checkbox(&mut on, words.enabled).changed() {
                self.draft.ligatures = Ligatures::ALL[usize::from(on)];
            }
            ui.end_row();
            ui.label(words.ambiguous);
            let mut wide = self.draft.ambiguous == Ambiguous::Wide;
            if ui.checkbox(&mut wide, words.enabled).changed() {
                self.draft.ambiguous = Ambiguous::ALL[usize::from(wide)];
            }
            ui.end_row();
            ui.label("");
            note(ui, words.ambiguous_note);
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

    fn cursor(&mut self, ui: &mut Ui, words: &Words) {
        ui.heading(words.cursor);
        Grid::new("cursor").num_columns(2).show(ui, |ui| {
            ui.label(words.shape);
            ComboBox::from_id_salt("shape")
                .selected_text(words.shapes[self.draft.cursor_shape as usize])
                .show_ui(ui, |ui| {
                    for shape in CursorShape::ALL {
                        ui.selectable_value(
                            &mut self.draft.cursor_shape,
                            shape,
                            words.shapes[shape as usize],
                        );
                    }
                });
            ui.end_row();
            ui.label(words.blink);
            ui.checkbox(&mut self.draft.cursor_blink, words.enabled);
            ui.end_row();
            ui.label("");
            note(ui, words.cursor_note);
            ui.end_row();
        });
        ui.add_space(12.0);
    }

    fn shell(&mut self, ui: &mut Ui, words: &Words) {
        ui.heading(words.shell);
        Grid::new("shell").num_columns(2).show(ui, |ui| {
            ui.label(words.program);
            if line(ui, &mut self.program) && self.program != self.draft.program {
                edit(
                    &mut self.draft,
                    &mut self.message,
                    &mut self.typed,
                    "shell.program",
                    &self.program,
                );
                self.program.clone_from(&self.draft.program);
            }
            ui.end_row();
            ui.label("");
            note(ui, words.program_note);
            ui.end_row();
            ui.label(words.arguments);
            ui.vertical(|ui| self.arguments(ui, words));
            ui.end_row();
            ui.label(words.directory);
            if line(ui, &mut self.directory) && self.directory != self.draft.directory {
                edit(
                    &mut self.draft,
                    &mut self.message,
                    &mut self.typed,
                    "shell.directory",
                    &self.directory,
                );
                self.directory.clone_from(&self.draft.directory);
            }
            ui.end_row();
            ui.label("");
            note(ui, words.directory_note);
            ui.end_row();
            ui.label("");
            note(ui, words.new_tabs);
            ui.end_row();
            ui.label(words.hold);
            ComboBox::from_id_salt("hold")
                .selected_text(words.holds[self.draft.hold as usize])
                .show_ui(ui, |ui| {
                    for hold in Hold::ALL {
                        ui.selectable_value(&mut self.draft.hold, hold, words.holds[hold as usize]);
                    }
                });
            ui.end_row();
            ui.label("");
            note(ui, words.hold_note);
            ui.end_row();
        });
        ui.add_space(12.0);
    }

    fn arguments(&mut self, ui: &mut Ui, words: &Words) {
        let mut changed = false;
        let mut removed = None;
        for (index, argument) in self.arguments.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                if ui.small_button(words.remove).clicked() {
                    removed = Some(index);
                }
                changed |= line(ui, argument);
            });
        }
        if let Some(index) = removed {
            self.arguments.remove(index);
            changed = true;
        }
        if ui
            .add_enabled(
                self.arguments.len() < ARGUMENTS,
                egui::Button::new(words.add_argument),
            )
            .clicked()
        {
            self.arguments.push(String::new());
            changed = true;
        }
        if changed && self.arguments != self.draft.arguments {
            let result = self.draft.with_items("shell.arguments", &self.arguments);
            settle(&mut self.draft, &mut self.message, &mut self.typed, result);
            self.arguments.clone_from(&self.draft.arguments);
        }
    }

    fn mouse(&mut self, ui: &mut Ui, words: &Words) {
        ui.heading(words.mouse);
        Grid::new("mouse").num_columns(2).show(ui, |ui| {
            ui.label(words.hide_while_typing);
            ui.checkbox(&mut self.draft.mouse.hide_while_typing, words.enabled);
            ui.end_row();
            ui.label("");
            note(ui, words.mouse_note);
            ui.end_row();
        });
        ui.add_space(12.0);
    }

    fn remote(&mut self, ui: &mut Ui, words: &Words) {
        ui.heading(words.remote);
        Grid::new("remote").num_columns(2).show(ui, |ui| {
            ui.label(words.port);
            ui.add(DragValue::new(&mut self.draft.remote.port).range(PORT));
            ui.end_row();
            ui.label(words.bind);
            if line(ui, &mut self.bind) && self.bind != self.draft.remote.bind.to_string() {
                edit(
                    &mut self.draft,
                    &mut self.message,
                    &mut self.typed,
                    "remote.bind",
                    &self.bind,
                );
                self.bind = self.draft.remote.bind.to_string();
            }
            ui.end_row();
            ui.label("");
            note(ui, words.remote_note);
            ui.end_row();
            ui.label(words.hosts);
            ui.vertical(|ui| self.hosts(ui, words));
            ui.end_row();
            ui.label("");
            note(ui, words.hosts_note);
            ui.end_row();
        });
        ui.add_space(12.0);
    }

    fn hosts(&mut self, ui: &mut Ui, words: &Words) {
        let mut changed = false;
        let mut removed = None;
        for (index, host) in self.hosts.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                if ui.small_button(words.remove).clicked() {
                    removed = Some(index);
                }
                changed |= ui
                    .add(
                        TextEdit::singleline(&mut host.name)
                            .hint_text(words.name)
                            .desired_width(HOST_WIDTH),
                    )
                    .lost_focus();
                changed |= ui
                    .add(
                        TextEdit::singleline(&mut host.address)
                            .font(TextStyle::Monospace)
                            .hint_text(words.address)
                            .desired_width(HOST_WIDTH),
                    )
                    .lost_focus();
            });
        }
        if let Some(index) = removed {
            self.hosts.remove(index);
            changed = true;
        }
        if ui
            .add_enabled(self.hosts.len() < HOSTS, egui::Button::new(words.add_host))
            .clicked()
        {
            self.hosts.push(Host {
                name: String::new(),
                address: String::new(),
            });
        }
        if !changed {
            return;
        }
        let (complete, pending) = filled(&self.hosts);
        if complete != self.draft.remote.hosts {
            let result = self.draft.with_hosts(&complete);
            settle(&mut self.draft, &mut self.message, &mut self.typed, result);
            self.hosts = self
                .draft
                .remote
                .hosts
                .iter()
                .cloned()
                .chain(pending)
                .collect();
        }
    }

    fn colors(&mut self, ui: &mut Ui, words: &Words) {
        ui.heading(words.colors);
        Grid::new("colors").num_columns(2).show(ui, |ui| {
            let entries = [
                (words.foreground, "foreground"),
                (words.background, "background"),
                (words.cursor, "cursor"),
            ]
            .map(|(label, key)| (label.to_owned(), format!("colors.{key}")))
            .into_iter()
            .chain(
                [(words.normal, "normal"), (words.bright, "bright")]
                    .into_iter()
                    .flat_map(|(group, section)| {
                        words.shades.iter().zip(SHADES).map(move |(name, shade)| {
                            (
                                format!("{group} {name}"),
                                format!("colors.{section}.{shade}"),
                            )
                        })
                    }),
            )
            .chain(std::iter::once((
                words.selection.to_owned(),
                "colors.selection.background".to_owned(),
            )));
            for (index, (label, key)) in entries.enumerate() {
                if color(
                    ui,
                    &label,
                    swatch(&mut self.draft, index),
                    &mut self.colors[index],
                ) && self.colors[index] != hex(*swatch(&mut self.draft, index))
                {
                    edit(
                        &mut self.draft,
                        &mut self.message,
                        &mut self.typed,
                        &key,
                        &self.colors[index],
                    );
                    self.colors[index] = hex(*swatch(&mut self.draft, index));
                }
            }
            ui.label(words.selected_text);
            let mut keep = self.draft.selection_foreground.is_none();
            if ui.checkbox(&mut keep, words.keep_text).changed() {
                self.draft.selection_foreground = (!keep).then_some(self.draft.foreground);
                self.colors[SELECTED_TEXT] = hex(self.draft.foreground);
            }
            ui.end_row();
            if let Some(rgb) = self.draft.selection_foreground.as_mut()
                && color(ui, "", rgb, &mut self.colors[SELECTED_TEXT])
                && self.colors[SELECTED_TEXT] != hex(*rgb)
            {
                edit(
                    &mut self.draft,
                    &mut self.message,
                    &mut self.typed,
                    "colors.selection.foreground",
                    &self.colors[SELECTED_TEXT],
                );
                self.colors[SELECTED_TEXT] = hex(self
                    .draft
                    .selection_foreground
                    .unwrap_or(self.draft.foreground));
            }
        });
        ui.add_space(12.0);
    }

    fn shortcuts(&mut self, ui: &mut Ui, words: &Words) {
        ui.heading(words.shortcuts);
        note(ui, words.shortcut_hint);
        Grid::new("shortcuts").num_columns(2).show(ui, |ui| {
            for (index, action) in Action::ALL.into_iter().enumerate() {
                if !action.supported() {
                    continue;
                }
                ui.label(words.actions[index]);
                let response =
                    ui.add(TextEdit::singleline(&mut self.keys[index]).desired_width(FIELD_WIDTH));
                let current = |draft: &Config| {
                    draft
                        .keys
                        .get(action)
                        .map_or_default(|shortcut| shortcut.to_string())
                };
                if response.lost_focus() && self.keys[index] != current(&self.draft) {
                    edit(
                        &mut self.draft,
                        &mut self.message,
                        &mut self.typed,
                        &format!("keys.{}", action.name()),
                        &self.keys[index],
                    );
                    self.keys[index] = current(&self.draft);
                }
                ui.end_row();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use dartel_config::Host;

    use super::filled;

    fn host(name: &str, address: &str) -> Host {
        Host {
            name: name.to_owned(),
            address: address.to_owned(),
        }
    }

    #[test]
    fn rows_with_a_name_and_an_address_are_complete() {
        assert_eq!(
            filled(&[host("work", "box"), host("home", "nas:2200")]),
            (
                vec![host("work", "box"), host("home", "nas:2200")],
                Vec::new()
            )
        );
    }

    #[test]
    fn rows_without_a_name_or_an_address_wait_in_their_order() {
        assert_eq!(
            filled(&[
                host("", "box"),
                host("work", "box"),
                host("home", ""),
                host("", "")
            ]),
            (
                vec![host("work", "box")],
                vec![host("", "box"), host("home", ""), host("", "")]
            )
        );
    }
}
