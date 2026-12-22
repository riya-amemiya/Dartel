use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::Term;

const MAX_COMMANDS: usize = 1000;

#[derive(Clone, Debug)]
pub struct Command {
    number: u64,
    line: Option<Arc<str>>,
    status: Option<i32>,
    started: SystemTime,
    clock: Instant,
    took: Option<Duration>,
}

impl Command {
    #[must_use]
    pub fn number(&self) -> u64 {
        self.number
    }

    #[must_use]
    pub fn line(&self) -> Option<&str> {
        self.line.as_deref()
    }

    #[must_use]
    pub fn status(&self) -> Option<i32> {
        self.status
    }

    #[must_use]
    pub fn started(&self) -> SystemTime {
        self.started
    }

    #[must_use]
    pub fn running(&self) -> bool {
        self.took.is_none()
    }

    #[must_use]
    pub fn duration(&self) -> Duration {
        self.took.unwrap_or_else(|| self.clock.elapsed())
    }

    pub(crate) fn fields(&self) -> String {
        format!(
            "{};{};{};{};{}",
            self.number,
            self.started
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis(),
            self.duration().as_millis(),
            self.status.map_or_default(|status| status.to_string()),
            u8::from(self.running()),
        )
    }

    fn from_fields(fields: &[&[u8]], line: Option<Arc<str>>) -> Option<Command> {
        let [number, started, took, status, running, ..] = fields else {
            return None;
        };
        let took = Duration::from_millis(parsed(took)?);
        let now = Instant::now();
        Some(Command {
            number: parsed(number)?,
            line,
            status: parsed(status),
            started: UNIX_EPOCH.checked_add(Duration::from_millis(parsed(started)?))?,
            clock: now.checked_sub(took).unwrap_or(now),
            took: (*running == b"0").then_some(took),
        })
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Commands {
    records: VecDeque<Command>,
    last: u64,
}

impl Commands {
    fn push(&mut self, command: Command) {
        self.last = command.number;
        if self.records.len() == MAX_COMMANDS {
            self.records.pop_front();
        }
        self.records.push_back(command);
    }

    pub(crate) fn running(&self) -> bool {
        self.records.back().is_some_and(Command::running)
    }

    pub(crate) fn start(&mut self, line: Option<Arc<str>>) -> u64 {
        self.end(None);
        self.push(Command {
            number: self.last.saturating_add(1),
            line,
            status: None,
            started: SystemTime::now(),
            clock: Instant::now(),
            took: None,
        });
        self.last
    }

    pub(crate) fn end(&mut self, status: Option<i32>) {
        if let Some(command) = self.records.back_mut().filter(|command| command.running()) {
            command.status = status;
            command.took = Some(command.clock.elapsed());
        }
    }

    pub(crate) fn restore(&mut self, fields: &[&[u8]], line: Option<Arc<str>>) {
        if let Some(command) = Command::from_fields(fields, line)
            .filter(|command| !self.running() && command.number > self.last)
        {
            self.push(command);
        }
    }
}

pub(crate) fn parsed<T: std::str::FromStr>(field: &[u8]) -> Option<T> {
    str::from_utf8(field).ok()?.parse().ok()
}

impl Term {
    pub fn commands(&self) -> impl ExactSizeIterator<Item = &Command> {
        self.commands.records.iter()
    }

    pub fn end_command(&mut self, status: Option<i32>) {
        self.commands.end(status);
    }
}
