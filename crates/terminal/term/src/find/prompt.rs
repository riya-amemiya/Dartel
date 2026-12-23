use std::ops::Range;

use super::{Cells, Point, PromptClick, Span};
use crate::{Click, Modes, Term};

impl Term {
    #[must_use]
    pub fn prompt_click(&self, point: Point) -> Option<PromptClick> {
        if self.running || self.modes.contains(Modes::ALTERNATE) {
            return None;
        }
        let history = self.grid.history();
        let cursor = history + self.cursor.line;
        match self.click {
            Click::Off => None,
            Click::Arrows => self.arrows(cursor, point).map(PromptClick::Arrows),
            Click::Report => self
                .prompt_before(cursor + 1)
                .filter(|&prompt| {
                    prompt <= point.line
                        && history <= point.line
                        && (prompt..=cursor).all(|line| !self.grid.absolute(line).is_output())
                })
                .map(|_| {
                    PromptClick::Report(Point {
                        line: point.line - history,
                        column: point.column,
                    })
                }),
        }
    }

    fn arrows(&self, cursor: usize, point: Point) -> Option<isize> {
        let cols = self.cols();
        let first = (0..cursor)
            .rev()
            .take_while(|&line| self.grid.absolute(line).is_wrapped())
            .last()
            .unwrap_or(cursor);
        let last = (cursor..self.grid.total())
            .find(|&line| !self.grid.absolute(line).is_wrapped())
            .unwrap_or(self.grid.total() - 1);
        if !(first..=last).contains(&point.line) {
            return None;
        }
        let input = (first..=cursor)
            .rev()
            .find(|&line| self.grid.absolute(line).is_input())?;
        let offset = |line: usize, column: usize| (line - first) * cols + column;
        let start = offset(input, usize::from(self.input));
        let here = offset(
            cursor,
            self.cursor.column + usize::from(self.cursor.pending_wrap),
        );
        if here < start {
            return None;
        }
        let end = (first..=last)
            .rev()
            .map(|line| (line, self.grid.absolute(line).occupied()))
            .find(|&(_, used)| used > 0)
            .map_or(0, |(line, used)| offset(line, used))
            .max(here);
        let mut cells = Cells::new(&self.grid, cursor);
        let clicked = offset(point.line, point.column);
        let spacer = cells.at(point.line, point.column).is_spacer();
        let target = (clicked - usize::from(spacer)).clamp(start, end);
        let mut characters = |range: Range<usize>| {
            range
                .filter(|&at| {
                    !cells.at(first + at / cols, at % cols).is_spacer() && !self.padding(first, at)
                })
                .count() as isize
        };
        let steps = if target > here {
            characters(here..target)
        } else {
            -characters(target..here)
        };
        (steps != 0).then_some(steps)
    }

    fn padding(&self, first: usize, at: usize) -> bool {
        let cols = self.cols();
        let line = first + at / cols;
        at % cols == cols - 1
            && self.grid.absolute(line).is_wrapped()
            && self.grid.absolute(line).row().cell(cols - 1).is_blank()
            && self.grid.absolute(line + 1).row().cell(0).is_wide()
    }

    #[must_use]
    pub fn prompt_before(&self, line: usize) -> Option<usize> {
        self.prompts(0..line.min(self.grid.total())).next_back()
    }

    #[must_use]
    pub fn prompt_after(&self, line: usize) -> Option<usize> {
        self.prompts(line + 1..self.grid.total()).next()
    }

    fn prompts(&self, lines: Range<usize>) -> impl DoubleEndedIterator<Item = usize> {
        self.grid
            .span(lines)
            .filter(|(_, line)| line.is_prompt())
            .map(|(index, _)| index)
    }

    fn outputs(&self, lines: Range<usize>) -> impl DoubleEndedIterator<Item = usize> {
        self.grid
            .span(lines)
            .filter(|(_, line)| line.is_output())
            .map(|(index, _)| index)
    }

    #[must_use]
    pub fn last_output(&self) -> Option<Span> {
        self.latest_command()
            .and_then(|command| self.output_of(command))
    }

    fn latest_command(&self) -> Option<usize> {
        self.outputs(0..self.grid.history() + self.cursor.line + 1)
            .next_back()
    }

    #[must_use]
    pub fn focused_command(&self) -> Option<usize> {
        if self.display_offset == 0 {
            return self.latest_command();
        }
        let first = self.first_whole_line();
        let prompt = self
            .prompt_before(first + 1)
            .or_else(|| self.prompt_after(first))?;
        let end = self.prompt_after(prompt).unwrap_or(self.grid.total() - 1);
        self.outputs(prompt + 1..end + 1).next()
    }

    #[must_use]
    pub fn output_of(&self, command: usize) -> Option<Span> {
        let cursor = self.grid.history() + self.cursor.line;
        let end = self
            .prompts(command + 1..cursor + 1)
            .next()
            .map_or(cursor, |prompt| prompt - 1);
        (!self.grid.absolute(command).is_prompt()).then_some(Span {
            start: Point {
                line: command,
                column: 0,
            },
            end: Point {
                line: end,
                column: self.cols() - 1,
            },
        })
    }

    #[must_use]
    pub fn command_line(&self, command: usize) -> Option<&str> {
        self.grid.absolute(command).command()
    }

    #[must_use]
    pub fn sticky_line(&self) -> Option<usize> {
        if self.display_offset == 0 {
            return None;
        }
        let first = self.first_whole_line();
        let command = self.focused_command()?;
        let end = self.prompt_after(command).unwrap_or(self.grid.total());
        (command > 0 && command <= first && first < end).then(|| command - 1)
    }
}
