use std::ops::RangeInclusive;

use dartel_config::toml::Error;
use dartel_config::{
    ARGUMENTS, Action, Ambiguous, CELL, COLUMNS, Config, CursorShape, FALLBACK_NAMES, FEATURES,
    FONT_SIZE, FontFeature, HOSTS, Hold, Host, LINES, Language, Ligatures, PADDING, PORT, Parsed,
    SCROLLBACK, SHADES, Scope, Warning,
};
use dartel_render::Feature;
use dartel_term::Rgb;

use super::ui::{Id, Ui};
use super::{Model, hex};
use crate::skill;
use crate::words::{Words, language_name, words};

const LIST_HEIGHT: f32 = 320.0;
const FIELD_WIDTH: f32 = 280.0;
const HEX_WIDTH: f32 = 80.0;
const HOST_WIDTH: f32 = 136.0;
const SECTION: f32 = 12.0;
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

fn color(ui: &mut Ui, index: usize, label: &str, rgb: &mut Rgb, text: &mut String) -> bool {
    ui.row(label, |ui| {
        ui.horizontal(|ui| {
            if ui.color(Id("color", index), rgb) {
                *text = hex(*rgb);
            }
            ui.field(Id("hex", index), text, true, HEX_WIDTH, "")
        })
    })
}

fn titled(chosen: FontFeature, features: &[Feature]) -> String {
    match features
        .iter()
        .find(|feature| feature.tag == chosen.tag)
        .and_then(|feature| feature.name.as_ref())
    {
        Some(name) => format!("{chosen}  {name}"),
        None => chosen.to_string(),
    }
}

