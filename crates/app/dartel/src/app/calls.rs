use std::sync::Arc;
use std::time::Instant;

use dartel_control::wire::field;
use dartel_control::{Connecting, Opening, Splitting};
use dartel_mux::layout::Side;
use dartel_remote::client::Target;
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};

use super::tabs::Place;
use super::{App, Common};
use crate::clipboard::{self, Done, Job};
use crate::control::{Call, Control, Entry, Tabs};
use crate::hosting;
use crate::session::Signal;
use crate::words::words;

pub(super) fn named(text: &str) -> Option<String> {
    (!text.is_empty()).then(|| field(text))
}

impl Common {
    pub(super) fn read(
        &self,
        proxy: &EventLoopProxy<Signal>,
        job: fn(Instant, Done) -> Job,
    ) -> Option<u64> {
        let paste = self.pastes.get();
        self.pastes.set(paste + 1);
        let caller = self.caller.clone();
        let proxy = proxy.clone();
        clipboard::submit(job(
            Instant::now() + clipboard::LIMIT,
            Box::new(move |text| {
                let _ = caller.send(Call::Pasted(paste, text));
                let _ = proxy.send_event(Signal::Control);
            }),
        ))
        .then_some(paste)
    }
}

impl App {
    pub(super) fn steer(&mut self) -> Result<(), String> {
        if !self.config.control {
            self.control = None;
        } else if let Some(control) = &self.control {
            control.limit(self.config.control_scope);
        } else {
            let directory = self
                .locations
                .as_ref()
                .and_then(|locations| locations.state.parent())
                .ok_or("the control socket could not be opened: the home directory is unknown")?;
            self.control = Some(
                Control::start(
                    directory,
                    self.config.control_scope,
                    self.common.caller.clone(),
                    self.common.waker.clone(),
                )
                .map_err(|error| format!("the control socket could not be opened: {error}"))?,
            );
        }
        *self.common.socket.borrow_mut() = self
            .control
            .as_ref()
            .map(|control| control.path().to_path_buf());
        Ok(())
    }

    pub(super) fn answer(&mut self, event_loop: &ActiveEventLoop) {
        while let Ok(call) = self.calls.try_recv() {
            match call {
                Call::Tabs(reply) => {
                    let _ = reply.send(self.tabs());
                }
                Call::Screenshot(id, late, reply) => {
                    let _ = reply.send(
                        self.find(id)
                            .map(|(window, place)| self.views[window].shoot(place, late)),
                    );
                }
                Call::Open(opening, reply) => {
                    let _ = reply.send(self.open_tab(opening));
                }
                Call::Split(splitting, reply) => {
                    let _ = reply.send(self.split_pane(splitting));
                }
                Call::Connect(connecting, reply) => {
                    let _ = reply.send(self.connect_tab(connecting));
                }
                Call::Focus(id, reply) => {
                    let _ = reply.send(self.focus_tab(id));
                }
                Call::Close(id, reply) => {
                    let found = self.find(id);
                    let _ = reply.send(found.map(|_| ()));
                    if let Ok((window, place)) = found {
                        self.views[window].close(place);
                        if !self.views[window].tabs.is_empty() {
                            self.views[window].window.request_redraw();
                        }
                        self.finish(event_loop, window);
                    }
                }
                Call::Title(id, text, reply) => {
                    let found = self.find(id);
                    if let Ok((window, (index, _))) = found {
                        self.views[window].rename(index, named(&text));
                    }
                    let _ = reply.send(found.map(|_| ()));
                }
                Call::Hosted(window, outcome) => {
                    if let Some(index) = self
                        .views
                        .iter()
                        .position(|view| view.window.id() == window)
                        .or_else(|| self.near(None).ok())
                    {
                        let view = &mut self.views[index];
                        view.notify(hosting::text(&outcome, words(view.config.language)));
                    }
                }
                Call::Pasted(paste, text) => self.deliver(paste, text),
            }
        }
    }

    fn deliver(&mut self, paste: u64, text: Option<String>) {
        if let Some(settings) = &mut self.settings
            && settings.waits(paste)
        {
            settings.fill(paste, text);
        } else if let Some((view, place)) = self
            .views
            .iter_mut()
            .find_map(|view| view.waiting(paste).map(|place| (view, place)))
        {
            view.pasted(place, paste, text);
        }
    }

