use std::fmt::Write;
use std::fs;
use std::path::Path;

use dartel_config::Action;

const RECENT: usize = 5;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Usage {
    order: Vec<(Action, u32)>,
}

impl Usage {
    pub fn load(path: &Path) -> Usage {
        fs::read_to_string(path).map_or_else(|_| Usage::default(), |text| parse(&text))
    }

    pub fn save(&self, path: &Path) {
        if let Some(directory) = path.parent() {
            let _ = fs::create_dir_all(directory);
        }
        let _ = fs::write(path, render(&self.order));
    }

    pub fn record(&mut self, action: Action) {
        let count = self
            .order
            .iter()
            .position(|(used, _)| *used == action)
            .map_or(0, |index| self.order.remove(index).1);
        self.order.insert(0, (action, count.saturating_add(1)));
    }

    pub fn choices(&self, query: &str, label: impl Fn(Action) -> &'static str) -> Vec<Action> {
        let mut found: Vec<Action> = Action::ALL
            .into_iter()
            .filter(|action| *action != Action::CommandPalette)
            .filter(|action| matches(query, label(*action), action.name()))
            .collect();
        found.sort_by_key(|action| rank(&self.order, *action));
        found
    }
}

pub fn lines(query: &str, lines: &[(usize, String)], limit: usize) -> Vec<usize> {
    lines
        .iter()
        .enumerate()
        .filter(|(_, (_, text))| matches(query, text, ""))
        .map(|(index, _)| index)
        .take(limit)
        .collect()
}

fn parse(text: &str) -> Usage {
    let mut order: Vec<(Action, u32)> = Vec::new();
    for (name, count) in text.lines().filter_map(|line| line.split_once(' ')) {
        if let (Some(action), Ok(count)) = (
            Action::ALL.into_iter().find(|action| action.name() == name),
            count.parse(),
        ) && order.iter().all(|(used, _)| *used != action)
        {
            order.push((action, count));
        }
    }
    Usage { order }
}

fn render(order: &[(Action, u32)]) -> String {
    order
        .iter()
        .fold(String::new(), |mut text, (action, count)| {
            let _ = writeln!(text, "{} {count}", action.name());
            text
        })
}

fn rank(order: &[(Action, u32)], action: Action) -> (bool, u32, usize) {
    match order.iter().position(|(used, _)| *used == action) {
        Some(index) if index < RECENT => (false, index as u32, action as usize),
        Some(index) => (true, u32::MAX - order[index].1, action as usize),
        None => (true, u32::MAX, action as usize),
    }
}

fn matches(query: &str, label: &str, name: &str) -> bool {
    let label = label.to_lowercase();
    query.split_whitespace().all(|word| {
        let word = word.to_lowercase();
        label.contains(&word) || name.contains(&word)
    })
}

#[cfg(test)]
mod tests {
    use dartel_config::Action;

    use super::{RECENT, Usage, lines, matches, parse, rank, render};

    fn label(action: Action) -> &'static str {
        action.name()
    }

    fn output() -> Vec<(usize, String)> {
        [
            "Compiling dartel",
            "warning: unused",
            "Finished dev",
            "error: failed",
        ]
        .into_iter()
        .enumerate()
        .map(|(index, text)| (index + 10, text.to_owned()))
        .collect()
    }

    #[test]
    fn lines_keep_the_matching_rows_in_their_order() {
        assert_eq!(lines("ING", &output(), 10), [0, 1]);
    }

    #[test]
    fn lines_with_an_empty_query_keep_every_row() {
        assert_eq!(lines("", &output(), 10), [0, 1, 2, 3]);
    }

    #[test]
    fn lines_stop_at_the_limit() {
        assert_eq!(lines("", &output(), 2), [0, 1]);
    }

    #[test]
    fn empty_query_matches_everything() {
        assert!(matches("", "New Tab", "new-tab"));
    }

    #[test]
    fn query_matches_the_label_ignoring_case() {
        assert!(matches("TAB", "New Tab", "new-tab"));
    }

    #[test]
    fn query_matches_the_name_when_the_label_is_in_another_language() {
        assert!(matches(
            "new-tab",
            "\u{65b0}\u{898f}\u{30bf}\u{30d6}",
            "new-tab"
        ));
    }

    #[test]
    fn every_word_of_the_query_must_match() {
        assert!(!matches("new window", "New Tab", "new-tab"));
    }

    #[test]
    fn words_may_match_in_any_order() {
        assert!(matches("tab new", "New Tab", "new-tab"));
    }

    #[test]
    fn recorded_action_moves_to_the_front_and_counts_up() {
        let mut usage = Usage::default();
        usage.record(Action::Copy);
        usage.record(Action::Paste);
        usage.record(Action::Copy);
        assert_eq!(usage.order, [(Action::Copy, 2), (Action::Paste, 1)]);
    }

    #[test]
    fn recent_actions_come_first_in_the_order_of_use() {
        let mut usage = Usage::default();
        usage.record(Action::ZoomIn);
        usage.record(Action::Search);
        assert_eq!(
            usage.choices("", label)[..3],
            [Action::Search, Action::ZoomIn, Action::Paste]
        );
    }

    #[test]
    fn older_actions_come_after_the_recent_ones_by_count() {
        let mut usage = Usage::default();
        for _ in 0..3 {
            usage.record(Action::ZoomOut);
        }
        usage.record(Action::ZoomIn);
        for action in Action::ALL.into_iter().take(RECENT) {
            usage.record(action);
        }
        assert!(rank(&usage.order, Action::ZoomOut) < rank(&usage.order, Action::ZoomIn));
        assert!(rank(&usage.order, Action::ZoomIn) < rank(&usage.order, Action::Settings));
    }

    #[test]
    fn unused_actions_keep_their_default_order() {
        assert_eq!(
            Usage::default().choices("", label)[..3],
            [Action::Paste, Action::Copy, Action::CopyOutput]
        );
    }

    #[test]
    fn choices_leave_out_the_command_palette() {
        assert!(
            !Usage::default()
                .choices("", label)
                .contains(&Action::CommandPalette)
        );
    }

    #[test]
    fn choices_keep_only_the_matching_actions() {
        assert_eq!(
            Usage::default().choices("zoom", label),
            [Action::ZoomIn, Action::ZoomOut, Action::ZoomReset]
        );
    }

    #[test]
    fn rendered_usage_parses_back() {
        let mut usage = Usage::default();
        usage.record(Action::Copy);
        usage.record(Action::Copy);
        usage.record(Action::NewTab);
        assert_eq!(parse(&render(&usage.order)), usage);
    }

    #[test]
    fn parse_skips_unknown_names_broken_lines_and_repeats() {
        assert_eq!(
            parse("copy 2\nnothing 4\npaste x\ncopy 9\nnew-tab\nnew-tab 1\n").order,
            [(Action::Copy, 2), (Action::NewTab, 1)]
        );
    }
}
