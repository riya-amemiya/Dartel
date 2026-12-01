use dartel_control::Opening;

use super::App;
use crate::control::{Call, Control, Entry, Tabs};

impl App {
    pub(super) fn steer(&mut self) -> Result<(), String> {
        if !self.config.control {
            self.control = None;
        } else if self.control.is_none() {
            let directory = self
                .locations
                .as_ref()
                .and_then(|locations| locations.state.parent())
                .ok_or("the control socket could not be opened: the home directory is unknown")?;
            self.control = Some(
                Control::start(directory, self.caller.clone(), self.proxy.clone())
                    .map_err(|error| format!("the control socket could not be opened: {error}"))?,
            );
        }
        *self.common.socket.borrow_mut() = self
            .control
            .as_ref()
            .map(|control| control.path().to_path_buf());
        Ok(())
    }

    pub(super) fn answer(&mut self) {
        while let Ok(call) = self.calls.try_recv() {
            match call {
                Call::Tabs(reply) => {
                    let _ = reply.send(self.tabs());
                }
                Call::Open(opening, reply) => {
                    let _ = reply.send(self.open_tab(opening));
                }
            }
        }
    }

    fn tabs(&self) -> Tabs {
        Tabs {
            entries: self
                .views
                .iter()
                .enumerate()
                .flat_map(|(window, view)| {
                    view.tabs.iter().enumerate().map(move |(index, tab)| Entry {
                        window: window + 1,
                        tab: index + 1,
                        active: index == view.active,
                        handle: tab.session.handle(),
                    })
                })
                .collect(),
            next: self.common.spawned.get(),
        }
    }

    fn open_tab(&mut self, opening: Opening) -> Result<u64, String> {
        let index = opening
            .near
            .and_then(|id| self.locate(id))
            .map(|(window, _)| window)
            .or_else(|| (0..self.views.len()).max_by_key(|&index| self.views[index].seen))
            .ok_or("no window is open")?;
        let view = &mut self.views[index];
        let directory = opening.directory.or_else(|| view.directory());
        view.open(directory)
            .map_err(|error| format!("a tab could not be opened: {error}"))?;
        let session = &view.tabs[view.tabs.len() - 1].session;
        if !opening.input.is_empty() {
            session.handle().send(opening.input);
        }
        Ok(session.id())
    }
}