    fn tabs(&mut self) -> Tabs {
        let used = self.near(None).ok();
        let mut entries = Vec::new();
        for (window, view) in self.views.iter_mut().enumerate() {
            for index in 0..view.tabs.len() {
                for pane in 0..view.tabs[index].panes.len() {
                    let picked = view.picked((index, pane));
                    let tab = &view.tabs[index];
                    entries.push(Entry {
                        window: window + 1,
                        tab: index + 1,
                        active: (index, pane) == view.here(),
                        used: used == Some(window),
                        title: tab.named.clone(),
                        picked,
                        handle: tab.panes[pane].session.handle(),
                        load: Arc::clone(&view.load),
                    });
                }
            }
        }
        Tabs::new(entries, self.common.spawned.get())
    }

    fn find(&self, id: u64) -> Result<(usize, (usize, usize)), u64> {
        self.locate(id)
            .filter(|&(window, (index, pane))| {
                !self.views[window].tabs[index].panes[pane].session.closing()
            })
            .ok_or(self.common.spawned.get())
    }

    fn focus_tab(&mut self, id: u64) -> Result<(), u64> {
        let (window, place) = self.find(id)?;
        let view = &mut self.views[window];
        view.visit(place);
        view.window.focus_window();
        view.window.request_redraw();
        Ok(())
    }

    fn near(&self, near: Option<u64>) -> Result<usize, String> {
        near.and_then(|id| self.locate(id))
            .map(|(window, _)| window)
            .or_else(|| (0..self.views.len()).max_by_key(|&index| self.views[index].seen))
            .ok_or_else(|| "no window is open".to_owned())
    }

    fn connect_tab(&mut self, connecting: Connecting) -> Result<u64, String> {
        let target = Target {
            host: connecting.host,
            port: connecting.port.unwrap_or(self.config.remote.port),
        };
        let view = self
            .near(connecting.near)
            .map(|index| &mut self.views[index])?;
        let index = view
            .connect(target)
            .map_err(|error| format!("a tab could not be opened: {error}"))?;
        let handle = view.tabs[index].pane().session.handle();
        handle.claim();
        Ok(handle.id())
    }

    fn open_tab(&mut self, opening: Opening) -> Result<u64, String> {
        let view = self
            .near(opening.near)
            .map(|index| &mut self.views[index])?;
        let directory = opening.directory.or_else(|| view.directory());
        let place = if opening.background {
            Place::Background
        } else {
            Place::Beside
        };
        let index = view
            .open(directory, place)
            .map_err(|error| format!("a tab could not be opened: {error}"))?;
        let handle = view.tabs[index].pane().session.handle();
        handle.claim();
        if !opening.input.is_empty() {
            handle.send(opening.input);
            view.wake((index, 0));
        }
        Ok(handle.id())
    }

    fn split_pane(&mut self, splitting: Splitting) -> Result<Result<u64, String>, u64> {
        let (window, place) = self.find(splitting.id)?;
        let view = &mut self.views[window];
        let side = if splitting.below {
            Side::Below
        } else {
            Side::Right
        };
        if !view.roomy(place, side) {
            return Ok(Err(format!("tab {} is too small to split", splitting.id)));
        }
        let directory = splitting
            .directory
            .or_else(|| view.located(&view.tabs[place.0].panes[place.1]));
        Ok(view
            .split(place, side, directory, splitting.background)
            .map(|place| {
                let handle = view.tabs[place.0].panes[place.1].session.handle();
                handle.claim();
                if !splitting.input.is_empty() {
                    handle.send(splitting.input);
                    view.wake(place);
                }
                handle.id()
            })
            .map_err(|error| format!("a pane could not be opened: {error}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_text_clears_the_title() {
        assert_eq!(named(""), None);
    }

    #[test]
    fn text_becomes_the_title() {
        assert_eq!(named("build logs"), Some("build logs".to_owned()));
    }

    #[test]
    fn control_characters_of_the_title_become_spaces() {
        assert_eq!(
            named("a\tb\nc\u{1b}d\u{7f}e\u{85}f"),
            Some("a b c d e f".to_owned())
        );
    }
}
