use std::time::{Duration, Instant};

use dartel_render::{Banner, Overlay, Picker, Popup, picker_caret};
use dartel_term::{Modes, Point, Rgb, Span};
use winit::dpi::{PhysicalPosition, PhysicalSize};

use super::search::SEARCH_LIMIT;
use super::tabs::{caption, label, take_progress};
use super::{Ask, BLINK, Grip, Mode, PROGRESS_TIMEOUT, View};
use crate::control::Snapshot;
use crate::words::words;

pub const SYNC_TIMEOUT: Duration = Duration::from_millis(150);
const NOTICE: Duration = Duration::from_secs(4);
const SETTLE: Duration = Duration::from_millis(1);
const SETTLE_LIMIT: Duration = Duration::from_millis(8);

pub(super) struct Settle {
    since: Instant,
    due: Instant,
    fed: u64,
}

impl Settle {
    pub(super) fn new(now: Instant, fed: u64) -> Settle {
        Settle {
            since: now,
            due: now + SETTLE,
            fed,
        }
    }

    pub(super) fn due(&self) -> Instant {
        self.due
    }

    fn waits(&mut self, now: Instant, fed: u64) -> bool {
        if now < self.due {
            return true;
        }
        if fed == self.fed || now.duration_since(self.since) >= SETTLE_LIMIT {
            return false;
        }
        self.fed = fed;
        self.due = now + SETTLE;
        true
    }
}

fn filling(color: Rgb) -> [f64; 3] {
    [color.r, color.g, color.b].map(|value| f64::from(value) / 255.0)
}

impl View {
    pub(super) fn shoot(&mut self, index: usize, late: bool) -> Snapshot {
        let tab = &self.tabs[index];
        let (size, clear) = {
            let term = tab.session.term();
            if !late && term.modes().contains(Modes::SYNC_UPDATE) {
                return Snapshot::Updating;
            }
            (
                self.scene
                    .portray(&term, self.focused && index == self.active, tab.selection),
                filling(term.palette().background),
            )
        };
        self.scene.flush(&self.gpu);
        self.gpu
            .shoot(self.scene.bytes(), self.scene.layers(), clear, size)
            .map_or(Snapshot::TooLarge, Snapshot::Drawn)
    }

    pub(super) fn rest(&mut self) {
        let fed = self.tabs[self.active].session.fed();
        if let Some(settle) = &mut self.quiet
            && !settle.waits(Instant::now(), fed)
        {
            self.quiet = None;
            self.window.request_redraw();
        }
    }

