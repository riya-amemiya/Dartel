use std::time::Instant;

use dartel_term::{Modes, Point, Span, Target};
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, Modifiers, MouseButton, MouseScrollDelta};
use winit::window::CursorIcon;

use super::{Grip, HOLD, View};
use crate::opener;

const WHEEL_LINES: f64 = 3.0;

impl View {
    fn follow(&self) {
        let point = self.pointed();
        let target = self.session().term().target_at(point);
        match target {
            Some(Target::Url(url)) => match opener::local_file(&url, &self.host) {
                Some(path) => opener::file(&path),
                None => opener::url(&url),
            },
            Some(Target::Path(path)) => {
                opener::path(&path, self.directory().as_deref(), self.home.as_deref());
            }
            None => {}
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
        let point = self.pointed();
        let (target, span) = self.session().term().link_at(point)?;
        match target {
            Target::Url(_) => Some(span),
            Target::Path(path) => {
                opener::resolve(&path, self.directory().as_deref(), self.home.as_deref())
                    .map(|_| span)
            }
        }
    }

    pub(super) fn modify(&mut self, modifiers: Modifiers) {
        let before = self.commanding();
        self.modifiers = modifiers;
        if self.present && before != self.commanding() {
            self.window.request_redraw();
        }
    }

    pub(super) fn leave_window(&mut self) {
        self.present = false;
        if self.commanding() {
            self.window.request_redraw();
        }
    }

    fn reporting(&self) -> Option<Modes> {
        Some(self.session().term().modes()).filter(|modes| {
            self.tabs[self.active].mouse
                && modes.contains(Modes::ANY_MOUSE)
                && !self.modifiers.state().shift_key()
        })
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

    pub(super) fn grab(&mut self) {
        self.grip = Some(Grip::Holding);
        self.window.set_cursor(CursorIcon::Grabbing);
        self.shift();
    }

    pub(super) fn loosen(&mut self) {
        if self.grip.take() == Some(Grip::Holding) {
            self.window.set_cursor(CursorIcon::Default);
        }
    }

    pub(super) fn press(&mut self, button: MouseButton, state: ElementState) {
        let code = match button {
            MouseButton::Left => 0,
            MouseButton::Middle => 1,
            MouseButton::Right => 2,
            _ => return,
        };
        if button == MouseButton::Left && state == ElementState::Released {
            self.loosen();
        }
        if state == ElementState::Pressed && self.scene.over_tabs(self.pointer.y) {
            self.swallowed |= 1 << code;
            if let Some(index) = self
                .scene
                .tab_at(self.pointer.x, self.tabs.len(), self.size.width)
                && button == MouseButton::Left
            {
                if index != self.active {
                    self.leave();
                    self.select(index);
                }
                self.grip = Some(Grip::Waiting(Instant::now() + HOLD));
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
        if let Some(modes) = self.reporting() {
            self.pressed = (state == ElementState::Pressed).then_some(code);
            self.report(modes, code, state == ElementState::Released);
        } else if button == MouseButton::Left && state == ElementState::Pressed {
            self.click();
        } else if button == MouseButton::Left {
            self.tabs[self.active].anchor = None;
        }
    }

    pub(super) fn point(&mut self, position: PhysicalPosition<f64>) {
        self.pointer = position;
        self.present = true;
        if self.commanding() {
            self.window.request_redraw();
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
        if let Some(modes) = self.reporting() {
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
