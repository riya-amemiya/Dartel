use std::sync::Arc;

use dartel_config::{Action, Key, Keys, Language, Modifiers, Named, Shortcut};
use muda::accelerator::{Key as Pressed, KeyAccelerator, Modifiers as Held, NamedKey};
use muda::dpi::{PhysicalPosition, Position};
use muda::{
    CheckMenuItem, ContextMenu, Menu, MenuEvent, MenuEventHandler, MenuItem, PredefinedMenuItem,
    Submenu,
};
use winit::event_loop::EventLoopProxy;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;

use crate::session::Signal;
use crate::words::{Words, words};

const QUIT: &str = "quit";
const CONTEXT: &str = "context-";
const HELD: [(Modifiers, Held); 4] = [
    (Modifiers::CMD, Held::META),
    (Modifiers::CTRL, Held::CONTROL),
    (Modifiers::SHIFT, Held::SHIFT),
    (Modifiers::ALT, Held::ALT),
];
const SHELL: [Option<Action>; 15] = [
    Some(Action::NewWindow),
    Some(Action::NewTab),
    None,
    Some(Action::SplitRight),
    Some(Action::SplitBelow),
    None,
    Some(Action::CloseTab),
    None,
    Some(Action::RerunCommand),
    None,
    Some(Action::SaveSettings),
    Some(Action::LoadSettings),
    None,
    Some(Action::StartHost),
    Some(Action::StopHost),
];
const EDIT: [Option<Action>; 7] = [
    Some(Action::Copy),
    Some(Action::Paste),
    Some(Action::CopyOutput),
    Some(Action::FilterOutput),
    Some(Action::CopyMode),
    None,
    Some(Action::Search),
];
const ZOOM: [Option<Action>; 5] = [
    Some(Action::CommandPalette),
    None,
    Some(Action::ZoomIn),
    Some(Action::ZoomOut),
    Some(Action::ZoomReset),
];
const SCROLL: [Option<Action>; 4] = [
    Some(Action::PreviousPrompt),
    Some(Action::NextPrompt),
    Some(Action::PageUp),
    Some(Action::PageDown),
];
const PANES: [Option<Action>; 20] = [
    Some(Action::FocusLeft),
    Some(Action::FocusRight),
    Some(Action::FocusUp),
    Some(Action::FocusDown),
    None,
    Some(Action::EnlargePane),
    Some(Action::EqualizePanes),
    Some(Action::BorderLeft),
    Some(Action::BorderRight),
    Some(Action::BorderUp),
    Some(Action::BorderDown),
    None,
    Some(Action::SwapLeft),
    Some(Action::SwapRight),
    Some(Action::SwapUp),
    Some(Action::SwapDown),
    None,
    Some(Action::PaneToNewTab),
    Some(Action::PaneToPreviousTab),
    Some(Action::PaneToNextTab),
];
const TABS: [Option<Action>; 12] = [
    Some(Action::PreviousTab),
    Some(Action::NextTab),
    None,
    Some(Action::Tab1),
    Some(Action::Tab2),
    Some(Action::Tab3),
    Some(Action::Tab4),
    Some(Action::Tab5),
    Some(Action::Tab6),
    Some(Action::Tab7),
    Some(Action::Tab8),
    Some(Action::Tab9),
];

struct Titles {
    shell: &'static str,
    edit: &'static str,
    view: &'static str,
    window: &'static str,
    about: &'static str,
    services: &'static str,
    hide: &'static str,
    hide_others: &'static str,
    show_all: &'static str,
    quit: &'static str,
    minimize: &'static str,
    zoom: &'static str,
    front: &'static str,
}

const ENGLISH: Titles = Titles {
    shell: "Shell",
    edit: "Edit",
    view: "View",
    window: "Window",
    about: "About Dartel",
    services: "Services",
    hide: "Hide Dartel",
    hide_others: "Hide Others",
    show_all: "Show All",
    quit: "Quit Dartel",
    minimize: "Minimize",
    zoom: "Zoom",
    front: "Bring All to Front",
};

const JAPANESE: Titles = Titles {
    shell: "\u{30b7}\u{30a7}\u{30eb}",
    edit: "\u{7de8}\u{96c6}",
    view: "\u{8868}\u{793a}",
    window: "\u{30a6}\u{30a4}\u{30f3}\u{30c9}\u{30a6}",
    about: "Dartel \u{306b}\u{3064}\u{3044}\u{3066}",
    services: "\u{30b5}\u{30fc}\u{30d3}\u{30b9}",
    hide: "Dartel \u{3092}\u{96a0}\u{3059}",
    hide_others: "\u{307b}\u{304b}\u{3092}\u{96a0}\u{3059}",
    show_all: "\u{3059}\u{3079}\u{3066}\u{3092}\u{8868}\u{793a}",
    quit: "Dartel \u{3092}\u{7d42}\u{4e86}",
    minimize: "\u{3057}\u{307e}\u{3046}",
    zoom: "\u{62e1}\u{5927}\u{ff0f}\u{7e2e}\u{5c0f}",
    front: "\u{3059}\u{3079}\u{3066}\u{3092}\u{624b}\u{524d}\u{306b}\u{79fb}\u{52d5}",
};

