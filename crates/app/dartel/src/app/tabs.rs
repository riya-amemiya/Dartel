use std::borrow::Cow;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use dartel_config::quoted;
use dartel_pty::{Exit, Size};
use dartel_remote::client::Target;
use dartel_render::{Part, Scene, TabState};
use dartel_term::{Modes, Progress, Term};
use winit::dpi::PhysicalSize;

use super::draw::Settle;
use super::{Ask, Mode, PROGRESS_TIMEOUT, Tab, View};
use crate::crash;
use crate::session::{Ending, Session};
use crate::words::{Words, words};

const REWRAP_DELAY: Duration = Duration::from_millis(200);

pub(super) fn take_progress(slot: &mut Option<(Progress, Instant)>, term: &mut Term) {
    if term.take_progress_change() {
        *slot = term.progress().map(|progress| (progress, Instant::now()));
    }
}

impl Tab {
    pub(super) fn name(&self) -> &str {
        self.named.as_deref().unwrap_or(&self.title)
    }

    pub(super) fn heading(&self, words: &Words) -> Cow<'_, str> {
        match self.exit {
            Some(_) => Cow::Owned(format!("{}{}", words.exited_tab, caption(self.name()))),
            None => Cow::Borrowed(self.name()),
        }
    }

    pub(super) fn expire(&mut self) {
        if self
            .progress
            .is_some_and(|(_, since)| since.elapsed() >= PROGRESS_TIMEOUT)
        {
            self.progress = None;
        }
    }

    pub(super) fn shown(&self) -> Option<Progress> {
        self.progress.map(|(progress, _)| progress)
    }

    pub(super) fn state(&self) -> TabState {
        if let Some(exit) = self.exit {
            if exit.success() {
                TabState::Exited
            } else {
                TabState::Failed
            }
        } else if self.attention {
            TabState::Attention
        } else if self.running {
            TabState::Running
        } else {
            TabState::Idle
        }
    }
}

fn cell_size(scene: &Scene) -> [u16; 2] {
    [scene.metrics().width, scene.metrics().height]
        .map(|side| u16::try_from(side).unwrap_or(u16::MAX))
}

fn pty_size(scene: &Scene, size: PhysicalSize<u32>) -> Size {
    let (lines, cols) = scene.grid_size(size.width, size.height);
    let [width, height] = cell_size(scene).map(usize::from);
    let clamp = |value: usize| u16::try_from(value).unwrap_or(u16::MAX);
    Size {
        lines: clamp(lines),
        cols: clamp(cols),
        width: clamp(cols * width),
        height: clamp(lines * height),
    }
}

