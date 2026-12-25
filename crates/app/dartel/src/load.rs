use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

const KEPT: usize = 16;
const NANOS: u32 = 1_000_000_000;

static START: LazyLock<Instant> = LazyLock::new(Instant::now);
static WATCHERS: AtomicUsize = AtomicUsize::new(0);

pub static TURNS: Meter = Meter::new();

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub count: u64,
    pub bytes: u64,
    pub busy: Duration,
    pub longest: Duration,
}

type Tallies = [(u64, Tally); KEPT];

pub struct Meter(Mutex<Tallies>);

#[derive(Default)]
pub struct Frames {
    pub compose: Meter,
    pub draw: Meter,
    pub answer: Meter,
    pub echo: Meter,
}

pub struct Watch {
    second: u64,
}

const EMPTY: Tallies = [(
    u64::MAX,
    Tally {
        count: 0,
        bytes: 0,
        busy: Duration::ZERO,
        longest: Duration::ZERO,
    },
); KEPT];

fn add(tallies: &mut Tallies, second: u64, busy: Duration, bytes: usize) {
    let (kept, tally) = &mut tallies[second as usize % KEPT];
    if *kept != second {
        (*kept, *tally) = (second, Tally::default());
    }
    tally.count += 1;
    tally.bytes += bytes as u64;
    tally.busy += busy;
    tally.longest = tally.longest.max(busy);
}

fn sum(tallies: &Tallies, seconds: &Range<u64>) -> Tally {
    tallies
        .iter()
        .filter(|(second, _)| seconds.contains(second))
        .fold(Tally::default(), |sum, (_, tally)| Tally {
            count: sum.count + tally.count,
            bytes: sum.bytes + tally.bytes,
            busy: sum.busy + tally.busy,
            longest: sum.longest.max(tally.longest),
        })
}

impl Default for Meter {
    fn default() -> Meter {
        Meter::new()
    }
}

impl Meter {
    const fn new() -> Meter {
        Meter(Mutex::new(EMPTY))
    }

    pub fn span(&self, from: Option<Instant>, to: Option<Instant>, bytes: usize) {
        if let (Some(from), Some(to)) = (from, to) {
            let mut tallies = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            add(&mut tallies, second(), to.duration_since(from), bytes);
        }
    }

    pub fn sum(&self, seconds: &Range<u64>) -> Tally {
        sum(
            &self.0.lock().unwrap_or_else(PoisonError::into_inner),
            seconds,
        )
    }
}

fn since(before: u64, now: u64) -> Range<u64> {
    before.max((now + 1).saturating_sub(KEPT as u64))..now
}

impl Watch {
    pub fn start() -> Watch {
        WATCHERS.fetch_add(1, Ordering::Relaxed);
        Watch {
            second: next_second(),
        }
    }

    pub fn wait(&mut self) -> Range<u64> {
        let seconds = since(self.second, next_second());
        self.second = seconds.end;
        seconds
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        WATCHERS.fetch_sub(1, Ordering::Relaxed);
    }
}

pub fn now() -> Option<Instant> {
    (WATCHERS.load(Ordering::Relaxed) > 0).then(Instant::now)
}

fn second() -> u64 {
    START.elapsed().as_secs()
}

fn next_second() -> u64 {
    thread::sleep(Duration::from_nanos(
        (NANOS - START.elapsed().subsec_nanos()).into(),
    ));
    second()
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn millis(count: u64) -> Duration {
        Duration::from_millis(count)
    }

    #[test]
    fn tallies_of_one_second_are_added_up() {
        let mut tallies = EMPTY;
        add(&mut tallies, 3, millis(2), 10);
        add(&mut tallies, 3, millis(5), 20);
        add(&mut tallies, 3, millis(1), 30);
        let sum = sum(&tallies, &(3..4));
        assert_eq!((sum.count, sum.bytes), (3, 60));
        assert_eq!((sum.busy, sum.longest), (millis(8), millis(5)));
    }

    #[test]
    fn tallies_of_several_seconds_are_added_up() {
        let mut tallies = EMPTY;
        add(&mut tallies, 3, millis(2), 1);
        add(&mut tallies, 4, millis(7), 2);
        add(&mut tallies, 6, millis(4), 3);
        let sum = sum(&tallies, &(3..7));
        assert_eq!((sum.count, sum.bytes), (3, 6));
        assert_eq!((sum.busy, sum.longest), (millis(13), millis(7)));
    }

    #[test]
    fn tallies_outside_the_range_are_left_out() {
        let mut tallies = EMPTY;
        add(&mut tallies, 2, millis(9), 9);
        add(&mut tallies, 3, millis(1), 1);
        add(&mut tallies, 4, millis(9), 9);
        assert_eq!(sum(&tallies, &(3..4)).longest, millis(1));
        assert_eq!(sum(&tallies, &(5..8)), Tally::default());
    }

    #[test]
    fn second_that_comes_around_again_starts_from_zero() {
        let mut tallies = EMPTY;
        let later = 3 + KEPT as u64;
        add(&mut tallies, 3, millis(9), 9);
        add(&mut tallies, later, millis(1), 1);
        assert_eq!(sum(&tallies, &(3..4)), Tally::default());
        assert_eq!(sum(&tallies, &(later..later + 1)).busy, millis(1));
    }

    #[test]
    fn meter_leaves_out_a_span_without_a_start_or_an_end() {
        let meter = Meter::new();
        meter.span(None, Some(Instant::now()), 1);
        meter.span(Some(Instant::now()), None, 1);
        assert_eq!(meter.sum(&(0..u64::MAX)), Tally::default());
    }

    #[test]
    fn meter_keeps_the_time_between_the_start_and_the_end() {
        let meter = Meter::new();
        let start = Instant::now();
        meter.span(Some(start), Some(start + millis(5)), 7);
        let sum = meter.sum(&(0..u64::MAX));
        assert_eq!((sum.count, sum.bytes, sum.busy), (1, 7, millis(5)));
    }

    #[test]
    fn clock_is_read_only_while_someone_watches() {
        assert_eq!(now(), None);
        let watch = Watch::start();
        assert!(now().is_some());
        drop(watch);
        assert_eq!(now(), None);
    }

    #[test]
    fn seconds_since_the_last_wait_are_counted_once() {
        assert_eq!(since(4, 5), 4..5);
        assert_eq!(since(4, 7), 4..7);
    }

    #[test]
    fn seconds_that_the_meters_no_longer_keep_are_left_out() {
        assert_eq!(since(4, 100), 85..100);
    }

    #[test]
    fn next_second_waits_until_the_second_is_over() {
        let before = second();
        assert!(next_second() > before);
    }
}
