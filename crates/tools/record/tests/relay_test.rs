#![cfg(unix)]

use std::collections::VecDeque;
use std::env;
use std::ffi::OsString;
use std::io::{self, Cursor, Read, Write};
use std::process;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use dartel_pty::{HELPER, Pty, Size, Starter, start};
use dartel_record::{Cast, Header, Inner, Outer, relay};
use rustix::io::Errno;

const SIZE: Size = Size {
    lines: 24,
    cols: 80,
    width: 800,
    height: 480,
};

const BIG: Size = Size {
    lines: 40,
    cols: 132,
    width: 1320,
    height: 800,
};

struct Gate(Receiver<()>);

impl Read for Gate {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        while self.0.recv().is_ok() {}
        Ok(0)
    }
}

struct Failing {
    _held: Sender<()>,
}

impl Write for Failing {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::other("closed"))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct Broken;

impl Read for Broken {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::other("broken"))
    }
}

impl Write for Broken {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::other("broken"))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct Hangup;

impl Read for Hangup {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(Errno::IO.into())
    }
}

struct Full(usize);

impl Write for Full {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.0 < bytes.len() {
            return Err(io::Error::other("full"));
        }
        self.0 -= bytes.len();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn header() -> Header {
    Header {
        width: SIZE.cols,
        height: SIZE.lines,
        timestamp: 0,
        env: Vec::new(),
    }
}

fn starter() -> Starter {
    Starter::new(
        "/bin/sh",
        [
            OsString::from("-c"),
            "exec \"$0\" --exact starts_the_program_of_another_test -- \"$@\" >/dev/null".into(),
            env::current_exe().unwrap().into_os_string(),
            HELPER.into(),
        ],
    )
}

fn shell(script: &str) -> Pty {
    let mut program = starter().command("/bin/sh");
    program.command.arg("-c").arg(script);
    Pty::spawn(&program, SIZE).unwrap()
}

fn keys(pressed: &[&[u8]]) -> impl FnMut(&mut [u8]) -> io::Result<usize> + Send + use<> {
    let mut pressed: VecDeque<Vec<u8>> = pressed.iter().map(|key| key.to_vec()).collect();
    move |buffer| {
        let Some(key) = pressed.pop_front() else {
            thread::sleep(Duration::from_millis(10));
            return Ok(0);
        };
        buffer[..key.len()].copy_from_slice(&key);
        Ok(key.len())
    }
}

fn idle() -> impl FnMut(&mut [u8]) -> io::Result<usize> + Send {
    keys(&[])
}

struct Run {
    display: String,
    cast: String,
    resizes: Vec<Size>,
}

fn run(script: &str, pressed: &[&[u8]], now: Size) -> Run {
    let pty = shell(script);
    let window = pty.writer().unwrap();
    let resizes = Arc::new(Mutex::new(Vec::new()));
    let mut display = Vec::new();
    let cast = relay(
        Outer {
            keys: keys(pressed),
            display: &mut display,
            size: move || Ok(now),
            known: SIZE,
        },
        Inner {
            output: pty.reader().unwrap(),
            input: pty.writer().unwrap(),
            resize: {
                let resizes = Arc::clone(&resizes);
                move |size: Size| {
                    resizes.lock().unwrap().push(size);
                    size.apply(&window)
                }
            },
        },
        Cast::new(Vec::new(), &header()).unwrap(),
        Instant::now(),
    )
    .unwrap();
    Run {
        display: String::from_utf8(display).unwrap(),
        cast: String::from_utf8(cast.finish(Duration::ZERO).unwrap()).unwrap(),
        resizes: resizes.lock().unwrap().clone(),
    }
}

fn fake<R: Read, W: Write + Send + 'static>(
    keys: impl FnMut(&mut [u8]) -> io::Result<usize> + Send + 'static,
    size: impl FnMut() -> io::Result<Size> + Send + 'static,
    output: R,
    input: W,
    resize: impl FnMut(Size) -> io::Result<()> + Send + 'static,
) -> io::Result<Cast<Vec<u8>>> {
    relay(
        Outer {
            keys,
            display: Vec::new(),
            size,
            known: SIZE,
        },
        Inner {
            output,
            input,
            resize,
        },
        Cast::new(Vec::new(), &header()).unwrap(),
        Instant::now(),
    )
}

#[test]
fn starts_the_program_of_another_test() {
    if env::args_os()
        .next_back()
        .is_some_and(|last| last == HELPER)
    {
        process::exit(start().into());
    }
}

#[test]
fn output_of_the_inner_terminal_reaches_the_display() {
    assert!(run("printf hello", &[], SIZE).display.contains("hello"));
}

#[test]
fn output_of_the_inner_terminal_is_recorded() {
    assert!(
        run("printf hello", &[], SIZE)
            .cast
            .contains(", \"o\", \"hello\"]\n")
    );
}

#[test]
fn keys_reach_the_inner_terminal() {
    let run = run("read line; printf 'got %s.' \"$line\"", &[b"ping\r"], SIZE);
    assert!(run.display.contains("got ping."));
}

