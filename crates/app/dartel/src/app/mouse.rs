use std::time::Instant;

use dartel_mux::layout::Side;
use dartel_render::Part;
use dartel_term::{Modes, Point, PromptClick, Span, Target};
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, Modifiers, MouseButton, MouseScrollDelta};
use winit::window::CursorIcon;

use super::tabs::Place;
use super::{Echo, Grip, HOLD, Hiding, MULTI_CLICK, Opening, View};
use crate::{input, opener};

const WHEEL_LINES: f64 = 3.0;

pub(super) fn launch(opening: &Opening) {
    match opening {
        Opening::Url(url) => opener::url(url),
        Opening::File(path) => opener::file(path),
    }
}

fn shape(
    link: bool,
    hover: Option<Part>,
    border: Option<Side>,
    reporting: bool,
    text: bool,
) -> CursorIcon {
    if link || matches!(hover, Some(Part::Close(_) | Part::New)) {
        CursorIcon::Pointer
    } else if let Some(side) = border {
        match side {
            Side::Right => CursorIcon::ColResize,
            Side::Below => CursorIcon::RowResize,
        }
    } else if reporting || !text {
        CursorIcon::Default
    } else {
        CursorIcon::Text
    }
}

fn pixels(delta: MouseScrollDelta, height: f64) -> f64 {
    match delta {
        MouseScrollDelta::LineDelta(_, lines) => f64::from(lines) * WHEEL_LINES * height,
        MouseScrollDelta::PixelDelta(position) => position.y,
    }
}

fn whole(held: &mut f64, step: f64) -> isize {
    let steps = (*held / step).trunc();
    *held -= steps * step;
    steps as isize
}

impl View {
    pub(super) fn aimed(&self) -> Option<(Opening, Span)> {
        let under = self.under();
        let point = self.pointed(under);
        let pane = &self.tabs[self.active].panes[under];
        let (target, span) = pane.session.term().link_at(point)?;
        let opening = match target {
            Target::Url(url) => match opener::local_file(&url, &self.host) {
                Some(path) => Opening::File(path.exists().then_some(path)?),
                None => Opening::Url(url),
            },
            Target::Path(path) => Opening::File(opener::resolve(
                &path,
                self.located(pane).as_deref(),
                self.home.as_deref(),
            )?),
        };
        Some((opening, span))
    }

    fn follow(&self) {
        if let Some((opening, _)) = self.aimed() {
            launch(&opening);
        }
    }

    pub(super) fn commanding(&self) -> bool {
        let state = self.modifiers.state();
        if cfg!(target_os = "macos") {
            state.super_key()
        } else {
            state.control_key() && state.shift_key()
        }
    }

    pub(super) fn blocking(&self) -> bool {
        self.modifiers.state().alt_key()
    }

    pub(super) fn over_text(&self, pane: usize) -> bool {
        self.scene
            .over_text(self.place(pane), self.pointer.x, self.pointer.y)
    }

    pub(super) fn over_thumb(&self, pane: usize) -> Option<i32> {
        self.scene
            .thumb_at(self.place(pane), self.pointer.x, self.pointer.y)
    }

    fn cell(&self, pane: usize) -> (usize, usize) {
        let slide = self.tabs[self.active].panes[pane].session.slide();
        self.scene.cell_at(
            self.place(pane),
            self.pointer.x,
            self.pointer.y + f64::from(slide),
        )
    }

    pub(super) fn pointed(&self, pane: usize) -> Point {
        let (line, column) = self.cell(pane);
        let term = self.tabs[self.active].panes[pane].session.term();
        Point {
            line: term.grid().history() - term.display_offset()
                + line.min(term.visible_lines() - 1),
            column: column.min(term.cols() - 1),
        }
    }

    pub(super) fn hovered(&self) -> Option<Span> {
        self.aimed().map(|(_, span)| span)
    }

    fn show(&mut self, icon: CursorIcon) {
        if self.icon != icon {
            self.icon = icon;
            self.window.set_cursor(icon);
        }
    }

