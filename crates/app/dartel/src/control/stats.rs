use std::io::{self, Write};
use std::process;
use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime};

use super::history::utc;
use super::{Call, Entry, Link};
use crate::load::{Frames, TURNS, Tally, Watch};
use crate::processes::{Share, Table};

fn millis(time: Duration) -> f64 {
    time.as_secs_f64() * 1000.0
}

fn rate(count: u64, seconds: u32) -> f64 {
    count as f64 / f64::from(seconds)
}

fn spent(name: &str, tally: Tally, seconds: u32) -> String {
    format!(
        " {name}={:.1}ms {name}_max={:.1}ms",
        millis(tally.busy / seconds),
        millis(tally.longest)
    )
}

fn used(share: &Share) -> String {
    format!(" cpu={:.1}% memory={}MB", share.cpu, share.memory >> 20)
}

fn programs(share: Option<&Share>) -> String {
    share
        .and_then(|share| {
            let (name, cpu) = share.busiest.as_ref()?;
            Some(format!("{} top={cpu:.1}% {name}", used(share)))
        })
        .unwrap_or_default()
}

fn whole(share: Option<&Share>, turns: Tally, seconds: u32) -> String {
    format!(
        "dartel{}{}",
        share.map_or_default(used),
        spent("busy", turns, seconds)
    )
}

fn slowest(name: &str, tally: Tally) -> String {
    if tally.count == 0 {
        String::new()
    } else {
        format!(" {name}_max={:.1}ms", millis(tally.longest))
    }
}

fn window(number: usize, [compose, draw, answer, echo]: [Tally; 4], seconds: u32) -> String {
    format!(
        "window={number} frames={:.0}{}{}{}{}",
        rate(draw.count, seconds),
        spent("compose", compose, seconds),
        spent("draw", draw, seconds),
        slowest("answer", answer),
        slowest("echo", echo)
    )
}

fn tab(id: u64, number: usize, output: Tally, share: Option<&Share>, seconds: u32) -> String {
    format!(
        "tab={id} window={number} reads={:.0} output={:.1}KB{}{}",
        rate(output.count, seconds),
        rate(output.bytes, seconds) / 1024.0,
        spent("parse", output, seconds),
        programs(share)
    )
}

fn windows(entries: &[Entry]) -> impl Iterator<Item = (usize, &Frames)> {
    entries
        .chunk_by(|one, other| one.window == other.window)
        .map(|entries| (entries[0].window, &*entries[0].load))
}

impl Link {
    pub(super) fn stats(&self, out: &mut impl Write) -> io::Result<()> {
        let mut watch = Watch::start();
        let mut before = Table::read();
        while !self.stopped.load(Ordering::Acquire) {
            let range = watch.wait();
            let seconds = (range.end - range.start) as u32;
            let stamp = utc(SystemTime::now());
            let entries = match self.ask(Call::Tabs) {
                Ok(tabs) => self.gate.entries(tabs),
                Err(message) => {
                    writeln!(out, "{stamp} {message}")?;
                    continue;
                }
            };
            let table = Table::read();
            let shares = table.as_ref().zip(before.as_ref()).map(|(table, before)| {
                let shells: Vec<Option<u32>> =
                    entries.iter().map(|entry| entry.handle.shell()).collect();
                table.shares(before, process::id(), &shells)
            });
            before = table;
            let lines = [whole(
                shares.as_ref().map(|shares| &shares.own),
                TURNS.sum(&range),
                seconds,
            )]
            .into_iter()
            .chain(windows(&entries).map(|(number, frames)| {
                window(
                    number,
                    [&frames.compose, &frames.draw, &frames.answer, &frames.echo]
                        .map(|meter| meter.sum(&range)),
                    seconds,
                )
            }))
            .chain(entries.iter().enumerate().map(|(index, entry)| {
                tab(
                    entry.handle.id(),
                    entry.window,
                    entry.handle.load(&range),
                    shares.as_ref().map(|shares| &shares.shells[index]),
                    seconds,
                )
            }))
            .chain(
                shares
                    .as_ref()
                    .map(|shares| format!("others{}", programs(Some(&shares.rest)))),
            );
            let mut block = Vec::new();
            for line in lines {
                writeln!(block, "{stamp} {line}")?;
            }
            out.write_all(&block)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn tally(count: u64, bytes: u64, busy: u64, longest: u64) -> Tally {
        Tally {
            count,
            bytes,
            busy: Duration::from_millis(busy),
            longest: Duration::from_millis(longest),
        }
    }

    fn share(cpu: f64, memory: u64, busiest: Option<(&str, f64)>) -> Share {
        Share {
            cpu,
            memory: memory << 20,
            busiest: busiest.map(|(name, cpu)| (name.to_owned(), cpu)),
        }
    }

    #[test]
    fn line_of_dartel_gives_its_process_and_its_event_loop() {
        assert_eq!(
            whole(
                Some(&share(12.34, 210, Some(("dartel", 12.34)))),
                tally(90, 0, 120, 8),
                1
            ),
            "dartel cpu=12.3% memory=210MB busy=120.0ms busy_max=8.0ms"
        );
    }

    #[test]
    fn line_of_dartel_without_a_table_of_processes_gives_the_event_loop() {
        assert_eq!(
            whole(None, tally(90, 0, 120, 8), 1),
            "dartel busy=120.0ms busy_max=8.0ms"
        );
    }

    #[test]
    fn line_of_a_window_gives_its_frames() {
        let idle = Tally::default();
        assert_eq!(
            window(
                2,
                [tally(60, 0, 90, 3), tally(60, 0, 240, 11), idle, idle],
                1
            ),
            "window=2 frames=60 compose=90.0ms compose_max=3.0ms draw=240.0ms draw_max=11.0ms"
        );
    }

    #[test]
    fn line_of_a_window_gives_the_slowest_key() {
        let line = window(
            1,
            [
                tally(1, 0, 1, 1),
                tally(1, 0, 2, 2),
                tally(3, 0, 90, 45),
                tally(3, 0, 20, 9),
            ],
            1,
        );
        assert!(
            line.ends_with(" answer_max=45.0ms echo_max=9.0ms"),
            "{line}"
        );
    }

    #[test]
    fn line_of_a_tab_gives_its_output_and_its_programs() {
        assert_eq!(
            tab(
                7,
                1,
                tally(40, 3072, 5, 1),
                Some(&share(101.0, 900, Some(("claude", 98.5)))),
                1
            ),
            "tab=7 window=1 reads=40 output=3.0KB parse=5.0ms parse_max=1.0ms cpu=101.0% memory=900MB top=98.5% claude"
        );
    }

    #[test]
    fn line_of_a_tab_without_programs_ends_with_its_output() {
        assert_eq!(
            tab(7, 1, Tally::default(), Some(&share(0.0, 0, None)), 1),
            "tab=7 window=1 reads=0 output=0.0KB parse=0.0ms parse_max=0.0ms"
        );
    }

    #[test]
    fn totals_of_several_seconds_are_given_for_one_second() {
        assert_eq!(
            tab(7, 1, tally(40, 4096, 8, 3), None, 2),
            "tab=7 window=1 reads=20 output=2.0KB parse=4.0ms parse_max=3.0ms"
        );
    }
}