pub struct Bar {
    _menu: Menu,
    items: Vec<(Action, MenuItem)>,
    mouse: CheckMenuItem,
    checked: bool,
    guard: CheckMenuItem,
    guarded: bool,
}

impl Bar {
    pub fn install(
        keys: &Keys,
        language: Language,
        checked: bool,
        guarded: bool,
        proxy: EventLoopProxy<Signal>,
    ) -> muda::Result<Bar> {
        let words = words(language);
        let titles = match language {
            Language::English => &ENGLISH,
            Language::Japanese => &JAPANESE,
        };
        let settings = MenuItem::with_id(
            Action::Settings.name(),
            words.actions[Action::Settings as usize],
            true,
            None,
        );
        let mut items = vec![(Action::Settings, settings.clone())];
        let guard = CheckMenuItem::with_id(
            Action::SecureInput.name(),
            words.actions[Action::SecureInput as usize],
            true,
            guarded,
            None,
        );
        let quit = MenuItem::with_id(QUIT, titles.quit, true, None);
        quit.set_key_accelerator(Some(KeyAccelerator::new(
            Held::META,
            Pressed::Character("q".to_owned()),
        )))?;
        let application = Submenu::with_items(
            "Dartel",
            true,
            &[
                &PredefinedMenuItem::about(Some(titles.about), None),
                &PredefinedMenuItem::separator(),
                &settings,
                &guard,
                &PredefinedMenuItem::separator(),
                &PredefinedMenuItem::services(Some(titles.services)),
                &PredefinedMenuItem::separator(),
                &PredefinedMenuItem::hide(Some(titles.hide)),
                &PredefinedMenuItem::hide_others(Some(titles.hide_others)),
                &PredefinedMenuItem::show_all(Some(titles.show_all)),
                &PredefinedMenuItem::separator(),
                &quit,
            ],
        )?;
        let shell = Submenu::new(titles.shell, true);
        fill(&shell, &SHELL, words, &mut items)?;
        let edit = Submenu::new(titles.edit, true);
        fill(&edit, &EDIT, words, &mut items)?;
        let mouse = CheckMenuItem::with_id(
            Action::MouseReporting.name(),
            words.actions[Action::MouseReporting as usize],
            true,
            checked,
            None,
        );
        let view = Submenu::new(titles.view, true);
        fill(&view, &ZOOM, words, &mut items)?;
        view.append_items(&[&PredefinedMenuItem::separator(), &mouse])?;
        view.append(&PredefinedMenuItem::separator())?;
        fill(&view, &SCROLL, words, &mut items)?;
        view.append(&PredefinedMenuItem::separator())?;
        fill(&view, &[Some(Action::Fullscreen)], words, &mut items)?;
        let window = Submenu::new(titles.window, true);
        window.append_items(&[
            &PredefinedMenuItem::minimize(Some(titles.minimize)),
            &PredefinedMenuItem::maximize(Some(titles.zoom)),
            &PredefinedMenuItem::separator(),
        ])?;
        fill(&window, &PANES, words, &mut items)?;
        window.append(&PredefinedMenuItem::separator())?;
        fill(&window, &TABS, words, &mut items)?;
        window.append_items(&[
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::bring_all_to_front(Some(titles.front)),
        ])?;
        let menu = Menu::with_items(&[&application, &shell, &edit, &view, &window])?;
        menu.init_for_nsapp();
        window.set_as_windows_menu_for_nsapp();
        let handler: MenuEventHandler = Arc::new(move |event: MenuEvent| {
            if event.id == QUIT {
                let _ = proxy.send_event(Signal::Quit);
            } else if let Some(index) = event
                .id
                .as_ref()
                .strip_prefix(CONTEXT)
                .and_then(|index| index.parse().ok())
            {
                let _ = proxy.send_event(Signal::Context(index));
            } else if let Some(action) = Action::ALL
                .into_iter()
                .find(|action| event.id == action.name())
            {
                let _ = proxy.send_event(Signal::Menu(action));
            }
        });
        MenuEvent::set_event_handler(Some(handler));
        let bar = Bar {
            _menu: menu,
            items,
            mouse,
            checked,
            guard,
            guarded,
        };
        bar.bind(keys);
        Ok(bar)
    }

