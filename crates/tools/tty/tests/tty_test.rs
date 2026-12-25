#![cfg(unix)]

use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::time::{Duration, Instant};

use dartel_tty::Tty;
use rustix::io::Errno;
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
use rustix::termios::{LocalModes, Termios, tcgetattr, tcgetwinsize, tcsetwinsize};

fn pair() -> (File, File) {
    let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
    grantpt(&master).unwrap();
    unlockpt(&master).unwrap();
    let slave = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(OpenptFlags::NOCTTY.bits() as i32)
        .open(OsStr::from_bytes(
            ptsname(&master, Vec::new()).unwrap().as_bytes(),
        ))
        .unwrap();
    (File::from(master), slave)
}

fn modes(attributes: &Termios) -> String {
    format!(
        "{:?} {:?} {:?} {:?}",
        attributes.input_modes,
        attributes.output_modes,
        attributes.control_modes,
        attributes.local_modes.difference(LocalModes::PENDIN)
    )
}

fn early(tty: &Tty) -> io::Result<()> {
    let _raw = tty.raw()?;
    Err(io::Error::other("early"))?;
    Ok(())
}

#[test]
fn file_that_is_not_a_terminal_is_refused() {
    let error = Tty::new(File::open("/dev/null").unwrap()).unwrap_err();
    assert_eq!(error.raw_os_error(), Some(Errno::NOTTY.raw_os_error()));
}

#[test]
fn pseudo_terminal_is_accepted() {
    let (_master, slave) = pair();
    assert!(Tty::new(slave).is_ok());
}

#[test]
fn raw_mode_turns_off_canonical_input_echo_and_signals() {
    let (_master, slave) = pair();
    let tty = Tty::new(slave.try_clone().unwrap()).unwrap();
    let _raw = tty.raw().unwrap();
    assert!(
        !tcgetattr(&slave)
            .unwrap()
            .local_modes
            .intersects(LocalModes::ICANON | LocalModes::ECHO | LocalModes::ISIG)
    );
}

#[test]
fn dropping_the_guard_restores_the_attributes() {
    let (_master, slave) = pair();
    let before = modes(&tcgetattr(&slave).unwrap());
    let tty = Tty::new(slave.try_clone().unwrap()).unwrap();
    drop(tty.raw().unwrap());
    assert_eq!(modes(&tcgetattr(&slave).unwrap()), before);
}

#[test]
fn early_return_restores_the_attributes() {
    let (_master, slave) = pair();
    let before = modes(&tcgetattr(&slave).unwrap());
    let tty = Tty::new(slave.try_clone().unwrap()).unwrap();
    assert!(early(&tty).is_err());
    assert_eq!(modes(&tcgetattr(&slave).unwrap()), before);
}

#[test]
fn read_without_a_timeout_returns_the_bytes_that_arrived() {
    let (mut master, slave) = pair();
    let tty = Tty::new(slave).unwrap();
    let raw = tty.raw().unwrap();
    master.write_all(b"\x1b[A").unwrap();
    let mut buffer = [0; 16];
    let count = raw.read_timeout(&mut buffer, None).unwrap();
    assert_eq!(&buffer[..count], b"\x1b[A");
}

#[test]
fn read_through_the_reader_returns_the_bytes_that_arrived() {
    let (mut master, slave) = pair();
    let tty = Tty::new(slave).unwrap();
    let raw = tty.raw().unwrap();
    master.write_all(b"q").unwrap();
    let mut buffer = [0; 16];
    let count = (&raw).read(&mut buffer).unwrap();
    assert_eq!(&buffer[..count], b"q");
}

#[test]
fn read_with_a_timeout_returns_the_bytes_that_arrived() {
    let (mut master, slave) = pair();
    let tty = Tty::new(slave).unwrap();
    let raw = tty.raw().unwrap();
    master.write_all(b"x").unwrap();
    let mut buffer = [0; 16];
    let count = raw
        .read_timeout(&mut buffer, Some(Duration::from_secs(5)))
        .unwrap();
    assert_eq!(&buffer[..count], b"x");
}

#[test]
fn read_with_a_timeout_returns_nothing_after_the_timeout() {
    let (_master, slave) = pair();
    let tty = Tty::new(slave).unwrap();
    let raw = tty.raw().unwrap();
    let start = Instant::now();
    let count = raw
        .read_timeout(&mut [0; 16], Some(Duration::from_millis(300)))
        .unwrap();
    assert_eq!(count, 0);
    assert!(start.elapsed() >= Duration::from_millis(250));
}

#[test]
fn read_with_a_zero_timeout_returns_at_once() {
    let (_master, slave) = pair();
    let tty = Tty::new(slave).unwrap();
    let raw = tty.raw().unwrap();
    let start = Instant::now();
    assert_eq!(
        raw.read_timeout(&mut [0; 16], Some(Duration::ZERO))
            .unwrap(),
        0
    );
    assert!(start.elapsed() < Duration::from_millis(100));
}

#[test]
fn file_of_the_keys_returns_the_bytes_that_arrived() {
    let (mut master, slave) = pair();
    let tty = Tty::new(slave).unwrap();
    let raw = tty.raw().unwrap();
    let mut keys = raw.keys(Duration::from_secs(5)).unwrap();
    master.write_all(b"x").unwrap();
    let mut buffer = [0; 16];
    let count = keys.read(&mut buffer).unwrap();
    assert_eq!(&buffer[..count], b"x");
}

#[test]
fn file_of_the_keys_returns_nothing_after_the_tick() {
    let (_master, slave) = pair();
    let tty = Tty::new(slave).unwrap();
    let raw = tty.raw().unwrap();
    let mut keys = raw.keys(Duration::from_millis(300)).unwrap();
    let start = Instant::now();
    assert_eq!(keys.read(&mut [0; 16]).unwrap(), 0);
    assert!(start.elapsed() >= Duration::from_millis(250));
}

#[test]
fn bytes_written_through_the_guard_reach_the_terminal() {
    let (mut master, slave) = pair();
    let tty = Tty::new(slave).unwrap();
    let raw = tty.raw().unwrap();
    (&raw).write_all(b"ab\n").unwrap();
    (&raw).flush().unwrap();
    let mut buffer = [0; 16];
    let count = master.read(&mut buffer).unwrap();
    assert_eq!(&buffer[..count], b"ab\n");
}

#[test]
fn bytes_written_through_the_terminal_reach_the_terminal() {
    let (mut master, slave) = pair();
    let tty = Tty::new(slave).unwrap();
    (&tty).write_all(b"hi").unwrap();
    (&tty).flush().unwrap();
    let mut buffer = [0; 16];
    let count = master.read(&mut buffer).unwrap();
    assert_eq!(&buffer[..count], b"hi");
}

#[test]
fn terminal_lends_the_descriptor_of_its_file() {
    let (master, slave) = pair();
    let mut size = tcgetwinsize(&master).unwrap();
    size.ws_col = 77;
    tcsetwinsize(&master, size).unwrap();
    let tty = Tty::new(slave).unwrap();
    assert_eq!(tcgetwinsize(&tty).unwrap().ws_col, 77);
}