    pub(super) fn conceal(&mut self) {
        if self.hiding == Hiding::Armed {
            self.hiding = Hiding::Hidden;
            self.window.set_cursor_visible(false);
        }
    }

    pub(super) fn arm(&mut self, enabled: bool) {
        match (enabled, self.hiding) {
            (true, Hiding::Off) => self.hiding = Hiding::Armed,
            (false, Hiding::Hidden) => {
                self.hiding = Hiding::Off;
                self.window.set_cursor_visible(true);
            }
            (false, _) => self.hiding = Hiding::Off,
            (true, Hiding::Armed | Hiding::Hidden) => {}
        }
    }

    fn expose(&mut self) {
        if self.hiding == Hiding::Hidden {
            self.hiding = Hiding::Armed;
            self.window.set_cursor_visible(true);
        }
    }

    pub(super) fn aim(&mut self, link: bool, reporting: bool) {
        if matches!(self.grip, Some(Grip::Holding | Grip::Thumb { .. })) {
            return;
        }
        self.show(shape(
            link,
            self.hover,
            self.bounded(),
            reporting,
            self.over_text(self.under()),
        ));
    }

    fn refresh(&mut self) {
        if self.commanding() {
            self.window.request_redraw();
        } else {
            let reporting = self.reporting(self.under()).is_some();
            self.aim(false, reporting);
        }
    }

    pub(super) fn skim(&mut self) {
        let hover = (self.present && self.scene.over_tabs(self.pointer.y))
            .then(|| {
                self.scene
                    .part_at(self.pointer.x, self.tabs.len(), self.size.width)
            })
            .flatten();
        if hover != self.hover {
            self.hover = hover;
            self.window.request_redraw();
        }
    }

    pub(super) fn brush(&self) {
        if self.grasping() != self.grasped {
            self.window.request_redraw();
        }
    }

    pub(super) fn modify(&mut self, modifiers: Modifiers) {
        let before = self.commanding();
        self.modifiers = modifiers;
        if self.present {
            if before != self.commanding() {
                self.window.request_redraw();
            }
            self.refresh();
        }
    }

    pub(super) fn leave_window(&mut self) {
        self.present = false;
        self.spot = None;
        if let Some(popup) = &mut self.popup
            && popup.selected.take().is_some()
        {
            self.window.request_redraw();
        }
        self.skim();
        self.brush();
        if self.commanding() {
            self.window.request_redraw();
        }
    }

    pub(super) fn captured(&self, pane: usize, modes: Modes) -> bool {
        self.tabs[self.active].panes[pane].mouse && modes.contains(Modes::ANY_MOUSE)
    }

    pub(super) fn reports(&self, pane: usize, modes: Modes) -> bool {
        self.captured(pane, modes) && !self.modifiers.state().shift_key()
    }

    pub(super) fn reporting(&self, pane: usize) -> Option<Modes> {
        Some(self.tabs[self.active].panes[pane].session.modes())
            .filter(|&modes| self.reports(pane, modes))
    }

    fn report(&self, pane: usize, modes: Modes, button: u8, released: bool) {
        let session = &self.tabs[self.active].panes[pane].session;
        let (line, column) = {
            let (line, column) = self.cell(pane);
            let term = session.term();
            (line.min(term.lines() - 1), column.min(term.cols() - 1))
        };
        let state = self.modifiers.state();
        let code = button
            + 4 * u8::from(state.shift_key())
            + 8 * u8::from(state.alt_key())
            + 16 * u8::from(state.control_key());
        if modes.contains(Modes::MOUSE_SGR) {
            session.send(
                format!(
                    "\x1b[<{code};{};{}{}",
                    column + 1,
                    line + 1,
                    if released { 'm' } else { 'M' }
                )
                .into_bytes(),
            );
        } else if line < 223 && column < 223 {
            session.send(vec![
                0x1B,
                b'[',
                b'M',
                32 + if released { code | 3 } else { code },
                33 + column as u8,
                33 + line as u8,
            ]);
        }
    }

