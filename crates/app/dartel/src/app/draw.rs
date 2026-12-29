use std::time::{Duration, Instant};

use dartel_render::{Banner, Chrome, Marks, Overlay, Part, Picker, Popup, Preedit, TabState};
use dartel_term::{Modes, Point, Progress, Rgb, Span};
use winit::dpi::{PhysicalPosition, PhysicalSize};

use super::panes::{joined, merged};
use super::search::SEARCH_LIMIT;
use super::tabs::{caption, label, take_progress};
use super::{Ask, BLINK, CommandPalette, ContextMenu, Grip, Mode, PROGRESS_TIMEOUT, Search, View};
use crate::control::Snapshot;
use crate::load;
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

struct Front<'a> {
    palette: Option<(&'a CommandPalette, &'a str)>,
    preedit: &'a Preedit,
    popup: Option<&'a ContextMenu>,
    typed: &'a [bool],
    active: usize,
    hover: Option<Part>,
}

impl<'a> Front<'a> {
    fn chrome(
        &self,
        tabs: &'a [String],
        states: &'a [TabState],
        progress: &'a [Option<Progress>],
    ) -> Chrome<'a> {
        Chrome {
            picker: self.palette.map(|(palette, query)| Picker {
                query,
                marks: self.preedit.marks(palette.query.len()),
                choices: &palette.choices,
                selected: palette.selected,
            }),
            tabs,
            states,
            progress,
            typed: self.typed,
            active: self.active,
            hover: self.hover,
            popup: self.popup.map(|popup| Popup {
                at: [popup.at.x as i32, popup.at.y as i32],
                choices: &popup.choices,
                selected: popup.selected,
            }),
        }
    }
}

fn typing(label: &str, text: &str, preedit: &Preedit) -> (String, bool, Marks) {
    (
        format!("{label}{text}{}", preedit.text()),
        false,
        preedit.marks(label.len() + text.len()),
    )
}

fn prompt(find: &str, search: &Search, preedit: &Preedit) -> (String, bool, Marks) {
    let (line, wrap, marks) = typing(find, &search.query, preedit);
    (
        format!(
            "{line}  {}/{}{}",
            search.finder.position(),
            search.finder.len(),
            if search.finder.partial() { "+" } else { "" }
        ),
        wrap,
        marks,
    )
}

fn notice(text: String) -> (String, bool, Marks) {
    (text, true, Marks::default())
}

fn earlier(one: Option<Instant>, other: Option<Instant>) -> Option<Instant> {
    one.into_iter().chain(other).min()
}

impl View {
    pub(super) fn shoot(&mut self, place: (usize, usize), late: bool) -> Snapshot {
        let focused = self.focused && place == self.here();
        let pane = &self.tabs[place.0].panes[place.1];
        let (portrait, clear) = {
            let term = pane.session.term();
            if !late && term.modes().contains(Modes::SYNC_UPDATE) {
                return Snapshot::Updating;
            }
            (
                self.scene.portray(&term, focused, pane.selection),
                filling(term.palette().background),
            )
        };
        self.scene.flush(self.gpu.graphics());
        self.gpu
            .shoot(&portrait, clear)
            .map_or(Snapshot::TooLarge, Snapshot::Drawn)
    }

    pub(super) fn rest(&mut self) {
        let fed = self.tabs[self.active].fed();
        if let Some(settle) = &mut self.quiet
            && !settle.waits(Instant::now(), fed)
        {
            self.quiet = None;
            self.window.request_redraw();
        }
    }

    fn banner(&self) -> Option<(String, bool, Marks)> {
        let tab = &self.tabs[self.active];
        let words = words(self.config.language);
        match (&self.ask, &tab.pane().mode, &self.notice) {
            (Some(Ask::Path { transfer, path }), _, _) => {
                Some(typing(transfer.prompt(&self.config), path, &self.preedit))
            }
            (Some(Ask::Rename { text, .. }), _, _) => {
                Some(typing(words.tab_title, text, &self.preedit))
            }
            (Some(Ask::Host { text, .. }), _, _) => {
                Some(typing(words.host_name, text, &self.preedit))
            }
            (Some(Ask::Close(_)), _, _) if tab.panes.len() > 1 => {
                Some(notice(words.close_pane_running.to_owned()))
            }
            (Some(Ask::Close(_) | Ask::Tab(_)), _, _) => {
                Some(notice(words.close_running.to_owned()))
            }
            (Some(Ask::Load { keys, .. }), _, _) => {
                let [start, separator, end] = words.load_drops;
                Some(notice(format!("{start}{}{end}", keys.join(separator))))
            }
            (Some(Ask::Window), _, _) => Some(notice(words.close_window_running.to_owned())),
            (Some(Ask::Paste { lines, .. }), _, _) => {
                let words = words.paste_lines;
                Some(notice(format!(
                    "{}{lines}{}",
                    words[0],
                    words[if *lines == 1 { 1 } else { 2 }]
                )))
            }
            #[cfg(target_os = "macos")]
            (Some(Ask::Quit), _, _) => Some(notice(words.quit_running.to_owned())),
            (None, Some(Mode::Search(search)), _) => {
                Some(prompt(words.find, search, &self.preedit))
            }
            (None, _, Some((message, _))) => Some(notice(message.clone())),
            (None, _, None) => None,
        }
    }

