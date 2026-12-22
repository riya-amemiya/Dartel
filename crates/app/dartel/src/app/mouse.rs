use std::time::Instant;

use dartel_render::Part;
use dartel_term::{Modes, Point, PromptClick, Span, Target};
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, Modifiers, MouseButton, MouseScrollDelta};
use winit::window::CursorIcon;

use super::tabs::Place;
use super::{Grip, HOLD, Hiding, MULTI_CLICK, Opening, View};
use crate::{input, opener};

const WHEEL_LINES: f64 = 3.0;

pub(super) fn launch(opening: &Opening) {
    match opening {
        Opening::Url(url) => opener::url(url),
        Opening::File(path) => opener::file(path),
    }
}

fn shape(link: bool, hover: Option<Part>, reporting: bool, text: bool) -> CursorIcon {
    if link || matches!(hover, Some(Part::Close(_) | Part::New)) {
        CursorIcon::Pointer
    } else if reporting || !text {
        CursorIcon::Default
    } else {
        CursorIcon::Text
    }
}

impl View {
    pub(super) fn aimed(&self) -> Option<(Opening, Span)> {
        let point = self.pointed();
        let (target, span) = self.session().term().link_at(point)?;
        let opening = match target {
            Target::Url(url) => match opener::local_file(&url, &self.host) {
                Some(path) => Opening::File(path.exists().then_some(path)?),
                None => Opening::Url(url),
            },
            Target::Path(path) => Opening::File(opener::resolve(
                &path,
                self.directory().as_deref(),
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

    pub(super) fn pointed(&self) -> Point {
        let (line, column) = self.scene.cell_at(self.pointer.x, self.pointer.y);
        let term = self.session().term();
        Point {
            line: term.grid().history() - term.display_offset() + line.min(term.lines() - 1),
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
        if self.grip == Some(Grip::Holding) {
            return;
        }
        self.show(shape(
            link,
            self.hover,
            reporting,
            self.scene.over_text(self.pointer.x, self.pointer.y),
        ));
    }

    fn refresh(&mut self) {
        if self.commanding() {
            self.window.request_redraw();
        } else {
            let reporting = self.reporting().is_some();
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
        if self.commanding() {
            self.window.request_redraw();
        }
    }

    pub(super) fn reports(&self, modes: Modes) -> bool {
        self.tabs[self.active].mouse
            && modes.contains(Modes::ANY_MOUSE)
            && !self.modifiers.state().shift_key()
    }

    pub(super) fn reporting(&self) -> Option<Modes> {
        Some(self.session().term().modes()).filter(|&modes| self.reports(modes))
    }

    fn report(&self, modes: Modes, button: u8, released: bool) {
        let (line, column) = {
            let (line, column) = self.scene.cell_at(self.pointer.x, self.pointer.y);
            let term = self.session().term();
            (line.min(term.lines() - 1), column.min(term.cols() - 1))
        };
        let state = self.modifiers.state();
        let code = button
            + 4 * u8::from(state.shift_key())
            + 8 * u8::from(state.alt_key())
            + 16 * u8::from(state.control_key());
        if modes.contains(Modes::MOUSE_SGR) {
            self.session().send(
                format!(
                    "\x1b[<{code};{};{}{}",
                    column + 1,
                    line + 1,
                    if released { 'm' } else { 'M' }
                )
                .into_bytes(),
            );
        } else if line < 223 && column < 223 {
            self.session().send(vec![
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
        self.echo = Some(self.session().id());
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

    pub(super) fn loosen(&mut self) {
        if self.grip.take() == Some(Grip::Holding) {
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
                let id = self.tabs[index].session.id();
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
        if state == ElementState::Pressed && !self.scene.over_text(self.pointer.x, self.pointer.y) {
            self.swallowed |= 1 << code;
            if button == MouseButton::Left && self.scene.over_tabs(self.pointer.y) {
                self.tap();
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
            && self.reporting().is_none()
        {
            self.swallowed |= 1 << code;
            self.paste_primary();
            return;
        }
        if let Some(modes) = self.reporting() {
            self.pressed = (state == ElementState::Pressed).then_some(code);
            self.report(modes, code, state == ElementState::Released);
        } else if button == MouseButton::Left && state == ElementState::Pressed {
            self.click();
        } else if button == MouseButton::Left {
            let anchor = self.tabs[self.active].anchor.take();
            #[cfg(not(target_os = "macos"))]
            self.offer();
            self.keep();
            if let Some((point, _)) = anchor
                && point == self.pointed()
                && self.tabs[self.active].selection.is_none()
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
            _ => {}
        }
        self.skim();
        let spot = (
            self.scene.over_text(position.x, position.y),
            self.scene.cell_at(position.x, position.y),
        );
        let moved = self.spot.replace(spot) != Some(spot);
        let reporting = self.reporting();
        if !self.commanding() {
            self.aim(false, reporting.is_some());
        } else if moved {
            self.window.request_redraw();
        }
        if let Some(modes) = reporting {
            let cell = self.scene.cell_at(position.x, position.y);
            if self.reported != Some(cell) {
                self.reported = Some(cell);
                match self.pressed {
                    Some(code)
                        if modes.contains(Modes::MOUSE_DRAG)
                            || modes.contains(Modes::MOUSE_MOTION) =>
                    {
                        self.report(modes, code + 32, false);
                    }
                    None if modes.contains(Modes::MOUSE_MOTION) => self.report(modes, 35, false),
                    _ => {}
                }
            }
            return;
        }
        if let Some((anchor, block)) = self.tabs[self.active].anchor {
            self.extend(anchor, block);
            if self.drift.is_none() {
                self.glide();
            }
        }
    }

    pub(super) fn scroll(&mut self, lines: isize) {
        self.settle();
        let mut term = self.session().term();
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
            self.session().send(key.repeat(lines.unsigned_abs()));
        }
    }

    pub(super) fn wheel(&mut self, delta: MouseScrollDelta) {
        self.wheel += match delta {
            MouseScrollDelta::LineDelta(_, lines) => f64::from(lines) * WHEEL_LINES,
            MouseScrollDelta::PixelDelta(position) => {
                position.y / f64::from(self.scene.metrics().height)
            }
        };
        let lines = self.wheel.trunc() as isize;
        self.wheel -= lines as f64;
        if lines == 0 {
            return;
        }
        match self.reporting() {
            Some(modes) => {
                for _ in 0..lines.unsigned_abs() {
                    self.report(modes, if lines > 0 { 64 } else { 65 }, false);
                }
            }
            None => self.scroll(lines),
        }
    }
}

#[cfg(test)]
mod tests {
    use dartel_render::Part;
    use winit::window::CursorIcon;

    use super::shape;

    #[test]
    fn close_button_shows_a_pointing_hand() {
        assert_eq!(
            shape(false, Some(Part::Close(1)), false, false),
            CursorIcon::Pointer
        );
    }

    #[test]
    fn new_tab_button_shows_a_pointing_hand() {
        assert_eq!(
            shape(false, Some(Part::New), false, false),
            CursorIcon::Pointer
        );
    }

    #[test]
    fn rest_of_a_tab_shows_an_arrow() {
        assert_eq!(
            shape(false, Some(Part::Tab(0)), false, false),
            CursorIcon::Default
        );
    }

    #[test]
    fn link_shows_a_pointing_hand() {
        assert_eq!(shape(true, None, false, true), CursorIcon::Pointer);
    }

    #[test]
    fn text_shows_a_text_cursor() {
        assert_eq!(shape(false, None, false, true), CursorIcon::Text);
    }

    #[test]
    fn text_under_mouse_reporting_shows_an_arrow() {
        assert_eq!(shape(false, None, true, true), CursorIcon::Default);
    }

    #[test]
    fn button_under_mouse_reporting_shows_a_pointing_hand() {
        assert_eq!(
            shape(false, Some(Part::New), true, false),
            CursorIcon::Pointer
        );
    }
}
