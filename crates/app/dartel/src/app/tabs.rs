use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;

use dartel_config::quoted;
use dartel_pty::{Exit, Size};
use dartel_remote::client::Target;
use dartel_render::Part;
use dartel_term::{Modes, Progress, Term};

use super::draw::Settle;
use super::{Ask, Pane, Tab, View};
use crate::crash;
use crate::load;
use crate::session::{Ending, Session};
use crate::words::{Words, words};

pub(super) fn take_progress(slot: &mut Option<(Progress, Instant)>, term: &mut Term) {
    if term.take_progress_change() {
        *slot = term.progress().map(|progress| (progress, Instant::now()));
    }
}

fn departed(active: usize, next: usize, count: usize) -> Option<usize> {
    (active != next && active < count).then_some(active)
}

pub(super) fn following(active: usize, forward: bool, count: usize) -> usize {
    (active + if forward { 1 } else { count - 1 }) % count
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Place {
    Beside,
    End,
    Background,
}

fn slot(place: Place, active: usize, count: usize) -> usize {
    match place {
        Place::Beside => (active + 1).min(count),
        Place::End | Place::Background => count,
    }
}

fn carry<T>(items: &mut [T], from: usize, to: usize) {
    if from < to {
        items[from..=to].rotate_left(1);
    } else {
        items[to..=from].rotate_right(1);
    }
}

pub(super) fn caption(title: &str) -> &str {
    if title.is_empty() { "Dartel" } else { title }
}

pub(super) fn label(index: usize, title: &str) -> String {
    format!("{} {title}", index + 1)
}

fn farewell(words: &Words, ending: Ending, log: Option<&Path>, split: bool) -> String {
    let line = match (ending, log) {
        (Ending::Exited(Exit::Code(code)), _) => {
            format!("{}{code}{}", words.exit_code[0], words.exit_code[1])
        }
        (Ending::Exited(Exit::Signal(signal)), _) => {
            format!("{}{signal}{}", words.exit_signal[0], words.exit_signal[1])
        }
        (Ending::Panicked, Some(log)) => format!(
            "{}{}{}",
            words.panicked_log[0],
            log.display(),
            words.panicked_log[1]
        ),
        (Ending::Panicked, None) => words.panicked.to_owned(),
    };
    line + words.close_key[usize::from(split)]
}

impl View {
    pub(super) fn new_tab(&mut self, place: Place) {
        if let Err(error) = self.open(self.directory(), place) {
            self.notify(format!("a tab could not be opened: {error}"));
        }
    }

    pub(super) fn open(&mut self, directory: Option<PathBuf>, place: Place) -> io::Result<usize> {
        self.scene.show_tabs(!self.tabs.is_empty());
        let (opened, fit) = self.common.first.take().map_or_else(
            || {
                let fit = self.fitting(None);
                (self.spawn(directory, fit), fit)
            },
            |first| (Ok((first.session, first.missing)), first.fit),
        );
        self.adopt(opened, String::new(), None, place, fit)
    }

    pub(super) fn spawn(
        &self,
        directory: Option<PathBuf>,
        fit: (Size, [u16; 2]),
    ) -> io::Result<(Session, bool)> {
        Session::spawn(
            &self.common.starter,
            self.number(),
            fit,
            directory,
            self.common.socket.borrow().as_deref(),
            &self.config,
            self.common.waker.clone(),
        )
    }

    fn number(&self) -> u64 {
        self.common.spawned.replace(self.common.spawned.get() + 1)
    }

    pub(super) fn connect(&mut self, target: Target) -> io::Result<usize> {
        self.scene.show_tabs(!self.tabs.is_empty());
        let title = target.name();
        let remote = Some(target.clone());
        let fit = self.fitting(None);
        let opened = Session::connect(
            self.number(),
            fit.0,
            fit.1,
            target,
            self.locations
                .as_ref()
                .and_then(|locations| locations.state.parent())
                .map(Path::to_path_buf),
            &self.config,
            self.common.waker.clone(),
        )
        .map(|session| (session, false));
        self.adopt(opened, title, remote, Place::Beside, fit)
    }

    fn adopt(
        &mut self,
        opened: io::Result<(Session, bool)>,
        title: String,
        remote: Option<Target>,
        place: Place,
        fit: (Size, [u16; 2]),
    ) -> io::Result<usize> {
        let background = place == Place::Background;
        let settled = background && self.tabs.len() > 1;
        let opened = opened.map(|(session, missing)| {
            if !background {
                self.leave();
            }
            let index = slot(place, self.active, self.tabs.len());
            self.tabs
                .insert(index, Tab::new(Pane::new(0, session, remote, title, fit)));
            if background {
                self.caret = None;
            } else {
                self.select(index);
            }
            if missing {
                self.miss();
            }
            index
        });
        if settled {
            self.enumerate();
            self.window.request_redraw();
        } else if !self.tabs.is_empty() {
            self.arrange();
        }
        opened
    }

    pub(super) fn miss(&mut self) {
        let words = words(self.config.language);
        self.notify(format!(
            "{}{}{}",
            words.missing_directory[0],
            quoted(&self.config.directory),
            words.missing_directory[1]
        ));
    }

    pub(super) fn leave(&self) {
        if let Some(tab) = self.tabs.get(self.active)
            && self.focused
            && tab.pane().session.modes().contains(Modes::FOCUS)
        {
            tab.pane().session.send(b"\x1b[O".to_vec());
        }
    }

    pub(super) fn select(&mut self, index: usize) {
        let left = departed(self.active, index, self.tabs.len());
        self.active = index;
        self.scene.invalidate();
        self.lay();
        self.land();
        self.find();
        if let Some(index) = left {
            for pane in self.tabs[index].span() {
                self.wake((index, pane));
            }
        }
    }

    pub(super) fn enumerate(&mut self) {
        self.scene.show_tabs(self.tabs.len() > 1);
        self.labels = self
            .tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| label(index, &tab.heading(words(self.config.language))))
            .collect();
        self.states = self.tabs.iter().map(Tab::state).collect();
        self.progress = self.tabs.iter().map(Tab::shown).collect();
        self.typed = self.tabs.iter().map(Tab::typed).collect();
        self.skim();
    }

    pub(super) fn wake(&mut self, (index, pane): (usize, usize)) {
        let tab = &mut self.tabs[index];
        tab.panes[pane].stir();
        if index == self.active && tab.span().contains(&pane) {
            let id = tab.panes[pane].session.id();
            if let Some(echo) = self.echo.take_if(|echo| echo.id == id) {
                self.echoed = echo.since.and(load::now());
                self.load.answer.span(echo.since, self.echoed, 0);
                self.quiet = None;
                self.window.request_redraw();
            } else if self.quiet.is_none() {
                self.quiet = Some(Settle::new(Instant::now(), tab.fed()));
            }
            return;
        }
        let hidden = &mut tab.panes[pane];
        let (titled, bell) = {
            let mut term = hidden.session.frame();
            let titled = term.take_title_change();
            if titled {
                term.title().clone_into(&mut hidden.title);
            }
            hidden.running = hidden.session.running(&term);
            take_progress(&mut hidden.progress, &mut term);
            (titled, term.take_bell())
        };
        hidden.attention |= bell;
        if titled && pane == tab.focus {
            self.labels[index] = label(index, &tab.heading(words(self.config.language)));
            self.window.request_redraw();
        }
        if self.states[index] != tab.state()
            || self.progress[index] != tab.shown()
            || self.typed[index] != tab.typed()
        {
            self.states[index] = tab.state();
            self.progress[index] = tab.shown();
            self.typed[index] = tab.typed();
            self.window.request_redraw();
        }
        self.deliver(bell);
    }

    pub(super) fn rename(&mut self, index: usize, named: Option<String>) {
        let tab = &mut self.tabs[index];
        tab.named = named;
        self.retitle(index);
    }

    pub(super) fn retitle(&mut self, index: usize) {
        let heading = self.tabs[index].heading(words(self.config.language));
        if let Some(shown) = self.labels.get_mut(index) {
            *shown = label(index, &heading);
        }
        if index == self.active {
            self.window.set_title(caption(&heading));
        }
        self.window.request_redraw();
    }

    pub(super) fn shift(&mut self) {
        let count = self.tabs.len();
        let from = self.active;
        let to = match self.scene.part_at(self.pointer.x, count, self.size.width) {
            Some(Part::Tab(index) | Part::Close(index)) => index,
            Some(Part::New) | None => count - 1,
        };
        if to == from {
            return;
        }
        carry(&mut self.tabs, from, to);
        carry(&mut self.states, from, to);
        carry(&mut self.progress, from, to);
        carry(&mut self.typed, from, to);
        for index in from.min(to)..=from.max(to) {
            self.labels[index] = label(
                index,
                &self.tabs[index].heading(words(self.config.language)),
            );
        }
        self.active = to;
        self.window.request_redraw();
    }

    pub(super) fn cycle(&mut self, forward: bool) {
        let count = self.tabs.len();
        if count > 1 {
            self.leave();
            self.select(following(self.active, forward, count));
        }
    }

    pub(super) fn end(&mut self, (index, pane): (usize, usize)) {
        let tab = &mut self.tabs[index];
        let split = tab.panes.len() > 1;
        let ended = &mut tab.panes[pane];
        let Some(ending) = ended.session.held() else {
            return self.close((index, pane));
        };
        ended.session.report(&farewell(
            words(self.config.language),
            ending,
            self.locations
                .as_ref()
                .map(crash::log)
                .filter(|log| log.is_file())
                .as_deref(),
            split,
        ));
        ended.exit = Some(ending.exit());
        ended.running = false;
        self.states[index] = tab.state();
        self.retitle(index);
    }

    pub(super) fn forget(&mut self, session: u64) {
        if let Some(Ask::Close(id) | Ask::Tab(id) | Ask::Rename { id, .. } | Ask::Paste { id, .. }) =
            self.ask
            && id == session
        {
            self.ask = None;
        }
    }

    pub(super) fn shut(&mut self, index: usize) {
        for pane in self.tabs.remove(index).panes {
            self.forget(pane.session.id());
            pane.session.close();
        }
        if self.tabs.is_empty() {
            return;
        }
        if index == self.active {
            self.select(index.min(self.tabs.len() - 1));
        } else if index < self.active {
            self.active -= 1;
        }
        self.arrange();
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use dartel_config::Language;
    use dartel_pty::Exit;

    use super::{Place, carry, departed, farewell, following, slot};
    use crate::session::Ending;
    use crate::words::words;

    #[test]
    fn line_of_a_panicked_reader_names_the_crash_log() {
        assert_eq!(
            farewell(
                words(Language::English),
                Ending::Panicked,
                Some(Path::new("/state/crash.log")),
                false
            ),
            "the thread that reads the output panicked, the report is in /state/crash.log, press a key to close the tab"
        );
    }

    #[test]
    fn line_of_a_panicked_reader_without_a_crash_log_names_no_file() {
        assert_eq!(
            farewell(words(Language::English), Ending::Panicked, None, false),
            "the thread that reads the output panicked, press a key to close the tab"
        );
    }

    #[test]
    fn line_of_a_shell_that_exited_beside_another_pane_closes_the_pane() {
        assert_eq!(
            farewell(
                words(Language::English),
                Ending::Exited(Exit::Code(3)),
                None,
                true
            ),
            "the process exited with status 3, press a key to close the pane"
        );
    }

    #[test]
    fn tab_that_stays_active_is_not_left() {
        assert_eq!(departed(1, 1, 3), None);
    }

    #[test]
    fn tab_that_gives_way_to_another_is_left() {
        assert_eq!(departed(0, 2, 3), Some(0));
    }

    #[test]
    fn closed_last_tab_is_not_left() {
        assert_eq!(departed(2, 1, 2), None);
    }

    #[test]
    fn tab_after_the_last_one_is_the_first() {
        assert_eq!(following(0, true, 3), 1);
        assert_eq!(following(2, true, 3), 0);
    }

    #[test]
    fn tab_before_the_first_one_is_the_last() {
        assert_eq!(following(1, false, 3), 0);
        assert_eq!(following(0, false, 3), 2);
    }

    #[test]
    fn new_tab_opens_right_of_the_active_tab() {
        let mut tabs = vec![1, 2, 3];
        tabs.insert(slot(Place::Beside, 1, tabs.len()), 4);
        assert_eq!(tabs, [1, 2, 4, 3]);
    }

    #[test]
    fn new_tab_beside_the_last_tab_opens_at_the_end() {
        assert_eq!(slot(Place::Beside, 2, 3), 3);
    }

    #[test]
    fn first_tab_of_a_window_opens_in_the_first_place() {
        assert_eq!(slot(Place::Beside, 0, 0), 0);
    }

    #[test]
    fn new_tab_at_the_end_opens_after_the_last_tab_whichever_tab_is_active() {
        let mut tabs = vec![1, 2, 3];
        tabs.insert(slot(Place::End, 0, tabs.len()), 4);
        assert_eq!(tabs, [1, 2, 3, 4]);
    }

    #[test]
    fn new_tab_in_the_background_opens_after_the_last_tab() {
        assert_eq!(slot(Place::Background, 0, 3), 3);
    }

    #[test]
    fn carry_to_the_right_moves_the_tabs_between_one_place_left() {
        let mut items = [0, 1, 2, 3, 4];
        carry(&mut items, 1, 3);
        assert_eq!(items, [0, 2, 3, 1, 4]);
    }

    #[test]
    fn carry_to_the_left_moves_the_tabs_between_one_place_right() {
        let mut items = [0, 1, 2, 3, 4];
        carry(&mut items, 3, 1);
        assert_eq!(items, [0, 3, 1, 2, 4]);
    }

    #[test]
    fn carry_to_the_same_place_keeps_the_order() {
        let mut items = [0, 1, 2];
        carry(&mut items, 1, 1);
        assert_eq!(items, [0, 1, 2]);
    }
}
