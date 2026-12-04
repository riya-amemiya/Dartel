use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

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

pub enum Job {
    Write(String),
    #[cfg(not(target_os = "macos"))]
    Select(String),
    Query(ClipboardQuery, Sender<Vec<u8>>),
}

static JOBS: OnceLock<Sender<Job>> = OnceLock::new();

pub fn submit(job: Job) {
    let jobs = JOBS.get_or_init(|| {
        let (sender, receiver) = mpsc::channel();
        let _ = thread::Builder::new()
            .name("dartel-clipboard".into())
            .spawn(move || work(&receiver, read, put));
        sender
    });
    let _ = jobs.send(job);
}

#[cfg(not(target_os = "macos"))]
pub fn select(text: String) {
    submit(Job::Select(text));
}

fn work(
    jobs: &Receiver<Job>,
    read: impl Fn() -> Option<String>,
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
                let _ = input.send(query.reply(&read().unwrap_or_default()));
            }
        }
    }
}

pub fn read() -> Option<String> {
    take(READERS)
}

#[cfg(not(target_os = "macos"))]
pub fn read_primary() -> Option<String> {
    take(PRIMARY_READERS)
}

fn take(commands: &[&[&str]]) -> Option<String> {
    commands.iter().find_map(|command| {
        Command::new(command[0])
            .args(&command[1..])
            .envs(ENVIRONMENT.iter().copied())
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|output| output.status.success())
            .and_then(|output| String::from_utf8(output.stdout).ok())
    })
}

pub fn write(text: &str) -> bool {
    put(WRITERS, text)
}

fn put(commands: &[&[&str]], text: &str) -> bool {
    commands.iter().any(|command| {
        Command::new(command[0])
            .args(&command[1..])
            .envs(ENVIRONMENT.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok_and(|mut child| {
                child
                    .stdin
                    .take()
                    .is_some_and(|mut stdin| stdin.write_all(text.as_bytes()).is_ok())
                    && child.wait().is_ok_and(|status| status.success())
            })
    })
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::sync::mpsc;

    use dartel_term::{ClipboardQuery, Term};
    use dartel_vt::Parser;

    use super::{Job, WRITERS, work};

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
            || {
                calls.borrow_mut().push("read".to_owned());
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
}
