use std::borrow::Cow;
use std::io;
use std::ops::Range;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use dartel_mux::layout::{Arrangement, Direction, Layout, Limits, Rect, Side};
use dartel_pty::Size;
use dartel_remote::client::Target;
use dartel_render::{Scene, TabState};
use dartel_term::{Modes, Progress, ProgressState};
use winit::dpi::PhysicalPosition;

use super::tabs::{caption, following};
use super::{Ask, Grip, Mode, PROGRESS_TIMEOUT, Pane, Tab, View};
use crate::session::Session;
use crate::words::{Words, words};

const REWRAP_DELAY: Duration = Duration::from_millis(200);
const PACK_DELAY: Duration = Duration::from_secs(10);
const LEAST: [usize; 2] = [10, 3];

fn rank(state: TabState) -> u8 {
    match state {
        TabState::Idle => 0,
        TabState::Exited => 1,
        TabState::Failed => 2,
        TabState::Running => 3,
        TabState::Attention => 4,
    }
}

pub(super) fn merged(one: TabState, other: TabState) -> TabState {
    if rank(other) > rank(one) { other } else { one }
}

fn urgency(progress: Progress) -> (u8, u8) {
    let state = match progress.state {
        ProgressState::Error => 0,
        ProgressState::Paused => 1,
        ProgressState::Normal => 2,
        ProgressState::Indeterminate => 3,
    };
    (state, progress.value)
}

pub(super) fn joined(one: Option<Progress>, other: Option<Progress>) -> Option<Progress> {
    one.into_iter()
        .chain(other)
        .min_by_key(|progress| urgency(*progress))
}

fn heir(layout: &Layout, pane: u32) -> Option<u32> {
    let Layout::Split { first, second, .. } = layout else {
        return None;
    };
    if **first == Layout::Pane(pane) {
        second.panes().first().copied()
    } else if **second == Layout::Pane(pane) {
        first.panes().last().copied()
    } else {
        heir(first, pane).or_else(|| heir(second, pane))
    }
}

fn clamped(pixels: i32) -> u16 {
    pixels.clamp(0, i32::from(u16::MAX)) as u16
}

fn edges(rect: Rect) -> [i32; 4] {
    [rect.x, rect.y, rect.cols, rect.lines].map(i32::from)
}

fn grabbed(border: (Side, Rect), reach: i32, x: i32, y: i32) -> Option<i32> {
    let (side, rect) = border;
    let [left, top, width, height] = edges(rect);
    let (along, across) = match side {
        Side::Right => ((x - left, width), (y - top, height)),
        Side::Below => ((y - top, height), (x - left, width)),
    };
    ((-reach..along.1 + reach).contains(&along.0) && (0..across.1).contains(&across.0))
        .then_some(along.0)
}

pub(super) fn cell_size(scene: &Scene) -> [u16; 2] {
    [scene.metrics().width, scene.metrics().height]
        .map(|side| u16::try_from(side).unwrap_or(u16::MAX))
}

pub(super) fn pty_size(cell: [u16; 2], (lines, cols): (usize, usize)) -> Size {
    let [width, height] = cell.map(usize::from);
    let clamp = |value: usize| u16::try_from(value).unwrap_or(u16::MAX);
    Size {
        lines: clamp(lines),
        cols: clamp(cols),
        width: clamp(cols * width),
        height: clamp(lines * height),
    }
}

impl Pane {
    pub(super) fn new(
        key: u32,
        session: Session,
        remote: Option<Target>,
        title: String,
        fit: (Size, [u16; 2]),
    ) -> Pane {
        Pane {
            key,
            session,
            remote,
            title,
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
            idle: None,
        }
    }

    pub(super) fn stir(&mut self) {
        if self.idle.is_none() {
            self.idle = Some((Instant::now() + PACK_DELAY, self.session.fed()));
        }
    }