    fn nudge(&mut self, point: Point) {
        let bytes = {
            let term = self.session().term();
            match term.prompt_click(point) {
                Some(PromptClick::Arrows(steps)) => {
                    input::arrows(steps, term.modes(), term.keyboard())
                }
                Some(PromptClick::Report(Point { line, column })) => format!(
                    "\x1b[<0;{column};{line}M\x1b[<0;{column};{line}m",
                    column = column + 1,
                    line = line + 1
                )
                .into_bytes(),
                None => return,
            }
        };
        self.echo = Some(Echo {
            id: self.session().id(),
            since: None,
        });
        self.session().send(bytes);
    }

    pub(super) fn grab(&mut self) {
        self.grip = Some(Grip::Holding);
        if self.hover.take().is_some() {
            self.window.request_redraw();
        }
        self.show(CursorIcon::Grabbing);
        self.shift();
    }

    pub(super) fn slide(&mut self) {
        let row = self.pointer.y as i32;
        let Some(Grip::Thumb { offset, at }) = self.grip else {
            return;
        };
        if row == at {
            return;
        }
        self.grip = Some(Grip::Thumb { offset, at: row });
        self.settle();
        let mut term = self.session().term();
        let history = term.grid().history();
        if let Some(first) = self.scene.thumb_row(
            self.place(self.here().1),
            row - offset,
            term.lines(),
            history,
        ) {
            term.scroll_to(history - first);
        }
    }

    pub(super) fn loosen(&mut self) {
        self.tug();
        self.slide();
        let grip = self.grip.take();
        if matches!(grip, Some(Grip::Border { .. } | Grip::Thumb { .. })) {
            self.window.request_redraw();
        }
        if matches!(
            grip,
            Some(Grip::Holding | Grip::Border { .. } | Grip::Thumb { .. })
        ) {
            self.skim();
            self.refresh();
        }
    }

    fn tap(&mut self) {
        let tapped = self.tapped.take();
        match self
            .scene
            .part_at(self.pointer.x, self.tabs.len(), self.size.width)
        {
            Some(Part::Tab(index)) => {
                let id = self.tabs[index].pane().session.id();
                if index != self.active {
                    self.leave();
                    self.select(index);
                }
                if tapped.is_some_and(|(at, last)| last == id && at.elapsed() < MULTI_CLICK) {
                    self.ask_title();
                } else {
                    self.tapped = Some((Instant::now(), id));
                    self.grip = Some(Grip::Waiting(Instant::now() + HOLD));
                }
            }
            Some(Part::Close(index)) => self.close_tab(index),
            Some(Part::New) => self.new_tab(Place::End),
            None => {}
        }
    }

