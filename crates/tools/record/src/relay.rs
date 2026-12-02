use std::io::{self, Read, Write};
use std::panic;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Instant;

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

struct Shared<'a, F> {
    cast: Mutex<&'a mut Cast<F>>,
    done: AtomicBool,
    start: Instant,
}

impl<'a, F: Write> Shared<'a, F> {
    fn cast(&self) -> MutexGuard<'_, &'a mut Cast<F>> {
        self.cast.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn forward<F: Write>(
    shared: &Shared<'_, F>,
    mut keys: impl FnMut(&mut [u8]) -> io::Result<usize>,
    mut input: impl Write,
    mut size: impl FnMut() -> io::Result<Size>,
    mut resize: impl FnMut(Size) -> io::Result<()>,
    mut known: Size,
) -> io::Result<()> {
    let mut buffer = [0; 4096];
    while !shared.done.load(Ordering::Acquire) {
        let count = keys(&mut buffer)?;
        let now = size()?;
        if now != known {
            resize(now)?;
            if (now.cols, now.lines) != (known.cols, known.lines) {
                shared
                    .cast()
                    .resize(shared.start.elapsed(), now.cols, now.lines)?;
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
    shared: &Shared<'_, F>,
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
        shared
            .cast()
            .output(shared.start.elapsed(), &buffer[..count])?;
    }
}

pub fn relay<K, D, Z, R, W, S, F>(
    outer: Outer<K, D, Z>,
    inner: Inner<R, W, S>,
    cast: &mut Cast<F>,
    start: Instant,
) -> io::Result<()>
where
    K: FnMut(&mut [u8]) -> io::Result<usize> + Send,
    D: Write,
    Z: FnMut() -> io::Result<Size> + Send,
    R: Read,
    W: Write + Send,
    S: FnMut(Size) -> io::Result<()> + Send,
    F: Write + Send,
{
    let Outer {
        keys,
        mut display,
        size,
        known,
    } = outer;
    let Inner {
        mut output,
        input,
        resize,
    } = inner;
    let shared = Shared {
        cast: Mutex::new(cast),
        done: AtomicBool::new(false),
        start,
    };
    thread::scope(|scope| {
        let forwarding = thread::Builder::new()
            .name("dartel-record-keys".into())
            .spawn_scoped(scope, || forward(&shared, keys, input, size, resize, known))?;
        let copied = copy(&shared, &mut output, &mut display);
        shared.done.store(true, Ordering::Release);
        let forwarded = forwarding
            .join()
            .unwrap_or_else(|payload| panic::resume_unwind(payload));
        copied.and(forwarded)
    })
}