#[test]
fn new_size_reaches_the_inner_terminal_before_the_next_key() {
    let run = run("read line; stty size", &[b"\r"], BIG);
    assert!(run.display.contains("40 132"));
}

#[test]
fn new_size_is_recorded_as_a_resize_event() {
    let run = run("read line", &[b"\r"], BIG);
    assert!(run.cast.contains(", \"r\", \"132x40\"]\n"));
}

#[test]
fn new_size_resizes_the_inner_terminal_once() {
    assert_eq!(run("read line", &[b"\r"], BIG).resizes, [BIG]);
}

#[test]
fn new_pixel_size_resizes_the_inner_terminal() {
    let pixels = Size { width: 960, ..SIZE };
    assert_eq!(run("read line", &[b"\r"], pixels).resizes, [pixels]);
}

#[test]
fn new_pixel_size_with_the_same_cells_records_no_resize_event() {
    let pixels = Size { width: 960, ..SIZE };
    assert!(!run("read line", &[b"\r"], pixels).cast.contains("\"r\""));
}

#[test]
fn same_size_does_not_resize_the_inner_terminal() {
    assert_eq!(run("read line", &[b"\r"], SIZE).resizes, Vec::<Size>::new());
}

#[test]
fn end_of_the_inner_output_ends_the_relay() {
    assert!(
        fake(
            idle(),
            || Ok(SIZE),
            Cursor::new(b"done"),
            io::sink(),
            |_| Ok(())
        )
        .is_ok()
    );
}

#[test]
fn end_of_the_inner_output_ends_the_relay_while_it_waits_for_a_key() {
    let (_held, gate) = mpsc::channel::<()>();
    let keys = move |_: &mut [u8]| {
        gate.recv().ok();
        Ok(0)
    };
    assert!(
        fake(
            keys,
            || Ok(SIZE),
            Cursor::new(b"done"),
            io::sink(),
            |_| Ok(())
        )
        .is_ok()
    );
}

#[test]
fn hangup_of_the_inner_terminal_ends_the_relay() {
    assert!(fake(idle(), || Ok(SIZE), Hangup, io::sink(), |_| Ok(())).is_ok());
}

#[test]
fn failed_read_of_the_inner_output_is_reported() {
    assert!(fake(idle(), || Ok(SIZE), Broken, io::sink(), |_| Ok(())).is_err());
}

#[test]
fn failed_write_to_the_display_is_reported() {
    let outcome = relay(
        Outer {
            keys: idle(),
            display: Broken,
            size: || Ok(SIZE),
            known: SIZE,
        },
        Inner {
            output: Cursor::new(b"x"),
            input: io::sink(),
            resize: |_| Ok(()),
        },
        Cast::new(Vec::new(), &header()).unwrap(),
        Instant::now(),
    );
    assert!(outcome.is_err());
}

#[test]
fn failed_write_to_the_recording_is_reported() {
    let outcome = relay(
        Outer {
            keys: idle(),
            display: Vec::new(),
            size: || Ok(SIZE),
            known: SIZE,
        },
        Inner {
            output: Cursor::new(vec![b'x'; 512]),
            input: io::sink(),
            resize: |_| Ok(()),
        },
        Cast::new(Full(256), &header()).unwrap(),
        Instant::now(),
    );
    assert!(outcome.is_err());
}

#[test]
fn failed_read_of_the_keys_is_reported() {
    let (opened, gate) = mpsc::channel();
    let keys = move |_: &mut [u8]| {
        let _held = &opened;
        Err(io::Error::other("no keys"))
    };
    assert!(fake(keys, || Ok(SIZE), Gate(gate), io::sink(), |_| Ok(())).is_err());
}

#[test]
#[should_panic(expected = "no keys")]
fn panic_while_reading_the_keys_reaches_the_caller() {
    let (opened, gate) = mpsc::channel();
    let keys = move |_: &mut [u8]| {
        let _held = &opened;
        panic!("no keys")
    };
    let _ = fake(keys, || Ok(SIZE), Gate(gate), io::sink(), |_| Ok(()));
}

#[test]
fn failed_size_query_is_reported() {
    let (opened, gate) = mpsc::channel();
    let size = move || {
        let _held = &opened;
        Err(io::Error::other("no size"))
    };
    assert!(fake(idle(), size, Gate(gate), io::sink(), |_| Ok(())).is_err());
}

#[test]
fn failed_resize_is_reported() {
    let (opened, gate) = mpsc::channel();
    let resize = move |_| {
        let _held = &opened;
        Err(io::Error::other("no resize"))
    };
    assert!(fake(idle(), || Ok(BIG), Gate(gate), io::sink(), resize).is_err());
}

#[test]
fn failed_write_to_the_inner_terminal_ends_the_forwarding_quietly() {
    let (opened, gate) = mpsc::channel();
    let outcome = fake(
        keys(&[b"a", b"b"]),
        || Ok(SIZE),
        Gate(gate),
        Failing { _held: opened },
        |_| Ok(()),
    );
    assert!(outcome.is_ok());
}
