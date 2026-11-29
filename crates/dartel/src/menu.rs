use std::sync::Arc;

use dartel_config::{Action, Key, Keys, Modifiers, Named, Shortcut};
use muda::accelerator::{Key as Pressed, KeyAccelerator, Modifiers as Held, NamedKey};
use muda::{
    CheckMenuItem, Menu, MenuEvent, MenuEventHandler, MenuItem, PredefinedMenuItem, Submenu,
};
use winit::event_loop::EventLoopProxy;

use crate::session::Signal;

const HELD: [(Modifiers, Held); 4] = [
    (Modifiers::CMD, Held::META),
    (Modifiers::CTRL, Held::CONTROL),
    (Modifiers::SHIFT, Held::SHIFT),
    (Modifiers::ALT, Held::ALT),
];
const SHELL: [Option<(Action, &str)>; 7] = [
    Some((Action::NewWindow, "New Window")),
    Some((Action::NewTab, "New Tab")),
    None,
    Some((Action::CloseTab, "Close Tab")),
    None,
    Some((Action::SaveSettings, "Save Settings\u{2026}")),
    Some((Action::LoadSettings, "Load Settings\u{2026}")),
];
const EDIT: [Option<(Action, &str)>; 5] = [
    Some((Action::Copy, "Copy")),
    Some((Action::Paste, "Paste")),
    Some((Action::CopyOutput, "Copy Output")),
    None,
    Some((Action::Search, "Find\u{2026}")),
];
const ZOOM: [Option<(Action, &str)>; 3] = [
    Some((Action::ZoomIn, "Bigger")),
    Some((Action::ZoomOut, "Smaller")),
    Some((Action::ZoomReset, "Default Size")),
];
const SCROLL: [Option<(Action, &str)>; 4] = [
    Some((Action::PreviousPrompt, "Previous Prompt")),
    Some((Action::NextPrompt, "Next Prompt")),
    Some((Action::PageUp, "Page Up")),
    Some((Action::PageDown, "Page Down")),
];
const TABS: [Option<(Action, &str)>; 9] = [
    Some((Action::Tab1, "Select Tab 1")),
    Some((Action::Tab2, "Select Tab 2")),
    Some((Action::Tab3, "Select Tab 3")),
    Some((Action::Tab4, "Select Tab 4")),
    Some((Action::Tab5, "Select Tab 5")),
    Some((Action::Tab6, "Select Tab 6")),
    Some((Action::Tab7, "Select Tab 7")),
    Some((Action::Tab8, "Select Tab 8")),
    Some((Action::Tab9, "Select Tab 9")),
];

pub struct Bar {
    _menu: Menu,
    items: Vec<(Action, MenuItem)>,
    mouse: CheckMenuItem,
    checked: bool,
}

impl Bar {
    pub fn install(keys: &Keys, proxy: EventLoopProxy<Signal>) -> muda::Result<Bar> {
        let settings = MenuItem::with_id(Action::Settings.name(), "Settings\u{2026}", true, None);
        let mut items = vec![(Action::Settings, settings.clone())];
        let application = Submenu::with_items(
            "Dartel",
            true,
            &[
                &PredefinedMenuItem::about(None, None),
                &PredefinedMenuItem::separator(),
                &settings,
                &PredefinedMenuItem::separator(),
                &PredefinedMenuItem::services(None),
                &PredefinedMenuItem::separator(),
                &PredefinedMenuItem::hide(None),
                &PredefinedMenuItem::hide_others(None),
                &PredefinedMenuItem::show_all(None),
                &PredefinedMenuItem::separator(),
                &PredefinedMenuItem::quit(None),
            ],
        )?;
        let shell = Submenu::new("Shell", true);
        fill(&shell, &SHELL, &mut items)?;
        let edit = Submenu::new("Edit", true);
        fill(&edit, &EDIT, &mut items)?;
        let mouse = CheckMenuItem::with_id(
            Action::MouseReporting.name(),
            "Allow Mouse Reporting",
            true,
            true,
            None,
        );
        let view = Submenu::new("View", true);
        fill(&view, &ZOOM, &mut items)?;
        view.append_items(&[&PredefinedMenuItem::separator(), &mouse])?;
        view.append(&PredefinedMenuItem::separator())?;
        fill(&view, &SCROLL, &mut items)?;
        let window = Submenu::new("Window", true);
        window.append_items(&[
            &PredefinedMenuItem::minimize(None),
            &PredefinedMenuItem::maximize(None),
            &PredefinedMenuItem::separator(),
        ])?;
        fill(&window, &TABS, &mut items)?;
        window.append_items(&[
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::bring_all_to_front(None),
        ])?;
        let menu = Menu::with_items(&[&application, &shell, &edit, &view, &window])?;
        menu.init_for_nsapp();
        window.set_as_windows_menu_for_nsapp();
        let handler: MenuEventHandler = Arc::new(move |event: MenuEvent| {
            if let Some(action) = Action::ALL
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
            checked: true,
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
    }

    pub fn check(&mut self, allowed: bool) {
        if self.checked != allowed {
            self.checked = allowed;
            self.mouse.set_checked(allowed);
        }
    }
}

fn fill(
    submenu: &Submenu,
    entries: &[Option<(Action, &str)>],
    items: &mut Vec<(Action, MenuItem)>,
) -> muda::Result<()> {
    for entry in entries {
        match *entry {
            Some((action, text)) => {
                let item = MenuItem::with_id(action.name(), text, true, None);
                submenu.append(&item)?;
                items.push((action, item));
            }
            None => submenu.append(&PredefinedMenuItem::separator())?,
        }
    }
    Ok(())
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