    pub(super) fn press(&mut self, button: MouseButton, state: ElementState) {
        self.expose();
        let code = match button {
            MouseButton::Left => 0,
            MouseButton::Middle => 1,
            MouseButton::Right => 2,
            _ => return,
        };
        if button == MouseButton::Left && state == ElementState::Released {
            self.loosen();
        }
        if state == ElementState::Pressed && self.popup.is_some() {
            self.swallowed |= 1 << code;
            self.popup_press(button);
            return;
        }
        if state == ElementState::Pressed {
            if button == MouseButton::Left
                && let Some((index, offset)) = self.border()
            {
                self.swallowed |= 1;
                self.grip = Some(Grip::Border { index, offset });
                return;
            }
            self.turn(self.under());
        }
        let pane = self.here().1;
        if state == ElementState::Pressed && !self.over_text(pane) {
            self.swallowed |= 1 << code;
            if button == MouseButton::Left {
                if self.scene.over_tabs(self.pointer.y) {
                    self.tap();
                } else if let Some(offset) = self.over_thumb(pane) {
                    self.grip = Some(Grip::Thumb {
                        offset,
                        at: self.pointer.y as i32,
                    });
                }
            }
            return;
        }
        let swallowed = self.swallowed & (1 << code) != 0;
        self.swallowed &= !(1 << code);
        if swallowed && state == ElementState::Released {
            return;
        }
        if button == MouseButton::Left && state == ElementState::Pressed && self.commanding() {
            self.swallowed |= 1;
            self.follow();
            return;
        }
        #[cfg(not(target_os = "macos"))]
        if button == MouseButton::Middle
            && state == ElementState::Pressed
            && self.reporting(pane).is_none()
        {
            self.swallowed |= 1 << code;
            self.paste_primary();
            return;
        }
        if let Some(modes) = self.reporting(pane) {
            self.pressed = (state == ElementState::Pressed).then_some(code);
            self.report(pane, modes, code, state == ElementState::Released);
        } else if button == MouseButton::Left && state == ElementState::Pressed {
            self.click();
        } else if button == MouseButton::Left {
            let anchor = self.pane_mut().anchor.take();
            if let Some((point, _)) = anchor
                && point == self.pointed(pane)
            {
                self.reach(point);
            }
            #[cfg(not(target_os = "macos"))]
            self.offer();
            self.keep();
            if let Some((point, _)) = anchor
                && point == self.pointed(pane)
                && self.pane().selection.is_none()
                && self.modifiers.state().is_empty()
            {
                self.nudge(point);
            }
        } else if button == MouseButton::Right && state == ElementState::Pressed {
            self.swallowed |= 1 << code;
            self.open_menu();
        }
    }

    pub(super) fn point(&mut self, position: PhysicalPosition<f64>) {
        self.expose();
        self.pointer = position;
        self.present = true;
        if self.popup.is_some() {
            self.popup_hover();
            return;
        }
        match self.grip {
            Some(Grip::Holding) => {
                self.shift();
                return;
            }
            Some(Grip::Waiting(due)) if due <= Instant::now() => {
                self.grab();
                return;
            }
            Some(Grip::Border { .. } | Grip::Thumb { .. }) => {
                self.window.request_redraw();
                return;
            }
            Some(Grip::Waiting(_)) | None => {}
        }
        self.skim();
        self.brush();
        let pane = self.under();
        let cell = self.cell(pane);
        let spot = (pane, self.over_text(pane), cell);
        let moved = self.spot.replace(spot) != Some(spot);
        let reporting = self.reporting(pane);
        if !self.commanding() {
            self.aim(false, reporting.is_some());
        } else if moved {
            self.window.request_redraw();
        }
        if let Some(modes) = reporting {
            if self.reported.replace((pane, cell)) != Some((pane, cell)) {
                match self.pressed {
                    Some(code)
                        if modes.contains(Modes::MOUSE_DRAG)
                            || modes.contains(Modes::MOUSE_MOTION) =>
                    {
                        self.report(pane, modes, code + 32, false);
                    }
                    None if modes.contains(Modes::MOUSE_MOTION) => {
                        self.report(pane, modes, 35, false);
                    }
                    _ => {}
                }
            }
            return;
        }
        if let Some((anchor, block)) = self.pane().anchor {
            if moved || anchor != self.pointed(pane) {
                self.extend(anchor, block);
            }
            if self.drift.is_none() {
                self.glide();
            }
        }
    }

    pub(super) fn scroll(&mut self, pane: usize, lines: isize) {
        self.settle_pane((self.active, pane));
        let session = &self.tabs[self.active].panes[pane].session;
        let mut term = session.term();
        if !term.modes().contains(Modes::ALTERNATE) {
            term.scroll_display(lines);
            self.window.request_redraw();
        } else if term.modes().contains(Modes::ALTERNATE_SCROLL) {
            let key: &[u8] = match (lines > 0, term.modes().contains(Modes::APP_CURSOR)) {
                (true, true) => b"\x1bOA",
                (true, false) => b"\x1b[A",
                (false, true) => b"\x1bOB",
                (false, false) => b"\x1b[B",
            };
            session.send(key.repeat(lines.unsigned_abs()));
        }
    }

