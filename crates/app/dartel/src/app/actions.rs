use dartel_config::Action;
use dartel_mux::layout::{Direction, Side};
use dartel_palette::Usage;
use dartel_term::Modes;
use winit::window::Fullscreen;

use super::tabs::Place;
use super::{CommandPalette, Mode, Request, Source, Transfer, View};
use crate::clipboard;
use crate::hosting::Job;
use crate::words::words;

const TABS: [Action; 9] = [
    Action::Tab1,
    Action::Tab2,
    Action::Tab3,
    Action::Tab4,
    Action::Tab5,
    Action::Tab6,
    Action::Tab7,
    Action::Tab8,
    Action::Tab9,
];

impl View {
    fn jump(&mut self, forward: bool) {
        self.settle();
        let mut term = self.session().term();
        let first = term.grid().history() - term.display_offset();
        let prompt = if forward {
            term.prompt_after(first)
        } else {
            term.prompt_before(first)
        };
        if forward || prompt.is_some() {
            let delta = prompt.map_or(0, |line| term.grid().history().saturating_sub(line))
                as isize
                - term.display_offset() as isize;
            term.scroll_display(delta);
        }
        self.window.request_redraw();
    }

    fn copy_output(&self) {
        let output = {
            let term = self.session().term();
            term.focused_command()
                .and_then(|command| term.output_of(command))
                .map(|span| term.text(span))
        };
        if let Some(text) = output {
            clipboard::write(text.trim_end().to_owned());
        }
    }

    fn rerun(&mut self) {
        let words = words(self.config.language);
        let command = {
            let term = self.session().term();
            if self.session().running(&term) || term.modes().contains(Modes::ALTERNATE) {
                Err(words.busy)
            } else {
                term.focused_command()
                    .and_then(|command| term.command_line(command))
                    .map(str::to_owned)
                    .ok_or(words.unknown_command)
            }
        };
        match command {
            Ok(text) => {
                self.settle();
                self.session().term().reset_display();
                self.type_text(&text);
                self.session().send(b"\r".to_vec());
                self.window.request_redraw();
            }
            Err(message) => self.notify(message.to_owned()),
        }
    }

    pub(super) fn perform(&mut self, action: Action) {
        match action {
            Action::Paste => self.paste(),
            Action::Copy => self.copy(),
            Action::CopyOutput => self.copy_output(),
            Action::Search => {
                self.ask = None;
                self.pane_mut().mode = Some(Mode::Search(Box::default()));
                self.window.request_redraw();
            }
            Action::PreviousPrompt => self.jump(false),
            Action::NextPrompt => self.jump(true),
            Action::NewTab => self.new_tab(Place::Beside),
            Action::CloseTab => self.close_pane(),
            Action::NewWindow => self.request = Some(Request::Window(self.directory())),
            Action::PreviousTab => self.cycle(false),
            Action::NextTab => self.cycle(true),
            Action::Tab1
            | Action::Tab2
            | Action::Tab3
            | Action::Tab4
            | Action::Tab5
            | Action::Tab6
            | Action::Tab7
            | Action::Tab8
            | Action::Tab9 => {
                if let Some(index) = TABS.iter().position(|tab| *tab == action)
                    && index < self.tabs.len()
                    && index != self.active
                {
                    self.leave();
                    self.select(index);
                }
            }
            Action::ZoomIn => self.request = Some(Request::Zoom(self.common.font_size.get() + 1.0)),
            Action::ZoomOut => {
                self.request = Some(Request::Zoom(self.common.font_size.get() - 1.0));
            }
            Action::ZoomReset => self.request = Some(Request::Zoom(self.config.font_size)),
            Action::SaveSettings => self.prompt(Transfer::Save),
            Action::LoadSettings => self.prompt(Transfer::Load),
            Action::PageUp => {
                let page = self.session().term().lines() as isize;
                self.scroll(self.here().1, page);
            }
            Action::PageDown => {
                let page = self.session().term().lines() as isize;
                self.scroll(self.here().1, -page);
            }
            Action::MouseReporting => {
                let words = words(self.config.language);
                let pane = self.pane_mut();
                pane.mouse = !pane.mouse;
                let state = if pane.mouse {
                    words.mouse_on
                } else {
                    words.mouse_off
                };
                self.notify(state.to_owned());
            }
            Action::Settings => self.request = Some(Request::Settings),
            Action::CommandPalette => {
                self.palette = match self.palette {
                    Some(_) => None,
                    None => Some(CommandPalette::new(Source::Actions(
                        self.usage_file()
                            .map_or_else(Usage::default, |file| Usage::load(&file)),
                    ))),
                };
                self.ask = None;
                let pane = self.pane_mut();
                if matches!(pane.mode, Some(Mode::Search(_))) {
                    pane.mode = None;
                }
                self.refilter();
            }
            Action::FilterOutput => {
                if self.palette.take().is_none() {
                    self.filter_output();
                }
                self.window.request_redraw();
            }
            Action::RerunCommand => self.rerun(),
            Action::CopyMode => {
                if matches!(self.pane().mode, Some(Mode::Copy(_))) {
                    self.leave_copy_mode();
                } else {
                    self.enter_copy_mode();
                }
            }
            Action::Fullscreen => self.window.set_fullscreen(
                self.window
                    .fullscreen()
                    .is_none()
                    .then(|| Fullscreen::Borderless(self.window.current_monitor())),
            ),
            #[cfg(target_os = "macos")]
            Action::SecureInput => self.request = Some(Request::SecureInput),
            #[cfg(not(target_os = "macos"))]
            Action::SecureInput => {}
            Action::StartHost => self.request = Some(Request::Host(Job::Start)),
            Action::StopHost => self.request = Some(Request::Host(Job::Stop)),
            Action::SplitRight => self.divide(Side::Right),
            Action::SplitBelow => self.divide(Side::Below),
            Action::FocusLeft => self.walk(Direction::Left),
            Action::FocusRight => self.walk(Direction::Right),
            Action::FocusUp => self.walk(Direction::Up),
            Action::FocusDown => self.walk(Direction::Down),
            Action::EnlargePane => self.enlarge(),
            Action::EqualizePanes => self.equalize(),
            Action::BorderLeft => self.push(Direction::Left),
            Action::BorderRight => self.push(Direction::Right),
            Action::BorderUp => self.push(Direction::Up),
            Action::BorderDown => self.push(Direction::Down),
            Action::SwapLeft => self.swap(Direction::Left),
            Action::SwapRight => self.swap(Direction::Right),
            Action::SwapUp => self.swap(Direction::Up),
            Action::SwapDown => self.swap(Direction::Down),
            Action::PaneToNewTab => self.eject(),
            Action::PaneToPreviousTab => self.hand(false),
            Action::PaneToNextTab => self.hand(true),
        }
    }
}
