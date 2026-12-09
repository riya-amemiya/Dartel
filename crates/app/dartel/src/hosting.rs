use std::env;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;

use dartel_remote::serve;

use crate::words::Words;

const HOMELESS: &str = "the home directory is unknown";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    Start,
    Stop,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Listening(String),
    Already(String),
    Stopped,
    Idle,
    Failed(Job, String),
}

fn read(job: Job, text: &str) -> Outcome {
    let line = text.lines().next().unwrap_or_default().trim();
    if let Some(address) = line.strip_prefix(serve::listening("").as_str()) {
        Outcome::Listening(address.to_owned())
    } else if let Some(address) = line.strip_prefix(serve::already("").as_str()) {
        Outcome::Already(address.to_owned())
    } else if line == serve::STOPPED {
        Outcome::Stopped
    } else if line == serve::IDLE {
        Outcome::Idle
    } else {
        Outcome::Failed(job, line.to_owned())
    }
}

fn reason(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default().trim();
    match line.strip_prefix("dartel: ").unwrap_or(line) {
        "" => serve::Error::Failed(String::new()).to_string(),
        reason => reason.to_owned(),
    }
}

fn starter() -> io::Result<Command> {
    let mut command = Command::new(env::current_exe()?);
    command.arg("serve");
    Ok(command)
}

fn start(mut starter: Command) -> Outcome {
    match starter.stdin(Stdio::null()).output() {
        Ok(output) if output.status.success() => {
            read(Job::Start, &String::from_utf8_lossy(&output.stdout))
        }
        Ok(output) => Outcome::Failed(Job::Start, reason(&String::from_utf8_lossy(&output.stderr))),
        Err(error) => Outcome::Failed(Job::Start, error.to_string()),
    }
}

fn stop(directory: Option<&Path>) -> Outcome {
    let Some(directory) = directory else {
        return Outcome::Failed(Job::Stop, HOMELESS.to_owned());
    };
    let mut output = Vec::new();
    match serve::stop(directory, &mut output) {
        Ok(()) => read(Job::Stop, &String::from_utf8_lossy(&output)),
        Err(error) => Outcome::Failed(Job::Stop, error.to_string()),
    }
}

fn perform(job: Job, directory: Option<&Path>) -> Outcome {
    match job {
        Job::Start => starter().map_or_else(
            |error| Outcome::Failed(Job::Start, error.to_string()),
            start,
        ),
        Job::Stop => stop(directory),
    }
}

pub fn spawn(
    job: Job,
    directory: Option<PathBuf>,
    done: impl FnOnce(Outcome) + Send + 'static,
) -> io::Result<()> {
    thread::Builder::new()
        .name("dartel-host".into())
        .spawn(move || done(perform(job, directory.as_deref())))
        .map(drop)
}