    fn pack(&mut self, due: Instant, seen: u64) {
        let fed = self.session.fed();
        self.idle = if fed == seen {
            self.session.pack().then_some((due, seen))
        } else {
            Some((Instant::now() + PACK_DELAY, fed))
        };
    }

    pub(super) fn heading<'t>(&'t self, named: Option<&'t str>, words: &Words) -> Cow<'t, str> {
        let name = named.unwrap_or(&self.title);
        match self.exit {
            Some(_) => Cow::Owned(format!("{}{}", words.exited_tab, caption(name))),
            None => Cow::Borrowed(name),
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

    fn expire(&mut self) {
        if self
            .progress
            .is_some_and(|(_, since)| since.elapsed() >= PROGRESS_TIMEOUT)
        {
            self.progress = None;
        }
    }

    fn clear(&mut self) {
        self.anchor = None;
        self.selection = None;
        if let Some(Mode::Copy(copy)) = &mut self.mode {
            copy.unmark();
        }
    }
}

impl Tab {
    pub(super) fn new(pane: Pane) -> Tab {
        Tab {
            layout: Layout::Pane(pane.key),
            panes: vec![pane],
            focus: 0,
            whole: false,
            named: None,
        }
    }

    pub(super) fn pane(&self) -> &Pane {
        &self.panes[self.focus]
    }

    pub(super) fn divided(&self) -> bool {
        !self.whole && self.panes.len() > 1
    }

    pub(super) fn span(&self) -> Range<usize> {
        if self.divided() {
            0..self.panes.len()
        } else {
            self.focus..self.focus + 1
        }
    }

    pub(super) fn place(&self, pane: usize) -> usize {
        pane - self.span().start
    }

    fn index(&self, key: u32) -> Option<usize> {
        self.panes.iter().position(|pane| pane.key == key)
    }

    fn spare(&self) -> u32 {
        self.panes.iter().map(|pane| pane.key).max().unwrap_or(0) + 1
    }

    fn detach(&mut self, pane: usize) -> Pane {
        let focused = pane == self.focus;
        let kept = if focused {
            heir(&self.layout, self.panes[pane].key)
        } else {
            Some(self.pane().key)
        };
        let detached = self.panes.remove(pane);
        self.layout.remove(detached.key);
        self.focus = kept.and_then(|key| self.index(key)).unwrap_or(0);
        self.whole &= !focused && self.panes.len() > 1;
        detached
    }

    fn attach(&mut self, pane: Pane, side: Side) {
        let key = self.spare();
        self.layout.split(self.pane().key, side, key);
        self.focus += 1;
        self.panes.insert(self.focus, Pane { key, ..pane });
        self.whole = false;
    }

    pub(super) fn name(&self) -> &str {
        self.named.as_deref().unwrap_or(&self.pane().title)
    }

    pub(super) fn heading(&self, words: &Words) -> Cow<'_, str> {
        self.pane().heading(self.named.as_deref(), words)
    }

    pub(super) fn state(&self) -> TabState {
        self.panes
            .iter()
            .map(Pane::state)
            .fold(TabState::Idle, merged)
    }

    pub(super) fn shown(&self) -> Option<Progress> {
        self.panes.iter().map(Pane::shown).fold(None, joined)
    }

    pub(super) fn typed(&self) -> bool {
        self.panes.iter().any(|pane| pane.session.typed())
    }

    pub(super) fn hidden(&self) -> (TabState, Option<Progress>) {
        let span = self.span();
        self.panes
            .iter()
            .enumerate()
            .filter(|(index, _)| !span.contains(index))
            .fold((TabState::Idle, None), |(state, progress), (_, pane)| {
                (merged(state, pane.state()), joined(progress, pane.shown()))
            })
    }

    pub(super) fn expire(&mut self) {
        for pane in &mut self.panes {
            pane.expire();
        }
    }

    pub(super) fn fed(&self) -> u64 {
        self.panes[self.span()]
            .iter()
            .map(|pane| pane.session.fed())
            .sum()
    }
}

impl View {
    pub(super) fn pane(&self) -> &Pane {
        self.tabs[self.active].pane()
    }