    pub(super) fn redraw(&mut self) {
        self.reshape();
        if self
            .notice
            .as_ref()
            .is_some_and(|(_, since)| since.elapsed() >= NOTICE)
        {
            self.notice = self
                .notices
                .pop_front()
                .map(|message| (message, Instant::now()));
        }
        for (shown, tab) in self.progress.iter_mut().zip(&mut self.tabs) {
            tab.expire();
            *shown = tab.shown();
        }
        let link = (self.present
            && self.commanding()
            && self.scene.over_text(self.pointer.x, self.pointer.y))
        .then(|| self.hovered())
        .flatten();
        let tab = &mut self.tabs[self.active];
        if let Some(Mode::Search(search)) = &mut tab.mode {
            search.follow(&tab.session.term());
            search.finder.scan(SEARCH_LIMIT);
        }
        let banner = match (&self.ask, &tab.mode, &self.notice) {
            (Some(Ask::Path { transfer, path }), _, _) => Some((
                format!("{}{}{}", transfer.prompt(&self.config), path, self.preedit),
                false,
            )),
            (Some(Ask::Rename { text, .. }), _, _) => Some((
                format!(
                    "{}{}{}",
                    words(self.config.language).tab_title,
                    text,
                    self.preedit
                ),
                false,
            )),
            (Some(Ask::Host { text, .. }), _, _) => Some((
                format!(
                    "{}{}{}",
                    words(self.config.language).host_name,
                    text,
                    self.preedit
                ),
                false,
            )),
            (Some(Ask::Close(_)), _, _) => {
                Some((words(self.config.language).close_running.to_owned(), true))
            }
            (Some(Ask::Load { keys, .. }), _, _) => {
                let [start, separator, end] = words(self.config.language).load_drops;
                Some((format!("{start}{}{end}", keys.join(separator)), true))
            }
            (Some(Ask::Window), _, _) => Some((
                words(self.config.language).close_window_running.to_owned(),
                true,
            )),
            (Some(Ask::Paste { lines, .. }), _, _) => {
                let words = words(self.config.language).paste_lines;
                Some((
                    format!(
                        "{}{lines}{}",
                        words[0],
                        words[if *lines == 1 { 1 } else { 2 }]
                    ),
                    true,
                ))
            }
            #[cfg(target_os = "macos")]
            (Some(Ask::Quit), _, _) => {
                Some((words(self.config.language).quit_running.to_owned(), true))
            }
            (None, Some(Mode::Search(search)), _) => Some((
                format!(
                    "{}{}{}  {}/{}",
                    words(self.config.language).find,
                    search.query,
                    self.preedit,
                    (search.current + 1).min(search.finder.len()),
                    search.finder.len()
                ),
                false,
            )),
            (None, _, Some((message, _))) => Some((message.clone(), true)),
            (None, _, None) => None,
        };
        let query = self
            .palette
            .as_ref()
            .map(|palette| format!("{}{}", palette.query, self.preedit));
        let (clear, bell, caret, modes) =
            {
                let mut term = tab.session.frame();
                if term.modes().contains(Modes::SYNC_UPDATE)
                    && tab.held.get_or_insert_with(Instant::now).elapsed() < SYNC_TIMEOUT
                {
                    return;
                }
                tab.held = None;
                let (current, matches) = match &mut tab.mode {
                    Some(Mode::Search(search)) => search.frame(&term),
                    Some(Mode::Copy(copy)) => {
                        (Some(copy.frame(&mut tab.selection, &mut term)), Vec::new())
                    }
                    None => (None, Vec::new()),
                };
                if term.take_title_change() {
                    term.title().clone_into(&mut tab.title);
                    let heading = tab.heading(words(self.config.language));
                    self.labels[self.active] = label(self.active, &heading);
                    self.window.set_title(caption(&heading));
                }
                self.blinking = self.focused && term.cursor().blinking && term.cursor().visible;
                self.animation = term.animate(Instant::now());
                let bell = term.take_bell();
                tab.running = tab.session.running(&term);
                tab.attention |= bell && !self.focused;
                take_progress(&mut tab.progress, &mut term);
                self.states[self.active] = tab.state();
                self.progress[self.active] = tab.shown();
                self.typed[self.active] = tab.session.typed();
                let sticky = term.sticky_line().map(|line| {
                    term.text(Span {
                        start: Point { line, column: 0 },
                        end: Point {
                            line,
                            column: term.cols() - 1,
                        },
                    })
                });
                self.scene.compose(
                    &term,
                    &Overlay {
                        focused: self.focused,
                        caret: self.ask.is_none()
                            && tab.mode.is_none()
                            && query.is_none()
                            && (!self.blinking
                                || (self.blink.elapsed().as_millis() / BLINK.as_millis())
                                    .is_multiple_of(2)),
                        preedit: if query.is_some() { "" } else { &self.preedit },
                        selection: tab.selection,
                        matches: &matches,
                        current,
                        link,
                        banner: banner
                            .as_ref()
                            .map(|(text, wrap)| Banner { text, wrap: *wrap }),
                        tabs: &self.labels,
                        states: &self.states,
                        progress: &self.progress,
                        typed: &self.typed,
                        active: self.active,
                        hover: self.hover,
                        width: self.size.width,
                        picker: self.palette.as_ref().zip(query.as_deref()).map(
                            |(palette, query)| Picker {
                                query,
                                choices: &palette.choices,
                                selected: palette.selected,
                            },
                        ),
                        sticky: sticky.as_deref(),
                        popup: self.popup.as_ref().map(|popup| Popup {
                            at: [popup.at.x as i32, popup.at.y as i32],
                            height: self.size.height,
                            choices: &popup.choices,
                            selected: popup.selected,
                        }),
                    },
                );
                term.reset_damage();
                (
                    term.palette().background,
                    bell,
                    query
                        .as_deref()
                        .map_or((term.cursor().line, term.cursor().column), |query| {
                            (0, picker_caret(term.cols(), query))
                        }),
                    term.modes(),
                )
            };
        if let Some(Mode::Search(search)) = &self.tabs[self.active].mode
            && search.finder.pending(SEARCH_LIMIT)
        {
            self.window.request_redraw();
        }
        self.deliver(bell);
        self.aim(link.is_some(), self.reports(modes));
        if self.caret != Some(caret) {
            self.caret = Some(caret);
            let origin = self.scene.cell_origin(caret.0, caret.1);
            self.window.set_ime_cursor_area(
                PhysicalPosition::new(origin.0, origin.1),
                PhysicalSize::new(self.scene.metrics().width, self.scene.metrics().height),
            );
        }
        self.scene.flush(&self.gpu);
        self.window.pre_present_notify();
        if !self.gpu.draw(
            self.scene.bytes(),
            self.scene.writes(),
            self.scene.layers(),
            filling(clear),
        ) {
            self.window.request_redraw();
        }
    }

    pub(super) fn deadline(&self) -> Option<Instant> {
        [
            self.tabs[self.active]
                .held
                .map(|since| since + SYNC_TIMEOUT),
            self.blinking.then(|| {
                self.blink
                    + BLINK * (self.blink.elapsed().as_millis() / BLINK.as_millis() + 1) as u32
            }),
            self.notice.as_ref().map(|(_, since)| *since + NOTICE),
            self.animation,
            self.drift,
            match self.grip {
                Some(Grip::Waiting(due)) => Some(due),
                Some(Grip::Holding) | None => None,
            },
        ]
        .into_iter()
        .flatten()
        .chain(
            self.tabs
                .iter()
                .filter_map(|tab| tab.progress.map(|(_, since)| since + PROGRESS_TIMEOUT)),
        )
        .chain(self.tabs.iter().filter_map(|tab| tab.rewrap))
        .min()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::{SETTLE, SETTLE_LIMIT, Settle};

    #[test]
    fn frame_waits_until_the_pause_has_passed() {
        let start = Instant::now();
        let mut settle = Settle::new(start, 1);
        assert!(settle.waits(start + SETTLE / 2, 1));
    }

    #[test]
    fn frame_is_drawn_when_no_output_arrived_during_the_pause() {
        let start = Instant::now();
        let mut settle = Settle::new(start, 1);
        assert!(!settle.waits(start + SETTLE, 1));
    }

    #[test]
    fn frame_waits_one_more_pause_when_output_arrived_during_the_pause() {
        let start = Instant::now();
        let mut settle = Settle::new(start, 1);
        assert!(settle.waits(start + SETTLE, 2));
        assert_eq!(settle.due(), start + SETTLE * 2);
    }

    #[test]
    fn frame_is_drawn_at_the_limit_while_output_keeps_arriving() {
        let start = Instant::now();
        let mut settle = Settle::new(start, 1);
        assert!(!settle.waits(start + SETTLE_LIMIT, 2));
    }
}