fn offered(features: &[Feature], chosen: &[FontFeature]) -> Vec<FontFeature> {
    features
        .iter()
        .filter(|feature| chosen.iter().all(|kept| kept.tag != feature.tag))
        .filter_map(|feature| FontFeature::new(feature.tag, u16::from(!feature.standard)))
        .collect()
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

fn line(ui: &mut Ui, id: Id, text: &mut String) -> bool {
    ui.field(id, text, true, FIELD_WIDTH, "")
}

fn whole<T>(ui: &mut Ui, id: Id, value: &mut T, range: RangeInclusive<i64>, speed: f64)
where
    T: Copy + Into<i64> + TryFrom<i64>,
{
    let mut number = (*value).into() as f64;
    if ui.number(
        id,
        &mut number,
        *range.start() as f64..=*range.end() as f64,
        speed,
        0,
    ) && let Ok(next) = T::try_from(number as i64)
    {
        *value = next;
    }
}

fn choose<T: Copy + PartialEq>(ui: &mut Ui, value: &mut T, all: &[T], names: &[&str]) {
    let selected = all.iter().position(|item| item == value);
    let text = selected.map_or("", |index| names[index]);
    if let Some(index) = ui.combo(text, names, selected, None) {
        *value = all[index];
    }
}

fn filled(hosts: &[Host]) -> (Vec<Host>, Vec<Host>) {
    hosts
        .iter()
        .cloned()
        .partition(|host| !host.name.is_empty() && !host.address.is_empty())
}

impl Model {
    pub(super) fn ui(&mut self, ui: &mut Ui) {
        let words = words(self.config.language);
        let theme = ui.theme();
        let messages: Vec<(String, Rgb)> = self
            .message
            .iter()
            .map(|message| (message.clone(), theme.error))
            .chain(
                self.typed
                    .iter()
                    .chain(&self.warnings)
                    .map(|warning| (words.issue(&warning.issue), theme.warning)),
            )
            .collect();
        let height = ui.footer(&messages);
        ui.scroll(height, |ui| {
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
    }

    fn general(&mut self, ui: &mut Ui, words: &Words) {
        ui.heading(words.general);
        ui.grid("general", |ui| {
            ui.row(words.language, |ui| {
                let names = Language::ALL.map(language_name);
                choose(ui, &mut self.draft.language, &Language::ALL, &names);
            });
            ui.row(words.control, |ui| {
                ui.checkbox(&mut self.draft.control, words.enabled)
            });
            ui.row(words.control_scope, |ui| {
                choose(
                    ui,
                    &mut self.draft.control_scope,
                    &Scope::ALL,
                    &words.control_scopes,
                );
            });
            ui.row("", |ui| ui.note(words.control_note));
            ui.row(words.clipboard_read, |ui| {
                ui.checkbox(&mut self.draft.clipboard_read, words.enabled)
            });
            ui.row("", |ui| ui.note(words.clipboard_read_note));
            ui.row(words.confirm_paste, |ui| {
                ui.checkbox(&mut self.draft.paste.confirm, words.enabled)
            });
            ui.row("", |ui| ui.note(words.confirm_paste_note));
            #[cfg(target_os = "macos")]
            {
                ui.row(words.option_as_meta, |ui| {
                    choose(
                        ui,
                        &mut self.draft.option_as_meta,
                        &dartel_config::Meta::ALL,
                        &words.option_keys,
                    );
                });
                ui.row("", |ui| ui.note(words.option_as_meta_note));
            }
            ui.row(words.skill, |ui| {
                if ui.button(words.export) {
                    self.exported = Some(skill::export(self.home.as_deref()));
                }
                match &self.exported {
                    Some(Ok(path)) => ui.label(&path.display().to_string()),
                    Some(Err(error)) => ui.tinted(error, ui.theme().error),
                    None => {}
                }
            });
            ui.row("", |ui| ui.note(words.skill_note));
        });
        ui.space(SECTION);
    }

    fn font(&mut self, ui: &mut Ui, words: &Words) {
        ui.heading(words.font);
        ui.grid("font", |ui| {
            ui.row(words.family, |ui| {
                let names: Vec<&str> = self.families.iter().map(String::as_str).collect();
                let selected = self
                    .families
                    .iter()
                    .position(|name| *name == self.draft.font_family);
                if let Some(index) = ui.combo(
                    &self.draft.font_family,
                    &names,
                    selected,
                    Some([FIELD_WIDTH, LIST_HEIGHT]),
                ) {
                    self.draft.font_family.clone_from(&self.families[index]);
                }
            });
            ui.row(words.size, |ui| {
                ui.number(
                    Id("font-size", 0),
                    &mut self.draft.font_size,
                    FONT_SIZE,
                    0.25,
                    1,
                )
            });
            ui.row(words.cell_height, |ui| {
                whole(
                    ui,
                    Id("cell-height", 0),
                    &mut self.draft.cell_height,
                    CELL,
                    1.0,
                );
            });
            ui.row(words.cell_width, |ui| {
                whole(
                    ui,
                    Id("cell-width", 0),
                    &mut self.draft.cell_width,
                    CELL,
                    1.0,
                );
            });
            ui.row("", |ui| ui.note(words.cell_note));
            ui.row(words.ligatures, |ui| {
                let mut on = self.draft.ligatures == Ligatures::On;
                if ui.checkbox(&mut on, words.enabled) {
                    self.draft.ligatures = Ligatures::ALL[usize::from(on)];
                }
            });
            ui.row(words.features, |ui| self.features(ui, words));
            ui.row(words.ambiguous, |ui| {
                let mut wide = self.draft.ambiguous == Ambiguous::Wide;
                if ui.checkbox(&mut wide, words.enabled) {
                    self.draft.ambiguous = Ambiguous::ALL[usize::from(wide)];
                }
            });
            ui.row("", |ui| ui.note(words.ambiguous_note));
            ui.row(words.fallback, |ui| self.fallback(ui, words));
        });
        ui.space(SECTION);
    }

    fn features(&mut self, ui: &mut Ui, words: &Words) {
        let mut removed = None;
        for (index, feature) in self.draft.font_features.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.small_button(words.remove) {
                    removed = Some(index);
                }
                ui.label(&titled(*feature, &self.features));
            });
        }
        if let Some(index) = removed {
            self.draft.font_features.remove(index);
        }
        let offered = offered(&self.features, &self.draft.font_features);
        let texts: Vec<String> = offered
            .iter()
            .map(|feature| titled(*feature, &self.features))
            .collect();
        let items: Vec<&str> = texts.iter().map(String::as_str).collect();
        let open = !items.is_empty() && self.draft.font_features.len() < FEATURES;
        let added = ui.enabled(open, |ui| {
            ui.combo(
                words.add_feature,
                &items,
                None,
                Some([FIELD_WIDTH, LIST_HEIGHT]),
            )
        });
        if let Some(index) = added {
            self.draft.font_features.push(offered[index]);
        }
    }

    fn fallback(&mut self, ui: &mut Ui, words: &Words) {
        let count = self.draft.font_fallback.len();
        let mut moved = None;
        let mut removed = None;
        for (index, name) in self.draft.font_fallback.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.enabled(index > 0, |ui| ui.small_button("\u{2191}")) {
                    moved = Some(index - 1);
                }
                if ui.enabled(index + 1 < count, |ui| ui.small_button("\u{2193}")) {
                    moved = Some(index);
                }
                if ui.small_button(words.remove) {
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
        let names: Vec<&str> = self
            .fonts
            .iter()
            .filter(|name| !self.draft.font_fallback.contains(name))
            .map(String::as_str)
            .collect();
        let added = ui.enabled(count < FALLBACK_NAMES, |ui| {
            ui.combo(words.add, &names, None, Some([FIELD_WIDTH, LIST_HEIGHT]))
        });
        if let Some(index) = added {
            let name = names[index].to_owned();
            self.draft.font_fallback.push(name);
        }
    }

    fn window_section(&mut self, ui: &mut Ui, words: &Words) {
        ui.heading(words.window);
        ui.grid("window", |ui| {
            ui.row(words.columns, |ui| {
                whole(ui, Id("columns", 0), &mut self.draft.columns, COLUMNS, 1.0);
            });
            ui.row(words.lines, |ui| {
                whole(ui, Id("lines", 0), &mut self.draft.lines, LINES, 1.0);
            });
            ui.row("", |ui| ui.note(words.new_windows));
            ui.row(words.padding, |ui| {
                ui.number(Id("padding", 0), &mut self.draft.padding, PADDING, 0.25, 1)
            });
            ui.row(words.scrollback, |ui| {
                whole(
                    ui,
                    Id("scrollback", 0),
                    &mut self.draft.scrollback,
                    SCROLLBACK,
                    100.0,
                );
            });
            ui.row("", |ui| ui.note(words.new_tabs));
        });
        ui.space(SECTION);
    }

    fn cursor(&mut self, ui: &mut Ui, words: &Words) {
        ui.heading(words.cursor);
        ui.grid("cursor", |ui| {
            ui.row(words.shape, |ui| {
                choose(
                    ui,
                    &mut self.draft.cursor_shape,
                    &CursorShape::ALL,
                    &words.shapes,
                );
            });
            ui.row(words.blink, |ui| {
                ui.checkbox(&mut self.draft.cursor_blink, words.enabled)
            });
            ui.row("", |ui| ui.note(words.cursor_note));
        });
        ui.space(SECTION);
    }

    fn shell(&mut self, ui: &mut Ui, words: &Words) {
        ui.heading(words.shell);
        ui.grid("shell", |ui| {
            ui.row(words.program, |ui| {
                if line(ui, Id("program", 0), &mut self.program)
                    && self.program != self.draft.program
                {
                    edit(
                        &mut self.draft,
                        &mut self.message,
                        &mut self.typed,
                        "shell.program",
                        &self.program,
                    );
                    self.program.clone_from(&self.draft.program);
                }
            });
            ui.row("", |ui| ui.note(words.program_note));
            ui.row(words.arguments, |ui| self.arguments(ui, words));
            ui.row(words.directory, |ui| {
                if line(ui, Id("directory", 0), &mut self.directory)
                    && self.directory != self.draft.directory
                {
                    edit(
                        &mut self.draft,
                        &mut self.message,
                        &mut self.typed,
                        "shell.directory",
                        &self.directory,
                    );
                    self.directory.clone_from(&self.draft.directory);
                }
            });
            ui.row("", |ui| ui.note(words.directory_note));
            ui.row("", |ui| ui.note(words.new_tabs));
            ui.row(words.hold, |ui| {
                choose(ui, &mut self.draft.hold, &Hold::ALL, &words.holds);
            });
            ui.row("", |ui| ui.note(words.hold_note));
        });
        ui.space(SECTION);
    }

    fn arguments(&mut self, ui: &mut Ui, words: &Words) {
        let mut changed = false;
        let mut removed = None;
        for (index, argument) in self.arguments.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                if ui.small_button(words.remove) {
                    removed = Some(index);
                }
                changed |= line(ui, Id("argument", index), argument);
            });
        }
        if let Some(index) = removed {
            self.arguments.remove(index);
            changed = true;
        }
        if ui.enabled(self.arguments.len() < ARGUMENTS, |ui| {
            ui.button(words.add_argument)
        }) {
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
        ui.grid("mouse", |ui| {
            ui.row(words.hide_while_typing, |ui| {
                ui.checkbox(&mut self.draft.mouse.hide_while_typing, words.enabled)
            });
            ui.row("", |ui| ui.note(words.mouse_note));
        });
        ui.space(SECTION);
    }

    fn remote(&mut self, ui: &mut Ui, words: &Words) {
        ui.heading(words.remote);
        ui.grid("remote", |ui| {
            ui.row(words.port, |ui| {
                whole(ui, Id("port", 0), &mut self.draft.remote.port, PORT, 1.0);
            });
            ui.row(words.bind, |ui| {
                if line(ui, Id("bind", 0), &mut self.bind)
                    && self.bind != self.draft.remote.bind.to_string()
                {
                    edit(
                        &mut self.draft,
                        &mut self.message,
                        &mut self.typed,
                        "remote.bind",
                        &self.bind,
                    );
                    self.bind = self.draft.remote.bind.to_string();
                }
            });
            ui.row("", |ui| ui.note(words.remote_note));
            ui.row(words.hosts, |ui| self.hosts(ui, words));
            ui.row("", |ui| ui.note(words.hosts_note));
        });
        ui.space(SECTION);
    }

    fn hosts(&mut self, ui: &mut Ui, words: &Words) {
        let mut changed = false;
        let mut removed = None;
        for (index, host) in self.hosts.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                if ui.small_button(words.remove) {
                    removed = Some(index);
                }
                changed |= ui.field(
                    Id("host-name", index),
                    &mut host.name,
                    false,
                    HOST_WIDTH,
                    words.name,
                );
                changed |= ui.field(
                    Id("host-address", index),
                    &mut host.address,
                    true,
                    HOST_WIDTH,
                    words.address,
                );
            });
        }
        if let Some(index) = removed {
            self.hosts.remove(index);
            changed = true;
        }
        if ui.enabled(self.hosts.len() < HOSTS, |ui| ui.button(words.add_host)) {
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
        ui.grid("colors", |ui| {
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
                    index,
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
            ui.row(words.selected_text, |ui| {
                let mut keep = self.draft.selection_foreground.is_none();
                if ui.checkbox(&mut keep, words.keep_text) {
                    self.draft.selection_foreground = (!keep).then_some(self.draft.foreground);
                    self.colors[SELECTED_TEXT] = hex(self.draft.foreground);
                }
            });
            if let Some(rgb) = self.draft.selection_foreground.as_mut()
                && color(ui, SELECTED_TEXT, "", rgb, &mut self.colors[SELECTED_TEXT])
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
        ui.space(SECTION);
    }

    fn shortcuts(&mut self, ui: &mut Ui, words: &Words) {
        ui.heading(words.shortcuts);
        ui.note(words.shortcut_hint);
        ui.grid("shortcuts", |ui| {
            for (index, action) in Action::ALL.into_iter().enumerate() {
                if !action.supported() {
                    continue;
                }
                let current = |draft: &Config| {
                    draft
                        .keys
                        .get(action)
                        .map_or_default(|shortcut| shortcut.to_string())
                };
                ui.row(words.actions[index], |ui| {
                    if ui.field(
                        Id("key", index),
                        &mut self.keys[index],
                        false,
                        FIELD_WIDTH,
                        "",
                    ) && self.keys[index] != current(&self.draft)
                    {
                        edit(
                            &mut self.draft,
                            &mut self.message,
                            &mut self.typed,
                            &format!("keys.{}", action.name()),
                            &self.keys[index],
                        );
                        self.keys[index] = current(&self.draft);
                    }
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use dartel_config::{FontFeature, Host};
    use dartel_render::Feature;

    use super::{filled, offered, titled};

    fn chosen(text: &str) -> FontFeature {
        FontFeature::parse(text).unwrap()
    }

    fn features() -> Vec<Feature> {
        vec![
            Feature {
                tag: *b"calt",
                name: None,
                standard: true,
            },
            Feature {
                tag: *b"ss01",
                name: Some("Classic construction".to_owned()),
                standard: false,
            },
            Feature {
                tag: *b"zero",
                name: None,
                standard: false,
            },
        ]
    }

    fn host(name: &str, address: &str) -> Host {
        Host {
            name: name.to_owned(),
            address: address.to_owned(),
        }
    }

    #[test]
    fn feature_with_a_name_in_the_font_shows_it() {
        assert_eq!(
            titled(chosen("ss01"), &features()),
            "ss01  Classic construction"
        );
    }

    #[test]
    fn feature_without_a_name_in_the_font_shows_its_tag() {
        assert_eq!(titled(chosen("-calt"), &features()), "-calt");
        assert_eq!(titled(chosen("cv01=2"), &features()), "cv01=2");
    }

    #[test]
    fn features_that_are_not_chosen_are_offered() {
        assert_eq!(
            offered(&features(), &[chosen("zero")]),
            [chosen("-calt"), chosen("ss01")]
        );
    }

    #[test]
    fn feature_chosen_with_another_value_is_not_offered() {
        assert_eq!(
            offered(&features(), &[chosen("calt"), chosen("-zero")]),
            [chosen("ss01")]
        );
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
