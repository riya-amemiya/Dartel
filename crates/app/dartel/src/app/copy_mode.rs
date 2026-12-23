use dartel_term::{Point, Selection, Span, Stamp, Term};
use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

use super::{Mode, View};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Stream,
    Line,
    Block,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Motion {
    Left,
    Right,
    Up,
    Down,
    LineStart,
    LineEnd,
    Top,
    Bottom,
    HalfUp,
    HalfDown,
    PageUp,
    PageDown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Command {
    Move(Motion),
    Word(bool),
    Mark(Kind),
    Yank,
    Leave,
    Ignore,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Bounds {
    lines: usize,
    cols: usize,
    history: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Here {
    occupied: usize,
    wide: bool,
}

pub(super) struct CopyMode {
    caret: Point,
    mark: Option<(Point, Kind)>,
    stamp: Stamp,
}

impl Bounds {
    fn of(term: &Term) -> Bounds {
        Bounds {
            lines: term.lines(),
            cols: term.cols(),
            history: term.grid().history(),
        }
    }

    fn last(self) -> usize {
        self.history + self.lines - 1
    }
}

fn command(key: &Key, control: bool) -> Command {
    match key {
        Key::Named(NamedKey::ArrowLeft) => Command::Move(Motion::Left),
        Key::Named(NamedKey::ArrowRight) => Command::Move(Motion::Right),
        Key::Named(NamedKey::ArrowUp) => Command::Move(Motion::Up),
        Key::Named(NamedKey::ArrowDown) => Command::Move(Motion::Down),
        Key::Named(NamedKey::PageUp) => Command::Move(Motion::PageUp),
        Key::Named(NamedKey::PageDown) => Command::Move(Motion::PageDown),
        Key::Named(NamedKey::Enter) => Command::Yank,
        Key::Named(NamedKey::Escape) => Command::Leave,
        Key::Character(text) if control => controlled(text),
        Key::Character(text) => typed(text),
        _ => Command::Ignore,
    }
}

fn controlled(text: &str) -> Command {
    match text {
        "u" | "U" => Command::Move(Motion::HalfUp),
        "d" | "D" => Command::Move(Motion::HalfDown),
        "v" | "V" => Command::Mark(Kind::Block),
        _ => Command::Ignore,
    }
}

fn typed(text: &str) -> Command {
    match text {
        "h" => Command::Move(Motion::Left),
        "j" => Command::Move(Motion::Down),
        "k" => Command::Move(Motion::Up),
        "l" => Command::Move(Motion::Right),
        "0" => Command::Move(Motion::LineStart),
        "$" => Command::Move(Motion::LineEnd),
        "g" => Command::Move(Motion::Top),
        "G" => Command::Move(Motion::Bottom),
        "w" => Command::Word(true),
        "b" => Command::Word(false),
        "v" => Command::Mark(Kind::Stream),
        "V" => Command::Mark(Kind::Line),
        "y" => Command::Yank,
        "q" => Command::Leave,
        _ => Command::Ignore,
    }
}

fn start(cursor: (usize, usize), offset: usize, bounds: Bounds) -> Point {
    let first = bounds.history - offset;
    if cursor.0 < bounds.lines {
        Point {
            line: first + cursor.0,
            column: cursor.1,
        }
    } else {
        Point {
            line: first + bounds.lines - 1,
            column: 0,
        }
    }
}

fn moved(caret: Point, motion: Motion, bounds: Bounds, here: Here) -> Point {
    let half = (bounds.lines / 2).max(1);
    let line = |line: usize| Point { line, ..caret };
    let column = |column: usize| Point { column, ..caret };
    match motion {
        Motion::Left => column(caret.column.saturating_sub(1)),
        Motion::Right => column((caret.column + 1 + usize::from(here.wide)).min(bounds.cols - 1)),
        Motion::Up => line(caret.line.saturating_sub(1)),
        Motion::Down => line((caret.line + 1).min(bounds.last())),
        Motion::LineStart => column(0),
        Motion::LineEnd => column(here.occupied.saturating_sub(1)),
        Motion::Top => Point { line: 0, column: 0 },
        Motion::Bottom => Point {
            line: bounds.last(),
            column: 0,
        },
        Motion::HalfUp => line(caret.line.saturating_sub(half)),
        Motion::HalfDown => line((caret.line + half).min(bounds.last())),
        Motion::PageUp => line(caret.line.saturating_sub(bounds.lines)),
        Motion::PageDown => line((caret.line + bounds.lines).min(bounds.last())),
    }
}

fn unspaced(point: Point, spacer: bool) -> Point {
    Point {
        column: point.column - usize::from(spacer && point.column > 0),
        ..point
    }
}

fn clamped(point: Point, bounds: Bounds) -> Point {
    Point {
        line: point.line.min(bounds.last()),
        column: point.column.min(bounds.cols - 1),
    }
}

fn lifted(point: Point, dropped: usize) -> Point {
    Point {
        line: point.line.saturating_sub(dropped),
        ..point
    }
}

fn revealed(line: usize, offset: usize, bounds: Bounds) -> usize {
    let first = bounds.history - offset;
    if line < first {
        bounds.history - line
    } else if line >= first + bounds.lines {
        bounds.history + bounds.lines - 1 - line
    } else {
        offset
    }
}

fn kept(offset: usize, added: usize) -> usize {
    if offset == 0 { added } else { offset }
}

fn marked(mark: Option<(Point, Kind)>, kind: Kind, caret: Point) -> Option<(Point, Kind)> {
    match mark {
        None => Some((caret, kind)),
        Some((_, held)) if held == kind => None,
        Some((anchor, _)) => Some((anchor, kind)),
    }
}

fn selection(
    kind: Kind,
    anchor: Point,
    caret: Point,
    line_at: impl Fn(Point) -> Span,
) -> Selection {
    let (low, high) = (anchor.min(caret), anchor.max(caret));
    match kind {
        Kind::Stream => Selection::Stream(Span {
            start: low,
            end: high,
        }),
        Kind::Line => Selection::Stream(Span {
            start: line_at(low).start,
            end: line_at(high).end,
        }),
        Kind::Block => Selection::Block(Span::block(anchor, caret)),
    }
}

impl CopyMode {
    fn select(&self, term: &Term) -> Option<Selection> {
        self.mark
            .map(|(anchor, kind)| selection(kind, anchor, self.caret, |point| term.line_at(point)))
    }

    fn hold(&mut self, chosen: &mut Option<Selection>, term: &mut Term) {
        if let Some(scrolled) = term.grid().scrolled_since(self.stamp) {
            let offset = kept(term.display_offset(), scrolled.added);
            term.scroll_display(offset as isize - term.display_offset() as isize);
            if scrolled.dropped > 0 {
                self.caret = lifted(self.caret, scrolled.dropped);
                self.mark = self
                    .mark
                    .map(|(anchor, kind)| (lifted(anchor, scrolled.dropped), kind));
                if self.mark.is_some() {
                    *chosen = self.select(term);
                }
            }
        }
        let bounds = Bounds::of(term);
        self.caret = clamped(self.caret, bounds);
        self.mark = self
            .mark
            .map(|(anchor, kind)| (clamped(anchor, bounds), kind));
        self.stamp = term.grid().stamp();
    }

    fn reveal(&self, term: &mut Term) {
        let offset = revealed(self.caret.line, term.display_offset(), Bounds::of(term));
        if offset != term.display_offset() || self.caret.line < term.first_whole_line() {
            term.scroll_to(offset);
        }
    }

    pub(super) fn frame(&mut self, chosen: &mut Option<Selection>, term: &mut Term) -> Span {
        self.hold(chosen, term);
        Span {
            start: self.caret,
            end: self.caret,
        }
    }

    pub(super) fn unmark(&mut self) {
        self.mark = None;
    }

    pub(super) fn marks(&self) -> bool {
        self.mark.is_some()
    }

    fn travel(&mut self, motion: Motion, term: &Term) {
        let row = term.grid().absolute(self.caret.line);
        let target = moved(
            self.caret,
            motion,
            Bounds::of(term),
            Here {
                occupied: row.occupied(),
                wide: row
                    .row()
                    .cells()
                    .get(self.caret.column)
                    .is_some_and(|cell| cell.is_wide()),
            },
        );
        self.caret = unspaced(
            target,
            term.grid()
                .absolute(target.line)
                .row()
                .cells()
                .get(target.column)
                .is_some_and(|cell| cell.is_spacer()),
        );
    }

    fn leap(&mut self, forward: bool, term: &Term) {
        self.caret = if forward {
            term.next_word(self.caret)
        } else {
            term.previous_word(self.caret)
        }
        .unwrap_or(self.caret);
    }

    fn toggle(&mut self, kind: Kind) {
        self.mark = marked(self.mark, kind, self.caret);
    }
}

impl View {
    pub(super) fn settle(&mut self) {
        self.settle_pane(self.here());
    }

    pub(super) fn settle_pane(&mut self, (index, pane): (usize, usize)) {
        let pane = &mut self.tabs[index].panes[pane];
        if let Some(Mode::Copy(copy)) = &mut pane.mode {
            copy.hold(&mut pane.selection, &mut pane.session.term());
        }
    }

    pub(super) fn enter_copy_mode(&mut self) {
        let pane = self.pane_mut();
        let copy = {
            let term = pane.session.term();
            let cursor = term.cursor();
            CopyMode {
                caret: start(
                    (cursor.line, cursor.column),
                    term.display_offset(),
                    Bounds::of(&term),
                ),
                mark: None,
                stamp: term.grid().stamp(),
            }
        };
        pane.mode = Some(Mode::Copy(copy));
        self.ask = None;
        self.window.request_redraw();
    }

    pub(super) fn leave_copy_mode(&mut self) {
        let pane = self.pane_mut();
        pane.mode = None;
        pane.selection = None;
        pane.session.term().reset_display();
        self.window.request_redraw();
    }

    pub(super) fn copy_key(&mut self, event: &KeyEvent) {
        match command(&event.logical_key, self.modifiers.state().control_key()) {
            Command::Yank => {
                self.copy();
                #[cfg(not(target_os = "macos"))]
                self.offer();
                self.keep();
                self.leave_copy_mode();
            }
            Command::Leave => self.leave_copy_mode(),
            Command::Ignore => {}
            Command::Move(motion) => self.drive(|copy, term| copy.travel(motion, term)),
            Command::Word(forward) => self.drive(|copy, term| copy.leap(forward, term)),
            Command::Mark(kind) => self.drive(|copy, _| copy.toggle(kind)),
        }
    }

    fn drive(&mut self, step: impl FnOnce(&mut CopyMode, &Term)) {
        let pane = self.pane_mut();
        let Some(Mode::Copy(copy)) = &mut pane.mode else {
            return;
        };
        let mut term = pane.session.term();
        copy.hold(&mut pane.selection, &mut term);
        let anchored = copy.mark.is_some();
        step(copy, &term);
        if anchored || copy.mark.is_some() {
            pane.selection = copy.select(&term);
        }
        copy.reveal(&mut term);
        copy.stamp = term.grid().stamp();
        drop(term);
        self.window.request_redraw();
    }
}

#[cfg(test)]
mod tests {
    use dartel_term::{Point, Selection, Span, Term};
    use dartel_vt::Parser;
    use winit::keyboard::{Key, NamedKey};

    use super::{
        Bounds, Command, CopyMode, Here, Kind, Motion, clamped, command, kept, lifted, marked,
        moved, revealed, selection, start, unspaced,
    };

    const BOUNDS: Bounds = Bounds {
        lines: 10,
        cols: 20,
        history: 30,
    };
    const PLAIN: Here = Here {
        occupied: 12,
        wide: false,
    };

    fn at(line: usize, column: usize) -> Point {
        Point { line, column }
    }

    fn key(text: &str) -> Key {
        Key::Character(text.into())
    }

    fn feed(term: &mut Term, input: &str) {
        Parser::new().advance(term, input.as_bytes());
    }

    fn held(term: &Term, caret: Point) -> CopyMode {
        CopyMode {
            caret,
            mark: None,
            stamp: term.grid().stamp(),
        }
    }

    #[test]
    fn rows_that_arrived_before_the_view_moved_are_not_counted_after_it() {
        let mut term = Term::new(2, 5, 100);
        feed(&mut term, "1\r\n2\r\n3\r\n4");
        term.scroll_display(1);
        let mut copy = held(&term, at(1, 0));
        let mut chosen = None;
        feed(&mut term, "\r\n5\r\n6");
        copy.hold(&mut chosen, &mut term);
        term.reset_display();
        copy.hold(&mut chosen, &mut term);
        assert_eq!(term.display_offset(), 0);
        assert_eq!(copy.caret, at(1, 0));
    }

    #[test]
    fn rows_that_arrive_at_the_bottom_keep_the_view_on_its_text() {
        let mut term = Term::new(2, 5, 100);
        feed(&mut term, "1\r\n2\r\n3");
        let mut copy = held(&term, at(1, 0));
        let mut chosen = None;
        feed(&mut term, "\r\n4\r\n5");
        copy.hold(&mut chosen, &mut term);
        assert_eq!(term.display_offset(), 2);
        assert_eq!(copy.caret, at(1, 0));
    }

    #[test]
    fn caret_on_a_cut_row_moves_the_view_until_the_row_is_whole() {
        let mut term = Term::new(2, 5, 100);
        feed(&mut term, "1\r\n2\r\n3\r\n4");
        term.scroll_pixels(1);
        held(&term, at(1, 0)).reveal(&mut term);
        assert_eq!((term.display_offset(), term.slide()), (1, 0));
    }

    #[test]
    fn caret_on_a_whole_row_leaves_the_view_between_two_rows() {
        let mut term = Term::new(2, 5, 100);
        feed(&mut term, "1\r\n2\r\n3\r\n4");
        term.scroll_pixels(1);
        let slide = term.slide();
        held(&term, at(2, 0)).reveal(&mut term);
        assert_eq!((term.display_offset(), term.slide()), (1, slide));
        assert!(slide > 0);
    }

    #[test]
    fn rows_that_arrive_leave_the_view_between_two_rows() {
        let mut term = Term::new(2, 5, 100);
        feed(&mut term, "1\r\n2\r\n3\r\n4");
        term.scroll_pixels(1);
        let slide = term.slide();
        let mut copy = held(&term, at(2, 0));
        feed(&mut term, "\r\n5");
        copy.hold(&mut None, &mut term);
        assert_eq!((term.display_offset(), term.slide()), (2, slide));
        assert!(slide > 0);
    }

    #[test]
    fn letters_move_the_caret_like_vi() {
        assert_eq!(command(&key("h"), false), Command::Move(Motion::Left));
        assert_eq!(command(&key("j"), false), Command::Move(Motion::Down));
        assert_eq!(command(&key("k"), false), Command::Move(Motion::Up));
        assert_eq!(command(&key("l"), false), Command::Move(Motion::Right));
    }

    #[test]
    fn arrow_keys_move_the_caret_by_one_cell_or_row() {
        assert_eq!(
            command(&Key::Named(NamedKey::ArrowLeft), false),
            Command::Move(Motion::Left)
        );
        assert_eq!(
            command(&Key::Named(NamedKey::ArrowRight), false),
            Command::Move(Motion::Right)
        );
        assert_eq!(
            command(&Key::Named(NamedKey::ArrowUp), false),
            Command::Move(Motion::Up)
        );
        assert_eq!(
            command(&Key::Named(NamedKey::ArrowDown), false),
            Command::Move(Motion::Down)
        );
    }

    #[test]
    fn page_keys_move_the_caret_by_a_page() {
        assert_eq!(
            command(&Key::Named(NamedKey::PageUp), false),
            Command::Move(Motion::PageUp)
        );
        assert_eq!(
            command(&Key::Named(NamedKey::PageDown), false),
            Command::Move(Motion::PageDown)
        );
    }

    #[test]
    fn line_keys_go_to_the_ends_of_the_line() {
        assert_eq!(command(&key("0"), false), Command::Move(Motion::LineStart));
        assert_eq!(command(&key("$"), false), Command::Move(Motion::LineEnd));
    }

    #[test]
    fn g_goes_to_the_top_and_capital_g_to_the_bottom() {
        assert_eq!(command(&key("g"), false), Command::Move(Motion::Top));
        assert_eq!(command(&key("G"), false), Command::Move(Motion::Bottom));
    }

    #[test]
    fn w_and_b_move_by_a_word() {
        assert_eq!(command(&key("w"), false), Command::Word(true));
        assert_eq!(command(&key("b"), false), Command::Word(false));
    }

    #[test]
    fn v_marks_a_stream_and_capital_v_a_line() {
        assert_eq!(command(&key("v"), false), Command::Mark(Kind::Stream));
        assert_eq!(command(&key("V"), false), Command::Mark(Kind::Line));
    }

    #[test]
    fn y_and_enter_copy() {
        assert_eq!(command(&key("y"), false), Command::Yank);
        assert_eq!(command(&Key::Named(NamedKey::Enter), false), Command::Yank);
    }

    #[test]
    fn q_and_escape_leave() {
        assert_eq!(command(&key("q"), false), Command::Leave);
        assert_eq!(
            command(&Key::Named(NamedKey::Escape), false),
            Command::Leave
        );
    }

    #[test]
    fn other_keys_do_nothing() {
        assert_eq!(command(&key("x"), false), Command::Ignore);
        assert_eq!(command(&Key::Named(NamedKey::Tab), false), Command::Ignore);
    }

    #[test]
    fn control_u_and_d_move_by_half_a_page() {
        assert_eq!(command(&key("u"), true), Command::Move(Motion::HalfUp));
        assert_eq!(command(&key("U"), true), Command::Move(Motion::HalfUp));
        assert_eq!(command(&key("d"), true), Command::Move(Motion::HalfDown));
        assert_eq!(command(&key("D"), true), Command::Move(Motion::HalfDown));
    }

    #[test]
    fn control_v_marks_a_block() {
        assert_eq!(command(&key("v"), true), Command::Mark(Kind::Block));
        assert_eq!(command(&key("V"), true), Command::Mark(Kind::Block));
    }

    #[test]
    fn other_control_keys_do_nothing() {
        assert_eq!(command(&key("h"), true), Command::Ignore);
    }

    #[test]
    fn caret_starts_at_a_cursor_on_the_screen() {
        assert_eq!(start((4, 7), 0, BOUNDS), at(34, 7));
        assert_eq!(start((9, 3), 5, BOUNDS), at(34, 3));
    }

    #[test]
    fn caret_starts_at_the_bottom_left_when_the_cursor_is_below_the_view() {
        assert_eq!(start((12, 7), 5, BOUNDS), at(34, 0));
    }

    #[test]
    fn left_moves_one_cell_and_stops_at_the_first_column() {
        assert_eq!(moved(at(5, 3), Motion::Left, BOUNDS, PLAIN), at(5, 2));
        assert_eq!(moved(at(5, 0), Motion::Left, BOUNDS, PLAIN), at(5, 0));
    }

    #[test]
    fn right_moves_one_cell_and_stops_at_the_last_column() {
        assert_eq!(moved(at(5, 3), Motion::Right, BOUNDS, PLAIN), at(5, 4));
        assert_eq!(moved(at(5, 19), Motion::Right, BOUNDS, PLAIN), at(5, 19));
    }

    #[test]
    fn right_skips_the_second_half_of_a_wide_character() {
        let wide = Here {
            occupied: 12,
            wide: true,
        };
        assert_eq!(moved(at(5, 3), Motion::Right, BOUNDS, wide), at(5, 5));
        assert_eq!(moved(at(5, 18), Motion::Right, BOUNDS, wide), at(5, 19));
    }

    #[test]
    fn up_moves_one_row_and_stops_at_the_top_of_the_scrollback() {
        assert_eq!(moved(at(5, 3), Motion::Up, BOUNDS, PLAIN), at(4, 3));
        assert_eq!(moved(at(0, 3), Motion::Up, BOUNDS, PLAIN), at(0, 3));
    }

    #[test]
    fn down_moves_one_row_and_stops_at_the_last_line() {
        assert_eq!(moved(at(5, 3), Motion::Down, BOUNDS, PLAIN), at(6, 3));
        assert_eq!(moved(at(39, 3), Motion::Down, BOUNDS, PLAIN), at(39, 3));
    }

    #[test]
    fn line_start_goes_to_the_first_column() {
        assert_eq!(moved(at(5, 9), Motion::LineStart, BOUNDS, PLAIN), at(5, 0));
    }

    #[test]
    fn line_end_goes_to_the_last_occupied_cell() {
        assert_eq!(moved(at(5, 2), Motion::LineEnd, BOUNDS, PLAIN), at(5, 11));
    }

    #[test]
    fn line_end_of_an_empty_line_stays_in_the_first_column() {
        let empty = Here {
            occupied: 0,
            wide: false,
        };
        assert_eq!(moved(at(5, 2), Motion::LineEnd, BOUNDS, empty), at(5, 0));
    }

    #[test]
    fn top_goes_to_the_first_line_of_the_scrollback() {
        assert_eq!(moved(at(25, 7), Motion::Top, BOUNDS, PLAIN), at(0, 0));
    }

    #[test]
    fn bottom_goes_to_the_last_line_of_the_screen() {
        assert_eq!(moved(at(5, 7), Motion::Bottom, BOUNDS, PLAIN), at(39, 0));
    }

    #[test]
    fn half_page_up_moves_half_the_lines_and_stops_at_the_top() {
        assert_eq!(moved(at(20, 3), Motion::HalfUp, BOUNDS, PLAIN), at(15, 3));
        assert_eq!(moved(at(2, 3), Motion::HalfUp, BOUNDS, PLAIN), at(0, 3));
    }

    #[test]
    fn half_page_down_moves_half_the_lines_and_stops_at_the_bottom() {
        assert_eq!(moved(at(20, 3), Motion::HalfDown, BOUNDS, PLAIN), at(25, 3));
        assert_eq!(moved(at(37, 3), Motion::HalfDown, BOUNDS, PLAIN), at(39, 3));
    }

    #[test]
    fn half_page_of_a_single_line_screen_is_one_line() {
        let single = Bounds { lines: 1, ..BOUNDS };
        assert_eq!(moved(at(20, 3), Motion::HalfUp, single, PLAIN), at(19, 3));
    }

    #[test]
    fn page_up_moves_a_page_and_stops_at_the_top() {
        assert_eq!(moved(at(20, 3), Motion::PageUp, BOUNDS, PLAIN), at(10, 3));
        assert_eq!(moved(at(4, 3), Motion::PageUp, BOUNDS, PLAIN), at(0, 3));
    }

    #[test]
    fn page_down_moves_a_page_and_stops_at_the_bottom() {
        assert_eq!(moved(at(20, 3), Motion::PageDown, BOUNDS, PLAIN), at(30, 3));
        assert_eq!(moved(at(35, 3), Motion::PageDown, BOUNDS, PLAIN), at(39, 3));
    }

    #[test]
    fn caret_on_the_second_half_of_a_wide_character_moves_to_its_first_half() {
        assert_eq!(unspaced(at(5, 4), true), at(5, 3));
    }

    #[test]
    fn caret_on_another_cell_stays() {
        assert_eq!(unspaced(at(5, 4), false), at(5, 4));
        assert_eq!(unspaced(at(5, 0), true), at(5, 0));
    }

    #[test]
    fn clamped_keeps_a_point_inside_the_grid() {
        assert_eq!(clamped(at(50, 30), BOUNDS), at(39, 19));
        assert_eq!(clamped(at(5, 3), BOUNDS), at(5, 3));
    }

    #[test]
    fn lifted_moves_a_point_up_by_the_dropped_lines() {
        assert_eq!(lifted(at(5, 3), 2), at(3, 3));
        assert_eq!(lifted(at(1, 3), 2), at(0, 3));
    }

    #[test]
    fn a_caret_inside_the_view_keeps_the_view() {
        assert_eq!(revealed(25, 10, BOUNDS), 10);
    }

    #[test]
    fn a_caret_above_the_view_scrolls_it_up_to_the_caret() {
        assert_eq!(revealed(15, 10, BOUNDS), 15);
    }

    #[test]
    fn a_caret_below_the_view_scrolls_it_down_to_the_caret() {
        assert_eq!(revealed(36, 10, BOUNDS), 3);
    }

    #[test]
    fn output_at_the_bottom_scrolls_the_view_back_by_the_added_lines() {
        assert_eq!(kept(0, 4), 4);
    }

    #[test]
    fn output_keeps_a_view_that_is_already_scrolled_back() {
        assert_eq!(kept(6, 4), 6);
    }

    #[test]
    fn a_first_mark_anchors_at_the_caret() {
        assert_eq!(
            marked(None, Kind::Stream, at(5, 3)),
            Some((at(5, 3), Kind::Stream))
        );
    }

    #[test]
    fn the_same_mark_again_drops_the_selection() {
        assert_eq!(
            marked(Some((at(2, 1), Kind::Line)), Kind::Line, at(5, 3)),
            None
        );
    }

    #[test]
    fn another_mark_changes_the_kind_and_keeps_the_anchor() {
        assert_eq!(
            marked(Some((at(2, 1), Kind::Stream)), Kind::Block, at(5, 3)),
            Some((at(2, 1), Kind::Block))
        );
    }

    fn whole(point: Point) -> Span {
        Span {
            start: at(point.line, 0),
            end: at(point.line, 19),
        }
    }

    #[test]
    fn stream_selection_runs_from_the_earlier_point_to_the_later_one() {
        assert_eq!(
            selection(Kind::Stream, at(5, 7), at(3, 2), whole),
            Selection::Stream(Span {
                start: at(3, 2),
                end: at(5, 7),
            })
        );
    }

    #[test]
    fn line_selection_covers_the_whole_lines() {
        assert_eq!(
            selection(Kind::Line, at(5, 7), at(3, 2), whole),
            Selection::Stream(Span {
                start: at(3, 0),
                end: at(5, 19),
            })
        );
    }

    #[test]
    fn block_selection_spans_the_rectangle_of_both_points() {
        assert_eq!(
            selection(Kind::Block, at(5, 2), at(3, 7), whole),
            Selection::Block(Span {
                start: at(3, 2),
                end: at(5, 7),
            })
        );
    }
}
