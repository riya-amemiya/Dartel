use std::time::Instant;

use winit::application::ApplicationHandler;
use winit::event::{StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::window::WindowId;

use super::draw::Settle;
use super::panes::cell_size;
use super::{App, Grip, View, early};
use crate::load;
use crate::session::Signal;
use crate::settings::{Request, Settings};

impl ApplicationHandler<Signal> for App {
    fn new_events(&mut self, _event_loop: &ActiveEventLoop, cause: StartCause) {
        self.turn = load::now();
        if matches!(cause, StartCause::ResumeTimeReached { .. }) {
            for view in &mut self.views {
                if view.drift.is_some_and(|due| due <= Instant::now()) {
                    view.glide();
                }
                if matches!(view.grip, Some(Grip::Waiting(due)) if due <= Instant::now()) {
                    view.grab();
                }
                view.rest();
                view.rewrap();
                view.pack();
                if view.deadline().is_some_and(|due| due <= Instant::now()) {
                    view.animation = None;
                    view.window.request_redraw();
                }
            }
            if let Some(settings) = &mut self.settings
                && settings
                    .deadline()
                    .is_some_and(|deadline| deadline <= Instant::now())
            {
                settings.wake();
            }
        }
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if !self.views.is_empty() {
            return;
        }
        match self.view(event_loop, None) {
            Ok(view) => {
                early::remember(
                    self.locations.as_ref(),
                    &self.config,
                    cell_size(&view.scene),
                );
                self.views.push(view);
            }
            Err(error) => {
                eprintln!("dartel: {error}");
                event_loop.exit();
            }
        }
        #[cfg(target_os = "macos")]
        self.install_menu();
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, signal: Signal) {
        match signal {
            Signal::Wake(id) => self.signal(event_loop, id, View::wake),
            Signal::Exit(id) => self.signal(event_loop, id, View::end),
            Signal::Control => self.answer(event_loop),
            Signal::Reload => self.follow(),
            #[cfg(target_os = "macos")]
            Signal::Menu(action) => self.command(event_loop, action),
            #[cfg(target_os = "macos")]
            Signal::Quit => self.quit(event_loop),
            #[cfg(target_os = "macos")]
            Signal::Context(index) => self.choose(event_loop, index),
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if let Some(settings) = &mut self.settings
            && settings.id() == id
        {
            if matches!(event, WindowEvent::CloseRequested) {
                self.settings = None;
            } else {
                match settings.event(&event) {
                    Some(Request::Adopt(config)) => self.adopt(*config),
                    Some(Request::Paste) => self.paste_settings(),
                    None => {}
                }
            }
            return;
        }
        let Some(index) = self.views.iter().position(|view| view.window.id() == id) else {
            return;
        };
        let view = &mut self.views[index];
        match event {
            WindowEvent::CloseRequested => view.close_window(),
            WindowEvent::Resized(size) => view.resize(size),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => view.rescale(scale_factor),
            WindowEvent::RedrawRequested => {
                view.redraw();
                self.fonts.index();
            }
            WindowEvent::Focused(focused) => view.focus(focused),
            WindowEvent::Occluded(false) => view.window.request_redraw(),
            WindowEvent::ModifiersChanged(modifiers) => view.modify(modifiers),
            WindowEvent::KeyboardInput { event, .. } => view.key(&event),
            WindowEvent::Ime(ime) => view.ime(ime),
            WindowEvent::DroppedFile(path) => view.drop_file(&path),
            WindowEvent::MouseWheel { delta, .. } => view.wheel(delta),
            WindowEvent::CursorMoved { position, .. } => view.point(position),
            WindowEvent::CursorLeft { .. } => view.leave_window(),
            WindowEvent::MouseInput { state, button, .. } => view.press(button, state),
            _ => {}
        }
        if let Some(request) = self.views[index].request.take() {
            self.serve(event_loop, index, request);
        }
        self.finish(event_loop, index);
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        #[cfg(target_os = "macos")]
        self.guard();
        #[cfg(target_os = "macos")]
        if let Some(menu) = &mut self.menu {
            if let Some(view) = self.views.iter().find(|view| view.focused) {
                menu.check(view.pane().mouse);
            }
            menu.secure(self.secure.wanted());
        }
        event_loop.set_control_flow(
            self.views
                .iter()
                .filter_map(|view| {
                    view.deadline()
                        .into_iter()
                        .chain(view.quiet.as_ref().map(Settle::due))
                        .chain(view.idle())
                        .min()
                })
                .chain(self.settings.as_ref().and_then(Settings::deadline))
                .min()
                .map_or(ControlFlow::Wait, ControlFlow::WaitUntil),
        );
        load::TURNS.span(self.turn.take(), load::now(), 0);
    }
}