fn departed(active: usize, next: usize, count: usize) -> Option<usize> {
    (active != next && active < count).then_some(active)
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

fn farewell(words: &Words, ending: Ending, log: Option<&Path>) -> String {
    match (ending, log) {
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
    }
}

impl View {
    pub(super) fn new_tab(&mut self, place: Place) {
        if let Err(error) = self.open(self.directory(), place) {
            self.notify(format!("a tab could not be opened: {error}"));
        }
    }

    pub(super) fn open(&mut self, directory: Option<PathBuf>, place: Place) -> io::Result<usize> {
        self.scene.show_tabs(!self.tabs.is_empty());
        let socket = self.common.socket.borrow().clone();
        let fit = self.fitting();
        let opened = Session::spawn(
            self.common.spawned.get(),
            fit.0,
            fit.1,
            directory,
            socket.as_deref(),
            &self.config,
            self.proxy.clone(),
        );
        self.adopt(opened, String::new(), None, place, fit)
    }

    pub(super) fn connect(&mut self, target: Target) -> io::Result<usize> {
        self.scene.show_tabs(!self.tabs.is_empty());
        let title = target.name();
        let remote = Some(target.clone());
        let fit = self.fitting();
        let opened = Session::connect(
            self.common.spawned.get(),
            fit.0,
            fit.1,
            target,
            self.locations
                .as_ref()
                .and_then(|locations| locations.state.parent())
                .map(Path::to_path_buf),
            &self.config,
            self.proxy.clone(),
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
        let opened = opened.map(|(session, missing)| {
            if !background {
                self.leave();
            }
            self.common.spawned.set(self.common.spawned.get() + 1);
            let index = slot(place, self.active, self.tabs.len());
            self.tabs.insert(
                index,
                Tab {
                    session,
                    remote,
                    title,
                    named: None,
                    anchor: None,
                    selection: None,
                    kept: None,
                    mode: None,
                    held: None,
                    mouse: true,
                    running: false,
                    attention: false,
                    progress: None,
                    exit: None,
                    fit,
                    rewrap: None,
                },
            );
            if background {
                self.caret = None;
            } else {
                self.select(index);
            }
            if missing {
                let words = words(self.config.language);
                self.notify(format!(
                    "{}{}{}",
                    words.missing_directory[0],
                    quoted(&self.config.directory),
                    words.missing_directory[1]
                ));
            }
            index
        });
        if background && self.tabs.get(self.active).is_some_and(|tab| tab.fit == fit) {
            self.enumerate();
            self.window.request_redraw();
        } else if !self.tabs.is_empty() {
            self.arrange();
        }
        opened
    }

    pub(super) fn leave(&self) {
        if let Some(tab) = self.tabs.get(self.active)
            && self.focused
            && tab.session.modes().contains(Modes::FOCUS)
        {
            tab.session.send(b"\x1b[O".to_vec());
        }
    }

    pub(super) fn select(&mut self, index: usize) {
        let left = departed(self.active, index, self.tabs.len());
        self.active = index;
        self.fit(index);
        self.scene.invalidate();
        self.preedit.clear();
        self.pressed = None;
        self.reported = None;
        self.caret = None;
        self.blink = Instant::now();
        let tab = &mut self.tabs[index];
        tab.attention &= !self.focused;
        if let Some(state) = self.states.get_mut(index) {
            *state = tab.state();
        }
        self.window
            .set_title(caption(&tab.heading(words(self.config.language))));
        if self.focused && tab.session.modes().contains(Modes::FOCUS) {
            tab.session.send(b"\x1b[I".to_vec());
        }
        self.find();
        if let Some(index) = left {
            self.wake(index);
        }
    }

    pub(super) fn arrange(&mut self) {
        self.enumerate();
        for tab in &mut self.tabs {
            tab.anchor = None;
            tab.selection = None;
            if let Some(Mode::Copy(copy)) = &mut tab.mode {
                copy.unmark();
            }
        }
        self.fit(self.active);
        self.find();
    }

    fn enumerate(&mut self) {
        self.scene.show_tabs(self.tabs.len() > 1);
        self.scene.balance(self.size.height);
        self.labels = self
            .tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| label(index, &tab.heading(words(self.config.language))))
            .collect();
        self.states = self.tabs.iter().map(Tab::state).collect();
        self.progress = self.tabs.iter().map(Tab::shown).collect();
        self.typed = self.tabs.iter().map(|tab| tab.session.typed()).collect();
        self.skim();
    }

    fn fitting(&self) -> (Size, [u16; 2]) {
        (pty_size(&self.scene, self.size), cell_size(&self.scene))
    }

    fn fit(&mut self, index: usize) {
        let fit = self.fitting();
        let tab = &mut self.tabs[index];
        let stale = if tab.fit == fit {
            tab.rewrap.is_some()
        } else {
            tab.fit = fit;
            tab.session.resize(fit.0, fit.1)
        };
        if stale && tab.mode.is_some() {
            tab.session.rewrap();
        }
        tab.rewrap = (stale && tab.mode.is_none()).then(|| Instant::now() + REWRAP_DELAY);
    }

    pub(super) fn rewrap(&mut self) {
        for tab in &mut self.tabs {
            if tab.rewrap.is_some_and(|due| due <= Instant::now()) {
                tab.rewrap = None;
                tab.session.rewrap();
                self.window.request_redraw();
            }
        }
    }

    pub(super) fn wake(&mut self, index: usize) {
        if index == self.active {
            if self.echo == Some(self.tabs[index].session.id()) {
                self.echo = None;
                self.quiet = None;
                self.window.request_redraw();
            } else if self.quiet.is_none() {
                self.quiet = Some(Settle::new(Instant::now(), self.tabs[index].session.fed()));
            }
            return;
        }
        let tab = &mut self.tabs[index];
        let bell = {
            let mut term = tab.session.frame();
            if term.take_title_change() {
                term.title().clone_into(&mut tab.title);
                self.labels[index] = label(index, &tab.heading(words(self.config.language)));
                self.window.request_redraw();
            }
            tab.running = tab.session.running(&term);
            take_progress(&mut tab.progress, &mut term);
            term.take_bell()
        };
        tab.attention |= bell;
        if self.states[index] != tab.state()
            || self.progress[index] != tab.shown()
            || self.typed[index] != tab.session.typed()
        {
            self.states[index] = tab.state();
            self.progress[index] = tab.shown();
            self.typed[index] = tab.session.typed();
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
        self.labels[index] = label(index, &heading);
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
            self.select((self.active + if forward { 1 } else { count - 1 }) % count);
        }
    }

    pub(super) fn end(&mut self, index: usize) {
        let tab = &mut self.tabs[index];
        let Some(ending) = tab.session.held() else {
            return self.close(index);
        };
        tab.session.report(&farewell(
            words(self.config.language),
            ending,
            self.locations
                .as_ref()
                .map(crash::log)
                .filter(|log| log.is_file())
                .as_deref(),
        ));
        tab.exit = Some(ending.exit());
        tab.running = false;
        self.states[index] = tab.state();
        self.retitle(index);
    }

    pub(super) fn close(&mut self, index: usize) {
        let session = self.tabs.remove(index).session;
        if let Some(Ask::Close(id) | Ask::Rename { id, .. } | Ask::Paste { id, .. }) = self.ask
            && id == session.id()
        {
            self.ask = None;
        }
        session.close();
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

    use super::{Place, carry, departed, farewell, slot};
    use crate::session::Ending;
    use crate::words::words;

    #[test]
    fn line_of_a_panicked_reader_names_the_crash_log() {
        assert_eq!(
            farewell(
                words(Language::English),
                Ending::Panicked,
                Some(Path::new("/state/crash.log"))
            ),
            "the thread that reads the output panicked, the report is in /state/crash.log, press a key to close the tab"
        );
    }

    #[test]
    fn line_of_a_panicked_reader_without_a_crash_log_names_no_file() {
        assert_eq!(
            farewell(words(Language::English), Ending::Panicked, None),
            "the thread that reads the output panicked, press a key to close the tab"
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
