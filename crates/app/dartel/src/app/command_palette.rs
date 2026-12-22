use std::path::PathBuf;

use dartel_config::{Config, Host, Remote, quoted};
use dartel_palette as palette;
use dartel_remote::client::Target;
use dartel_render::Choice;
use dartel_term::{Point, Selection, Span};
use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

use super::{Ask, CommandPalette, Pick, Request, Source, View};
use crate::words::words;

const LINE_LIMIT: usize = 1000;
const REMEMBER: &str = "save-host";

fn unsaved<'t>(target: Option<&'t Target>, remote: &Remote) -> Option<&'t Target> {
    target.filter(|target| !remote.knows(&target.host, target.port))
}

fn remembered(config: &Config, address: String, name: &str) -> Result<Config, String> {
    let name = if name.is_empty() {
        address.clone()
    } else {
        name.to_owned()
    };
    let mut hosts = config.remote.hosts.clone();
    hosts.push(Host { name, address });
    config
        .with_hosts(&hosts)
        .map(|parsed| parsed.config)
        .map_err(|error| error.message)
}

impl View {
    pub(super) fn filter_output(&mut self) {
        let lines: Option<Vec<(usize, String)>> = {
            let term = self.session().term();
            term.focused_command()
                .and_then(|command| term.output_of(command))
                .map(|span| {
                    (span.start.line..=span.end.line)
                        .map(|line| {
                            (
                                line,
                                term.text(Span {
                                    start: Point { line, column: 0 },
                                    end: Point {
                                        line,
                                        column: term.cols() - 1,
                                    },
                                }),
                            )
                        })
                        .collect()
                })
        };
        match lines {
            Some(lines) => {
                self.palette = Some(CommandPalette::new(Source::Lines(lines)));
                self.ask = None;
                self.tabs[self.active].mode = None;
                self.refilter();
            }
            None => self.notify(words(self.config.language).no_output.to_owned()),
        }
    }

    fn show_line(&mut self, line: usize) {
        let cols = {
            let mut term = self.session().term();
            let delta = (term.grid().history() + term.lines() / 2)
                .saturating_sub(line)
                .min(term.grid().history()) as isize
                - term.display_offset() as isize;
            term.scroll_display(delta);
            term.cols()
        };
        self.tabs[self.active].selection = Some(Selection::Stream(Span {
            start: Point { line, column: 0 },
            end: Point {
                line,
                column: cols - 1,
            },
        }));
        self.keep();
        self.window.request_redraw();
    }

    fn connect_host(&mut self, index: usize) {
        let Some(host) = self.config.remote.hosts.get(index) else {
            return;
        };
        let opened = self
            .config
            .remote
            .resolve(&host.address)
            .and_then(|(host, port)| {
                self.connect(Target { host, port })
                    .map_err(|error| error.to_string())
            });
        if let Err(error) = opened {
            self.notify(format!("a tab could not be opened: {error}"));
        }
    }

    fn ask_host(&mut self) {
        if let Some(target) = unsaved(self.tabs[self.active].remote.as_ref(), &self.config.remote) {
            let address = target.name();
            self.confirm(Ask::Host {
                text: address.clone(),
                address,
            });
        }
    }

    pub(super) fn remember(&mut self, address: String, name: &str) {
        match remembered(&self.config, address, name) {
            Ok(config) => {
                let words = words(self.config.language);
                if let Some(host) = config.remote.hosts.last() {
                    self.notify(format!(
                        "{}{}{}",
                        words.host_saved[0],
                        quoted(&host.name),
                        words.host_saved[1]
                    ));
                }
                self.request = Some(Request::Adopt(Box::new(config)));
            }
            Err(message) => self.notify(format!("the host was not saved: {message}")),
        }
    }

    pub(super) fn usage_file(&self) -> Option<PathBuf> {
        self.locations
            .as_ref()
            .map(|locations| locations.state.with_file_name("palette.txt"))
    }

