use dartel_search::{Case, Query};
use dartel_term::{Span, Term};
use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

use super::{Mode, Search, View};

pub(super) const SEARCH_LIMIT: usize = 10_000;

impl Search {
    pub(super) fn wait(&mut self, paste: u64) {
        self.pastes.push_back((paste, self.query.len()));
    }

    pub(super) fn waits(&self, paste: u64) -> bool {
        self.pastes.iter().any(|(waiting, _)| *waiting == paste)
    }

    pub(super) fn fill(&mut self, paste: u64, text: &str) {
        if let Some((_, at)) = self.pastes.pop_front_if(|(waiting, _)| *waiting == paste) {
            let text: String = text
                .chars()
                .filter(|character| !character.is_control())
                .collect();
            self.query.insert_str(at, &text);
            for (_, later) in &mut self.pastes {
                *later += text.len();
            }
        }
    }

    fn erase(&mut self) {
        self.query.pop();
        for (_, at) in &mut self.pastes {
            *at = (*at).min(self.query.len());
        }
    }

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
        self.find_in(self.here());
    }

    pub(super) fn find_in(&mut self, (index, pane): (usize, usize)) {
        let found = &mut self.tabs[index].panes[pane];
        if let Some(Mode::Search(search)) = &mut found.mode {
            found.session.term().follow(&mut search.finder);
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
        self.reveal((index, pane));
    }

    fn step(&mut self, forward: bool) {
        if let Some(Mode::Search(search)) = &mut self.pane_mut().mode
            && !search.finder.is_empty()
        {
            search.current = (search.current + if forward { 1 } else { search.finder.len() - 1 })
                % search.finder.len();
        }
        self.reveal(self.here());
    }

    fn reveal(&mut self, (index, pane): (usize, usize)) {
        let pane = &mut self.tabs[index].panes[pane];
        if let Some(Mode::Search(search)) = &mut pane.mode {
            let mut term = pane.session.term();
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
        let tab = &mut self.tabs[self.active];
        match (&event.logical_key, &mut tab.panes[tab.focus].mode) {
            (Key::Named(NamedKey::Escape), mode) => {
                *mode = None;
                self.window.request_redraw();
            }
            (Key::Named(NamedKey::Enter), _) => self.step(self.modifiers.state().shift_key()),
            (Key::Named(NamedKey::Backspace), Some(Mode::Search(search))) => {
                search.erase();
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

#[cfg(test)]
mod tests {
    use super::Search;

    fn prompt(query: &str) -> Search {
        Search {
            query: query.to_owned(),
            ..Search::default()
        }
    }

    #[test]
    fn paste_lands_before_the_text_typed_after_it() {
        let mut search = prompt("a");
        search.wait(1);
        search.query.push('b');
        search.fill(1, "xyz");
        assert_eq!(search.query, "axyzb");
    }

    #[test]
    fn pastes_keep_the_order_of_their_shortcuts() {
        let mut search = prompt("a");
        search.wait(1);
        search.query.push('b');
        search.wait(2);
        search.query.push('c');
        search.fill(1, "\u{3042}");
        search.fill(2, "y");
        assert_eq!(search.query, "a\u{3042}byc");
    }

    #[test]
    fn paste_loses_its_control_characters() {
        let mut search = prompt("");
        search.wait(1);
        search.fill(1, "a\nb\x1b");
        assert_eq!(search.query, "ab");
    }

    #[test]
    fn paste_of_a_closed_search_is_dropped() {
        let mut search = prompt("a");
        search.wait(2);
        search.fill(1, "x");
        assert_eq!(search.query, "a");
        assert!(search.waits(2));
        assert!(!search.waits(1));
    }

    #[test]
    fn paste_lands_at_the_end_of_a_query_that_got_shorter() {
        let mut search = prompt("abc");
        search.wait(1);
        search.erase();
        search.erase();
        search.fill(1, "x");
        assert_eq!(search.query, "ax");
    }
}
