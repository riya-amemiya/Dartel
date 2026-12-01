use dartel_search::{Case, Query};
use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

use super::View;

const SEARCH_LIMIT: usize = 10_000;

impl View {
    pub(super) fn find(&mut self) {
        let tab = &mut self.tabs[self.active];
        if let Some(search) = &mut tab.search {
            search.matches = Query::regex(&search.query, Case::Smart)
                .or_else(|_| Query::literal(&search.query, Case::Smart))
                .map_or_default(|query| tab.session.term().search(&query, SEARCH_LIMIT));
            search.current = search.matches.len().saturating_sub(1);
        }
        self.reveal();
    }

    fn step(&mut self, forward: bool) {
        if let Some(search) = &mut self.tabs[self.active].search
            && !search.matches.is_empty()
        {
            search.current = (search.current + if forward { 1 } else { search.matches.len() - 1 })
                % search.matches.len();
        }
        self.reveal();
    }

    fn reveal(&mut self) {
        let tab = &self.tabs[self.active];
        if let Some(span) = tab
            .search
            .as_ref()
            .and_then(|search| search.matches.get(search.current))
        {
            let mut term = tab.session.term();
            let first = term.grid().history() - term.display_offset();
            if !(first..first + term.lines() - 1).contains(&span.start.line) {
                let delta = term
                    .grid()
                    .history()
                    .saturating_sub(span.start.line.saturating_sub(term.lines() / 2))
                    as isize
                    - term.display_offset() as isize;
                term.scroll_display(delta);
            }
        }
        self.window.request_redraw();
    }

    pub(super) fn search_key(&mut self, event: &KeyEvent) {
        match (&event.logical_key, &mut self.tabs[self.active].search) {
            (Key::Named(NamedKey::Escape), search) => {
                *search = None;
                self.window.request_redraw();
            }
            (Key::Named(NamedKey::Enter), _) => self.step(self.modifiers.state().shift_key()),
            (Key::Named(NamedKey::Backspace), Some(search)) => {
                search.query.pop();
                self.find();
            }
            (_, Some(search)) => {
                if let Some(text) = event
                    .text
                    .as_deref()
                    .filter(|text| !text.chars().any(char::is_control))
                {
                    search.query.push_str(text);
                    self.find();
                }
            }
            (_, None) => {}
        }
    }
}