    pub(super) fn pane_mut(&mut self) -> &mut Pane {
        let tab = &mut self.tabs[self.active];
        &mut tab.panes[tab.focus]
    }

    pub(super) fn here(&self) -> (usize, usize) {
        (self.active, self.tabs[self.active].focus)
    }

    pub(super) fn seek(&self, sought: impl Fn(&Pane) -> bool) -> Option<(usize, usize)> {
        self.tabs
            .iter()
            .enumerate()
            .find_map(|(index, tab)| tab.panes.iter().position(&sought).map(|pane| (index, pane)))
    }

    pub(super) fn position(&self, id: u64) -> Option<(usize, usize)> {
        self.seek(|pane| pane.session.id() == id)
    }

    pub(super) fn place(&self, pane: usize) -> usize {
        self.tabs[self.active].place(pane)
    }

    fn area(&self) -> Rect {
        let header = self.scene.header();
        Rect {
            x: 0,
            y: clamped(header),
            cols: clamped(self.size.width as i32),
            lines: clamped(self.size.height as i32 - header),
        }
    }

    fn limits(&self) -> Limits {
        let [cols, lines] = self
            .scene
            .window_size(LEAST[0], LEAST[1])
            .map(|pixels| pixels as i32);
        Limits {
            border: clamped(2 * self.scene.metrics().stroke as i32),
            cols: clamped(cols),
            lines: clamped(lines - self.scene.header()),
        }
    }

    pub(super) fn fitting(&self, rect: Option<Rect>) -> (Size, [u16; 2]) {
        let grid = match rect {
            Some(rect) => self
                .scene
                .pane_size(i32::from(rect.cols), i32::from(rect.lines)),
            None => self.scene.grid_size(self.size.width, self.size.height),
        };
        let cell = cell_size(&self.scene);
        (pty_size(cell, grid), cell)
    }

    fn fit(&mut self, index: usize) {
        if self.resized.is_some() {
            return;
        }
        let fit = self.fitting(self.arrangement.panes.get(index).map(|(_, rect)| *rect));
        let pane = &mut self.tabs[self.active].panes[index];
        let stale = if pane.fit == fit {
            pane.rewrap.is_some()
        } else {
            pane.clear();
            pane.fit = fit;
            pane.session.resize(fit.0, fit.1)
        };
        if stale && pane.mode.is_some() {
            pane.session.rewrap();
        }
        pane.rewrap = (stale && pane.mode.is_none()).then(|| Instant::now() + REWRAP_DELAY);
    }

    pub(super) fn rewrap(&mut self) {
        for pane in self.tabs.iter_mut().flat_map(|tab| &mut tab.panes) {
            if pane.rewrap.is_some_and(|due| due <= Instant::now()) {
                pane.rewrap = None;
                pane.session.rewrap();
                self.window.request_redraw();
            }
        }
    }

    pub(super) fn idle(&self) -> Option<Instant> {
        self.tabs
            .iter()
            .flat_map(|tab| &tab.panes)
            .filter_map(|pane| pane.idle)
            .map(|(due, _)| due)
            .min()
    }

    pub(super) fn pack(&mut self) {
        let now = Instant::now();
        for pane in self.tabs.iter_mut().flat_map(|tab| &mut tab.panes) {
            if let Some((due, seen)) = pane.idle
                && due <= now
            {
                pane.pack(due, seen);
                return;
            }
        }
    }

    pub(super) fn lay(&mut self) {
        let tab = &self.tabs[self.active];
        let span = tab.span();
        self.arrangement = if tab.divided() {
            tab.layout.arrange(self.area(), self.limits())
        } else {
            Arrangement::default()
        };
        let areas: Vec<[i32; 4]> = self
            .arrangement
            .panes
            .iter()
            .map(|(_, rect)| edges(*rect))
            .collect();
        let borders: Vec<[i32; 4]> = self
            .arrangement
            .borders
            .iter()
            .map(|(_, rect)| edges(*rect))
            .collect();
        self.scene
            .arrange([self.size.width, self.size.height], &areas, &borders);
        for index in span {
            self.fit(index);
        }
    }

