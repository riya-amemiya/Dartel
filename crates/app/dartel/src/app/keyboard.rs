use std::iter;
use std::path::Path;
use std::time::Instant;

use dartel_render::Preedit;
use dartel_term::Modes;
use winit::event::{ElementState, Ime, KeyEvent};

use super::{Ask, BLINK, Echo, Mode, View};
use crate::clipboard::{Done, Job};
use crate::input;
use crate::load;
use crate::session::Session;

fn unsafe_lines(text: &str) -> Option<usize> {
    text.chars()
        .any(|character| character.is_control() && character != '\t')
        .then(|| {
            text.replace("\r\n", "\n")
                .split_terminator(['\n', '\r'])
                .count()
        })
}

fn typed(session: &Session, text: &str) -> Vec<u8> {
    input::pasted(text, session.modes())
}

impl View {
    pub(super) fn paste(&mut self) {
        self.fetch(Job::Read);
    }

    #[cfg(not(target_os = "macos"))]
    pub(super) fn paste_primary(&mut self) {
        self.fetch(Job::ReadPrimary);
    }

    fn fetch(&mut self, job: fn(Instant, Done) -> Job) {
        if matches!(self.ask, Some(Ask::Paste { .. })) {
            return;
        }
        let Some(paste) = self.common.read(&self.proxy, job) else {
            return;
        };
        let tab = &mut self.tabs[self.active];
        let pane = &mut tab.panes[tab.focus];
        match &mut pane.mode {
            Some(Mode::Search(search)) if self.palette.is_none() && self.ask.is_none() => {
                search.wait(paste);
            }
            _ => pane.session.wait(paste),
        }
    }

    pub(super) fn waiting(&self, paste: u64) -> Option<(usize, usize)> {
        self.seek(|pane| {
            pane.session.waits(paste)
                || matches!(&pane.mode, Some(Mode::Search(search)) if search.waits(paste))
        })
    }

    pub(super) fn pasted(
        &mut self,
        (index, pane): (usize, usize),
        paste: u64,
        text: Option<String>,
    ) {
        let target = &mut self.tabs[index].panes[pane];
        let Some(held) = target.session.arrive(paste) else {
            if let Some(Mode::Search(search)) = &mut target.mode {
                search.fill(paste, &text.unwrap_or_default());
                self.find_in((index, pane));
            }
            return;
        };
        let session = &target.session;
        let asked = match &mut self.ask {
            Some(Ask::Paste { id, after, .. }) if *id == session.id() => {
                after.extend(held);
                return;
            }
            ask => matches!(ask, Some(Ask::Paste { .. })),
        };
        let Some(text) = text else {
            return session.pass(held);
        };
        let lines = unsafe_lines(&text).filter(|_| {
            self.config.paste.confirm && !session.term().modes().contains(Modes::BRACKETED_PASTE)
        });
        match lines {
            None => self.pour((index, pane), &text, held),
            Some(_) if asked => session.pass(held),
            Some(lines) => {
                let id = session.id();
                self.visit((index, pane));
                self.confirm(Ask::Paste {
                    id,
                    text,
                    lines,
                    after: held,
                });
            }
        }
    }

    pub(super) fn pour(&mut self, (index, pane): (usize, usize), text: &str, after: Vec<Vec<u8>>) {
        self.settle_pane((index, pane));
        let session = &self.tabs[index].panes[pane].session;
        self.echo = Some(Echo {
            id: session.id(),
            since: None,
        });
        session.term().reset_display();
        session.pass(iter::once(typed(session, text)).chain(after));
        self.window.request_redraw();
    }

    fn await_echo(&mut self) {
        let id = self.session().id();
        self.echo = Some(Echo {
            id,
            since: self
                .echo
                .take()
                .filter(|echo| echo.id == id)
                .and_then(|echo| echo.since)
                .or_else(load::now),
        });
    }

    pub(super) fn type_text(&self, text: &str) {
        self.session().send(typed(self.session(), text));
    }

