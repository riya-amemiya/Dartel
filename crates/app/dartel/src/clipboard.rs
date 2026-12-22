use std::io::{self, Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use dartel_term::ClipboardQuery;

#[cfg(target_os = "macos")]
const READERS: &[&[&str]] = &[&["pbpaste"]];
#[cfg(not(target_os = "macos"))]
const READERS: &[&[&str]] = &[
    &["wl-paste", "--no-newline"],
    &["xclip", "-selection", "clipboard", "-out"],
];

#[cfg(not(target_os = "macos"))]
const PRIMARY_READERS: &[&[&str]] = &[
    &["wl-paste", "--primary", "--no-newline"],
    &["xclip", "-selection", "primary", "-out"],
];

#[cfg(target_os = "macos")]
const WRITERS: &[&[&str]] = &[&["pbcopy"]];
#[cfg(not(target_os = "macos"))]
const WRITERS: &[&[&str]] = &[&["wl-copy"], &["xclip", "-selection", "clipboard", "-in"]];

#[cfg(not(target_os = "macos"))]
const PRIMARY_WRITERS: &[&[&str]] = &[
    &["wl-copy", "--primary"],
    &["xclip", "-selection", "primary", "-in"],
];

#[cfg(target_os = "macos")]
const ENVIRONMENT: &[(&str, &str)] = &[("LC_ALL", "en_US.UTF-8")];
#[cfg(not(target_os = "macos"))]
const ENVIRONMENT: &[(&str, &str)] = &[];

pub const LIMIT: Duration = Duration::from_secs(5);
const TICK: Duration = Duration::from_millis(1);

pub type Done = Box<dyn FnOnce(Option<String>) + Send>;

pub enum Job {
    Write(String),
    #[cfg(not(target_os = "macos"))]
    Select(String),
    Query(ClipboardQuery, Sender<Vec<u8>>),
    Read(Instant, Done),
    #[cfg(not(target_os = "macos"))]
    ReadPrimary(Instant, Done),
    Finish(Sender<()>),
}

static JOBS: OnceLock<Sender<Job>> = OnceLock::new();

pub fn submit(job: Job) -> bool {
    let jobs = JOBS.get_or_init(|| {
        let (sender, receiver) = mpsc::channel();
        let _ = thread::Builder::new()
            .name("dartel-clipboard".into())
            .spawn(move || {
                work(&receiver, take, |commands, text| put(commands, text, LIMIT));
            });
        sender
    });
    jobs.send(job).is_ok()
}

pub fn write(text: String) {
    submit(Job::Write(text));
}

#[cfg(not(target_os = "macos"))]
pub fn select(text: String) {
    submit(Job::Select(text));
}

pub fn finish() {
    let (done, finished) = mpsc::channel();
    if let Some(jobs) = JOBS.get()
        && jobs.send(Job::Finish(done)).is_ok()
    {
        let _ = finished.recv_timeout(LIMIT);
    }
}

fn work(
    jobs: &Receiver<Job>,
    read: impl Fn(&[&[&str]], Instant) -> Option<String>,
    write: impl Fn(&[&[&str]], &str) -> bool,
) {
    for job in jobs {
        match job {
            Job::Write(text) => {
                write(WRITERS, &text);
            }
            #[cfg(not(target_os = "macos"))]
            Job::Select(text) => {
                write(PRIMARY_WRITERS, &text);
            }
            Job::Query(query, input) => {
                let text = read(READERS, Instant::now() + LIMIT).unwrap_or_default();
                let _ = input.send(query.reply(&text));
            }
            Job::Read(until, done) => done(read(READERS, until)),
            #[cfg(not(target_os = "macos"))]
            Job::ReadPrimary(until, done) => done(read(PRIMARY_READERS, until)),
            Job::Finish(done) => {
                let _ = done.send(());
            }
        }
    }
}

fn pair(limit: Duration) -> io::Result<(UnixStream, Stdio)> {
    let (ours, theirs) = UnixStream::pair()?;
    ours.set_read_timeout(Some(limit))?;
    ours.set_write_timeout(Some(limit))?;
    Ok((ours, OwnedFd::from(theirs).into()))
}

fn start(command: &[&str], stdin: Stdio, stdout: Stdio) -> io::Result<Child> {
    Command::new(command[0])
        .args(&command[1..])
        .envs(ENVIRONMENT.iter().copied())
        .stdin(stdin)
        .stdout(stdout)
        .stderr(Stdio::null())
        .spawn()
}

fn take(commands: &[&[&str]], until: Instant) -> Option<String> {
    commands.iter().find_map(|command| {
        let (mut ours, theirs) = pair(until.saturating_duration_since(Instant::now())).ok()?;
        let mut child = start(command, Stdio::null(), theirs).ok()?;
        let mut text = Vec::new();
        let read = ours.read_to_end(&mut text);
        if read.is_err() {
            let _ = child.kill();
        }
        let status = child.wait().ok()?;
        (read.is_ok() && status.success())
            .then(|| String::from_utf8(text).ok())
            .flatten()
    })
}

fn put(commands: &[&[&str]], text: &str, limit: Duration) -> bool {
    commands.iter().any(|command| {
        let Ok((mut ours, theirs)) = pair(limit) else {
            return false;
        };
        let Ok(mut child) = start(command, theirs, Stdio::null()) else {
            return false;
        };
        let written = ours.write_all(text.as_bytes()).is_ok();
        drop(ours);
        let until = Instant::now() + limit;
        loop {
            match child.try_wait() {
                Ok(Some(status)) => return written && status.success(),
                Ok(None) if written && Instant::now() < until => thread::sleep(TICK),
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return false;
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use dartel_term::{ClipboardQuery, Term};
    use dartel_vt::Parser;

    use super::{Job, READERS, WRITERS, put, take, work};

    const SHORT: Duration = Duration::from_millis(100);
    const LONG: Duration = Duration::from_secs(20);

    fn query(input: &str) -> ClipboardQuery {
        let mut term = Term::new(1, 5, 100);
        term.set_clipboard_read(true);
        Parser::new().advance(&mut term, input.as_bytes());
        term.take_clipboard_query().unwrap()
    }

    fn run(jobs: Vec<Job>, clipboard: Option<&str>) -> Vec<String> {
        let (sender, receiver) = mpsc::channel();
        for job in jobs {
            sender.send(job).unwrap();
        }
        drop(sender);
        let calls = RefCell::new(Vec::new());
        work(
            &receiver,
            |commands, _| {
                calls.borrow_mut().push(if commands == READERS {
                    "read".to_owned()
                } else {
                    "read primary".to_owned()
                });
                clipboard.map(str::to_owned)
            },
            |commands, text| {
                calls.borrow_mut().push(if commands == WRITERS {
                    format!("write {text}")
                } else {
                    format!("select {text}")
                });
                true
            },
        );
        calls.into_inner()
    }

    #[test]
    fn write_job_writes_its_text() {
        assert_eq!(run(vec![Job::Write("hi".to_owned())], None), ["write hi"]);
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn select_job_writes_its_text_to_the_primary_selection_only() {
        assert_eq!(run(vec![Job::Select("hi".to_owned())], None), ["select hi"]);
    }

    #[test]
    fn query_job_sends_the_clipboard_as_a_reply() {
        let (input, replies) = mpsc::channel();
        run(
            vec![Job::Query(query("\x1b]52;c;?\x07"), input)],
            Some("hi"),
        );
        assert_eq!(replies.recv().unwrap(), b"\x1b]52;c;aGk=\x07");
    }

    #[test]
    fn query_job_sends_an_empty_reply_when_the_clipboard_cannot_be_read() {
        let (input, replies) = mpsc::channel();
        run(vec![Job::Query(query("\x1b]52;c;?\x1b\\"), input)], None);
        assert_eq!(replies.recv().unwrap(), b"\x1b]52;c;\x1b\\");
    }

    #[test]
    fn jobs_run_in_the_order_they_were_sent() {
        let (input, _replies) = mpsc::channel();
        assert_eq!(
            run(
                vec![
                    Job::Write("a".to_owned()),
                    Job::Query(query("\x1b]52;c;?\x07"), input),
                    Job::Write("b".to_owned()),
                ],
                Some("a"),
            ),
            ["write a", "read", "write b"]
        );
    }

    #[test]
    fn read_job_hands_over_the_clipboard() {
        let (sender, texts) = mpsc::channel();
        let job = Job::Read(
            Instant::now(),
            Box::new(move |text| sender.send(text).unwrap()),
        );
        assert_eq!(run(vec![job], Some("hi")), ["read"]);
        assert_eq!(texts.recv().unwrap(), Some("hi".to_owned()));
    }

    #[test]
    fn read_job_hands_over_nothing_when_the_clipboard_cannot_be_read() {
        let (sender, texts) = mpsc::channel();
        run(
            vec![Job::Read(
                Instant::now(),
                Box::new(move |text| sender.send(text).unwrap()),
            )],
            None,
        );
        assert_eq!(texts.recv().unwrap(), None);
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn read_primary_job_reads_the_primary_selection_only() {
        let (sender, texts) = mpsc::channel();
        let job = Job::ReadPrimary(
            Instant::now(),
            Box::new(move |text| sender.send(text).unwrap()),
        );
        assert_eq!(run(vec![job], Some("hi")), ["read primary"]);
        assert_eq!(texts.recv().unwrap(), Some("hi".to_owned()));
    }

    #[test]
    fn finish_job_answers_after_the_jobs_before_it() {
        let (done, finished) = mpsc::channel();
        assert_eq!(
            run(vec![Job::Write("a".to_owned()), Job::Finish(done)], None),
            ["write a"]
        );
        assert_eq!(finished.try_recv(), Ok(()));
    }

    #[test]
    fn take_returns_what_the_command_prints() {
        assert_eq!(
            take(
                &[&["/bin/sh", "-c", "printf 'a\nb'"]],
                Instant::now() + LONG
            ),
            Some("a\nb".to_owned())
        );
    }

    #[test]
    fn take_runs_the_next_command_after_one_that_fails() {
        assert_eq!(
            take(
                &[
                    &["/bin/sh", "-c", "printf a; exit 1"],
                    &["/bin/sh", "-c", "printf b"],
                ],
                Instant::now() + LONG,
            ),
            Some("b".to_owned())
        );
    }

    #[test]
    fn take_gives_up_a_command_that_stays_silent() {
        let start = Instant::now();
        assert_eq!(
            take(
                &[
                    &["/bin/sh", "-c", "sleep 30"],
                    &["/bin/sh", "-c", "printf b"],
                ],
                start + SHORT,
            ),
            None
        );
        assert!(start.elapsed() < LONG);
    }

    #[test]
    fn take_starts_no_command_after_its_time() {
        assert_eq!(
            take(&[&["/bin/sh", "-c", "printf a"]], Instant::now()),
            None
        );
    }

    #[test]
    fn put_hands_the_text_to_the_command() {
        let command = ["/bin/sh", "-c", "test \"$(cat)\" = hi"];
        assert!(put(&[&command], "hi", LONG));
        assert!(!put(&[&command], "ho", LONG));
    }

    #[test]
    fn put_gives_up_a_command_that_does_not_exit() {
        let start = Instant::now();
        assert!(!put(
            &[&["/bin/sh", "-c", "cat > /dev/null; sleep 30"]],
            "hi",
            SHORT,
        ));
        assert!(start.elapsed() < LONG);
    }
}