    fn release(&mut self) {
        if matches!(self.grip, Some(Grip::Border { .. } | Grip::Thumb { .. })) {
            self.grip = None;
        }
    }

    pub(super) fn relay(&mut self) {
        self.release();
        self.spot = None;
        self.grasped = None;
        self.reported = None;
        self.enumerate();
        self.scene.invalidate();
        self.lay();
        self.window.request_redraw();
    }

    pub(super) fn arrange(&mut self) {
        for pane in self.tabs.iter_mut().flat_map(|tab| &mut tab.panes) {
            pane.clear();
        }
        self.relay();
        self.find();
    }

    pub(super) fn heed(&mut self) {
        let tab = &mut self.tabs[self.active];
        let span = tab.span();
        for pane in &mut tab.panes[span] {
            pane.attention &= !self.focused;
        }
        if let Some(state) = self.states.get_mut(self.active) {
            *state = tab.state();
        }
    }

    pub(super) fn land(&mut self) {
        self.release();
        self.preedit.clear();
        self.pressed = None;
        self.reported = None;
        self.caret = None;
        self.clicks = None;
        self.blink = Instant::now();
        self.heed();
        self.retitle(self.active);
        if self.focused && self.session().modes().contains(Modes::FOCUS) {
            self.session().send(b"\x1b[I".to_vec());
        }
    }

    pub(super) fn turn(&mut self, pane: usize) {
        if pane == self.tabs[self.active].focus {
            return;
        }
        self.leave();
        self.palette = None;
        let tab = &mut self.tabs[self.active];
        tab.focus = pane;
        if tab.whole {
            tab.whole = false;
            self.relay();
        }
        self.land();
    }

    pub(super) fn visit(&mut self, (index, pane): (usize, usize)) {
        if index == self.active {
            self.turn(pane);
            return;
        }
        self.leave();
        let tab = &mut self.tabs[index];
        tab.whole &= tab.focus == pane;
        tab.focus = pane;
        self.select(index);
    }

    fn beside(&self, direction: Direction) -> Option<usize> {
        let tab = &self.tabs[self.active];
        tab.layout
            .arrange(self.area(), self.limits())
            .neighbor(tab.pane().key, direction)
            .and_then(|key| tab.index(key))
    }

    pub(super) fn walk(&mut self, direction: Direction) {
        if let Some(pane) = self.beside(direction) {
            self.turn(pane);
        }
    }

    fn unfold(&mut self) {
        self.tabs[self.active].whole = false;
        self.relay();
        self.heed();
    }

    pub(super) fn equalize(&mut self) {
        let (area, limits) = (self.area(), self.limits());
        let tab = &mut self.tabs[self.active];
        if tab.panes.len() > 1 {
            tab.layout.equalize(area, limits);
            self.unfold();
        }
    }

    pub(super) fn push(&mut self, direction: Direction) {
        let (area, limits) = (self.area(), self.limits());
        let [width, height] = cell_size(&self.scene);
        let step = match direction {
            Direction::Left | Direction::Right => width,
            Direction::Up | Direction::Down => height,
        };
        let tab = &mut self.tabs[self.active];
        let key = tab.pane().key;
        if tab.layout.nudge(key, direction, step, area, limits) {
            self.unfold();
        }
    }

    pub(super) fn swap(&mut self, direction: Direction) {
        let Some(other) = self.beside(direction) else {
            return;
        };
        let tab = &mut self.tabs[self.active];
        let (key, neighbor) = (tab.pane().key, tab.panes[other].key);
        tab.layout.swap(key, neighbor);
        tab.panes.swap(tab.focus, other);
        tab.focus = other;
        self.unfold();
    }

