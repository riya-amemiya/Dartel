use std::io::{self, Write};
use std::time::Duration;

use crate::reader::{Kind, Recording};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace {
    pub speed: f64,
    pub idle: Option<Duration>,
}

impl Default for Pace {
    fn default() -> Pace {
        Pace {
            speed: 1.0,
            idle: None,
        }
    }
}

#[must_use]
pub fn pause(gap: Duration, pace: Pace) -> Duration {
    pace.idle
        .map_or(gap, |idle| gap.min(idle))
        .div_f64(pace.speed)
}

pub fn play(
    recording: &Recording,
    pace: Pace,
    mut output: impl Write,
    mut sleep: impl FnMut(Duration),
) -> io::Result<()> {
    let mut previous = Duration::ZERO;
    for event in &recording.events {
        let wait = pause(event.time.saturating_sub(previous), pace);
        if !wait.is_zero() {
            sleep(wait);
        }
        previous = event.time;
        if let Kind::Output(text) = &event.kind {
            output.write_all(text.as_bytes())?;
            output.flush()?;
        }
    }
    Ok(())
}
