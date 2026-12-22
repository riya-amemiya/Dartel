use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};

use dartel_control::{Outcome, Report, Running};
use dartel_term::{Captured, InputLine, Modes, Stage};

use super::link::{lined, refusal};
use super::{Link, Reply};
use crate::session::Handle;

const POLL: Duration = Duration::from_millis(100);
const FIRST_POLL: Duration = Duration::from_millis(5);
const PROMPT_TIMEOUT: Duration = Duration::from_secs(5);
const PROMPT_AFTER_END: Duration = Duration::from_secs(1);

fn keystrokes(command: &[u8], bracketed: bool) -> Option<Vec<u8>> {
    if bracketed {
        Some([b"\x1b[200~", command, b"\x1b[201~\r"].concat())
    } else {
        (!command.iter().any(u8::is_ascii_control)).then(|| [command, b"\r"].concat())
    }
}

fn typeable(command: &[u8]) -> bool {
    command
        .iter()
        .all(|byte| matches!(byte, b'\t' | b'\n') || !byte.is_ascii_control())
}

fn unready(id: u64, line: InputLine, running: bool) -> String {
    match line {
        InputLine::Running => format!("a command runs in tab {id}"),
        InputLine::Unmarked if running => format!("a command runs in tab {id}"),
        InputLine::Unmarked => {
            format!("tab {id} shows no prompt of a shell with shell integration")
        }
        InputLine::Typed => format!("the input line of tab {id} is not empty"),
        InputLine::Empty => {
            format!("the shell in tab {id} takes no command with a newline or a tab character")
        }
    }
}

fn unstarted(id: u64) -> String {
    format!("the shell in tab {id} reported no start of the command")
}

fn report(captured: Option<Captured>, ended: bool, typed: Duration) -> Report {
    let captured = captured.unwrap_or(Captured {
        status: None,
        elapsed: typed,
        cut: false,
        output: String::new(),
    });
    Report {
        outcome: if ended {
            Outcome::Ended(captured.status)
        } else {
            Outcome::Running
        },
        elapsed: captured.elapsed,
        cut: captured.cut,
        output: lined(captured.output.trim_end()),
    }
}

impl Link {
    fn alive(&self, handle: &Handle) -> Result<(), String> {
        if handle.ended() {
            Err(refusal(handle.id(), handle.held()))
        } else if self.stopped.load(Ordering::Acquire) {
            Err("the control socket was closed".to_owned())
        } else {
            Ok(())
        }
    }

    fn enter(
        &self,
        handle: &Handle,
        command: &[u8],
        deadline: Option<Instant>,
    ) -> Result<Vec<u8>, String> {
        let limit = Instant::now() + PROMPT_TIMEOUT;
        let limit = deadline.map_or(limit, |deadline| deadline.min(limit));
        let mut ready = false;
        loop {
            self.alive(handle)?;
            let (line, running) = {
                let mut term = handle.term();
                let line = term.input_line();
                let keys = (line == InputLine::Empty)
                    .then(|| keystrokes(command, term.modes().contains(Modes::BRACKETED_PASTE)))
                    .flatten();
                if let Some(keys) = keys {
                    if ready || handle.settled(term.finished()) {
                        term.trace();
                        return Ok(keys);
                    }
                    ready = true;
                } else {
                    ready = false;
                }
                (line, handle.running(&term))
            };
            let left = limit.saturating_duration_since(Instant::now());
            if line == InputLine::Running || left.is_zero() {
                return Err(unready(handle.id(), line, running));
            }
            thread::sleep(left.min(POLL));
        }
    }