    fn withdraw(&mut self) {
        if matches!(self.ask, Some(Ask::Tab(_) | Ask::Rename { .. })) {
            self.ask = None;
        }
    }

    pub(super) fn eject(&mut self) {
        let (index, focus) = self.here();
        if self.tabs[index].panes.len() < 2 {
            return;
        }
        self.leave();
        self.withdraw();
        let pane = self.tabs[index].detach(focus);
        self.tabs.insert(index + 1, Tab::new(pane));
        self.enumerate();
        self.select(index + 1);
    }

    pub(super) fn hand(&mut self, forward: bool) {
        let (index, focus) = self.here();
        let count = self.tabs.len();
        if count < 2 {
            return;
        }
        let next = following(index, forward, count);
        let target = (next, self.tabs[next].focus);
        let Some(side) = [Side::Right, Side::Below]
            .into_iter()
            .find(|side| self.roomy(target, *side))
        else {
            self.notify(words(self.config.language).full_tab.to_owned());
            return;
        };
        self.leave();
        self.withdraw();
        let (pane, next) = if self.tabs[index].panes.len() > 1 {
            (self.tabs[index].detach(focus), next)
        } else {
            let next = next - usize::from(next > index);
            self.active = next;
            (self.tabs.remove(index).panes.remove(0), next)
        };
        self.tabs[next].attach(pane, side);
        self.enumerate();
        self.select(next);
    }

    pub(super) fn enlarge(&mut self) {
        let (index, focus) = self.here();
        let tab = &mut self.tabs[index];
        if tab.panes.len() < 2 {
            return;
        }
        tab.whole = !tab.whole;
        let whole = tab.whole;
        let count = tab.panes.len();
        self.relay();
        self.heed();
        if whole {
            for pane in (0..count).filter(|pane| *pane != focus) {
                self.wake((index, pane));
            }
        }
    }

    pub(super) fn roomy(&self, (index, pane): (usize, usize), side: Side) -> bool {
        let limits = self.limits();
        let tab = &self.tabs[index];
        tab.layout
            .arrange(self.area(), limits)
            .rect(tab.panes[pane].key)
            .is_some_and(|rect| rect.fits(side, limits))
    }

    pub(super) fn split(
        &mut self,
        (index, pane): (usize, usize),
        side: Side,
        directory: Option<PathBuf>,
        background: bool,
    ) -> io::Result<(usize, usize)> {
        let tab = &self.tabs[index];
        let new = tab.spare();
        let mut layout = tab.layout.clone();
        layout.split(tab.panes[pane].key, side, new);
        let fit = self.fitting(layout.arrange(self.area(), self.limits()).rect(new));
        let (session, missing) = self.spawn(directory, fit)?;
        let active = index == self.active;
        if active && !background {
            self.leave();
        }
        let tab = &mut self.tabs[index];
        tab.panes
            .insert(pane + 1, Pane::new(new, session, None, String::new(), fit));
        tab.layout = layout;
        if background {
            tab.focus += usize::from(tab.focus > pane);
        } else {
            tab.focus = pane + 1;
            tab.whole = false;
        }
        if active {
            self.relay();
            if !background {
                self.land();
            }
        } else {
            self.enumerate();
            self.window.request_redraw();
        }
        if missing {
            self.miss();
        }
        Ok((index, pane + 1))
    }

    pub(super) fn divide(&mut self, side: Side) {
        let here = self.here();
        if !self.roomy(here, side) {
            self.notify(words(self.config.language).narrow_pane.to_owned());
        } else if let Err(error) = self.split(here, side, self.directory(), false) {
            self.notify(format!("a pane could not be opened: {error}"));
        }
    }

    pub(super) fn close(&mut self, (index, pane): (usize, usize)) {
        let tab = &mut self.tabs[index];
        if tab.panes.len() < 2 {
            return self.shut(index);
        }
        let focused = pane == tab.focus;
        let closed = tab.detach(pane);
        self.forget(closed.session.id());
        closed.session.close();
        if index == self.active {
            self.relay();
            if focused {
                self.land();
            }
        } else {
            self.enumerate();
            self.window.request_redraw();
        }
    }

