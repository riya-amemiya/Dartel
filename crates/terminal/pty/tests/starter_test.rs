#![cfg(unix)]

use std::env;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{self, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use dartel_pty::{HELPER, MODE, Program, Pty, Size, Starter, login_shell, start};

const SIZE: Size = Size {
    lines: 24,
    cols: 80,
    width: 800,
    height: 480,
};

const RUN: &str = "exec \"$0\" --exact starts_the_program_of_another_test -- \"$1\" >/dev/null";

fn scratch(name: &str) -> PathBuf {
    let directory = env::temp_dir().join(format!("dartel-starter-{name}-{}", process::id()));
    fs::create_dir_all(&directory).unwrap();
    directory
}

struct Counted {
    starter: Starter,
    directory: PathBuf,
}

impl Counted {
    fn new(name: &str, script: &str) -> Counted {
        let directory = scratch(name);
        let starter = Starter::new(
            "/bin/sh",
            [
                "-c".into(),
                format!("echo run >>\"$2/runs\"; {script}").into(),
                env::current_exe().unwrap().into_os_string(),
                HELPER.into(),
                directory.clone().into_os_string(),
            ],
        );
        Counted { starter, directory }
    }

    fn with_a_small_helper(name: &str) -> Counted {
        let mut counted = Counted::new(name, RUN);
        let written = Command::new("/bin/sh")
            .arg("-c")
            .arg(
                "printf '#!/bin/sh\\necho run >>\"%s/runs\"\\nexec \"%s\" --exact \
                 starts_the_program_of_another_test -- %s >/dev/null\\n' \
                 \"$1\" \"$3\" \"$2\" >\"$1/$2\" && chmod 755 \"$1/$2\"",
            )
            .arg("sh")
            .arg(&counted.directory)
            .arg(HELPER)
            .arg(env::current_exe().unwrap())
            .status()
            .unwrap();
        assert!(written.success());
        counted.starter = counted
            .starter
            .clone()
            .beside(&counted.directory.join("dartel"));
        counted
    }

    fn waiting(name: &str) -> Counted {
        let counted = Counted::new(name, RUN);
        counted.starter.prepare();
        counted
    }

    fn runs(&self) -> usize {
        fs::read_to_string(self.directory.join("runs")).map_or(0, |text| text.lines().count())
    }

    fn reaches(&self, runs: usize) -> bool {
        let deadline = Instant::now() + Duration::from_secs(30);
        while self.runs() != runs {
            if Instant::now() >= deadline {
                return false;
            }
            thread::sleep(Duration::from_millis(10));
        }
        true
    }

    fn shows(&self, script: &str) -> String {
        shown(&self.starter.spawn(shell(script), SIZE).unwrap())
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

fn command(name: impl AsRef<OsStr>) -> Program {
    Command::new(name).into()
}

fn shell(script: &str) -> Program {
    let mut program = command("/bin/sh");
    program.command.arg("-c").arg(script);
    program
}

fn shown(pty: &Pty) -> String {
    let mut reader = pty.reader().unwrap();
    let mut output = Vec::new();
    let mut buffer = [0; 4096];
    while !String::from_utf8_lossy(&output).contains("done") {
        match reader.read(&mut buffer) {
            Ok(count) if count > 0 => output.extend_from_slice(&buffer[..count]),
            _ => break,
        }
    }
    String::from_utf8_lossy(&output).into_owned()
}

fn ended(mut pty: Pty) -> (String, Option<i32>) {
    let mut output = Vec::new();
    let _ = pty.reader().unwrap().read_to_end(&mut output);
    (
        String::from_utf8_lossy(&output).into_owned(),
        pty.wait().unwrap().code(),
    )
}

fn idle() -> Pty {
    let starter = Starter::new("/bin/sh", ["-c", "sleep 30"]);
    starter.prepare();
    starter.begin(command("/bin/sh"), SIZE).unwrap()
}

fn nul() -> Program {
    let mut program = shell("printf done");
    program.command.env("SET", "a\0b");
    program
}

fn parts(helper: &Command) -> (&OsStr, Vec<&OsStr>) {
    (helper.get_program(), helper.get_args().collect())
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
fn starter_runs_the_helper_with_its_arguments() {
    let starter = Starter::new("/opt/dartel/bin/dartel", [MODE]);
    assert_eq!(
        parts(&starter.helper()),
        (OsStr::new("/opt/dartel/bin/dartel"), vec![OsStr::new(MODE)])
    );
}

#[test]
fn starter_of_the_running_executable_names_an_absolute_helper_with_the_mode() {
    let helper = Starter::current().unwrap().helper();
    let (program, arguments) = parts(&helper);
    assert!(Path::new(program).is_absolute());
    assert_eq!(arguments, [MODE]);
}

#[test]
fn starter_prefers_the_small_helper_beside_the_executable() {
    let directory = scratch("prefers");
    let small = directory.join(HELPER);
    File::create(&small).unwrap();
    let helper = Starter::new("/opt/dartel/bin/dartel", [MODE])
        .beside(&directory.join("dartel"))
        .helper();
    fs::remove_dir_all(&directory).unwrap();
    assert_eq!(parts(&helper), (small.as_os_str(), Vec::new()));
}

#[test]
fn starter_uses_the_mode_of_the_executable_when_the_small_helper_goes_away() {
    let directory = scratch("goes-away");
    File::create(directory.join(HELPER)).unwrap();
    let starter = Starter::new("/opt/dartel/bin/dartel", [MODE]).beside(&directory.join("dartel"));
    fs::remove_dir_all(&directory).unwrap();
    assert_eq!(
        parts(&starter.helper()),
        (OsStr::new("/opt/dartel/bin/dartel"), vec![OsStr::new(MODE)])
    );
}

#[test]
fn first_start_runs_no_helper() {
    let counted = Counted::with_a_small_helper("first");
    assert!(counted.shows("printf done").contains("done"));
    assert_eq!(counted.runs(), 0);
}

#[test]
fn later_start_runs_the_small_helper_only_where_it_takes_no_longer_than_a_fork() {
    let counted = Counted::with_a_small_helper("later");
    assert!(counted.shows("printf done").contains("done"));
    assert!(counted.shows("printf done").contains("done"));
    assert_eq!(counted.runs(), usize::from(!cfg!(target_os = "macos")));
}

#[test]
fn later_start_without_a_small_helper_runs_no_helper() {
    let counted = Counted::new("no-small", RUN);
    assert!(counted.shows("printf done").contains("done"));
    assert!(counted.shows("printf done").contains("done"));
    assert_eq!(counted.runs(), 0);
}

#[test]
fn later_start_without_a_waiting_helper_sets_and_removes_the_variables_of_the_program() {
    let counted = Counted::with_a_small_helper("variables");
    assert!(counted.shows("printf done").contains("done"));
    let mut program = shell("printf '%s,%s.done' \"$SET\" \"${HOME-unset}\"");
    program.command.env("SET", "a=b").env_remove("HOME");
    let pty = counted.starter.spawn(program, SIZE).unwrap();
    assert!(shown(&pty).contains("a=b,unset.done"));
}

#[test]
fn spawn_uses_the_helper_that_waits() {
    let counted = Counted::waiting("spawn-waits");
    assert!(counted.shows("printf done").contains("done"));
    assert_eq!(counted.runs(), 1);
}

#[test]
fn begin_uses_the_helper_that_waits() {
    let counted = Counted::waiting("begin-waits");
    let pty = counted.starter.begin(shell("printf done"), SIZE).unwrap();
    assert!(shown(&pty).contains("done"));
    assert_eq!(counted.runs(), 1);
}

#[test]
fn prepare_starts_no_second_helper_beside_a_waiting_one() {
    let counted = Counted::waiting("second");
    counted.starter.prepare();
    assert!(counted.shows("printf done").contains("done"));
    assert_eq!(counted.runs(), 1);
}

#[test]
fn prepare_next_starts_a_helper_for_the_next_program() {
    let counted = Counted::new("next", RUN);
    counted.starter.prepare_next();
    assert!(counted.reaches(1));
}

#[test]
fn waiting_helper_ends_when_the_starter_goes_away() {
    let mut counted = Counted::new("away", "cat; echo run >>\"$2/runs\"");
    counted.starter.prepare();
    assert!(counted.reaches(1));
    counted.starter = Starter::new("/bin/sh", [MODE]);
    assert!(counted.reaches(2));
}

#[test]
fn helper_without_a_request_starts_no_program() {
    let counted = Counted::new("no-request", RUN);
    let (link, end) = UnixStream::pair().unwrap();
    drop(link);
    let status = counted
        .starter
        .helper()
        .stdin(OwnedFd::from(end))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn spawn_starts_the_program_after_a_missing_helper() {
    let starter = Starter::new("/nonexistent/dartel", [MODE]);
    starter.prepare();
    let pty = starter.spawn(shell("printf done"), SIZE).unwrap();
    assert!(shown(&pty).contains("done"));
}

#[test]
fn spawn_starts_the_program_after_a_helper_that_reads_the_request_and_ends() {
    let counted = Counted::new("reads-and-ends", "cat >/dev/null; exit 2");
    counted.starter.prepare();
    assert!(counted.shows("printf done").contains("done"));
    assert_eq!(counted.runs(), 1);
}

#[test]
fn terminal_ends_with_a_helper_that_never_takes_it() {
    let starter = Starter::new("/bin/sh", ["-c", "sleep 0.2"]);
    starter.prepare();
    let (output, _) = ended(starter.begin(command("/bin/sh"), SIZE).unwrap());
    assert_eq!(output, "");
}

#[test]
fn hangup_ends_a_helper_that_has_not_started_the_program_yet() {
    let mut pty = idle();
    pty.hangup().unwrap();
    assert_eq!(pty.wait().unwrap().signal(), Some(1));
}

#[test]
fn terminal_is_not_busy_before_the_helper_starts_the_program() {
    assert!(!idle().busy());
}

#[test]
fn program_of_a_waiting_helper_sees_the_size_of_its_start() {
    let counted = Counted::waiting("size");
    assert!(counted.shows("stty size; printf done").contains("24 80"));
}

#[test]
fn program_of_a_waiting_helper_owns_a_controlling_terminal() {
    let counted = Counted::waiting("controlling");
    assert!(counted.shows("printf done >/dev/tty").contains("done"));
}

#[test]
fn program_of_a_waiting_helper_reads_the_input() {
    let counted = Counted::waiting("input");
    let pty = counted
        .starter
        .spawn(shell("read line; printf 'got %s done' \"$line\""), SIZE)
        .unwrap();
    pty.writer().unwrap().write_all(b"ping\n").unwrap();
    assert!(shown(&pty).contains("got ping done"));
}

#[test]
fn program_of_a_waiting_helper_leads_its_own_process_group() {
    let counted = Counted::waiting("group");
    let output = counted.shows("ps -o pgid= -p $$; printf 'pid %s done' $$");
    let (group, pid) = output.split_once("pid ").unwrap();
    assert_eq!(group.trim(), pid.trim_end_matches(" done"));
}

#[test]
fn program_of_a_waiting_helper_writes_its_errors_to_the_terminal() {
    let counted = Counted::waiting("errors");
    assert!(counted.shows("printf done >&2").contains("done"));
}

#[test]
fn arguments_reach_the_program_of_a_waiting_helper_unchanged() {
    let counted = Counted::waiting("arguments");
    let mut program = shell("printf '[%s]' \"$@\"; printf done");
    program
        .command
        .args(["name", "", "two words", "\u{3042}\n"]);
    let pty = counted.starter.spawn(program, SIZE).unwrap();
    assert!(shown(&pty).contains("[][two words][\u{3042}\r\n]done"));
}

#[test]
fn variables_of_the_program_of_a_waiting_helper_are_set_and_removed() {
    let counted = Counted::waiting("set-and-removed");
    let mut program = shell("printf '%s,%s,%s.done' \"$SET\" \"${EMPTY-unset}\" \"${HOME-unset}\"");
    program
        .command
        .env("SET", "a=b")
        .env("EMPTY", "")
        .env_remove("HOME");
    let pty = counted.starter.spawn(program, SIZE).unwrap();
    assert!(shown(&pty).contains("a=b,,unset.done"));
}

#[test]
fn program_of_a_waiting_helper_runs_in_the_command_directory() {
    let counted = Counted::waiting("directory");
    let mut program = shell("pwd; printf done");
    program.command.current_dir("/");
    let pty = counted.starter.spawn(program, SIZE).unwrap();
    assert!(shown(&pty).contains("/\r\n"));
}

#[test]
fn login_shell_of_a_waiting_helper_starts_with_a_dash_prefixed_name() {
    let counted = Counted::waiting("dash");
    let mut program = login_shell(None, None, 0, None, None);
    let mut name = OsString::from("name=-");
    name.push(
        Path::new(program.command.get_program())
            .file_name()
            .unwrap(),
    );
    program
        .command
        .arg("-c")
        .arg("printf 'name=%s done' \"$0\"");
    let pty = counted.starter.spawn(program, SIZE).unwrap();
    assert!(shown(&pty).contains(&format!("{} done", name.display())));
}

#[test]
fn script_without_an_interpreter_line_runs_in_the_shell() {
    let counted = Counted::waiting("script");
    let written = Command::new("/bin/sh")
        .arg("-c")
        .arg("printf 'printf \"%%s in %%s done\" \"$1\" \"$PLACE\"' >script; chmod 755 script")
        .current_dir(&counted.directory)
        .status()
        .unwrap();
    assert!(written.success());
    let mut program = command("./script");
    program
        .command
        .arg("run")
        .env("PLACE", "sh")
        .current_dir(&counted.directory);
    let pty = counted.starter.spawn(program, SIZE).unwrap();
    assert!(shown(&pty).contains("run in sh done"));
}

#[test]
fn spawn_through_a_waiting_helper_fails_for_a_missing_program() {
    let counted = Counted::waiting("spawn-missing");
    let outcome = counted
        .starter
        .spawn(command("/nonexistent/dartel-shell"), SIZE);
    assert_eq!(outcome.err().unwrap().kind(), ErrorKind::NotFound);
}

#[test]
fn spawn_through_a_waiting_helper_fails_for_a_program_that_cannot_run() {
    let counted = Counted::waiting("spawn-refused");
    let outcome = counted.starter.spawn(command(env::temp_dir()), SIZE);
    assert_eq!(outcome.err().unwrap().kind(), ErrorKind::PermissionDenied);
}

#[test]
fn spawn_fails_for_a_variable_that_holds_a_nul() {
    let counted = Counted::waiting("spawn-nul");
    let outcome = counted.starter.spawn(nul(), SIZE);
    assert_eq!(outcome.err().unwrap().kind(), ErrorKind::InvalidInput);
}

fn missing(starter: &Starter) {
    let (output, code) = ended(
        starter
            .begin(command("/nonexistent/dartel-shell"), SIZE)
            .unwrap(),
    );
    assert!(output.starts_with("dartel: cannot start /nonexistent/dartel-shell: "));
    assert_eq!(code, Some(127));
}

fn refused(starter: &Starter) {
    let directory = env::temp_dir();
    let (output, code) = ended(starter.begin(command(&directory), SIZE).unwrap());
    assert!(output.starts_with(&format!("dartel: cannot start {}: ", directory.display())));
    assert_eq!(code, Some(126));
}

#[test]
fn first_begin_shows_a_missing_program_and_exits_with_127() {
    missing(&Counted::new("first-missing", RUN).starter);
}

#[test]
fn begin_through_a_waiting_helper_shows_a_missing_program_and_exits_with_127() {
    missing(&Counted::waiting("begin-missing").starter);
}

#[test]
fn first_begin_shows_a_program_that_cannot_run_and_exits_with_126() {
    refused(&Counted::new("first-refused", RUN).starter);
}

#[test]
fn begin_through_a_waiting_helper_shows_a_program_that_cannot_run_and_exits_with_126() {
    refused(&Counted::waiting("begin-refused").starter);
}

#[test]
fn begin_shows_a_variable_that_holds_a_nul_and_exits_with_126() {
    let counted = Counted::waiting("begin-nul");
    let (output, code) = ended(counted.starter.begin(nul(), SIZE).unwrap());
    assert!(output.starts_with("dartel: cannot start /bin/sh: "));
    assert_eq!(code, Some(126));
}
