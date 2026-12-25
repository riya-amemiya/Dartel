#![cfg(unix)]

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::time::{Duration, Instant};

use rustix::io::Errno;
use rustix::termios::{OptionalActions, SpecialCodeIndex, Termios, isatty, tcgetattr, tcsetattr};

const TENTH: Duration = Duration::from_millis(100);
const LONGEST: Duration = Duration::from_millis(25_500);

#[derive(Debug)]
pub struct Tty {
    file: File,
}

pub struct Raw<'a> {
    tty: &'a Tty,
    saved: Termios,
}

fn tenths(left: Duration) -> u8 {
    left.as_millis()
        .div_ceil(TENTH.as_millis())
        .min(u128::from(u8::MAX)) as u8
}

impl Tty {
    pub fn open() -> io::Result<Tty> {
        Tty::new(OpenOptions::new().read(true).write(true).open("/dev/tty")?)
    }

    pub fn new(file: File) -> io::Result<Tty> {
        if isatty(&file) {
            Ok(Tty { file })
        } else {
            Err(Errno::NOTTY.into())
        }
    }

    pub fn raw(&self) -> io::Result<Raw<'_>> {
        let saved = tcgetattr(&self.file)?;
        let mut raw = saved.clone();
        raw.make_raw();
        tcsetattr(&self.file, OptionalActions::Now, &raw)?;
        Ok(Raw { tty: self, saved })
    }
}

impl AsFd for Tty {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.file.as_fd()
    }
}

impl Write for &Tty {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        (&self.file).write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        (&self.file).flush()
    }
}

impl Raw<'_> {
    pub fn read_timeout(&self, buffer: &mut [u8], timeout: Option<Duration>) -> io::Result<usize> {
        match timeout {
            None => self.wait(buffer, 1, 0),
            Some(timeout) => {
                let deadline = Instant::now() + timeout;
                loop {
                    let left = deadline.saturating_duration_since(Instant::now());
                    let count = self.wait(buffer, 0, tenths(left))?;
                    if count > 0 || left <= LONGEST {
                        return Ok(count);
                    }
                }
            }
        }
    }

    pub fn keys(&self, tick: Duration) -> io::Result<File> {
        self.set(0, tenths(tick))?;
        self.tty.file.try_clone()
    }

    fn wait(&self, buffer: &mut [u8], least: u8, time: u8) -> io::Result<usize> {
        self.set(least, time)?;
        (&self.tty.file).read(buffer)
    }

    fn set(&self, least: u8, time: u8) -> io::Result<()> {
        let mut attributes = tcgetattr(&self.tty.file)?;
        if attributes.special_codes[SpecialCodeIndex::VMIN] != least
            || attributes.special_codes[SpecialCodeIndex::VTIME] != time
        {
            attributes.special_codes[SpecialCodeIndex::VMIN] = least;
            attributes.special_codes[SpecialCodeIndex::VTIME] = time;
            tcsetattr(&self.tty.file, OptionalActions::Now, &attributes)?;
        }
        Ok(())
    }
}

impl Read for &Raw<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.read_timeout(buffer, None)
    }
}

impl Write for &Raw<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        (&self.tty.file).write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        (&self.tty.file).flush()
    }
}

impl Drop for Raw<'_> {
    fn drop(&mut self) {
        tcsetattr(&self.tty.file, OptionalActions::Now, &self.saved).ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_time_left_waits_no_tenth() {
        assert_eq!(tenths(Duration::ZERO), 0);
    }

    #[test]
    fn part_of_a_tenth_waits_a_whole_tenth() {
        assert_eq!(tenths(Duration::from_millis(1)), 1);
    }

    #[test]
    fn whole_tenths_wait_as_many_tenths() {
        assert_eq!(tenths(Duration::from_millis(1_200)), 12);
    }

    #[test]
    fn time_past_the_longest_wait_waits_the_longest() {
        assert_eq!(tenths(Duration::from_secs(60)), u8::MAX);
    }
}
