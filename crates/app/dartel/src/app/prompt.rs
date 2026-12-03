use dartel_config::Config;
use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

use super::{Ask, Request, Transfer, View};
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

    pub(super) fn close_active(&mut self) {
        if self.session().busy() {
            self.ask = Some(Ask::Close(self.session().id()));
            self.palette = None;
            self.window.request_redraw();
        } else {
            self.close(self.active);
        }
    }

    pub(super) fn ask_key(&mut self, event: &KeyEvent) {
        match (&event.logical_key, &mut self.ask) {
            (Key::Named(NamedKey::Escape), ask) => *ask = None,
            (Key::Named(NamedKey::Enter), ask) => match ask.take() {
                Some(Ask::Path { transfer, path }) => self.transfer(transfer, &path),
                Some(Ask::Close(id)) => {
                    if let Some(index) = self.tabs.iter().position(|tab| tab.session.id() == id) {
                        self.close(index);
                    }
                }
                None => {}
            },
            (Key::Named(NamedKey::Backspace), Some(Ask::Path { path, .. })) => {
                path.pop();
            }
            (_, Some(Ask::Path { path, .. })) => {
                if let Some(text) = event
                    .text
                    .as_deref()
                    .filter(|text| !text.chars().any(char::is_control))
                {
                    path.push_str(text);
                }
            }
            (_, Some(Ask::Close(_)) | None) => {}
        }
        self.window.request_redraw();
    }

    fn transfer(&mut self, transfer: Transfer, path: &str) {
        let path = dartel_config::expand(path, self.home.as_deref());
        let words = words(self.config.language);
        let message = match (transfer, &self.locations) {
            (Transfer::Save, _) => match dartel_config::save(&self.config, &path) {
                Ok(()) => format!("{}{}{}", words.saved[0], path.display(), words.saved[1]),
                Err(error) => format!("settings were not saved: {error}"),
            },
            (Transfer::Load, Some(locations)) => {
                match dartel_config::load(&path, &locations.state) {
                    Ok(config) => {
                        self.request = Some(Request::Apply(Box::new(config)));
                        format!("{}{}{}", words.loaded[0], path.display(), words.loaded[1])
                    }
                    Err(error) => format!("settings were not loaded: {error}"),
                }
            }
            (Transfer::Load, None) => {
                "settings were not loaded: the home directory is unknown".to_owned()
            }
        };
        self.notify(message);
    }
}