    pub(super) fn redraw(&mut self) {
        let start = load::now();
        self.reshape();
        self.tug();
        self.slide();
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
        let under = self.under();
        let grasped = self.grasping();
        let link = (self.present && self.commanding() && self.over_text(under))
            .then(|| self.hovered())
            .flatten();
        let span = self.tabs[self.active].span();
        for pane in &mut self.tabs[self.active].panes[span.clone()] {
            if let Some(Mode::Search(search)) = &mut pane.mode {
                pane.session.term().follow(&mut search.finder);
                search.finder.scan(SEARCH_LIMIT);
            }
        }
        let banner = self.banner();
        let query = self
            .palette
            .as_ref()
            .map(|palette| format!("{}{}", palette.query, self.preedit.text()));
        self.typed[self.active] = self.tabs[self.active].typed();
        let front = Front {
            palette: self.palette.as_ref().zip(query.as_deref()),
            preedit: &self.preedit,
            popup: self.popup.as_ref(),
            typed: &self.typed,
            active: self.active,
            hover: self.hover,
        };
        let words = words(self.config.language);
        let tab = &mut self.tabs[self.active];
        let (divided, focus) = (tab.divided(), tab.focus);
        let hidden = tab.hidden();
        let (mut composed, mut bell, mut animation) = (false, false, None);
        let (mut modes, mut cursor, mut clear, mut palette) = (None, None, None, None);
        for again in [false, true] {
            for index in span.clone() {
                let place = tab.place(index);
                let stale = self.scene.stale(place);
                if again && !stale {
                    continue;
                }
                let pane = &mut tab.panes[index];
                let mut term = pane.session.frame();
                if index == under {
                    modes = Some(term.modes());
                }
                if index == focus {
                    clear = Some(term.palette().background);
                    if divided {
                        palette = Some(term.palette().clone());
                    }
                }
                if term.modes().contains(Modes::SYNC_UPDATE)
                    && pane.held.get_or_insert_with(Instant::now).elapsed() < SYNC_TIMEOUT
                    && !(divided && stale)
                {
                    if !divided {
                        return;
                    }
                    self.scene.hold(place);
                    continue;
                }
                pane.held = None;
                let searching =
                    (index != focus)
                        .then_some(&pane.mode)
                        .and_then(|mode| match mode {
                            Some(Mode::Search(search)) => {
                                Some(prompt(words.find, search, &Preedit::default()))
                            }
                            _ => None,
                        });
                let (current, matches) = match &mut pane.mode {
                    Some(Mode::Search(search)) => search.frame(&term),
                    Some(Mode::Copy(copy)) => {
                        (Some(copy.frame(&mut pane.selection, &mut term)), Vec::new())
                    }
                    None => (None, Vec::new()),
                };
                if term.take_title_change() {
                    term.title().clone_into(&mut pane.title);
                    if index == focus {
                        let heading = pane.heading(tab.named.as_deref(), words);
                        self.labels[self.active] = label(self.active, &heading);
                        self.window.set_title(caption(&heading));
                    }
                }
                animation = earlier(animation, term.animate(Instant::now()));
                let rang = term.take_bell();
                bell |= rang;
                pane.running = pane.session.running(&term);
                pane.attention |= rang && !self.focused;
                take_progress(&mut pane.progress, &mut term);
                if !divided {
                    self.states[self.active] = merged(pane.state(), hidden.0);
                    self.progress[self.active] = joined(pane.shown(), hidden.1);
                }
                let caret = if index == focus {
                    self.blinking = self.focused && term.cursor().blinking && term.cursor().visible;
                    let (row, column) = if banner.is_none() {
                        self.preedit.spot(term.cursor().column, term.cols())
                    } else {
                        (0, term.cursor().column)
                    };
                    cursor = Some((term.cursor().line + row, column, term.slide()));
                    self.ask.is_none()
                        && pane.mode.is_none()
                        && query.is_none()
                        && (!self.blinking
                            || (self.blink.elapsed().as_millis() / BLINK.as_millis())
                                .is_multiple_of(2))
                } else {
                    pane.mode.is_none()
                };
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
                    place,
                    &term,
                    &Overlay {
                        focused: self.focused && index == focus,
                        caret,
                        preedit: (query.is_none() && index == focus && !self.preedit.is_empty())
                            .then_some(&self.preedit),
                        selection: pane.selection,
                        matches: &matches,
                        current,
                        link: link.filter(|_| index == under),
                        banner: if index == focus { &banner } else { &searching }
                            .as_ref()
                            .map(|(text, wrap, marks)| Banner {
                                text,
                                wrap: *wrap,
                                marks: marks.clone(),
                            }),
                        sticky: sticky.as_deref(),
                        grasped: grasped == Some(index),
                        chrome: (!divided)
                            .then(|| front.chrome(&self.labels, &self.states, &self.progress)),
                    },
                );
                term.reset_damage();
                composed = true;
            }
        }
        if !composed {
            return;
        }
        self.animation = animation;
        if tab.panes[span].iter().any(|pane| {
            matches!(&pane.mode, Some(Mode::Search(search))
                if search.finder.pending(SEARCH_LIMIT))
        }) {
            self.window.request_redraw();
        }
        let place = tab.place(focus);
        if let Some(palette) = palette {
            self.states[self.active] = tab.state();
            self.progress[self.active] = tab.shown();
            self.scene.compose_frame(
                &palette,
                &front.chrome(&self.labels, &self.states, &self.progress),
                place,
            );
        }
        let origin = match &query {
            Some(query) => Some(self.scene.picker_origin(query)),
            None => cursor.map(|(line, column, slide)| {
                let (left, top) = self.scene.cell_origin(place, line, column);
                (left, top - slide as i32)
            }),
        };
        self.deliver(bell);
        if let Some(modes) = modes {
            self.aim(link.is_some(), self.reports(under, modes));
        }
        self.grasped = grasped;
        self.brush();
        if let Some(origin) = origin
            && self.caret != Some(origin)
        {
            self.caret = Some(origin);
            self.window.set_ime_cursor_area(
                PhysicalPosition::new(origin.0, origin.1),
                PhysicalSize::new(self.scene.metrics().width, self.scene.metrics().height),
            );
        }
        self.scene.flush(self.gpu.graphics());
        let composed = load::now();
        self.load.compose.span(start, composed, 0);
        self.window.pre_present_notify();
        let clear = clear.unwrap_or_default();
        if !self.gpu.draw(&self.scene.batches(), filling(clear)) {
            self.window.request_redraw();
        }
        let drawn = load::now();
        self.load.draw.span(composed, drawn, 0);
        self.load.echo.span(self.echoed.take(), drawn, 0);
    }

    pub(super) fn deadline(&self) -> Option<Instant> {
        let tab = &self.tabs[self.active];
        [
            self.blinking.then(|| {
                self.blink
                    + BLINK * (self.blink.elapsed().as_millis() / BLINK.as_millis() + 1) as u32
            }),
            self.notice.as_ref().map(|(_, since)| *since + NOTICE),
            self.animation,
            self.drift,
            match self.grip {
                Some(Grip::Waiting(due)) => Some(due),
                Some(Grip::Holding | Grip::Border { .. } | Grip::Thumb { .. }) | None => None,
            },
        ]
        .into_iter()
        .flatten()
        .chain(
            tab.panes[tab.span()]
                .iter()
                .filter_map(|pane| pane.held.map(|since| since + SYNC_TIMEOUT)),
        )
        .chain(
            self.tabs
                .iter()
                .flat_map(|tab| &tab.panes)
                .flat_map(|pane| {
                    [
                        pane.progress.map(|(_, since)| since + PROGRESS_TIMEOUT),
                        pane.rewrap,
                    ]
                })
                .flatten(),
        )
        .min()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::{SETTLE, SETTLE_LIMIT, Settle, earlier};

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

    #[test]
    fn next_frame_of_two_animated_panes_is_due_at_the_earlier_one() {
        let start = Instant::now();
        assert_eq!(
            earlier(Some(start + SETTLE_LIMIT), Some(start + SETTLE)),
            Some(start + SETTLE)
        );
    }

    #[test]
    fn next_frame_beside_a_still_pane_is_due_with_the_animated_one() {
        let start = Instant::now();
        assert_eq!(earlier(None, Some(start)), Some(start));
        assert_eq!(earlier(Some(start), None), Some(start));
    }
}