    pub(super) fn key(&mut self, event: &KeyEvent) {
        let pressed = event.state == ElementState::Pressed;
        if self.popup.is_some() {
            if pressed {
                self.popup_key(event);
            }
            return;
        }
        if pressed && (self.shortcut(event) || !self.preedit.is_empty()) {
            return;
        }
        if pressed && self.palette.is_some() {
            self.palette_key(event);
            return;
        }
        if pressed && self.ask.is_some() {
            self.ask_key(event);
            return;
        }
        if pressed && let Some(mode) = &self.pane().mode {
            if matches!(mode, Mode::Copy(_)) {
                self.copy_key(event);
            } else {
                self.search_key(event);
            }
            return;
        }
        if self.pane().exit.is_some() {
            let modes = self.session().modes();
            if pressed
                && input::encode(event, self.modifiers, self.config.option_as_meta, modes, 0)
                    .is_some()
            {
                self.close(self.here());
            }
            return;
        }
        if !pressed
            && (self.commanding()
                || self.action(event).is_some()
                || self.modifiers.state().super_key()
                || self.palette.is_some()
                || self.ask.is_some()
                || self.pane().mode.is_some()
                || !self.preedit.is_empty())
        {
            return;
        }
        let (modes, keyboard, scrolled) = {
            let term = self.session().term();
            (term.modes(), term.keyboard(), term.display_offset() > 0)
        };
        if let Some(bytes) = input::encode(
            event,
            self.modifiers,
            self.config.option_as_meta,
            modes,
            keyboard,
        ) {
            if pressed {
                let hidden = self.blinking
                    && !(self.blink.elapsed().as_millis() / BLINK.as_millis()).is_multiple_of(2);
                self.blink = Instant::now();
                self.conceal();
                if scrolled {
                    self.session().term().reset_display();
                }
                self.await_echo();
                if self.pane_mut().selection.take().is_some() || scrolled || hidden {
                    self.window.request_redraw();
                }
            }
            self.session().send(bytes);
        }
    }

    fn enter(&mut self, text: &str) -> bool {
        if self.popup.is_some() {
            return true;
        }
        if let Some(palette) = &mut self.palette {
            palette.query.push_str(text);
            self.refilter();
            return true;
        }
        let tab = &mut self.tabs[self.active];
        match (&mut self.ask, &mut tab.panes[tab.focus].mode) {
            (
                Some(
                    Ask::Path { path: line, .. }
                    | Ask::Rename { text: line, .. }
                    | Ask::Host { text: line, .. },
                ),
                _,
            ) => {
                line.push_str(text);
            }
            (None, Some(Mode::Search(search))) => {
                search.query.push_str(text);
                self.find();
            }
            (
                Some(
                    Ask::Close(_)
                    | Ask::Tab(_)
                    | Ask::Load { .. }
                    | Ask::Window
                    | Ask::Paste { .. },
                ),
                _,
            )
            | (None, Some(Mode::Copy(_))) => {}
            #[cfg(target_os = "macos")]
            (Some(Ask::Quit), _) => {}
            (None, None) => return false,
        }
        true
    }

    pub(super) fn ime(&mut self, ime: Ime) {
        match ime {
            Ime::Preedit(text, range) => self.preedit = Preedit::new(text, range),
            Ime::Commit(text) => {
                self.preedit.clear();
                if !self.enter(&text) {
                    if self.pane().exit.is_some() {
                        self.close(self.here());
                    } else {
                        self.conceal();
                        self.await_echo();
                        self.session().send(text.into_bytes());
                    }
                }
            }
            Ime::Enabled | Ime::Disabled => self.preedit.clear(),
        }
        self.window.request_redraw();
    }

    pub(super) fn drop_file(&mut self, path: &Path) {
        if !self.enter(&path.to_string_lossy()) {
            self.type_text(&input::dropped(path));
        }
        self.window.request_redraw();
    }
}

#[cfg(test)]
mod tests {
    use super::unsafe_lines;

    #[test]
    fn text_without_control_characters_is_safe() {
        assert_eq!(unsafe_lines("echo \u{3042} 'a b'"), None);
    }

    #[test]
    fn text_with_a_newline_counts_its_lines() {
        assert_eq!(unsafe_lines("ls\nrm -rf build\n"), Some(2));
    }

    #[test]
    fn text_with_a_line_after_the_last_newline_counts_that_line() {
        assert_eq!(unsafe_lines("ls\npwd"), Some(2));
    }

    #[test]
    fn carriage_return_and_newline_count_as_one_line_break() {
        assert_eq!(unsafe_lines("ls\r\npwd\r\n"), Some(2));
    }

    #[test]
    fn lone_carriage_return_counts_as_a_line_break() {
        assert_eq!(unsafe_lines("ls\rpwd"), Some(2));
    }

    #[test]
    fn empty_lines_count() {
        assert_eq!(unsafe_lines("ls\n\npwd"), Some(3));
    }

    #[test]
    fn tab_leaves_text_of_one_line_safe() {
        assert_eq!(unsafe_lines("a\tb"), None);
    }

    #[test]
    fn text_with_a_tab_and_a_newline_counts_its_lines() {
        assert_eq!(unsafe_lines("a\tb\nc"), Some(2));
    }

    #[test]
    fn escape_makes_text_unsafe() {
        assert_eq!(unsafe_lines("\x1b[31mred"), Some(1));
    }

    #[test]
    fn c1_control_character_makes_text_unsafe() {
        assert_eq!(unsafe_lines("a\u{85}b"), Some(1));
    }
}