    fn follow(&self, handle: &Handle, deadline: Option<Instant>) -> Result<Report, String> {
        let typed = Instant::now();
        let mut ended = None;
        let mut pause = FIRST_POLL;
        loop {
            let alive = self.alive(handle);
            let stage = handle.term().stage();
            let left = deadline.map(|deadline| deadline.saturating_duration_since(Instant::now()));
            let over = left.is_some_and(|left| left.is_zero());
            ended = (stage == Stage::Ended).then(|| ended.unwrap_or_else(Instant::now));
            let unprompted = ended
                .is_some_and(|ended| over || alive.is_err() || ended.elapsed() >= PROMPT_AFTER_END);
            if stage == Stage::Settled || unprompted {
                return Ok(report(handle.term().take_captured(), true, typed.elapsed()));
            }
            alive?;
            if stage == Stage::Missed || stage == Stage::Armed && typed.elapsed() >= PROMPT_TIMEOUT
            {
                return Err(unstarted(handle.id()));
            }
            if over {
                return Ok(report(
                    handle.term().take_captured(),
                    false,
                    typed.elapsed(),
                ));
            }
            thread::sleep(left.map_or(pause, |left| left.min(pause)));
            pause = (pause * 2).min(POLL);
        }
    }

    pub(super) fn run(&self, running: &Running) -> Result<Reply, String> {
        let deadline = running
            .timeout
            .and_then(|timeout| Instant::now().checked_add(timeout));
        if !typeable(&running.command) {
            return Err(
                "a command takes no control character other than a tab and a newline".to_owned(),
            );
        }
        let handle = self.tab(running.id)?;
        let keys = self.enter(&handle, &running.command, deadline)?;
        let report = self
            .deliver(&handle, keys)
            .and_then(|_| self.follow(&handle, deadline));
        handle.term().untrace();
        report.map(Reply::Report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_is_pasted_and_entered_while_the_shell_takes_a_bracketed_paste() {
        assert_eq!(
            keystrokes(b"echo a\necho b", true),
            Some(b"\x1b[200~echo a\necho b\x1b[201~\r".to_vec())
        );
    }

    #[test]
    fn command_on_one_line_is_typed_without_a_bracketed_paste() {
        assert_eq!(keystrokes(b"ls -l", false), Some(b"ls -l\r".to_vec()));
    }

    #[test]
    fn command_with_a_newline_or_a_tab_waits_for_a_bracketed_paste() {
        assert_eq!(keystrokes(b"echo a\necho b", false), None);
        assert_eq!(keystrokes(b"echo\ta", false), None);
    }

    #[test]
    fn command_takes_tabs_newlines_and_text_that_is_not_ascii() {
        assert!(typeable("echo\ta\necho \u{3042}".as_bytes()));
    }

    #[test]
    fn command_refuses_other_control_characters() {
        for command in [b"a\x03".as_slice(), b"a\rb", b"\x1b[201~", b"a\x7f"] {
            assert!(!typeable(command));
        }
    }

    #[test]
    fn unready_tab_names_the_reason() {
        for (line, running, message) in [
            (InputLine::Running, true, "a command runs in tab 3"),
            (InputLine::Unmarked, true, "a command runs in tab 3"),
            (
                InputLine::Unmarked,
                false,
                "tab 3 shows no prompt of a shell with shell integration",
            ),
            (
                InputLine::Typed,
                true,
                "the input line of tab 3 is not empty",
            ),
            (
                InputLine::Empty,
                false,
                "the shell in tab 3 takes no command with a newline or a tab character",
            ),
        ] {
            assert_eq!(unready(3, line, running), message);
        }
    }

    fn captured(output: &str) -> Captured {
        Captured {
            status: Some(2),
            elapsed: Duration::from_millis(40),
            cut: true,
            output: output.to_owned(),
        }
    }

    #[test]
    fn report_of_an_ended_command_carries_its_status() {
        assert_eq!(
            report(Some(captured("a\nb  \n\n")), true, Duration::from_secs(9)),
            Report {
                outcome: Outcome::Ended(Some(2)),
                elapsed: Duration::from_millis(40),
                cut: true,
                output: b"a\nb\n".to_vec(),
            }
        );
    }

    #[test]
    fn report_of_a_running_command_carries_no_status() {
        assert_eq!(
            report(Some(captured("")), false, Duration::from_secs(9)).outcome,
            Outcome::Running
        );
    }

    #[test]
    fn report_of_a_command_that_has_not_started_counts_from_the_typing() {
        assert_eq!(
            report(None, false, Duration::from_secs(9)),
            Report {
                outcome: Outcome::Running,
                elapsed: Duration::from_secs(9),
                cut: false,
                output: Vec::new(),
            }
        );
    }
}
