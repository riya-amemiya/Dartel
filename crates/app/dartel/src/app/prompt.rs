use std::iter;
use std::path::Path;

use dartel_config::{Config, Parsed};
use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

use super::calls::named;
use super::{Ask, Request, Transfer, View};
use crate::reload;
use crate::words::words;

impl Transfer {
    pub(super) fn prompt(self, config: &Config) -> &'static str {
        match self {
            Transfer::Save => words(config.language).save_to,
            Transfer::Load => words(config.language).load_from,
        }
    }
}

impl View {
    pub(super) fn prompt(&mut self, transfer: Transfer) {
        self.ask = Some(Ask::Path {
            transfer,
            path: self
                .locations
                .as_ref()
                .map_or_default(|locations| locations.file.to_string_lossy().into_owned()),
        });
        self.window.request_redraw();
    }

    pub(super) fn close_tab(&mut self, index: usize) {
        let tab = &self.tabs[index];
        if tab
            .panes
            .iter()
            .any(|pane| pane.session.running(&pane.session.term()))
        {
            self.confirm(Ask::Tab(tab.pane().session.id()));
        } else {
            self.shut(index);
        }
    }

    pub(super) fn close_pane(&mut self) {
        let session = self.session();
        if session.running(&session.term()) {
            self.confirm(Ask::Close(session.id()));
        } else {
            self.close(self.here());
        }
    }

    pub(super) fn ask_title(&mut self) {
        let tab = &self.tabs[self.active];
        self.confirm(Ask::Rename {
            id: tab.pane().session.id(),
            text: tab.name().to_owned(),
        });
    }

    pub(super) fn close_window(&mut self) {
        if self.busy() {
            self.confirm(Ask::Window);
        } else {
            self.close_tabs();
        }
    }

    pub(super) fn busy(&self) -> bool {
        self.tabs
            .iter()
            .flat_map(|tab| &tab.panes)
            .any(|pane| pane.session.running(&pane.session.term()))
    }

    pub(super) fn confirm(&mut self, ask: Ask) {
        self.ask = Some(ask);
        self.palette = None;
        self.window.request_redraw();
    }

    pub(super) fn close_tabs(&mut self) {
        for pane in self.tabs.drain(..).flat_map(|tab| tab.panes) {
            pane.session.close();
        }
    }

    pub(super) fn ask_key(&mut self, event: &KeyEvent) {
        match (&event.logical_key, &mut self.ask) {
            (Key::Named(NamedKey::Escape), ask) => *ask = None,
            (Key::Named(NamedKey::Enter), ask) => match ask.take() {
                Some(Ask::Path { transfer, path }) => self.transfer(transfer, &path),
                Some(Ask::Close(id)) => {
                    if let Some(place) = self.position(id) {
                        self.close(place);
                    }
                }
                Some(Ask::Tab(id)) => {
                    if let Some((index, _)) = self.position(id) {
                        self.shut(index);
                    }
                }
                Some(Ask::Rename { id, text }) => {
                    if let Some((index, _)) = self.position(id) {
                        self.rename(index, named(&text));
                    }
                }
                Some(Ask::Load { path, parsed, .. }) => {
                    let messages = self.apply_load(&path, *parsed);
                    self.notify_each(messages);
                }
                Some(Ask::Host { address, text }) => self.remember(address, &text),
                Some(Ask::Window) => self.close_tabs(),
                Some(Ask::Paste {
                    id, text, after, ..
                }) => {
                    if let Some(place) = self.position(id) {
                        self.pour(place, &text, after);
                    }
                }
                #[cfg(target_os = "macos")]
                Some(Ask::Quit) => self.request = Some(Request::Quit),
                None => {}
            },
            (
                Key::Named(NamedKey::Backspace),
                Some(
                    Ask::Path { path: line, .. }
                    | Ask::Rename { text: line, .. }
                    | Ask::Host { text: line, .. },
                ),
            ) => {
                line.pop();
            }
            (
                _,
                Some(
                    Ask::Path { path: line, .. }
                    | Ask::Rename { text: line, .. }
                    | Ask::Host { text: line, .. },
                ),
            ) => {
                if let Some(text) = event
                    .text
                    .as_deref()
                    .filter(|text| !text.chars().any(char::is_control))
                {
                    line.push_str(text);
                }
            }
            (
                _,
                Some(
                    Ask::Close(_)
                    | Ask::Tab(_)
                    | Ask::Load { .. }
                    | Ask::Window
                    | Ask::Paste { .. },
                )
                | None,
            ) => {}
            #[cfg(target_os = "macos")]
            (_, Some(Ask::Quit)) => {}
        }
        self.window.request_redraw();
    }

    fn transfer(&mut self, transfer: Transfer, path: &str) {
        let path = dartel_config::expand(path, self.home.as_deref());
        let messages = match transfer {
            Transfer::Save => self.save(&path),
            Transfer::Load if self.locations.is_none() => {
                vec!["settings were not loaded: the home directory is unknown".to_owned()]
            }
            Transfer::Load => match dartel_config::read(&path) {
                Ok(parsed) => {
                    let keys: Vec<String> = self
                        .config
                        .dropped(&parsed.config)
                        .into_iter()
                        .map(|dropped| dropped.key)
                        .collect();
                    if !keys.is_empty() {
                        self.confirm(Ask::Load {
                            path,
                            parsed: Box::new(parsed),
                            keys,
                        });
                        return;
                    }
                    self.apply_load(&path, parsed)
                }
                Err(dartel_config::Error::Toml(errors)) => errors
                    .iter()
                    .enumerate()
                    .map(|(index, error)| match index {
                        0 => format!("settings were not loaded: {error}"),
                        _ => error.to_string(),
                    })
                    .collect(),
                Err(error) => vec![format!("settings were not loaded: {error}")],
            },
        };
        self.notify_each(messages);
    }

    fn save(&mut self, path: &Path) -> Vec<String> {
        let words = words(self.config.language);
        if let Err(error) = dartel_config::save(&self.config, path) {
            return vec![format!("settings were not saved: {error}")];
        }
        let mut messages = vec![format!(
            "{}{}{}",
            words.saved[0],
            path.display(),
            words.saved[1]
        )];
        if let Some(locations) = &self.locations
            && !self.config.changes.is_empty()
        {
            let config = Config {
                changes: Vec::new(),
                ..self.config.clone()
            };
            match dartel_config::keep(&config, &locations.state) {
                Ok(()) => {
                    if let Some(directory) = locations.state.parent() {
                        reload::announce(directory);
                    }
                    self.request = Some(Request::Apply(Box::new(config)));
                }
                Err(error) => messages.push(format!("settings were not kept: {error}")),
            }
        }
        messages
    }

    fn apply_load(&mut self, path: &Path, parsed: Parsed) -> Vec<String> {
        let Some(locations) = &self.locations else {
            return vec!["settings were not loaded: the home directory is unknown".to_owned()];
        };
        if let Err(error) = dartel_config::keep(&parsed.config, &locations.state) {
            return vec![format!("settings were not loaded: {error}")];
        }
        if let Some(directory) = locations.state.parent() {
            reload::announce(directory);
        }
        let words = words(self.config.language);
        let Parsed { config, warnings } = parsed;
        let messages = iter::once(format!(
            "{}{}{}",
            words.loaded[0],
            path.display(),
            words.loaded[1]
        ))
        .chain(
            warnings
                .iter()
                .chain(&super::warnings(&config, &self.scene.library()))
                .map(|warning| words.warning(warning)),
        )
        .collect();
        self.request = Some(Request::Apply(Box::new(config)));
        messages
    }
}
