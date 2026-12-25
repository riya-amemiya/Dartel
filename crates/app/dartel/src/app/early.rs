use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::{env, fs};

use dartel_config::{Config, Locations};
use dartel_pty::{Size, Starter};

use super::panes::pty_size;
use crate::control::{self, Call, Control};
use crate::session::{Session, Waker};

pub(super) struct First {
    pub(super) session: Session,
    pub(super) missing: bool,
    pub(super) fit: (Size, [u16; 2]),
}

pub struct Early {
    pub(super) starter: Starter,
    pub(super) waker: Waker,
    pub(super) caller: Sender<Call>,
    pub(super) calls: Receiver<Call>,
    pub(super) control: Option<Control>,
    pub(super) first: Option<First>,
}

impl Early {
    pub fn prepare(starter: &Starter, locations: Option<&Locations>) {
        let socket = locations
            .and_then(|locations| locations.state.parent())
            .map(control::path);
        starter
            .login_shell(None, env::current_exe().ok(), 0, socket.as_deref(), None)
            .prepare();
    }

    pub fn start(starter: Starter, config: &Config, locations: Option<&Locations>) -> Early {
        let waker = Waker::default();
        let (caller, calls) = mpsc::channel();
        let control = locations
            .filter(|_| config.control)
            .and_then(|locations| locations.state.parent())
            .and_then(|directory| {
                Control::start(
                    directory,
                    config.control_scope,
                    caller.clone(),
                    waker.clone(),
                )
                .ok()
            });
        let first = locations
            .filter(|_| config.control == control.is_some())
            .and_then(|locations| fs::read_to_string(file(locations)).ok())
            .and_then(|text| recall(&text, config))
            .and_then(|cell| {
                let fit = (
                    pty_size(cell, (config.lines.into(), config.columns.into())),
                    cell,
                );
                Session::spawn(
                    &starter,
                    0,
                    fit,
                    None,
                    control.as_ref().map(Control::path),
                    config,
                    waker.clone(),
                )
                .ok()
                .map(|(session, missing)| First {
                    session,
                    missing,
                    fit,
                })
            });
        Early {
            starter,
            waker,
            caller,
            calls,
            control,
            first,
        }
    }
}

fn file(locations: &Locations) -> PathBuf {
    locations.state.with_file_name("cell.txt")
}

fn record(config: &Config, [width, height]: [u16; 2]) -> String {
    format!(
        "{width} {height}\n{} {} {} {}\n",
        config.font_size, config.cell_width, config.cell_height, config.font_family
    )
}

fn recall(text: &str, config: &Config) -> Option<[u16; 2]> {
    let (width, height) = text.lines().next()?.split_once(' ')?;
    let cell = [width.parse().ok()?, height.parse().ok()?];
    (!cell.contains(&0) && record(config, cell) == text).then_some(cell)
}

pub(super) fn remember(locations: Option<&Locations>, config: &Config, cell: [u16; 2]) {
    if let Some(locations) = locations
        && let file = file(locations)
        && let text = record(config, cell)
        && fs::read_to_string(&file).ok().as_ref() != Some(&text)
    {
        let _ = file.parent().map_or(Ok(()), fs::create_dir_all);
        let _ = fs::write(file, text);
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::{env, fs, process};

    use dartel_config::{Config, Locations};

    use super::{file, recall, record, remember};

    const CELL: [u16; 2] = [16, 34];

    fn locations(name: &str) -> Locations {
        let directory = env::temp_dir().join(format!("dartel-early-{name}-{}", process::id()));
        let _ = fs::remove_dir_all(&directory);
        Locations {
            file: PathBuf::new(),
            state: directory.join("dartel/settings.bin"),
        }
    }

    #[test]
    fn cell_size_is_recalled_for_the_font_it_was_recorded_with() {
        let config = Config::default();
        assert_eq!(recall(&record(&config, CELL), &config), Some(CELL));
    }

    #[test]
    fn cell_size_of_another_font_size_is_not_recalled() {
        let config = Config::default();
        let larger = Config {
            font_size: config.font_size + 1.0,
            ..config.clone()
        };
        assert_eq!(recall(&record(&config, CELL), &larger), None);
    }

    #[test]
    fn cell_size_of_another_family_is_not_recalled() {
        let config = Config::default();
        let other = Config {
            font_family: "Other Mono".into(),
            ..config.clone()
        };
        assert_eq!(recall(&record(&config, CELL), &other), None);
    }

    #[test]
    fn cell_without_a_width_is_not_recalled() {
        let config = Config::default();
        assert_eq!(recall(&record(&config, [0, 34]), &config), None);
    }

    #[test]
    fn empty_file_recalls_no_cell_size() {
        assert_eq!(recall("", &Config::default()), None);
    }

    #[test]
    fn remembered_cell_size_is_recalled_from_a_directory_that_was_missing() {
        let locations = locations("missing");
        let config = Config::default();
        remember(Some(&locations), &config, CELL);
        let text = fs::read_to_string(file(&locations)).unwrap();
        assert_eq!(recall(&text, &config), Some(CELL));
    }
}