    pub fn bind(&self, keys: &Keys) {
        for (action, item) in &self.items {
            let _ = item.set_key_accelerator(keys.get(*action).map(accelerator));
        }
        let _ = self
            .mouse
            .set_key_accelerator(keys.get(Action::MouseReporting).map(accelerator));
        let _ = self
            .guard
            .set_key_accelerator(keys.get(Action::SecureInput).map(accelerator));
    }

    pub fn check(&mut self, allowed: bool) {
        if self.checked != allowed {
            self.checked = allowed;
            self.mouse.set_checked(allowed);
        }
    }

    pub fn secure(&mut self, guarded: bool) {
        if self.guarded != guarded {
            self.mark(guarded);
        }
    }

    pub fn mark(&mut self, guarded: bool) {
        self.guarded = guarded;
        self.guard.set_checked(guarded);
    }

    pub fn checked(&self) -> bool {
        self.checked
    }
}

fn fill(
    submenu: &Submenu,
    entries: &[Option<Action>],
    words: &Words,
    items: &mut Vec<(Action, MenuItem)>,
) -> muda::Result<()> {
    for entry in entries {
        match *entry {
            Some(action) => {
                let item =
                    MenuItem::with_id(action.name(), words.actions[action as usize], true, None);
                submenu.append(&item)?;
                items.push((action, item));
            }
            None => submenu.append(&PredefinedMenuItem::separator())?,
        }
    }
    Ok(())
}

pub fn pop_up(window: &Window, items: &[Option<(&str, Option<Shortcut>)>], at: [f64; 2]) -> bool {
    let menu = Menu::new();
    for (index, item) in items.iter().enumerate() {
        let appended = match *item {
            Some((text, shortcut)) => {
                let entry = MenuItem::with_id(format!("{CONTEXT}{index}"), text, true, None);
                let _ = entry.set_key_accelerator(shortcut.map(accelerator));
                menu.append(&entry)
            }
            None => menu.append(&PredefinedMenuItem::separator()),
        };
        if appended.is_err() {
            return false;
        }
    }
    let Ok(handle) = window.window_handle() else {
        return false;
    };
    let RawWindowHandle::AppKit(view) = handle.as_raw() else {
        return false;
    };
    unsafe {
        menu.show_context_menu_for_nsview(
            view.ns_view.as_ptr(),
            Some(Position::Physical(PhysicalPosition::new(
                at[0] as i32,
                at[1] as i32,
            ))),
        )
    }
}

fn accelerator(shortcut: Shortcut) -> KeyAccelerator {
    KeyAccelerator::new(
        HELD.into_iter()
            .filter(|(ours, _)| shortcut.modifiers.contains(*ours))
            .fold(Held::empty(), |held, (_, theirs)| held | theirs),
        pressed(shortcut.key),
    )
}

fn pressed(key: Key) -> Pressed {
    let named = match key {
        Key::Character(character) => return Pressed::Character(character.to_string()),
        Key::Named(Named::Space) => return Pressed::Character(" ".to_owned()),
        Key::Named(Named::Up) => NamedKey::ArrowUp,
        Key::Named(Named::Down) => NamedKey::ArrowDown,
        Key::Named(Named::Left) => NamedKey::ArrowLeft,
        Key::Named(Named::Right) => NamedKey::ArrowRight,
        Key::Named(Named::PageUp) => NamedKey::PageUp,
        Key::Named(Named::PageDown) => NamedKey::PageDown,
        Key::Named(Named::Home) => NamedKey::Home,
        Key::Named(Named::End) => NamedKey::End,
        Key::Named(Named::Enter) => NamedKey::Enter,
        Key::Named(Named::Tab) => NamedKey::Tab,
        Key::Named(Named::Escape) => NamedKey::Escape,
        Key::Named(Named::Backspace) => NamedKey::Backspace,
        Key::Named(Named::Delete) => NamedKey::Delete,
        Key::Named(Named::Insert) => NamedKey::Insert,
        Key::Named(Named::F1) => NamedKey::F1,
        Key::Named(Named::F2) => NamedKey::F2,
        Key::Named(Named::F3) => NamedKey::F3,
        Key::Named(Named::F4) => NamedKey::F4,
        Key::Named(Named::F5) => NamedKey::F5,
        Key::Named(Named::F6) => NamedKey::F6,
        Key::Named(Named::F7) => NamedKey::F7,
        Key::Named(Named::F8) => NamedKey::F8,
        Key::Named(Named::F9) => NamedKey::F9,
        Key::Named(Named::F10) => NamedKey::F10,
        Key::Named(Named::F11) => NamedKey::F11,
        Key::Named(Named::F12) => NamedKey::F12,
    };
    Pressed::Named(named)
}
