use std::path::PathBuf;

use dartel_palette as palette;
use dartel_render::Choice;
use dartel_term::{Point, Selection, Span};
use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

use super::{CommandPalette, Pick, Source, View};
use crate::words::words;

const LINE_LIMIT: usize = 1000;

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
                self.tabs[self.active].search = None;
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
        self.window.request_redraw();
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
                Source::Actions(usage) => usage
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
                    .unzip(),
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
