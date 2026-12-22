use std::sync::Arc;
use std::time::{Duration, Instant};

use dartel_term::{Point, Selection, Span};

use super::{MULTI_CLICK, Mode, View};
use crate::clipboard;
use crate::control::Picked;

const DRIFT: Duration = Duration::from_millis(50);

fn overshoot(y: f64, top: i32, bottom: i32, height: u32) -> isize {
    let rows = |pixels: f64| (pixels / f64::from(height)) as isize + 1;
    if y < f64::from(top) {
        rows(f64::from(top) - y)
    } else if y >= f64::from(bottom) {
        -rows(y - f64::from(bottom))
    } else {
        0
    }
}

impl View {
    pub(super) fn click(&mut self) {
        let point = self.pointed(self.here().1);
        let count = match self.clicks {
            Some((at, last, count)) if at.elapsed() < MULTI_CLICK && last == point && count < 3 => {
                count + 1
            }
            _ => 1,
        };
        self.clicks = Some((Instant::now(), point, count));
        let block = self.blocking();
        let pane = self.pane_mut();
        pane.kept = None;
        pane.selection = match count {
            2 => pane.session.term().word_at(point).map(Selection::Stream),
            3 => Some(Selection::Stream(pane.session.term().line_at(point))),
            _ => None,
        };
        pane.anchor = (count == 1).then_some((point, block));
        self.window.request_redraw();
    }

    pub(super) fn extend(&mut self, anchor: Point, block: bool) {
        let head = self.pointed(self.here().1);
        let selection = (anchor != head).then(|| {
            if block {
                Selection::Block(Span::block(anchor, head))
            } else {
                Selection::Stream(Span {
                    start: anchor.min(head),
                    end: anchor.max(head),
                })
            }
        });
        if selection != self.pane().selection {
            self.pane_mut().selection = selection;
            self.window.request_redraw();
        }
    }

    pub(super) fn glide(&mut self) {
        let Some((anchor, block)) = self.pane().anchor else {
            self.drift = None;
            return;
        };
        let lines = self.session().term().lines();
        let place = self.place(self.here().1);
        let rows = overshoot(
            self.pointer.y,
            self.scene.cell_origin(place, 0, 0).1,
            self.scene.cell_origin(place, lines, 0).1,
            self.scene.metrics().height,
        );
        if rows != 0 {
            self.settle();
        }
        let moved = rows != 0 && {
            let mut term = self.session().term();
            let offset = term.display_offset();
            term.scroll_display(rows);
            term.display_offset() != offset
        };
        self.drift = moved.then(|| Instant::now() + DRIFT);
        if moved {
            self.extend(anchor, block);
            self.window.request_redraw();
        }
    }

    fn selected(&self) -> Option<String> {
        let pane = self.pane();
        pane.selection
            .map(|selection| pane.session.term().selected(selection))
    }

    pub(super) fn keep(&mut self) {
        if self.common.socket.borrow().is_none() {
            return;
        }
        if let Some(text) = self.selected() {
            self.pane_mut().kept = (!text.trim().is_empty()).then(|| (text.into(), Instant::now()));
        }
    }

    pub(super) fn picked(&mut self, (index, pane): (usize, usize)) -> Option<Picked> {
        self.settle_pane((index, pane));
        let pane = &self.tabs[index].panes[pane];
        if let Some(Mode::Copy(copy)) = &pane.mode
            && copy.marks()
        {
            pane.selection.map(Picked::Marked)
        } else {
            pane.kept
                .as_ref()
                .map(|(text, at)| Picked::Kept(Arc::clone(text), *at))
        }
    }

    pub(super) fn copy(&self) {
        if let Some(text) = self.selected() {
            clipboard::write(text);
        }
    }

    #[cfg(not(target_os = "macos"))]
    pub(super) fn offer(&self) {
        if let Some(text) = self.selected() {
            clipboard::select(text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::overshoot;

    #[test]
    fn pointer_inside_the_text_scrolls_nothing() {
        assert_eq!(overshoot(10.0, 10, 110, 20), 0);
        assert_eq!(overshoot(109.5, 10, 110, 20), 0);
    }

    #[test]
    fn pointer_above_the_text_scrolls_up_one_row_per_line_height() {
        assert_eq!(overshoot(9.5, 10, 110, 20), 1);
        assert_eq!(overshoot(-10.0, 10, 110, 20), 2);
        assert_eq!(overshoot(-50.0, 10, 110, 20), 4);
    }

    #[test]
    fn pointer_below_the_text_scrolls_down_one_row_per_line_height() {
        assert_eq!(overshoot(110.0, 10, 110, 20), -1);
        assert_eq!(overshoot(130.0, 10, 110, 20), -2);
        assert_eq!(overshoot(175.0, 10, 110, 20), -4);
    }
}
