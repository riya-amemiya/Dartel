use std::iter;

use dartel_config::{Config, Parsed};
use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

use super::calls::named;
use super::keyboard::send_text;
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
        let session = &self.tabs[index].session;
        if session.running(&session.term()) {
            self.confirm(Ask::Close(session.id()));
        } else {
            self.close(index);
        }
    }

    pub(super) fn ask_title(&mut self) {
        let tab = &self.tabs[self.active];
        self.confirm(Ask::Rename {
            id: tab.session.id(),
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
            .any(|tab| tab.session.running(&tab.session.term()))
    }

    pub(super) fn confirm(&mut self, ask: Ask) {
        self.ask = Some(ask);
        self.palette = None;
        self.window.request_redraw();
    }

    fn position(&self, id: u64) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.session.id() == id)
    }

    pub(super) fn close_tabs(&mut self) {
        for tab in self.tabs.drain(..) {
            tab.session.close();
        }
    }

    pub(super) fn ask_key(&mut self, event: &KeyEvent) {
        match (&event.logical_key, &mut self.ask) {
            (Key::Named(NamedKey::Escape), ask) => *ask = None,
            (Key::Named(NamedKey::Enter), ask) => match ask.take() {
                Some(Ask::Path { transfer, path }) => self.transfer(transfer, &path),
                Some(Ask::Close(id)) => {
                    if let Some(index) = self.position(id) {
                        self.close(index);
                    }
                }
                Some(Ask::Rename { id, text }) => {
                    if let Some(index) = self.position(id) {
                        self.rename(index, named(&text));
                    }
                }
                Some(Ask::Window) => self.close_tabs(),
                Some(Ask::Paste { id, text, .. }) => {
                    if let Some(index) = self.position(id) {
                        send_text(&self.tabs[index].session, &text);
                    }
                }
                #[cfg(target_os = "macos")]
                Some(Ask::Quit) => self.request = Some(Request::Quit),
                None => {}
            },
            (
                Key::Named(NamedKey::Backspace),
                Some(Ask::Path { path: line, .. } | Ask::Rename { text: line, .. }),
            ) => {
                line.pop();
            }
            (_, Some(Ask::Path { path: line, .. } | Ask::Rename { text: line, .. })) => {
                if let Some(text) = event
                    .text
                    .as_deref()
                    .filter(|text| !text.chars().any(char::is_control))
                {
                    line.push_str(text);
                }
            }
            (_, Some(Ask::Close(_) | Ask::Window | Ask::Paste { .. }) | None) => {}
            #[cfg(target_os = "macos")]
            (_, Some(Ask::Quit)) => {}
        }
        self.window.request_redraw();
    }

    fn transfer(&mut self, transfer: Transfer, path: &str) {
        let path = dartel_config::expand(path, self.home.as_deref());
        let words = words(self.config.language);
        let messages = match (transfer, &self.locations) {
            (Transfer::Save, _) => vec![match dartel_config::save(&self.config, &path) {
                Ok(()) => format!("{}{}{}", words.saved[0], path.display(), words.saved[1]),
                Err(error) => format!("settings were not saved: {error}"),
            }],
            (Transfer::Load, Some(locations)) => {
                match dartel_config::load(&path, &locations.state) {
                    Ok(Parsed { config, warnings }) => {
                        if let Some(directory) = locations.state.parent() {
                            reload::announce(directory);
                        }
                        let messages = iter::once(format!(
                            "{}{}{}",
                            words.loaded[0],
                            path.display(),
                            words.loaded[1]
                        ))
                        .chain(
                            warnings
                                .iter()
                                .chain(&config.warnings(&self.scene.names()))
                                .map(|warning| words.warning(warning)),
                        )
                        .collect();
                        self.request = Some(Request::Apply(Box::new(config)));
                        messages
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
                }
            }
            (Transfer::Load, None) => {
                vec!["settings were not loaded: the home directory is unknown".to_owned()]
            }
        };
        self.notify_each(messages);
    }
}