    pub(super) fn refilter(&mut self) {
        let words = words(self.config.language);
        if let Some(palette) = &mut self.palette {
            (palette.picks, palette.choices) = match &palette.source {
                Source::Actions(usage) => {
                    let hosts = &self.config.remote.hosts;
                    let remember =
                        unsaved(self.tabs[self.active].remote.as_ref(), &self.config.remote)
                            .filter(|_| palette::matches(&palette.query, words.save_host, REMEMBER))
                            .map(|target| {
                                (
                                    Pick::Remember,
                                    Choice {
                                        text: words.save_host.to_owned(),
                                        hint: target.name(),
                                    },
                                )
                            });
                    usage
                        .choices(&palette.query, |action| words.actions[action as usize])
                        .into_iter()
                        .map(|action| {
                            (
                                Pick::Action(action),
                                Choice {
                                    text: words.actions[action as usize].to_owned(),
                                    hint: self
                                        .config
                                        .keys
                                        .get(action)
                                        .map_or_else(String::new, |shortcut| shortcut.to_string()),
                                },
                            )
                        })
                        .chain(
                            palette::hosts(&palette.query, words.connect_host, hosts)
                                .into_iter()
                                .map(|index| {
                                    (
                                        Pick::Host(index),
                                        Choice {
                                            text: format!(
                                                "{}{}",
                                                words.connect_host, hosts[index].name
                                            ),
                                            hint: hosts[index].address.clone(),
                                        },
                                    )
                                }),
                        )
                        .chain(remember)
                        .unzip()
                }
                Source::Lines(lines) => palette::lines(&palette.query, lines, LINE_LIMIT)
                    .into_iter()
                    .map(|index| {
                        (
                            Pick::Line(lines[index].0),
                            Choice {
                                text: lines[index].1.clone(),
                                hint: (index + 1).to_string(),
                            },
                        )
                    })
                    .unzip(),
            };
            palette.selected = 0;
        }
        self.window.request_redraw();
    }

    pub(super) fn palette_key(&mut self, event: &KeyEvent) {
        let Some(palette) = &mut self.palette else {
            return;
        };
        let count = palette.picks.len().max(1);
        match &event.logical_key {
            Key::Named(NamedKey::Escape) => self.palette = None,
            Key::Named(NamedKey::Enter) => {
                if let Some(mut palette) = self.palette.take() {
                    match (palette.picks.get(palette.selected), &mut palette.source) {
                        (Some(&Pick::Action(action)), Source::Actions(usage)) => {
                            usage.record(action);
                            if let Some(file) = self.usage_file() {
                                usage.save(&file);
                            }
                            self.perform(action);
                        }
                        (Some(&Pick::Line(line)), _) => self.show_line(line),
                        (Some(&Pick::Host(index)), _) => self.connect_host(index),
                        (Some(&Pick::Remember), _) => self.ask_host(),
                        _ => {}
                    }
                }
            }
            Key::Named(NamedKey::ArrowUp) => {
                palette.selected = (palette.selected + count - 1) % count;
            }
            Key::Named(NamedKey::ArrowDown) => palette.selected = (palette.selected + 1) % count,
            Key::Named(NamedKey::Backspace) => {
                palette.query.pop();
                self.refilter();
            }
            _ => {
                if let Some(text) = event
                    .text
                    .as_deref()
                    .filter(|text| !text.chars().any(char::is_control))
                {
                    palette.query.push_str(text);
                    self.refilter();
                }
            }
        }
        self.window.request_redraw();
    }
}

#[cfg(test)]
mod tests {
    use dartel_config::{Config, Host};
    use dartel_remote::client::Target;

    use super::{remembered, unsaved};

    fn host(name: &str, address: &str) -> Host {
        Host {
            name: name.to_owned(),
            address: address.to_owned(),
        }
    }

    fn target(host: &str, port: u16) -> Target {
        Target {
            host: host.to_owned(),
            port,
        }
    }

    fn saving(hosts: Vec<Host>) -> Config {
        let mut config = Config::default();
        config.remote.hosts = hosts;
        config
    }

    #[test]
    fn local_tab_offers_no_save() {
        assert_eq!(unsaved(None, &Config::default().remote), None);
    }

    #[test]
    fn remote_tab_to_a_host_outside_the_list_offers_the_save() {
        let config = saving(vec![host("work", "box:2200")]);
        let tab = target("box", 7422);
        assert_eq!(unsaved(Some(&tab), &config.remote), Some(&tab));
    }

    #[test]
    fn remote_tab_to_a_listed_address_offers_no_save() {
        let config = saving(vec![host("work", "box")]);
        assert_eq!(unsaved(Some(&target("box", 7422)), &config.remote), None);
    }

    #[test]
    fn save_appends_the_host_with_the_typed_name() {
        let config = saving(vec![host("work", "box:2200")]);
        assert_eq!(
            remembered(&config, "[::1]:7422".to_owned(), "loop")
                .unwrap()
                .remote
                .hosts,
            [host("work", "box:2200"), host("loop", "[::1]:7422")]
        );
    }

    #[test]
    fn save_with_an_empty_name_names_the_host_by_its_address() {
        assert_eq!(
            remembered(&Config::default(), "box:7422".to_owned(), "")
                .unwrap()
                .remote
                .hosts,
            [host("box:7422", "box:7422")]
        );
    }

    #[test]
    fn save_under_a_name_in_the_list_is_refused() {
        let config = saving(vec![host("work", "box:2200")]);
        assert_eq!(
            remembered(&config, "other:7422".to_owned(), "work"),
            Err("`remote.hosts` must be an array that names each host once, not \"work\" more than once".to_owned())
        );
    }
}
