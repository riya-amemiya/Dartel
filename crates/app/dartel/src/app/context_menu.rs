use dartel_config::Action;
use dartel_render::Choice;
use winit::event::{KeyEvent, MouseButton};
use winit::keyboard::{Key, NamedKey};

#[cfg(target_os = "macos")]
use super::Request;
use super::mouse::launch;
use super::{ContextMenu, Entry, Opening, View};
use crate::clipboard;
use crate::words::words;

const EDITING: [Action; 2] = [Action::Copy, Action::Paste];
const COMMANDS: [Action; 3] = [
    Action::CopyOutput,
    Action::FilterOutput,
    Action::RerunCommand,
];
const SCREEN: [Action; 7] = [
    Action::NewTab,
    Action::SplitRight,
    Action::SplitBelow,
    Action::CloseTab,
    Action::Search,
    Action::Settings,
    Action::CommandPalette,
];

fn entries(link: bool) -> Vec<Option<Entry>> {
    let group = |actions: &[Action]| {
        actions
            .iter()
            .map(|&action| Some(Entry::Action(action)))
            .collect::<Vec<_>>()
    };
    [
        Some(group(&EDITING)),
        link.then(|| vec![Some(Entry::OpenLink), Some(Entry::CopyLink)]),
        Some(group(&COMMANDS)),
        Some(group(&SCREEN)),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(&None)
}

fn step<T>(entries: &[Option<T>], selected: Option<usize>, forward: bool) -> Option<usize> {
    let count = entries.len();
    let start = selected.unwrap_or(if forward { count - 1 } else { 0 });
    (1..=count)
        .map(|offset| {
            if forward {
                (start + offset) % count
            } else {
                (start + count - offset) % count
            }
        })
        .find(|&index| entries[index].is_some())
}

impl View {
    pub(super) fn context_menu(&self) -> ContextMenu {
        let words = words(self.config.language);
        let link = self.aimed().map(|(opening, _)| opening);
        let entries = entries(link.is_some());
        let choices = entries
            .iter()
            .map(|entry| {
                entry.map(|entry| match entry {
                    Entry::Action(action) => Choice {
                        text: words.actions[action as usize].to_owned(),
                        hint: self
                            .config
                            .keys
                            .get(action)
                            .map_or_else(String::new, |shortcut| shortcut.to_string()),
                    },
                    Entry::OpenLink => Choice {
                        text: words.open_link.to_owned(),
                        hint: String::new(),
                    },
                    Entry::CopyLink => Choice {
                        text: words.copy_link.to_owned(),
                        hint: String::new(),
                    },
                })
            })
            .collect();
        ContextMenu {
            entries,
            choices,
            link,
            at: self.pointer,
            selected: None,
        }
    }

    #[cfg(target_os = "macos")]
    pub(super) fn open_menu(&mut self) {
        self.request = Some(Request::Menu);
    }

    #[cfg(not(target_os = "macos"))]
    pub(super) fn open_menu(&mut self) {
        self.popup = Some(self.context_menu());
        self.window.request_redraw();
    }

    pub(super) fn choose(&mut self, menu: &ContextMenu, index: usize) {
        match (menu.entries.get(index).copied().flatten(), &menu.link) {
            (Some(Entry::Action(action)), _) => self.perform(action),
            (Some(Entry::OpenLink), Some(link)) => launch(link),
            (Some(Entry::CopyLink), Some(Opening::Url(url))) => {
                clipboard::write(url.clone());
            }
            (Some(Entry::CopyLink), Some(Opening::File(path))) => {
                clipboard::write(path.to_string_lossy().into_owned());
            }
            _ => {}
        }
        self.window.request_redraw();
    }

    pub(super) fn popup_key(&mut self, event: &KeyEvent) {
        let Some(popup) = &mut self.popup else {
            return;
        };
        match &event.logical_key {
            Key::Named(NamedKey::Escape) => self.popup = None,
            Key::Named(NamedKey::Enter) => {
                if let Some(index) = popup.selected
                    && let Some(popup) = self.popup.take()
                {
                    self.choose(&popup, index);
                }
            }
            Key::Named(NamedKey::ArrowUp) => {
                popup.selected = step(&popup.entries, popup.selected, false);
            }
            Key::Named(NamedKey::ArrowDown) => {
                popup.selected = step(&popup.entries, popup.selected, true);
            }
            _ => return,
        }
        self.window.request_redraw();
    }

    pub(super) fn popup_press(&mut self, button: MouseButton) {
        let (x, y) = (self.pointer.x, self.pointer.y);
        if !self.scene.over_popup(x, y) {
            self.popup = None;
        } else if button != MouseButton::Middle
            && let Some(index) = self.scene.popup_item_at(x, y)
            && let Some(popup) = self.popup.take()
        {
            self.choose(&popup, index);
        }
        self.window.request_redraw();
    }

    pub(super) fn popup_hover(&mut self) {
        let selected = self.scene.popup_item_at(self.pointer.x, self.pointer.y);
        if let Some(popup) = &mut self.popup
            && popup.selected != selected
        {
            popup.selected = selected;
            self.window.request_redraw();
        }
        let reporting = self.reporting(self.under()).is_some();
        self.aim(false, reporting);
    }
}

#[cfg(test)]
mod tests {
    use dartel_config::Action;

    use super::{Entry, entries, step};

    fn actions(entries: &[Option<Entry>]) -> Vec<Option<Action>> {
        entries
            .iter()
            .map(|entry| match entry {
                Some(Entry::Action(action)) => Some(*action),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn menu_without_a_link_has_three_groups() {
        assert_eq!(
            actions(&entries(false)),
            [
                Some(Action::Copy),
                Some(Action::Paste),
                None,
                Some(Action::CopyOutput),
                Some(Action::FilterOutput),
                Some(Action::RerunCommand),
                None,
                Some(Action::NewTab),
                Some(Action::SplitRight),
                Some(Action::SplitBelow),
                Some(Action::CloseTab),
                Some(Action::Search),
                Some(Action::Settings),
                Some(Action::CommandPalette),
            ]
        );
    }

    #[test]
    fn menu_over_a_link_puts_the_link_group_second() {
        let entries = entries(true);
        assert!(matches!(
            entries[2..6],
            [None, Some(Entry::OpenLink), Some(Entry::CopyLink), None]
        ));
        assert_eq!(entries.len(), 17);
    }

    #[test]
    fn step_down_without_a_selection_takes_the_first_item() {
        assert_eq!(step(&[Some(1), None, Some(2)], None, true), Some(0));
    }

    #[test]
    fn step_up_without_a_selection_takes_the_last_item() {
        assert_eq!(step(&[Some(1), None, Some(2)], None, false), Some(2));
    }

    #[test]
    fn step_skips_separators() {
        assert_eq!(step(&[Some(1), None, Some(2)], Some(0), true), Some(2));
    }

    #[test]
    fn step_wraps_around_the_ends() {
        assert_eq!(step(&[Some(1), None, Some(2)], Some(2), true), Some(0));
        assert_eq!(step(&[Some(1), None, Some(2)], Some(0), false), Some(2));
    }
}
