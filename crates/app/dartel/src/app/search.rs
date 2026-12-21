use dartel_search::{Case, Query};
use dartel_term::{Span, Term};
use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

use super::{Mode, Search, View};

pub(super) const SEARCH_LIMIT: usize = 10_000;

impl Search {
    pub(super) fn follow(&mut self, term: &Term) {
        let dropped = term.follow(&mut self.finder);
        self.current = self
            .current
            .saturating_sub(dropped)
            .min(self.finder.len().saturating_sub(1));
    }

    pub(super) fn frame(&mut self, term: &Term) -> (Option<Span>, Vec<Span>) {
        self.follow(term);
        let first = term.grid().history() - term.display_offset();
        (
            self.finder.span(term, self.current),
            self.finder.spans(term, first..first + term.lines()),
        )
    }
}

impl View {
    pub(super) fn find(&mut self) {
        let tab = &mut self.tabs[self.active];
        if let Some(Mode::Search(search)) = &mut tab.mode {
            tab.session.term().follow(&mut search.finder);
            search.finder.set_query(
                (!search.query.is_empty())
                    .then(|| {
                        Query::regex(&search.query, Case::Smart)
                            .or_else(|_| Query::literal(&search.query, Case::Smart))
                            .ok()
                    })
                    .flatten(),
            );
            search.finder.scan(SEARCH_LIMIT);
            search.current = search.finder.len().saturating_sub(1);
        }
        self.reveal();
    }

    fn step(&mut self, forward: bool) {
        if let Some(Mode::Search(search)) = &mut self.tabs[self.active].mode
            && !search.finder.is_empty()
        {
            search.current = (search.current + if forward { 1 } else { search.finder.len() - 1 })
                % search.finder.len();
        }
        self.reveal();
    }

    fn reveal(&mut self) {
        let tab = &mut self.tabs[self.active];
        if let Some(Mode::Search(search)) = &mut tab.mode {
            let mut term = tab.session.term();
            search.follow(&term);
            if let Some(line) = search.finder.line(search.current) {
                let first = term.grid().history() - term.display_offset();
                if !(first..first + term.lines() - 1).contains(&line) {
                    let delta = term
                        .grid()
                        .history()
                        .saturating_sub(line.saturating_sub(term.lines() / 2))
                        as isize
                        - term.display_offset() as isize;
                    term.scroll_display(delta);
                }
            }
        }
        self.window.request_redraw();
    }

    pub(super) fn search_key(&mut self, event: &KeyEvent) {
        match (&event.logical_key, &mut self.tabs[self.active].mode) {
            (Key::Named(NamedKey::Escape), mode) => {
                *mode = None;
                self.window.request_redraw();
            }
            (Key::Named(NamedKey::Enter), _) => self.step(self.modifiers.state().shift_key()),
            (Key::Named(NamedKey::Backspace), Some(Mode::Search(search))) => {
                search.query.pop();
                self.find();
            }
            (_, Some(Mode::Search(search))) => {
                if let Some(text) = event
                    .text
                    .as_deref()
                    .filter(|text| !text.chars().any(char::is_control))
                {
                    search.query.push_str(text);
                    self.find();
                }
            }
            (_, _) => {}
        }
    }
}
