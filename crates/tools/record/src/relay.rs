use std::io::{self, Read, Write};
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use dartel_pty::Size;
use rustix::io::Errno;

use crate::cast::Cast;

const BUFFER: usize = 1 << 16;

pub struct Outer<K, D, Z> {
    pub keys: K,
    pub display: D,
    pub size: Z,
    pub known: Size,
}

pub struct Inner<R, W, S> {
    pub output: R,
    pub input: W,
    pub resize: S,
}

struct Shared<F> {
    cast: Mutex<Option<Cast<F>>>,
    done: AtomicBool,
    start: Instant,
}

impl<F: Write> Shared<F> {
    fn cast(&self) -> MutexGuard<'_, Option<Cast<F>>> {
        self.cast.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(
        &self,
        event: impl FnOnce(&mut Cast<F>, Duration) -> io::Result<()>,
    ) -> io::Result<()> {
        self.cast()
            .as_mut()
            .map_or(Ok(()), |cast| event(cast, self.start.elapsed()))
    }
}

fn forward<F: Write>(
    shared: &Shared<F>,
    keys: &mut impl FnMut(&mut [u8]) -> io::Result<usize>,
    input: &mut impl Write,
    size: &mut impl FnMut() -> io::Result<Size>,
    resize: &mut impl FnMut(Size) -> io::Result<()>,
    mut known: Size,
) -> io::Result<()> {
    let mut buffer = [0; 4096];
    while !shared.done.load(Ordering::Acquire) {
        let count = keys(&mut buffer)?;
        let now = size()?;
        if now != known {
            resize(now)?;
            if (now.cols, now.lines) != (known.cols, known.lines) {
                shared.write(|cast, time| cast.resize(time, now.cols, now.lines))?;
            }
            known = now;
        }
        if count > 0
            && input
                .write_all(&buffer[..count])
                .and_then(|()| input.flush())
                .is_err()
        {
            return Ok(());
        }
    }
    Ok(())
}

fn copy<F: Write>(
    shared: &Shared<F>,
    output: &mut impl Read,
    display: &mut impl Write,
) -> io::Result<()> {
    let mut buffer = vec![0; BUFFER];
    loop {
        let count = match output.read(&mut buffer) {
            Ok(0) => return Ok(()),
            Ok(count) => count,
            Err(error) if error.raw_os_error() == Some(Errno::IO.raw_os_error()) => return Ok(()),
            Err(error) => return Err(error),
        };
        display.write_all(&buffer[..count])?;
        display.flush()?;
        shared.write(|cast, time| cast.output(time, &buffer[..count]))?;
    }
}

pub fn relay<K, D, Z, R, W, S, F>(
    outer: Outer<K, D, Z>,
    inner: Inner<R, W, S>,
    cast: Cast<F>,
    start: Instant,
) -> io::Result<Cast<F>>
where
    K: FnMut(&mut [u8]) -> io::Result<usize> + Send + 'static,
    D: Write,
    Z: FnMut() -> io::Result<Size> + Send + 'static,
    R: Read,
    W: Write + Send + 'static,
    S: FnMut(Size) -> io::Result<()> + Send + 'static,
    F: Write + Send + 'static,
{
    let Outer {
        mut keys,
        mut display,
        mut size,
        known,
    } = outer;
    let Inner {
        mut output,
        mut input,
        mut resize,
    } = inner;
    let shared = Arc::new(Shared {
        cast: Mutex::new(Some(cast)),
        done: AtomicBool::new(false),
        start,
    });
    let (ended, forwarded) = mpsc::channel();
    thread::Builder::new()
        .name("dartel-record-keys".into())
        .spawn({
            let shared = Arc::clone(&shared);
            move || {
                let outcome = panic::catch_unwind(AssertUnwindSafe(|| {
                    forward(
                        &shared,
                        &mut keys,
                        &mut input,
                        &mut size,
                        &mut resize,
                        known,
                    )
                }));
                ended.send(outcome).ok();
            }
        })?;
    let copied = copy(&shared, &mut output, &mut display);
    shared.done.store(true, Ordering::Release);
    let cast = shared.cast().take();
    copied?;
    if let Ok(outcome) = forwarded.try_recv() {
        outcome.unwrap_or_else(|payload| panic::resume_unwind(payload))?;
    }
    cast.ok_or_else(|| io::ErrorKind::BrokenPipe.into())
}