    fn roll(&mut self, pane: usize, pixels: isize) {
        self.settle_pane((self.active, pane));
        if self.tabs[self.active].panes[pane]
            .session
            .term()
            .scroll_pixels(pixels)
        {
            self.window.request_redraw();
        }
    }

    pub(super) fn wheel(&mut self, delta: MouseScrollDelta) {
        let height = f64::from(self.scene.metrics().height);
        self.wheel += pixels(delta, height);
        let pane = self.under();
        let modes = self.tabs[self.active].panes[pane].session.modes();
        let reports = self.reports(pane, modes);
        if !reports && !modes.contains(Modes::ALTERNATE) {
            let pixels = whole(&mut self.wheel, 1.0);
            if pixels != 0 {
                self.roll(pane, pixels);
            }
            return;
        }
        let lines = whole(&mut self.wheel, height);
        if reports {
            for _ in 0..lines.unsigned_abs() {
                self.report(pane, modes, if lines > 0 { 64 } else { 65 }, false);
            }
        } else if lines != 0 {
            self.scroll(pane, lines);
        }
    }
}

#[cfg(test)]
mod tests {
    use dartel_mux::layout::Side;
    use dartel_render::Part;
    use winit::dpi::PhysicalPosition;
    use winit::event::MouseScrollDelta;
    use winit::window::CursorIcon;

    use super::{pixels, shape, whole};

    #[test]
    fn close_button_shows_a_pointing_hand() {
        assert_eq!(
            shape(false, Some(Part::Close(1)), None, false, false),
            CursorIcon::Pointer
        );
    }

    #[test]
    fn new_tab_button_shows_a_pointing_hand() {
        assert_eq!(
            shape(false, Some(Part::New), None, false, false),
            CursorIcon::Pointer
        );
    }

    #[test]
    fn rest_of_a_tab_shows_an_arrow() {
        assert_eq!(
            shape(false, Some(Part::Tab(0)), None, false, false),
            CursorIcon::Default
        );
    }

    #[test]
    fn link_shows_a_pointing_hand() {
        assert_eq!(shape(true, None, None, false, true), CursorIcon::Pointer);
    }

    #[test]
    fn text_shows_a_text_cursor() {
        assert_eq!(shape(false, None, None, false, true), CursorIcon::Text);
    }

    #[test]
    fn text_under_mouse_reporting_shows_an_arrow() {
        assert_eq!(shape(false, None, None, true, true), CursorIcon::Default);
    }

    #[test]
    fn button_under_mouse_reporting_shows_a_pointing_hand() {
        assert_eq!(
            shape(false, Some(Part::New), None, true, false),
            CursorIcon::Pointer
        );
    }

    #[test]
    fn border_between_panes_side_by_side_shows_a_sideways_arrow() {
        assert_eq!(
            shape(false, None, Some(Side::Right), true, false),
            CursorIcon::ColResize
        );
    }

    #[test]
    fn border_between_stacked_panes_shows_an_up_and_down_arrow() {
        assert_eq!(
            shape(false, None, Some(Side::Below), false, false),
            CursorIcon::RowResize
        );
    }

    #[test]
    fn finger_on_a_trackpad_moves_the_view_by_its_own_pixels() {
        let delta = MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, -7.5));
        assert_eq!(pixels(delta, 20.0), -7.5);
    }

    #[test]
    fn notch_of_a_wheel_moves_the_view_by_three_rows() {
        assert_eq!(pixels(MouseScrollDelta::LineDelta(0.0, 1.0), 20.0), 60.0);
    }

    #[test]
    fn part_of_a_step_is_held_for_the_next_event() {
        let mut held = 7.5;
        assert_eq!(whole(&mut held, 1.0), 7);
        assert_eq!(held, 0.5);
        held += 0.5;
        assert_eq!(whole(&mut held, 1.0), 1);
        assert_eq!(held, 0.0);
    }

    #[test]
    fn part_of_a_step_down_is_held_with_its_direction() {
        let mut held = -45.0;
        assert_eq!(whole(&mut held, 20.0), -2);
        assert_eq!(held, -5.0);
    }
}
