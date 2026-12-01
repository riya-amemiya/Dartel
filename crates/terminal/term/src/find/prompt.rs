use super::{Point, Span};
use crate::Term;

impl Term {
    #[must_use]
    pub fn prompt_before(&self, line: usize) -> Option<usize> {
        (0..line.min(self.grid.total()))
            .rev()
            .find(|&index| self.grid.absolute(index).is_prompt())
    }

    #[must_use]
    pub fn prompt_after(&self, line: usize) -> Option<usize> {
        (line + 1..self.grid.total()).find(|&index| self.grid.absolute(index).is_prompt())
    }

    #[must_use]
    pub fn last_output(&self) -> Option<Span> {
        self.latest_command()
            .and_then(|command| self.output_of(command))
    }

    fn latest_command(&self) -> Option<usize> {
        let cursor = self.grid.history() + self.cursor.line;
        (0..=cursor)
            .rev()
            .find(|&index| self.grid.absolute(index).is_output())
    }

    #[must_use]
    pub fn focused_command(&self) -> Option<usize> {
        if self.display_offset == 0 {
            return self.latest_command();
        }
        let first = self.grid.history() - self.display_offset;
        let prompt = self
            .prompt_before(first + 1)
            .or_else(|| self.prompt_after(first))?;
        let end = self.prompt_after(prompt).unwrap_or(self.grid.total() - 1);
        (prompt + 1..=end).find(|&index| self.grid.absolute(index).is_output())
    }

    #[must_use]
    pub fn output_of(&self, command: usize) -> Option<Span> {
        let cursor = self.grid.history() + self.cursor.line;
        let end = (command + 1..=cursor)
            .find(|&index| self.grid.absolute(index).is_prompt())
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
        let first = self.grid.history() - self.display_offset;
        let command = self.focused_command()?;
        let end = self.prompt_after(command).unwrap_or(self.grid.total());
        (command > 0 && command <= first && first < end).then(|| command - 1)
    }
}