#[must_use]
pub fn text(outcome: &Outcome, words: &Words) -> String {
    match outcome {
        Outcome::Listening(address) => {
            format!(
                "{}{address}{}",
                words.host_listens[0], words.host_listens[1]
            )
        }
        Outcome::Already(address) => {
            format!(
                "{}{address}{}",
                words.host_already[0], words.host_already[1]
            )
        }
        Outcome::Stopped => words.host_stopped.to_owned(),
        Outcome::Idle => words.no_host.to_owned(),
        Outcome::Failed(Job::Start, reason) => format!("the host could not be started: {reason}"),
        Outcome::Failed(Job::Stop, reason) => format!("the host could not be stopped: {reason}"),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixListener;
    use std::process;
    use std::sync::mpsc;

    use dartel_config::Language;

    use super::*;
    use crate::words::words;

    fn scratch(name: &str) -> PathBuf {
        let path = env::temp_dir().join(format!("dartel-hosting-{}-{name}", process::id()));
        fs::remove_dir_all(&path).ok();
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn shell(script: &str) -> Command {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script]);
        command
    }

    fn answering(directory: &Path, answer: &'static str) -> thread::JoinHandle<String> {
        let listener = UnixListener::bind(serve::socket(directory)).unwrap();
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            writeln!(stream, "{answer}").unwrap();
            line
        })
    }

    fn english(outcome: &Outcome) -> String {
        text(outcome, words(Language::English))
    }

    fn japanese(outcome: &Outcome) -> String {
        text(outcome, words(Language::Japanese))
    }

    #[test]
    fn read_takes_the_address_of_a_host_that_started() {
        assert_eq!(
            read(Job::Start, "the host listens on 0.0.0.0:7422\n"),
            Outcome::Listening("0.0.0.0:7422".to_owned())
        );
    }

    #[test]
    fn read_takes_the_address_of_a_host_that_already_ran() {
        assert_eq!(
            read(Job::Start, "a host already listens on [::]:7422\n"),
            Outcome::Already("[::]:7422".to_owned())
        );
    }

    #[test]
    fn read_tells_a_stopped_host() {
        assert_eq!(read(Job::Stop, "the host stopped\n"), Outcome::Stopped);
    }

    #[test]
    fn read_tells_that_no_host_ran() {
        assert_eq!(read(Job::Stop, "no host runs\n"), Outcome::Idle);
    }

    #[test]
    fn read_keeps_any_other_line_as_the_failure_of_its_job() {
        assert_eq!(
            read(Job::Stop, "something else\nand more"),
            Outcome::Failed(Job::Stop, "something else".to_owned())
        );
    }

    #[test]
    fn reason_takes_the_first_line_without_the_prefix_of_dartel() {
        assert_eq!(
            reason("dartel: 0.0.0.0:7422 cannot be bound: Address in use\nmore\n"),
            "0.0.0.0:7422 cannot be bound: Address in use"
        );
    }

    #[test]
    fn reason_keeps_a_line_without_the_prefix() {
        assert_eq!(reason("Killed\n"), "Killed");
    }

    #[test]
    fn reason_of_an_empty_error_says_that_the_host_ended_before_it_listened() {
        assert_eq!(reason(""), "the host ended before it listened");
    }

    #[test]
    fn starter_runs_this_executable_with_serve() {
        let command = starter().unwrap();
        assert_eq!(command.get_program(), env::current_exe().unwrap());
        assert_eq!(command.get_args().collect::<Vec<_>>(), ["serve"]);
    }

    #[test]
    fn start_reads_the_line_of_a_starter_that_succeeds() {
        assert_eq!(
            start(shell("echo the host listens on 127.0.0.1:7422")),
            Outcome::Listening("127.0.0.1:7422".to_owned())
        );
    }

    #[test]
    fn start_reads_a_host_that_already_runs() {
        assert_eq!(
            start(shell("echo a host already listens on 127.0.0.1:7422")),
            Outcome::Already("127.0.0.1:7422".to_owned())
        );
    }

    #[test]
    fn start_gives_the_error_line_of_a_starter_that_fails() {
        assert_eq!(
            start(shell(
                "echo 'dartel: the home directory is unknown' >&2; exit 1"
            )),
            Outcome::Failed(Job::Start, "the home directory is unknown".to_owned())
        );
    }

    #[test]
    fn start_gives_the_error_of_a_starter_that_cannot_run() {
        assert!(matches!(
            start(Command::new("/nonexistent/dartel")),
            Outcome::Failed(Job::Start, _)
        ));
    }

    #[test]
    fn stop_without_a_directory_fails_on_the_unknown_home_directory() {
        assert_eq!(
            stop(None),
            Outcome::Failed(Job::Stop, "the home directory is unknown".to_owned())
        );
    }

    #[test]
    fn stop_without_a_socket_tells_that_no_host_ran() {
        let directory = scratch("idle");
        assert_eq!(stop(Some(&directory)), Outcome::Idle);
        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn stop_asks_the_host_to_stop_and_tells_that_it_stopped() {
        let directory = scratch("stopped");
        let host = answering(&directory, "stopped");
        assert_eq!(stop(Some(&directory)), Outcome::Stopped);
        assert_eq!(host.join().unwrap(), "stop\n");
        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn stop_fails_on_a_host_that_does_not_confirm() {
        let directory = scratch("unanswered");
        let host = answering(&directory, "busy");
        assert_eq!(
            stop(Some(&directory)),
            Outcome::Failed(
                Job::Stop,
                format!(
                    "{} did not answer the stop",
                    serve::socket(&directory).display()
                )
            )
        );
        host.join().unwrap();
        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn stop_fails_on_a_file_that_is_not_a_socket() {
        let directory = scratch("file");
        fs::write(serve::socket(&directory), "").unwrap();
        assert_eq!(
            stop(Some(&directory)),
            Outcome::Failed(
                Job::Stop,
                format!("{} is not a socket", serve::socket(&directory).display())
            )
        );
        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn perform_stops_through_the_directory() {
        let directory = scratch("perform");
        assert_eq!(perform(Job::Stop, Some(&directory)), Outcome::Idle);
        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn spawn_hands_the_outcome_over_from_a_thread_of_its_own() {
        let (sender, receiver) = mpsc::channel();
        spawn(Job::Stop, None, move |outcome| {
            let _ = sender.send((thread::current().name().map(str::to_owned), outcome));
        })
        .unwrap();
        assert_eq!(
            receiver.recv().unwrap(),
            (
                Some("dartel-host".to_owned()),
                Outcome::Failed(Job::Stop, "the home directory is unknown".to_owned())
            )
        );
    }

    #[test]
    fn english_lines_read_as_dartel_serve_prints_them() {
        assert_eq!(
            english(&Outcome::Listening("0.0.0.0:7422".to_owned())),
            serve::listening("0.0.0.0:7422")
        );
        assert_eq!(
            english(&Outcome::Already("0.0.0.0:7422".to_owned())),
            serve::already("0.0.0.0:7422")
        );
        assert_eq!(english(&Outcome::Stopped), serve::STOPPED);
        assert_eq!(english(&Outcome::Idle), serve::IDLE);
    }

    #[test]
    fn japanese_started_host_gives_its_address() {
        assert_eq!(
            japanese(&Outcome::Listening("0.0.0.0:7422".to_owned())),
            "\u{30db}\u{30b9}\u{30c8}\u{306f} 0.0.0.0:7422 \u{3067}\u{5f85}\u{3061}\u{53d7}\u{3051}\u{3066}\u{3044}\u{307e}\u{3059}"
        );
    }

    #[test]
    fn japanese_running_host_gives_its_address() {
        assert_eq!(
            japanese(&Outcome::Already("0.0.0.0:7422".to_owned())),
            "\u{30db}\u{30b9}\u{30c8}\u{306f}\u{3059}\u{3067}\u{306b} 0.0.0.0:7422 \u{3067}\u{5f85}\u{3061}\u{53d7}\u{3051}\u{3066}\u{3044}\u{307e}\u{3059}"
        );
    }

    #[test]
    fn japanese_stopped_host_says_that_it_stopped() {
        assert_eq!(
            japanese(&Outcome::Stopped),
            "\u{30db}\u{30b9}\u{30c8}\u{3092}\u{505c}\u{6b62}\u{3057}\u{307e}\u{3057}\u{305f}"
        );
    }

    #[test]
    fn japanese_idle_says_that_no_host_runs() {
        assert_eq!(
            japanese(&Outcome::Idle),
            "\u{30db}\u{30b9}\u{30c8}\u{306f}\u{52d5}\u{3044}\u{3066}\u{3044}\u{307e}\u{305b}\u{3093}"
        );
    }

    #[test]
    fn failed_start_stays_in_english_in_both_languages() {
        let outcome = Outcome::Failed(Job::Start, "0.0.0.0:7422 cannot be bound".to_owned());
        assert_eq!(
            english(&outcome),
            "the host could not be started: 0.0.0.0:7422 cannot be bound"
        );
        assert_eq!(japanese(&outcome), english(&outcome));
    }

    #[test]
    fn failed_stop_stays_in_english_in_both_languages() {
        let outcome = Outcome::Failed(Job::Stop, "the home directory is unknown".to_owned());
        assert_eq!(
            english(&outcome),
            "the host could not be stopped: the home directory is unknown"
        );
        assert_eq!(japanese(&outcome), english(&outcome));
    }
}
