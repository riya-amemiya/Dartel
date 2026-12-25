use std::mem;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use dartel_control::Until;
use dartel_term::Term;

use super::link::lined;
use super::{Link, Reply};
use crate::session::{Ending, Handle, exit_code};

const POLL: Duration = Duration::from_millis(100);

struct Quiet {
    fed: u64,
    since: Instant,
}

impl Quiet {
    fn left(&mut self, fed: u64, now: Instant, idle: Duration) -> Duration {
        if fed != self.fed {
            *self = Quiet { fed, since: now };
        }
        idle.saturating_sub(now.saturating_duration_since(self.since))
    }
}

fn over(until: &Until, code: Option<i32>) -> Reply {
    let payload = lined(&code.map_or_default(|code| code.to_string()));
    if *until == Until::default() {
        Reply::Success(payload)
    } else {
        Reply::Ended(payload)
    }
}

impl Link {
    pub(super) fn wait(
        &self,
        handle: &Handle,
        timeout: Option<Duration>,
        until: &Until,
    ) -> Result<Reply, String> {
        if until.password && handle.hides_input().is_none() {
            return Err(format!(
                "tab {} shows another machine, so --password cannot see its prompts",
                handle.id()
            ));
        }
        let start = Instant::now();
        let deadline = timeout.and_then(|timeout| start.checked_add(timeout));
        let close = |ending: Ending| over(until, Some(exit_code(ending.exit())));
        let (finished, sent, mut watch, mut quiet) = {
            let mut term = handle.term();
            if until.text.is_some() {
                term.rewrap();
            }
            (
                term.finished(),
                !handle.settled(term.finished()),
                until
                    .text
                    .as_deref()
                    .filter(|_| handle.held() != Some(Ending::Panicked))
                    .map(|text| (text, handle.viewed(&term))),
                Quiet {
                    fed: handle.fed(),
                    since: start,
                },
            )
        };
        let free = |term: &Term| {
            let running = if sent {
                term.running()
            } else {
                handle.running(term)
            };
            !running && handle.settled(term.finished())
        };
        let mut hidden = false;
        loop {
            let ended = handle.ended();
            let ending = handle.held().filter(|_| ended);
            if let Some(ending) =
                ending.filter(|ending| watch.is_none() || *ending == Ending::Panicked)
            {
                return Ok(close(ending));
            }
            let (fed, found, done, status) = {
                let mut term = handle.term();
                if watch.is_some() {
                    term.rewrap();
                }
                let fed = handle.fed();
                (
                    fed,
                    watch
                        .as_mut()
                        .is_some_and(|(text, viewed)| viewed.look(&term, fed, text)),
                    free(&term),
                    term.last_status(),
                )
            };
            if let Some((_, viewed)) = watch.take_if(|_| found) {
                handle.found(viewed.seen);
                return Ok(Reply::Success(lined("text")));
            }
            if let Some(ending) = ending {
                return Ok(close(ending));
            }
            if done {
                return Ok(over(until, status));
            }
            if ended {
                return Err(format!("tab {} is closed", handle.id()));
            }
            if self.stopped.load(Ordering::Acquire) {
                return Err("the control socket was closed".to_owned());
            }
            let prompted = until.password && handle.hides_input() == Some(true);
            if mem::replace(&mut hidden, prompted) && prompted {
                return Ok(Reply::Success(lined("password")));
            }
            let now = Instant::now();
            let rest = until.idle.map(|idle| quiet.left(fed, now, idle));
            if rest.is_some_and(|rest| rest.is_zero()) {
                return Ok(Reply::Success(lined("idle")));
            }
            let left = deadline.map(|deadline| deadline.saturating_duration_since(now));
            if left.is_some_and(|left| left.is_zero()) {
                return Ok(Reply::Timeout(Vec::new()));
            }
            let pause = [left, rest].into_iter().flatten().fold(POLL, Duration::min);
            handle.rest(pause, !sent, |term| {
                free(term) && (term.finished() != finished || handle.reads_keys())
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IDLE: Duration = Duration::from_secs(2);

    #[test]
    fn quiet_time_counts_from_the_start_of_the_wait() {
        let since = Instant::now();
        assert_eq!(
            Quiet { fed: 5, since }.left(5, since + Duration::from_millis(500), IDLE),
            Duration::from_millis(1500)
        );
    }

    #[test]
    fn output_starts_the_quiet_time_again() {
        let since = Instant::now();
        let mut quiet = Quiet { fed: 5, since };
        assert_eq!(quiet.left(6, since + Duration::from_secs(1), IDLE), IDLE);
        assert_eq!(
            quiet.left(6, since + Duration::from_secs(2), IDLE),
            Duration::from_secs(1)
        );
    }

    #[test]
    fn quiet_time_past_the_idle_time_leaves_nothing() {
        let since = Instant::now();
        assert_eq!(
            Quiet { fed: 5, since }.left(5, since + Duration::from_secs(3), IDLE),
            Duration::ZERO
        );
    }

    #[test]
    fn end_of_the_command_is_a_success_for_a_wait_without_a_condition() {
        assert_eq!(
            over(&Until::default(), Some(3)),
            Reply::Success(b"3\n".to_vec())
        );
        assert_eq!(over(&Until::default(), None), Reply::Success(Vec::new()));
    }

    #[test]
    fn end_of_the_command_before_a_condition_is_told_apart_from_the_condition() {
        assert_eq!(
            over(
                &Until {
                    password: true,
                    ..Until::default()
                },
                Some(1)
            ),
            Reply::Ended(b"1\n".to_vec())
        );
    }
}
