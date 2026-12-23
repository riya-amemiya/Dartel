use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::mem;
use std::os::unix::fs::{DirBuilderExt, FileExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;

use dartel_term::{Line, Mark, Modes, Replay, Term};
use dartel_vt::Parser;

const CHUNK: usize = 1 << 20;
const BLOCK: usize = 1 << 18;
const LIMIT: u64 = 1 << 24;
const GAP: &str = "[dartel: lines after the first 16 MiB left out]\n";

static CREATED: AtomicU64 = AtomicU64::new(0);

#[derive(Default)]
enum State {
    #[default]
    Opening,
    Open(Arc<File>, u64),
    Failed(String),
}

#[derive(Default)]
struct Shelf {
    state: Mutex<State>,
    moved: Condvar,
}

struct Spool {
    shelf: Arc<Shelf>,
    chunks: Sender<Vec<u8>>,
    spares: Receiver<Vec<u8>>,
    sent: u64,
}

struct Stored {
    shelf: Arc<Shelf>,
    length: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Running,
    Ended,
    Cut,
}

struct Log {
    base: Replay,
    sizes: Vec<(u64, [usize; 2])>,
    size: [usize; 2],
    spool: Option<Spool>,
    buffer: Vec<u8>,
    stage: Stage,
}

struct Record {
    base: Replay,
    sizes: Vec<(u64, [usize; 2])>,
    stored: Option<Stored>,
    rest: Vec<u8>,
    cut: bool,
}

pub struct Output {
    record: Option<Box<Record>>,
    tail: String,
}

pub struct Keeper {
    directory: Option<PathBuf>,
    limit: u64,
    log: Mutex<Option<Log>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn create(directory: Option<&Path>) -> io::Result<File> {
    let directory = directory.ok_or_else(|| io::Error::other("the home directory is unknown"))?;
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(directory)?;
    let path = directory.join(format!(
        "output-{}-{}",
        process::id(),
        CREATED.fetch_add(1, Ordering::Relaxed)
    ));
    if let Err(error) = fs::remove_file(&path)
        && error.kind() != ErrorKind::NotFound
    {
        return Err(error);
    }
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)?;
    fs::remove_file(&path)?;
    Ok(file)
}

fn store(
    directory: Option<&Path>,
    chunks: Receiver<Vec<u8>>,
    spares: &SyncSender<Vec<u8>>,
    shelf: &Arc<Shelf>,
) {
    let stored = create(directory).and_then(|file| {
        let file = Arc::new(file);
        shelf.set(State::Open(Arc::clone(&file), 0));
        chunks
            .into_iter()
            .take_while(|_| Arc::strong_count(shelf) > 1)
            .try_fold(0, |written, mut chunk| {
                file.write_all_at(&chunk, written)?;
                let written = written + chunk.len() as u64;
                shelf.set(State::Open(Arc::clone(&file), written));
                chunk.clear();
                let _ = spares.try_send(chunk);
                Ok(written)
            })
    });
    if let Err(error) = stored {
        shelf.set(State::Failed(error.to_string()));
    }
}

impl Shelf {
    fn set(&self, state: State) {
        *lock(&self.state) = state;
        self.moved.notify_all();
    }
}

impl Spool {
    fn start(directory: Option<PathBuf>) -> Spool {
        let shelf = Arc::new(Shelf::default());
        let (chunks, pending) = mpsc::channel();
        let (emptied, spares) = mpsc::sync_channel(1);
        let spawned = thread::Builder::new().name("dartel-output".into()).spawn({
            let shelf = Arc::clone(&shelf);
            move || store(directory.as_deref(), pending, &emptied, &shelf)
        });
        if let Err(error) = spawned {
            shelf.set(State::Failed(error.to_string()));
        }
        Spool {
            shelf,
            chunks,
            spares,
            sent: 0,
        }
    }

    fn stored(&self) -> Stored {
        Stored {
            shelf: Arc::clone(&self.shelf),
            length: self.sent,
        }
    }
}

impl Stored {
    fn wait(&self) -> Result<Arc<File>, String> {
        let mut state = lock(&self.shelf.state);
        loop {
            match &*state {
                State::Open(file, written) if *written >= self.length => {
                    return Ok(Arc::clone(file));
                }
                State::Failed(error) => return Err(error.clone()),
                State::Opening | State::Open(..) => {}
            }
            state = self
                .shelf
                .moved
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

impl Log {
    fn new(base: Replay, term: &Term) -> Log {
        Log {
            base,
            sizes: Vec::new(),
            size: [term.lines(), term.cols()],
            spool: None,
            buffer: Vec::new(),
            stage: Stage::Running,
        }
    }

    fn length(&self) -> u64 {
        self.spool.as_ref().map_or(0, |spool| spool.sent) + self.buffer.len() as u64
    }

    fn push(&mut self, term: &Term, bytes: &[u8]) {
        let size = [term.lines(), term.cols()];
        if size != self.size {
            self.size = size;
            self.sizes.push((self.length(), size));
        }
        self.buffer.extend_from_slice(bytes);
    }

    fn flush(&mut self, directory: Option<&PathBuf>) {
        let spool = self
            .spool
            .get_or_insert_with(|| Spool::start(directory.cloned()));
        let spare = spool.spares.try_recv().unwrap_or_default();
        spool.sent += self.buffer.len() as u64;
        let _ = spool.chunks.send(mem::replace(&mut self.buffer, spare));
    }

    fn record(&self) -> Record {
        Record {
            base: self.base.clone(),
            sizes: self.sizes.clone(),
            stored: self.spool.as_ref().map(Spool::stored),
            rest: self.buffer.clone(),
            cut: self.stage == Stage::Cut,
        }
    }
}

impl Record {
    fn advance(&mut self, offset: u64, bytes: &[u8], text: &mut Vec<u8>) {
        let mut start = 0;
        for &(at, [lines, cols]) in &self.sizes {
            if let Some(end) = at
                .checked_sub(offset)
                .and_then(|end| usize::try_from(end).ok())
                .filter(|&end| end < bytes.len())
            {
                self.base.advance(&bytes[start..end], text);
                self.base.resize(lines, cols);
                start = end;
            }
        }
        self.base.advance(&bytes[start..], text);
    }

    fn write(mut self, text: &mut Vec<u8>, out: &mut impl Write) -> io::Result<()> {
        let mut offset = 0;
        if let Some(stored) = self.stored.take() {
            let file = stored.wait().map_err(io::Error::other)?;
            let mut block = vec![0; BLOCK];
            while offset < stored.length {
                let length = BLOCK.min(usize::try_from(stored.length - offset).unwrap_or(BLOCK));
                file.read_exact_at(&mut block[..length], offset)?;
                self.advance(offset, &block[..length], text);
                out.write_all(text)?;
                text.clear();
                offset += length as u64;
            }
        }
        let rest = mem::take(&mut self.rest);
        self.advance(offset, &rest, text);
        self.base.finish(self.cut, text);
        Ok(())
    }
}

impl Output {
    pub fn wait(&self) -> Result<(), String> {
        match self
            .record
            .as_ref()
            .and_then(|record| record.stored.as_ref())
        {
            Some(stored) => stored.wait().map(drop),
            None => Ok(()),
        }
    }

    pub fn write(self, out: &mut impl Write) -> io::Result<()> {
        let mut text = Vec::new();
        if let Some(record) = self.record {
            record.write(&mut text, out)?;
        }
        text.extend_from_slice(self.tail.as_bytes());
        text.truncate(text.trim_ascii_end().len());
        if !text.is_empty() {
            text.push(b'\n');
        }
        out.write_all(&text)
    }
}

impl Keeper {
    pub fn new(directory: Option<PathBuf>) -> Keeper {
        Keeper {
            directory,
            limit: LIMIT,
            log: Mutex::new(None),
        }
    }

    pub fn keep(&self, term: &mut Term, on: bool) {
        term.follow_output(on);
        if !on {
            *lock(&self.log) = None;
        }
    }

    pub fn collect(&self, term: &mut Term, parser: &Parser, bytes: &[u8]) {
        let mut current = lock(&self.log);
        let mark = term.take_mark();
        if let Some(log) = current.as_mut().filter(|log| log.stage == Stage::Running) {
            log.push(term, bytes);
            if mark == Some(Mark::End) {
                log.stage = Stage::Ended;
            } else if mark.is_none() && log.length() >= self.limit {
                log.flush(self.directory.as_ref());
                log.stage = Stage::Cut;
                term.cut_output();
            } else if log.buffer.len() >= CHUNK {
                log.flush(self.directory.as_ref());
            }
        }
        match mark {
            Some(Mark::Start) => *current = Some(Log::new(term.replay(parser, false), term)),
            Some(Mark::Clear) => {
                *current = current
                    .take()
                    .filter(|log| log.stage != Stage::Ended)
                    .map(|_| Log::new(term.replay(parser, true), term));
            }
            Some(Mark::Reset) => *current = None,
            Some(Mark::End) | None => {}
        }
    }

    pub fn read(&self, term: &mut Term) -> Option<Output> {
        term.rewrap();
        if let Some(span) = term.last_output() {
            return Some(Output {
                record: None,
                tail: term.text(span),
            });
        }
        if term.modes().contains(Modes::ALTERNATE) || term.grid().rows().any(Line::is_output) {
            return None;
        }
        let record = lock(&self.log).as_ref().map(Log::record)?;
        let tail = if record.cut {
            let (joined, tail) = term.output_after_cut();
            [if joined { "" } else { GAP }, &tail].concat()
        } else {
            String::new()
        };
        Some(Output {
            record: Some(Box::new(record)),
            tail,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::os::unix::fs::MetadataExt;
    use std::time::{Duration, Instant};

    use super::*;

    const COMMAND: &str = "\x1b]133;A\x07$ \x1b]133;B\x07run\r\n\x1b]133;C\x07";
    const PROMPT: &str = "\x1b]133;D;0\x07\x1b]133;A\x07$ \x1b]133;B\x07";
    const LONG: usize = 100_000;

    struct Tab {
        keeper: Keeper,
        term: Term,
        parser: Parser,
    }

    impl Tab {
        fn new(directory: Option<PathBuf>) -> Tab {
            Tab::limited(directory, LIMIT)
        }

        fn limited(directory: Option<PathBuf>, limit: u64) -> Tab {
            let keeper = Keeper {
                limit,
                ..Keeper::new(directory)
            };
            let mut term = Term::new(3, 20, 4);
            keeper.keep(&mut term, true);
            Tab {
                keeper,
                term,
                parser: Parser::new(),
            }
        }

        fn feed(&mut self, input: &str) {
            for piece in input.as_bytes().chunks(1 << 12) {
                let mut index = 0;
                while index < piece.len() {
                    let start = index;
                    index += self
                        .parser
                        .advance_until_paused(&mut self.term, &piece[start..]);
                    self.keeper
                        .collect(&mut self.term, &self.parser, &piece[start..index]);
                }
            }
        }

        fn output(&mut self) -> Option<Output> {
            self.keeper.read(&mut self.term)
        }

        fn text(&mut self) -> String {
            let mut bytes = Vec::new();
            self.output().unwrap().write(&mut bytes).unwrap();
            String::from_utf8(bytes).unwrap()
        }

        fn file(&self) -> Option<Arc<File>> {
            let stored = lock(&self.keeper.log)
                .as_ref()
                .and_then(|log| log.spool.as_ref().map(Spool::stored))?;
            Some(stored.wait().unwrap())
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let path = env::temp_dir().join(format!("dartel-output-{}-{name}", process::id()));
        fs::remove_dir_all(&path).ok();
        path
    }

    fn lines(word: &str, count: usize, end: &str) -> String {
        (1..=count)
            .map(|line| format!("{word} {line:06}{end}"))
            .collect::<Vec<_>>()
            .concat()
    }

    fn command(word: &str, count: usize) -> String {
        [COMMAND, &lines(word, count, "\r\n")].concat()
    }

    #[test]
    fn long_output_is_read_from_its_first_line() {
        let directory = scratch("long");
        let mut tab = Tab::new(Some(directory.clone()));
        tab.feed(&command("line", LONG));
        assert!(tab.file().is_some());
        assert_eq!(tab.text(), lines("line", LONG, "\n"));
        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn output_ends_at_the_prompt_that_follows_it() {
        let mut tab = Tab::new(None);
        tab.feed(&[&command("line", 100), PROMPT, &"\r\n".repeat(20)].concat());
        assert_eq!(tab.text(), lines("line", 100, "\n"));
    }

    #[test]
    fn output_that_the_scrollback_holds_is_read_from_there() {
        let mut tab = Tab::new(None);
        tab.feed(&command("line", 3));
        let output = tab.output().unwrap();
        assert!(output.record.is_none());
        assert_eq!(output.tail, lines("line", 3, "\n"));
    }

    #[test]
    fn output_shorter_than_a_chunk_opens_no_file() {
        let directory = scratch("short");
        let mut tab = Tab::new(Some(directory.clone()));
        tab.feed(&command("line", 100));
        assert_eq!(tab.text(), lines("line", 100, "\n"));
        assert!(tab.file().is_none());
        assert!(!directory.exists());
    }

    #[test]
    fn file_is_private_to_the_user_and_has_no_name() {
        let directory = scratch("private");
        let mut tab = Tab::new(Some(directory.clone()));
        tab.feed(&command("line", LONG));
        let metadata = tab.file().unwrap().metadata().unwrap();
        assert_eq!(metadata.mode() & 0o777, 0o600);
        assert_eq!(metadata.nlink(), 0);
        assert_eq!(fs::read_dir(&directory).unwrap().count(), 0);
        assert_eq!(directory.metadata().unwrap().mode() & 0o777, 0o700);
        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn file_is_closed_once_keeping_is_turned_off() {
        let directory = scratch("closed");
        let mut tab = Tab::new(Some(directory.clone()));
        tab.feed(&command("line", LONG));
        let file = Arc::downgrade(&tab.file().unwrap());
        tab.keeper.keep(&mut tab.term, false);
        let deadline = Instant::now() + Duration::from_secs(30);
        while file.strong_count() > 0 {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        assert!(tab.output().is_none());
        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn next_command_replaces_the_output() {
        let mut tab = Tab::new(None);
        tab.feed(&command("first", 100));
        tab.feed(&command("second", 100));
        assert_eq!(tab.text(), lines("second", 100, "\n"));
    }

    #[test]
    fn next_command_drops_the_file_at_its_start() {
        let directory = scratch("start");
        let mut tab = Tab::new(Some(directory.clone()));
        tab.feed(&command("line", LONG));
        tab.feed(COMMAND);
        assert!(tab.file().is_none());
        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn full_reset_drops_the_output() {
        let mut tab = Tab::new(None);
        tab.feed(&[&command("line", 100), "\x1bc"].concat());
        assert!(tab.output().is_none());
    }

    #[test]
    fn erasing_the_scrollback_drops_the_output_before_it() {
        let mut tab = Tab::new(None);
        tab.feed(&command("line", 100));
        tab.feed("\x1b[H\x1b[2J\x1b[3J");
        tab.feed(&lines("after", 100, "\r\n"));
        assert_eq!(tab.text(), lines("after", 100, "\n"));
    }

    #[test]
    fn output_is_absent_on_the_alternate_screen() {
        let mut tab = Tab::new(None);
        tab.feed(&[&command("line", 100), "\x1b[?1049h"].concat());
        assert!(tab.output().is_none());
    }

    #[test]
    fn output_is_absent_before_the_first_command() {
        let mut tab = Tab::new(None);
        tab.feed(&lines("line", 100, "\r\n"));
        assert!(tab.output().is_none());
    }

    #[test]
    fn size_that_changes_during_the_output_is_followed() {
        let directory = scratch("resized");
        let mut tab = Tab::new(Some(directory.clone()));
        tab.feed(&command("line", LONG));
        tab.term.resize(3, 40);
        tab.feed(&["\x1b[30Gwide\r\n", &lines("after", 100, "\r\n")].concat());
        assert_eq!(
            tab.text(),
            [
                &lines("line", LONG, "\n"),
                &" ".repeat(29),
                "wide\n",
                &lines("after", 100, "\n")
            ]
            .concat()
        );
        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn end_of_an_output_past_the_limit_comes_from_the_scrollback() {
        let directory = scratch("joined");
        let mut tab = Tab::limited(Some(directory.clone()), 1 << 10);
        tab.feed(&command("line", 100));
        tab.feed("last\r\n");
        assert_eq!(tab.text(), [&lines("line", 100, "\n"), "last\n"].concat());
        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn lines_that_neither_the_file_nor_the_scrollback_holds_are_named_as_missing() {
        let directory = scratch("gap");
        let mut tab = Tab::limited(Some(directory.clone()), 1 << 10);
        tab.feed(&command("line", 2000));
        let text = tab.text();
        let (head, tail) = text.split_once(GAP).unwrap();
        assert!(lines("line", 2000, "\n").starts_with(head));
        assert!(head.len() > 1 << 10);
        assert_eq!(
            tail,
            "line 001995\nline 001996\nline 001997\nline 001998\nline 001999\nline 002000\n"
        );
        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn directory_that_cannot_be_made_fails_the_read_with_the_reason() {
        let directory = scratch("blocked");
        fs::write(&directory, b"").unwrap();
        let mut tab = Tab::new(Some(directory.join("state")));
        tab.feed(&command("line", LONG));
        let error = tab.output().unwrap().wait().unwrap_err();
        assert!(error.contains("Not a directory"), "{error}");
        fs::remove_file(&directory).unwrap();
    }

    #[test]
    fn unknown_home_directory_fails_the_read_with_the_reason() {
        let mut tab = Tab::new(None);
        tab.feed(&command("line", LONG));
        assert_eq!(
            tab.output().unwrap().wait(),
            Err("the home directory is unknown".to_owned())
        );
    }
}
