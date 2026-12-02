#![cfg(unix)]

use std::io::{self, Write};
use std::time::Duration;

use dartel_record::{Event, Kind, Pace, Recording, pause, play};

struct Broken;

impl Write for Broken {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::other("broken"))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn at(millis: u64, kind: Kind) -> Event {
    Event {
        time: Duration::from_millis(millis),
        kind,
    }
}

fn output(millis: u64, text: &str) -> Event {
    at(millis, Kind::Output(text.into()))
}

fn recording(events: Vec<Event>) -> Recording {
    Recording {
        width: 80,
        height: 24,
        events,
    }
}

fn played(events: Vec<Event>, pace: Pace) -> (Vec<u8>, Vec<Duration>) {
    let mut written = Vec::new();
    let mut sleeps = Vec::new();
    play(&recording(events), pace, &mut written, |time| {
        sleeps.push(time);
    })
    .unwrap();
    (written, sleeps)
}

fn pace(speed: f64, idle: Option<u64>) -> Pace {
    Pace {
        speed,
        idle: idle.map(Duration::from_millis),
    }
}

#[test]
fn default_pace_is_the_recorded_speed_without_an_idle_limit() {
    assert_eq!(Pace::default(), pace(1.0, None));
}

#[test]
fn pause_at_the_recorded_speed_is_the_recorded_gap() {
    assert_eq!(
        pause(Duration::from_millis(700), Pace::default()),
        Duration::from_millis(700)
    );
}

#[test]
fn pause_is_divided_by_the_speed() {
    assert_eq!(
        pause(Duration::from_millis(800), pace(4.0, None)),
        Duration::from_millis(200)
    );
}

#[test]
fn speed_below_one_makes_the_pause_longer() {
    assert_eq!(
        pause(Duration::from_millis(100), pace(0.5, None)),
        Duration::from_millis(200)
    );
}

#[test]
fn pause_longer_than_the_idle_limit_is_cut_to_it() {
    assert_eq!(
        pause(Duration::from_secs(30), pace(1.0, Some(2000))),
        Duration::from_secs(2)
    );
}

#[test]
fn pause_shorter_than_the_idle_limit_stays() {
    assert_eq!(
        pause(Duration::from_millis(500), pace(1.0, Some(2000))),
        Duration::from_millis(500)
    );
}

#[test]
fn pause_is_cut_to_the_idle_limit_before_the_speed_divides_it() {
    assert_eq!(
        pause(Duration::from_secs(30), pace(2.0, Some(2000))),
        Duration::from_secs(1)
    );
}

#[test]
fn play_writes_the_output_in_order() {
    let (written, _) = played(
        vec![output(0, "a"), output(10, "\u{3042}"), output(20, "\r\n")],
        Pace::default(),
    );
    assert_eq!(written, "a\u{3042}\r\n".as_bytes());
}

#[test]
fn play_writes_nothing_for_input_marker_and_resize_events() {
    let (written, _) = played(
        vec![
            at(0, Kind::Input("x".into())),
            at(0, Kind::Marker("m".into())),
            at(
                0,
                Kind::Resize {
                    cols: 100,
                    lines: 50,
                },
            ),
        ],
        Pace::default(),
    );
    assert_eq!(written, b"");
}

#[test]
fn play_waits_the_gap_before_each_event() {
    let (_, sleeps) = played(vec![output(300, "a"), output(1300, "b")], Pace::default());
    assert_eq!(sleeps, [Duration::from_millis(300), Duration::from_secs(1)]);
}

#[test]
fn play_does_not_wait_between_events_at_the_same_time() {
    let (_, sleeps) = played(vec![output(0, "a"), output(0, "b")], Pace::default());
    assert_eq!(sleeps, Vec::<Duration>::new());
}

#[test]
fn play_counts_the_gaps_of_events_it_does_not_write() {
    let (_, sleeps) = played(
        vec![at(400, Kind::Marker(String::new())), output(1000, "b")],
        Pace::default(),
    );
    assert_eq!(
        sleeps,
        [Duration::from_millis(400), Duration::from_millis(600)]
    );
}

#[test]
fn play_divides_the_gaps_by_the_speed() {
    let (_, sleeps) = played(vec![output(400, "a")], pace(4.0, None));
    assert_eq!(sleeps, [Duration::from_millis(100)]);
}

#[test]
fn play_cuts_the_gaps_to_the_idle_limit() {
    let (_, sleeps) = played(vec![output(9000, "a")], pace(1.0, Some(500)));
    assert_eq!(sleeps, [Duration::from_millis(500)]);
}

#[test]
fn play_reports_a_failed_write() {
    assert!(
        play(
            &recording(vec![output(0, "a")]),
            Pace::default(),
            Broken,
            |_| {}
        )
        .is_err()
    );
}