    fn over(&self) -> Option<usize> {
        let [x, y] = [self.pointer.x, self.pointer.y].map(|pixels| pixels as i32);
        let key = self
            .arrangement
            .pane_at(u16::try_from(x).ok()?, u16::try_from(y).ok()?)?;
        self.tabs[self.active].index(key)
    }

    fn dragging(&self) -> bool {
        self.pressed.is_some()
            || self.pane().anchor.is_some()
            || matches!(self.grip, Some(Grip::Thumb { .. }))
    }

    pub(super) fn under(&self) -> usize {
        let tab = &self.tabs[self.active];
        if self.dragging() {
            return tab.focus;
        }
        self.over().unwrap_or(tab.focus)
    }

    pub(super) fn grasping(&self) -> Option<usize> {
        let pane = self.under();
        match self.grip {
            Some(Grip::Thumb { .. }) => true,
            Some(_) => false,
            None => {
                self.present
                    && self.popup.is_none()
                    && !self.dragging()
                    && self.over_thumb(pane).is_some()
            }
        }
        .then_some(pane)
    }

    pub(super) fn border(&self) -> Option<(usize, i32)> {
        if self.over_thumb(self.under()).is_some() {
            return None;
        }
        let metrics = self.scene.metrics();
        let stroke = metrics.stroke as i32;
        let reach = (self.scene.window_size(0, 0)[0] as i32 / 2)
            .clamp(stroke, (metrics.width as i32 / 2).max(stroke));
        let PhysicalPosition { x, y } = self.pointer;
        self.arrangement
            .borders
            .iter()
            .enumerate()
            .find_map(|(index, border)| {
                grabbed(*border, reach, x as i32, y as i32).map(|offset| (index, offset))
            })
    }

    pub(super) fn bounded(&self) -> Option<Side> {
        let index = match self.grip {
            Some(Grip::Border { index, .. }) => index,
            _ if self.dragging() => return None,
            _ => self.border()?.0,
        };
        self.arrangement.borders.get(index).map(|(side, _)| *side)
    }

    pub(super) fn tug(&mut self) {
        let Some(Grip::Border { index, offset }) = self.grip else {
            return;
        };
        let Some((side, _)) = self.arrangement.borders.get(index) else {
            return;
        };
        let pixels = match side {
            Side::Right => self.pointer.x,
            Side::Below => self.pointer.y,
        };
        let (area, limits) = (self.area(), self.limits());
        if self.tabs[self.active]
            .layout
            .shift(index, clamped(pixels as i32 - offset), area, limits)
        {
            self.lay();
        }
    }
}

#[cfg(test)]
mod tests {
    use dartel_mux::layout::{Layout, Rect, Side};
    use dartel_render::TabState;
    use dartel_term::{Progress, ProgressState};

    use super::{grabbed, heir, joined, merged};

    fn progress(state: ProgressState, value: u8) -> Progress {
        Progress { state, value }
    }

    fn tree(splits: &[(u32, Side, u32)]) -> Layout {
        let mut layout = Layout::Pane(0);
        for (pane, side, new) in splits {
            assert!(layout.split(*pane, *side, *new));
        }
        layout
    }

    #[test]
    fn tab_with_a_pane_that_asks_for_attention_shows_it_over_a_running_one() {
        assert_eq!(
            merged(TabState::Running, TabState::Attention),
            TabState::Attention
        );
    }

    #[test]
    fn tab_with_a_running_pane_shows_it_over_a_failed_one() {
        assert_eq!(
            merged(TabState::Running, TabState::Failed),
            TabState::Running
        );
    }

    #[test]
    fn tab_with_a_failed_pane_shows_it_over_one_that_ended_well() {
        assert_eq!(merged(TabState::Exited, TabState::Failed), TabState::Failed);
    }

    #[test]
    fn tab_with_an_idle_pane_shows_the_state_of_the_other() {
        assert_eq!(merged(TabState::Idle, TabState::Exited), TabState::Exited);
    }

    #[test]
    fn progress_of_a_tab_is_that_of_the_pane_that_is_behind() {
        assert_eq!(
            joined(
                Some(progress(ProgressState::Normal, 70)),
                Some(progress(ProgressState::Normal, 20))
            ),
            Some(progress(ProgressState::Normal, 20))
        );
    }

    #[test]
    fn failed_progress_of_a_pane_shows_over_the_others() {
        assert_eq!(
            joined(
                Some(progress(ProgressState::Normal, 20)),
                Some(progress(ProgressState::Error, 90))
            ),
            Some(progress(ProgressState::Error, 90))
        );
    }

    #[test]
    fn paused_progress_of_a_pane_shows_over_a_running_one() {
        assert_eq!(
            joined(
                Some(progress(ProgressState::Paused, 90)),
                Some(progress(ProgressState::Normal, 20))
            ),
            Some(progress(ProgressState::Paused, 90))
        );
    }

    #[test]
    fn progress_with_a_value_shows_over_one_without() {
        assert_eq!(
            joined(
                Some(progress(ProgressState::Indeterminate, 0)),
                Some(progress(ProgressState::Normal, 20))
            ),
            Some(progress(ProgressState::Normal, 20))
        );
    }

    #[test]
    fn pane_without_progress_leaves_that_of_the_other() {
        assert_eq!(
            joined(None, Some(progress(ProgressState::Normal, 20))),
            Some(progress(ProgressState::Normal, 20))
        );
    }

    #[test]
    fn closed_first_pane_hands_the_focus_to_the_pane_that_follows_it() {
        let layout = tree(&[(0, Side::Right, 1), (1, Side::Below, 2)]);
        assert_eq!(heir(&layout, 0), Some(1));
    }

    #[test]
    fn closed_second_pane_hands_the_focus_to_the_pane_before_it() {
        let layout = tree(&[(0, Side::Right, 1), (0, Side::Below, 2)]);
        assert_eq!(heir(&layout, 1), Some(2));
    }

    #[test]
    fn closed_nested_pane_hands_the_focus_to_the_pane_that_takes_its_space() {
        let layout = tree(&[(0, Side::Right, 1), (1, Side::Below, 2)]);
        assert_eq!(heir(&layout, 2), Some(1));
    }

    #[test]
    fn only_pane_has_no_other_to_hand_the_focus_to() {
        assert_eq!(heir(&Layout::Pane(0), 0), None);
    }

    const BORDER: (Side, Rect) = (
        Side::Right,
        Rect {
            x: 100,
            y: 20,
            cols: 4,
            lines: 60,
        },
    );

    #[test]
    fn pointer_beside_a_border_grabs_it_and_keeps_its_distance_to_the_start() {
        assert_eq!(grabbed(BORDER, 5, 96, 40), Some(-4));
        assert_eq!(grabbed(BORDER, 5, 108, 40), Some(8));
    }

    #[test]
    fn pointer_past_the_reach_of_a_border_grabs_nothing() {
        assert_eq!(grabbed(BORDER, 5, 94, 40), None);
        assert_eq!(grabbed(BORDER, 5, 109, 40), None);
    }

    #[test]
    fn pointer_past_the_end_of_a_border_grabs_nothing() {
        assert_eq!(grabbed(BORDER, 5, 102, 19), None);
        assert_eq!(grabbed(BORDER, 5, 102, 80), None);
    }

    #[test]
    fn pointer_above_a_lying_border_grabs_it() {
        let border = (
            Side::Below,
            Rect {
                x: 0,
                y: 50,
                cols: 80,
                lines: 4,
            },
        );
        assert_eq!(grabbed(border, 5, 40, 47), Some(-3));
    }
}
