#![cfg(unix)]

use std::env;
use std::ffi::{OsStr, OsString};
use std::io::{ErrorKind, Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{self, Command, Stdio};
use std::time::{Duration, Instant};

use std::fs::{self, File, OpenOptions};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;

use dartel_pty::{
    Exit, HELPER, MODE, Program, Pty, Size, Starter, host_name, missing_locale, start,
    start_directory, user_shell,
};
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
use rustix::termios::tcsetwinsize;

const SIZE: Size = Size {
    lines: 24,
    cols: 80,
    width: 800,
    height: 480,
};

#[cfg(target_os = "macos")]
const DEFAULT_SHELL: &str = "/bin/zsh";
#[cfg(not(target_os = "macos"))]
const DEFAULT_SHELL: &str = "/bin/sh";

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

fn scratch(name: &str) -> PathBuf {
    let directory = env::temp_dir().join(format!("dartel-pty-{name}-{}", process::id()));
    fs::create_dir_all(&directory).unwrap();
    directory
}

fn idle() -> Pty {
    let program = Starter::new("/bin/sh", ["-c", "sleep 30"]).command("/bin/sh");
    program.prepare();
    Pty::begin(&program, SIZE).unwrap()
}

fn shell(script: &str) -> Program {
    let mut program = starter().command("/bin/sh");
    program.command.arg("-c").arg(script);
    program
}

fn login_shell(
    directory: Option<PathBuf>,
    executable: Option<PathBuf>,
    session: u64,
    socket: Option<&Path>,
    lang: Option<&str>,
) -> Command {
    starter()
        .login_shell(directory, executable, session, socket, lang)
        .command
}

fn program(
    directory: Option<PathBuf>,
    executable: Option<PathBuf>,
    session: u64,
    socket: Option<&Path>,
    lang: Option<&str>,
) -> Command {
    let name = OsStr::new("/bin/sh");
    starter()
        .program(name, directory, executable, session, socket, lang)
        .command
}

fn variable(command: &Command, name: &str) -> Option<OsString> {
    command
        .get_envs()
        .find(|(key, _)| *key == OsStr::new(name))
        .and_then(|(_, value)| value)
        .map(OsStr::to_owned)
}

fn read_until(reader: &mut impl Read, needle: &str) -> String {
    let mut output = Vec::new();
    let mut buffer = [0; 4096];
    while !String::from_utf8_lossy(&output).contains(needle) {
        match reader.read(&mut buffer) {
            Ok(count) if count > 0 => output.extend_from_slice(&buffer[..count]),
            _ => break,
        }
    }
    String::from_utf8_lossy(&output).into_owned()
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
fn child_output_arrives_on_the_reader() {
    let pty = Pty::spawn(&shell("printf hello"), SIZE).unwrap();
    assert!(read_until(&mut pty.reader().unwrap(), "hello").contains("hello"));
}

#[test]
fn writer_input_reaches_the_child() {
    let pty = Pty::spawn(&shell("read line; printf 'got %s.' \"$line\""), SIZE).unwrap();
    pty.writer().unwrap().write_all(b"ping\n").unwrap();
    assert!(read_until(&mut pty.reader().unwrap(), "got ping.").contains("got ping."));
}

#[test]
fn child_sees_the_initial_window_size() {
    let pty = Pty::spawn(&shell("stty size; printf done"), SIZE).unwrap();
    assert!(read_until(&mut pty.reader().unwrap(), "done").contains("24 80"));
}

#[test]
fn resize_updates_the_window_size_seen_by_the_child() {
    let pty = Pty::spawn(&shell("read line; stty size; printf done"), SIZE).unwrap();
    pty.resize(Size {
        lines: 40,
        cols: 132,
        width: 1320,
        height: 800,
    })
    .unwrap();
    pty.writer().unwrap().write_all(b"\n").unwrap();
    assert!(read_until(&mut pty.reader().unwrap(), "done").contains("40 132"));
}

#[test]
fn child_owns_a_controlling_terminal() {
    let pty = Pty::spawn(&shell("printf done >/dev/tty"), SIZE).unwrap();
    assert!(read_until(&mut pty.reader().unwrap(), "done").contains("done"));
}

#[test]
fn child_owns_a_controlling_terminal_when_the_caller_leads_a_session_without_one() {
    let _ = rustix::process::setsid();
    let pty = Pty::spawn(&shell("printf done >/dev/tty"), SIZE).unwrap();
    assert!(read_until(&mut pty.reader().unwrap(), "done").contains("done"));
}

#[test]
fn child_of_begin_owns_a_controlling_terminal() {
    let pty = Pty::begin(&shell("printf done >/dev/tty"), SIZE).unwrap();
    assert!(read_until(&mut pty.reader().unwrap(), "done").contains("done"));
}

#[test]
fn child_leads_its_own_process_group() {
    let pty = Pty::spawn(
        &shell("ps -o pgid= -p $$; printf 'pid %s.' $$; read line"),
        SIZE,
    )
    .unwrap();
    let output = read_until(&mut pty.reader().unwrap(), ".");
    let (group, pid) = output.split_once("pid ").unwrap();
    assert_eq!(group.trim(), pid.trim_end_matches('.'));
}

#[test]
fn standard_error_of_the_child_is_the_terminal() {
    let pty = Pty::spawn(&shell("printf done >&2"), SIZE).unwrap();
    assert!(read_until(&mut pty.reader().unwrap(), "done").contains("done"));
}

#[test]
fn try_wait_reports_the_exit_status() {
    let mut pty = Pty::spawn(&shell("exit 3"), SIZE).unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    let status = loop {
        if let Some(status) = pty.try_wait().unwrap() {
            break status;
        }
        assert!(Instant::now() < deadline, "child did not exit");
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(status.code(), Some(3));
}

#[test]
fn wait_blocks_until_the_child_exits() {
    let mut pty = Pty::spawn(&shell("exit 5"), SIZE).unwrap();
    assert_eq!(pty.wait().unwrap().code(), Some(5));
}

#[test]
fn leader_wait_reports_the_exit_status() {
    let pty = Pty::spawn(&shell("exit 3"), SIZE).unwrap();
    assert_eq!(pty.leader().wait(), Some(Exit::Code(3)));
}

#[test]
fn leader_wait_reports_the_signal_that_ended_the_child() {
    let pty = Pty::spawn(&shell("kill -9 $$"), SIZE).unwrap();
    assert_eq!(pty.leader().wait(), Some(Exit::Signal(9)));
}

#[test]
fn leader_wait_leaves_the_child_to_try_wait() {
    let mut pty = Pty::spawn(&shell("exit 3"), SIZE).unwrap();
    assert_eq!(pty.leader().wait(), Some(Exit::Code(3)));
    assert_eq!(
        pty.try_wait().unwrap().and_then(|status| status.code()),
        Some(3)
    );
}

#[test]
fn leader_wait_of_a_reaped_child_is_absent() {
    let mut pty = Pty::spawn(&shell("exit 3"), SIZE).unwrap();
    pty.wait().unwrap();
    assert_eq!(pty.leader().wait(), None);
}

#[test]
fn exit_with_status_zero_is_a_success() {
    assert!(Exit::Code(0).success());
}

#[test]
fn exit_with_another_status_or_a_signal_is_a_failure() {
    assert!(!Exit::Code(3).success());
    assert!(!Exit::Signal(0).success());
}

fn refused(program: &Program) -> ErrorKind {
    Pty::spawn(program, SIZE).err().unwrap().kind()
}

#[test]
fn spawn_fails_for_a_missing_program() {
    assert_eq!(
        refused(&starter().command("/nonexistent/dartel-shell")),
        ErrorKind::NotFound
    );
}

#[test]
fn spawn_fails_for_a_program_that_cannot_run() {
    assert_eq!(
        refused(&starter().command(env::temp_dir())),
        ErrorKind::PermissionDenied
    );
}

#[cfg(not(target_os = "macos"))]
#[test]
fn spawn_fails_for_a_missing_helper() {
    let starter = Starter::new("/nonexistent/dartel", [MODE]);
    assert_eq!(refused(&starter.command("/bin/sh")), ErrorKind::NotFound);
}

#[cfg(not(target_os = "macos"))]
#[test]
fn spawn_fails_for_a_helper_that_starts_no_program() {
    let starter = Starter::new("/bin/sh", ["-c", "exit 2"]);
    assert_eq!(
        Pty::spawn(&starter.command("/bin/sh"), SIZE)
            .err()
            .unwrap()
            .to_string(),
        "the helper started no program"
    );
}

fn nul() -> Program {
    let mut program = shell("printf done");
    program.command.env("SET", "a\0b");
    program
}

#[test]
fn spawn_fails_for_a_variable_that_holds_a_nul() {
    assert_eq!(refused(&nul()), ErrorKind::InvalidInput);
}

#[test]
fn begin_fails_for_a_variable_that_holds_a_nul() {
    assert_eq!(
        Pty::begin(&nul(), SIZE).err().unwrap().kind(),
        ErrorKind::InvalidInput
    );
}

fn parts(helper: &Command) -> (&OsStr, Vec<&OsStr>) {
    (helper.get_program(), helper.get_args().collect())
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

struct Counted {
    starter: Starter,
    directory: PathBuf,
}

impl Counted {
    fn new(name: &str, before: &str) -> Counted {
        let directory = scratch(name);
        let starter = Starter::new(
            "/bin/sh",
            [
                "-c".into(),
                format!(
                    "echo run >>\"$2/runs\"; {before} exec \"$0\" --exact \
                     starts_the_program_of_another_test -- \"$1\" >/dev/null"
                )
                .into(),
                env::current_exe().unwrap().into_os_string(),
                HELPER.into(),
                directory.clone().into_os_string(),
            ],
        );
        Counted { starter, directory }
    }

    fn runs(&self) -> usize {
        fs::read_to_string(self.directory.join("runs")).map_or(0, |text| text.lines().count())
    }

    fn shell(&self, script: &str) -> Program {
        let mut program = self.starter.command("/bin/sh");
        program.command.arg("-c").arg(script);
        program
    }

    fn reaches(&self, runs: usize) -> bool {
        becomes(true, || self.runs() == runs)
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

fn shown(pty: &Pty) -> String {
    read_until(&mut pty.reader().unwrap(), "done")
}

#[test]
fn spawn_uses_the_helper_that_waits() {
    let counted = Counted::new("spawn-waits", "");
    counted.starter.prepare();
    let pty = Pty::spawn(&counted.shell("printf done"), SIZE).unwrap();
    assert!(shown(&pty).contains("done"));
    assert_eq!(counted.runs(), 1);
}

#[test]
fn begin_uses_the_helper_that_waits() {
    let counted = Counted::new("begin-waits", "");
    counted.starter.prepare();
    let pty = Pty::begin(&counted.shell("printf done"), SIZE).unwrap();
    assert!(shown(&pty).contains("done"));
    assert_eq!(counted.runs(), 1);
}

#[test]
fn program_of_a_waiting_helper_sees_the_size_of_its_start() {
    let counted = Counted::new("size", "");
    counted.starter.prepare();
    let pty = Pty::begin(&counted.shell("stty size; printf done"), SIZE).unwrap();
    assert!(shown(&pty).contains("24 80"));
}

#[test]
fn prepare_starts_no_second_helper_beside_a_waiting_one() {
    let counted = Counted::new("second", "");
    counted.starter.prepare();
    counted.starter.prepare();
    let pty = Pty::spawn(&counted.shell("printf done"), SIZE).unwrap();
    assert!(shown(&pty).contains("done"));
    assert_eq!(counted.runs(), 1);
}

#[cfg(not(target_os = "macos"))]
#[test]
fn start_without_a_waiting_helper_runs_a_helper_of_its_own() {
    let counted = Counted::new("own", "");
    counted.starter.prepare();
    let first = Pty::spawn(&counted.shell("printf done"), SIZE).unwrap();
    let second = Pty::spawn(&counted.shell("printf done"), SIZE).unwrap();
    assert!(shown(&first).contains("done"));
    assert!(shown(&second).contains("done"));
    assert_eq!(counted.runs(), 2);
}

#[cfg(not(target_os = "macos"))]
#[test]
fn spawn_runs_another_helper_when_the_waiting_one_ended() {
    let counted = Counted::new("ended", "[ \"$(wc -l <\"$2/runs\")\" -gt 1 ] || exit 2;");
    counted.starter.prepare();
    let pty = Pty::spawn(&counted.shell("printf done"), SIZE).unwrap();
    assert!(shown(&pty).contains("done"));
    assert_eq!(counted.runs(), 2);
}

#[cfg(target_os = "macos")]
#[test]
fn start_without_a_waiting_helper_runs_no_helper() {
    let counted = Counted::new("none", "");
    let pty = Pty::spawn(&counted.shell("printf done"), SIZE).unwrap();
    assert!(shown(&pty).contains("done"));
    assert_eq!(counted.runs(), 0);
}

#[cfg(target_os = "macos")]
#[test]
fn spawn_runs_no_other_helper_when_the_waiting_one_ended() {
    let counted = Counted::new("ended", "exit 2;");
    counted.starter.prepare();
    let pty = Pty::spawn(&counted.shell("printf done"), SIZE).unwrap();
    assert!(shown(&pty).contains("done"));
    assert_eq!(counted.runs(), 1);
}

#[test]
fn prepare_first_keeps_a_helper_only_where_a_start_without_one_takes_longer() {
    let counted = Counted::new("first", "");
    counted.starter.prepare_first();
    let pty = Pty::spawn(&counted.shell("printf done"), SIZE).unwrap();
    assert!(shown(&pty).contains("done"));
    assert_eq!(counted.runs(), usize::from(!cfg!(target_os = "macos")));
}

#[test]
fn prepared_program_starts_in_the_helper_that_waits() {
    let counted = Counted::new("prepared", "");
    let mut program = counted.shell("printf \"$DARTEL_TEST\"; printf done");
    program.command.env("DARTEL_TEST", "set");
    program.prepare();
    let pty = Pty::spawn(&program, SIZE).unwrap();
    assert!(shown(&pty).contains("setdone"));
    assert_eq!(counted.runs(), 1);
}

#[test]
fn helper_of_a_prepared_program_takes_the_other_value_of_the_next_one() {
    let counted = Counted::new("value", "");
    let mut program = counted.shell("printf \"$DARTEL_TEST\"; printf done");
    program.command.env("DARTEL_TEST", "first");
    program.prepare();
    program.command.env("DARTEL_TEST", "second");
    let pty = Pty::spawn(&program, SIZE).unwrap();
    assert!(shown(&pty).contains("seconddone"));
    assert_eq!(counted.runs(), 1);
}

#[test]
fn variables_of_a_prepared_program_reach_no_other_program() {
    let counted = Counted::new("other", "");
    let mut program = counted.shell("printf done");
    program.command.env("DARTEL_TEST", "set");
    program.prepare();
    let other = counted.shell("printf \"${DARTEL_TEST-unset}\"; printf done");
    let pty = Pty::spawn(&other, SIZE).unwrap();
    assert!(shown(&pty).contains("unsetdone"));
}

#[test]
fn prepare_next_starts_a_helper_for_the_next_program() {
    let counted = Counted::new("next", "");
    counted.starter.prepare_next();
    assert!(counted.reaches(1));
}

#[test]
fn waiting_helper_ends_when_the_starter_goes_away() {
    let mut counted = Counted::new("away", "cat; echo run >>\"$2/runs\"; exit 0;");
    counted.starter.prepare();
    assert!(counted.reaches(1));
    counted.starter = starter();
    assert!(counted.reaches(2));
}

#[test]
fn terminal_ends_with_a_helper_that_never_takes_it() {
    let program = Starter::new("/bin/sh", ["-c", "sleep 0.2"]).command("/bin/sh");
    program.prepare();
    let pty = Pty::begin(&program, SIZE).unwrap();
    let mut output = String::new();
    let _ = pty.reader().unwrap().read_to_string(&mut output);
    assert_eq!(output, "");
}

#[test]
fn helper_without_a_request_starts_no_program() {
    let (link, end) = UnixStream::pair().unwrap();
    drop(link);
    let status = starter()
        .helper()
        .stdin(OwnedFd::from(end))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn arguments_reach_the_program_unchanged() {
    let mut program = shell("printf '[%s]' \"$@\"; printf done");
    program
        .command
        .args(["name", "", "two words", "\u{3042}\n"]);
    let pty = Pty::spawn(&program, SIZE).unwrap();
    assert!(shown(&pty).contains("[][two words][\u{3042}\r\n]done"));
}

#[test]
fn variables_of_the_program_are_set_and_removed() {
    let mut program = shell("printf '%s,%s,%s.done' \"$SET\" \"${EMPTY-unset}\" \"${PATH-unset}\"");
    program
        .command
        .env("SET", "a=b")
        .env("EMPTY", "")
        .env_remove("PATH");
    let pty = Pty::spawn(&program, SIZE).unwrap();
    assert!(shown(&pty).contains("a=b,,"));
}

#[test]
fn login_shell_sets_the_terminal_environment() {
    let command = login_shell(None, None, 0, None, None);
    assert_eq!(
        variable(&command, "TERM").as_deref(),
        Some(OsStr::new("xterm-256color"))
    );
    assert_eq!(
        variable(&command, "COLORTERM").as_deref(),
        Some(OsStr::new("truecolor"))
    );
}

#[test]
fn login_shell_passes_the_executable_in_dartel_bin() {
    assert_eq!(
        variable(
            &login_shell(None, Some("/opt/dartel/bin/dartel".into()), 0, None, None),
            "DARTEL_BIN"
        )
        .as_deref(),
        Some(OsStr::new("/opt/dartel/bin/dartel"))
    );
}

#[test]
fn login_shell_removes_dartel_bin_without_an_executable() {
    let command = login_shell(None, None, 0, None, None);
    assert_eq!(
        command
            .get_envs()
            .find(|(key, _)| *key == OsStr::new("DARTEL_BIN")),
        Some((OsStr::new("DARTEL_BIN"), None))
    );
}

#[test]
fn login_shell_removes_dartel_bin_for_a_relative_executable() {
    let command = login_shell(None, Some("target/debug/dartel".into()), 0, None, None);
    assert_eq!(
        command
            .get_envs()
            .find(|(key, _)| *key == OsStr::new("DARTEL_BIN")),
        Some((OsStr::new("DARTEL_BIN"), None))
    );
}

#[test]
fn login_shell_passes_the_session_id_in_dartel_session() {
    assert_eq!(
        variable(&login_shell(None, None, 42, None, None), "DARTEL_SESSION").as_deref(),
        Some(OsStr::new("42"))
    );
}

#[test]
fn login_shell_passes_the_socket_in_dartel_socket() {
    assert_eq!(
        variable(
            &login_shell(
                None,
                None,
                0,
                Some(Path::new("/home/u/.local/state/dartel/control-7.sock")),
                None
            ),
            "DARTEL_SOCKET"
        )
        .as_deref(),
        Some(OsStr::new("/home/u/.local/state/dartel/control-7.sock"))
    );
}

#[test]
fn login_shell_removes_dartel_socket_without_a_socket() {
    let command = login_shell(None, None, 0, None, None);
    assert_eq!(
        command
            .get_envs()
            .find(|(key, _)| *key == OsStr::new("DARTEL_SOCKET")),
        Some((OsStr::new("DARTEL_SOCKET"), None))
    );
}

#[test]
fn login_shell_sets_the_given_lang() {
    assert_eq!(
        variable(
            &login_shell(None, None, 0, None, Some("ja_JP.UTF-8")),
            "LANG"
        )
        .as_deref(),
        Some(OsStr::new("ja_JP.UTF-8"))
    );
}

#[test]
fn start_directory_is_the_home_directory_when_it_exists() {
    assert_eq!(
        start_directory(Some(env::temp_dir().into_os_string())),
        Some(env::temp_dir())
    );
}

#[test]
fn start_directory_is_absent_without_a_home() {
    assert_eq!(start_directory(None), None);
}

#[test]
fn start_directory_is_absent_when_home_is_not_a_directory() {
    assert_eq!(
        start_directory(Some("/nonexistent/dartel-home".into())),
        None
    );
}

#[test]
fn locale_is_missing_without_any_locale_variable() {
    assert!(missing_locale(&[None, None, None]));
}

#[test]
fn locale_is_missing_when_every_locale_variable_is_empty() {
    assert!(missing_locale(&[
        Some(OsString::new()),
        Some(OsString::new()),
        Some(OsString::new())
    ]));
}

#[test]
fn locale_is_present_when_lang_is_set() {
    assert!(!missing_locale(&[None, None, Some("ja_JP.UTF-8".into())]));
}

#[test]
fn locale_is_present_when_lc_ctype_is_set() {
    assert!(!missing_locale(&[None, Some("UTF-8".into()), None]));
}

#[test]
fn locale_is_present_when_lc_all_is_set() {
    assert!(!missing_locale(&[Some("C".into()), None, None]));
}

#[test]
fn login_shell_starts_in_the_home_directory() {
    assert_eq!(
        login_shell(None, None, 0, None, None)
            .get_current_dir()
            .map(Path::to_path_buf),
        start_directory(env::var_os("HOME"))
    );
}

#[test]
fn login_shell_starts_in_the_given_directory() {
    assert_eq!(
        login_shell(Some(env::temp_dir()), None, 0, None, None)
            .get_current_dir()
            .map(Path::to_path_buf),
        Some(env::temp_dir())
    );
}

#[test]
fn login_shell_falls_back_to_home_for_a_missing_directory() {
    assert_eq!(
        login_shell(
            Some("/nonexistent/dartel-directory".into()),
            None,
            0,
            None,
            None
        )
        .get_current_dir()
        .map(Path::to_path_buf),
        start_directory(env::var_os("HOME"))
    );
}

fn ended(program: &Program) -> (String, Option<i32>) {
    let mut pty = Pty::begin(program, SIZE).unwrap();
    let output = read_until(&mut pty.reader().unwrap(), "\n");
    (output, pty.wait().unwrap().code())
}

#[test]
fn program_runs_the_given_program() {
    assert_eq!(program(None, None, 0, None, None).get_program(), "/bin/sh");
}

#[test]
fn program_sets_the_terminal_environment() {
    let command = program(None, None, 0, None, None);
    assert_eq!(
        variable(&command, "TERM").as_deref(),
        Some(OsStr::new("xterm-256color"))
    );
    assert_eq!(
        variable(&command, "COLORTERM").as_deref(),
        Some(OsStr::new("truecolor"))
    );
}

#[test]
fn program_passes_the_dartel_variables_and_the_given_lang() {
    let command = program(
        None,
        Some("/opt/dartel/bin/dartel".into()),
        42,
        Some(Path::new("/tmp/dartel-501/dartel.sock")),
        Some("ja_JP.UTF-8"),
    );
    assert_eq!(
        ["DARTEL_BIN", "DARTEL_SESSION", "DARTEL_SOCKET", "LANG"]
            .map(|name| variable(&command, name)),
        [
            Some("/opt/dartel/bin/dartel".into()),
            Some("42".into()),
            Some("/tmp/dartel-501/dartel.sock".into()),
            Some("ja_JP.UTF-8".into())
        ]
    );
}

#[test]
fn program_starts_in_the_given_directory() {
    assert_eq!(
        program(Some(env::temp_dir()), None, 0, None, None)
            .get_current_dir()
            .map(Path::to_path_buf),
        Some(env::temp_dir())
    );
}

#[test]
fn program_falls_back_to_home_for_a_missing_directory() {
    assert_eq!(
        program(
            Some("/nonexistent/dartel-directory".into()),
            None,
            0,
            None,
            None
        )
        .get_current_dir()
        .map(Path::to_path_buf),
        start_directory(env::var_os("HOME"))
    );
}

#[test]
fn program_reaches_the_child_with_its_session_and_directory() {
    let mut program = starter().program(
        OsStr::new("/bin/sh"),
        Some(env::temp_dir()),
        None,
        7,
        None,
        None,
    );
    program
        .command
        .arg("-c")
        .arg("printf '%s:%s.\\n' \"$DARTEL_SESSION\" \"$(pwd -P)\"");
    assert_eq!(
        ended(&program),
        (
            format!(
                "7:{}.\r\n",
                fs::canonicalize(env::temp_dir()).unwrap().display()
            ),
            Some(0)
        )
    );
}

#[test]
fn begin_shows_a_missing_program_and_exits_with_127() {
    let (output, code) = ended(&starter().command("/nonexistent/dartel-shell"));
    assert!(output.starts_with("dartel: cannot start /nonexistent/dartel-shell: "));
    assert_eq!(code, Some(127));
}

#[test]
fn begin_shows_a_program_that_cannot_run_and_exits_with_126() {
    let directory = env::temp_dir();
    let (output, code) = ended(&starter().command(&directory));
    assert!(output.starts_with(&format!("dartel: cannot start {}: ", directory.display())));
    assert_eq!(code, Some(126));
}

#[cfg(not(target_os = "macos"))]
#[test]
fn begin_shows_a_missing_helper_and_exits_with_127() {
    let (output, code) = ended(&Starter::new("/nonexistent/dartel", [MODE]).command("/bin/sh"));
    assert!(output.starts_with("dartel: cannot start /bin/sh through /nonexistent/dartel: "));
    assert_eq!(code, Some(127));
}

#[cfg(not(target_os = "macos"))]
#[test]
fn begin_shows_a_helper_that_cannot_run_and_exits_with_126() {
    let (output, code) = ended(&Starter::new(env::temp_dir(), [MODE]).command("/bin/sh"));
    assert!(output.starts_with("dartel: cannot start /bin/sh through "));
    assert_eq!(code, Some(126));
}

#[test]
fn host_name_is_not_empty() {
    assert_ne!(host_name(), "");
}

#[test]
fn hangup_ends_the_child_with_a_signal() {
    let mut pty = Pty::spawn(&shell("sleep 30"), SIZE).unwrap();
    pty.hangup().unwrap();
    assert_eq!(pty.wait().unwrap().signal(), Some(1));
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

fn interactive_shell(job: &str) -> Pty {
    let mut program = starter().command("/bin/sh");
    program.command.arg("-i");
    let pty = Pty::spawn(&program, SIZE).unwrap();
    pty.writer()
        .unwrap()
        .write_all(format!("{job}\n").as_bytes())
        .unwrap();
    pty
}

fn becomes(expected: bool, busy: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(30);
    while busy() != expected {
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    true
}

#[test]
fn shell_without_a_foreground_job_is_not_busy() {
    let pty = Pty::spawn(&shell("read line"), SIZE).unwrap();
    assert!(!pty.busy());
}

#[test]
fn foreground_job_of_an_interactive_shell_makes_it_busy() {
    let pty = interactive_shell("sleep 30");
    assert!(becomes(true, || pty.busy()));
}

#[test]
fn interactive_shell_is_not_busy_after_its_job_ends() {
    let pty = interactive_shell("sleep 1");
    assert!(becomes(true, || pty.busy()));
    assert!(becomes(false, || pty.busy()));
}

#[test]
fn terminal_that_hands_over_lines_is_canonical() {
    let pty = Pty::spawn(&shell("read line"), SIZE).unwrap();
    assert!(!pty.noncanonical());
}

#[test]
fn terminal_that_hands_over_characters_is_noncanonical() {
    let pty = Pty::spawn(&shell("stty -icanon; sleep 30"), SIZE).unwrap();
    assert!(becomes(true, || pty.noncanonical()));
}

#[test]
fn foreground_names_the_process_of_the_shell() {
    let pty = Pty::spawn(&shell("echo $$"), SIZE).unwrap();
    assert_eq!(
        read_until(&mut pty.reader().unwrap(), "\n").trim_end(),
        pty.foreground().unwrap().shell().to_string()
    );
}

#[test]
fn foreground_of_a_shell_without_a_job_is_not_busy() {
    let pty = Pty::spawn(&shell("read line"), SIZE).unwrap();
    assert!(!pty.foreground().unwrap().busy());
}

#[test]
fn foreground_job_of_an_interactive_shell_makes_the_foreground_busy() {
    let pty = interactive_shell("sleep 30");
    let foreground = pty.foreground().unwrap();
    assert!(becomes(true, || foreground.busy()));
}

#[test]
fn foreground_is_not_busy_after_the_job_ends() {
    let pty = interactive_shell("sleep 1");
    let foreground = pty.foreground().unwrap();
    assert!(becomes(true, || foreground.busy()));
    assert!(becomes(false, || foreground.busy()));
}

#[test]
fn foreground_keeps_answering_after_the_pty_is_dropped() {
    let foreground = interactive_shell("sleep 30").foreground().unwrap();
    assert!(becomes(true, || foreground.busy()));
}

#[test]
fn foreground_of_a_terminal_that_hands_over_lines_is_canonical() {
    let pty = Pty::spawn(&shell("read line"), SIZE).unwrap();
    assert!(!pty.foreground().unwrap().noncanonical());
}

#[test]
fn foreground_of_a_terminal_that_hands_over_characters_is_noncanonical() {
    let pty = Pty::spawn(&shell("stty -icanon; sleep 30"), SIZE).unwrap();
    let foreground = pty.foreground().unwrap();
    assert!(becomes(true, || foreground.noncanonical()));
}

#[test]
fn foreground_hides_input_while_a_line_is_read_without_echo() {
    let pty = Pty::spawn(&shell("stty -echo; read line"), SIZE).unwrap();
    let foreground = pty.foreground().unwrap();
    assert!(becomes(true, || foreground.hides_input()));
}

#[test]
fn foreground_hides_input_while_keys_are_read_one_by_one_with_only_newlines_echoed() {
    let pty = Pty::spawn(&shell("stty -echo -icanon echonl; read line"), SIZE).unwrap();
    let foreground = pty.foreground().unwrap();
    assert!(becomes(true, || foreground.hides_input()));
}

#[test]
fn foreground_shows_input_while_the_terminal_echoes() {
    let pty = Pty::spawn(&shell("printf ready; read line"), SIZE).unwrap();
    read_until(&mut pty.reader().unwrap(), "ready");
    assert!(!pty.foreground().unwrap().hides_input());
}

#[test]
fn foreground_shows_input_again_after_the_echo_is_back() {
    let pty = Pty::spawn(&shell("stty -echo; read line; stty echo; read line"), SIZE).unwrap();
    let foreground = pty.foreground().unwrap();
    assert!(becomes(true, || foreground.hides_input()));
    pty.writer().unwrap().write_all(b"secret\n").unwrap();
    assert!(becomes(false, || foreground.hides_input()));
}

#[test]
fn raw_terminal_without_echo_hides_no_input() {
    let pty = Pty::spawn(&shell("stty raw -echo; printf ready; read line"), SIZE).unwrap();
    read_until(&mut pty.reader().unwrap(), "ready");
    assert!(!pty.foreground().unwrap().hides_input());
}

#[test]
fn kill_job_ends_a_job_that_ignores_hangup_and_terminate() {
    let pty = interactive_shell("sh -c 'trap \"\" HUP TERM; sleep 30'");
    assert!(becomes(true, || pty.busy()));
    pty.kill_job().unwrap();
    assert!(becomes(false, || pty.busy()));
}

#[test]
fn kill_job_leaves_the_shell_running() {
    let mut pty = interactive_shell("sleep 30");
    assert!(becomes(true, || pty.busy()));
    pty.kill_job().unwrap();
    assert!(becomes(false, || pty.busy()));
    assert!(pty.try_wait().unwrap().is_none());
}

#[test]
fn kill_job_without_a_job_succeeds() {
    let mut pty = Pty::spawn(&shell("read line"), SIZE).unwrap();
    pty.kill_job().unwrap();
    assert!(pty.try_wait().unwrap().is_none());
}

#[test]
fn spawned_child_runs_in_the_command_directory() {
    let mut program = shell("pwd; printf done");
    program.command.current_dir("/");
    let pty = Pty::spawn(&program, SIZE).unwrap();
    assert!(read_until(&mut pty.reader().unwrap(), "done").contains("/\r\n"));
}

#[test]
fn script_without_an_interpreter_line_runs_in_the_shell() {
    let directory = scratch("script");
    let written = Command::new("/bin/sh")
        .arg("-c")
        .arg("printf 'printf \"%%s in %%s.\" \"$1\" \"$PLACE\"' >script; chmod 755 script")
        .current_dir(&directory)
        .status()
        .unwrap();
    assert!(written.success());
    let mut program = starter().command("./script");
    program
        .command
        .arg("run")
        .env("PLACE", "sh")
        .current_dir(&directory);
    let pty = Pty::spawn(&program, SIZE).unwrap();
    let output = read_until(&mut pty.reader().unwrap(), "sh.");
    fs::remove_dir_all(&directory).unwrap();
    assert!(output.contains("run in sh."), "{output}");
}

#[test]
fn login_shell_starts_with_a_dash_prefixed_name() {
    let mut program = starter().login_shell(None, None, 0, None, None);
    let name = Path::new(program.command.get_program())
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    program.command.arg("-c").arg("printf 'name=%s.' \"$0\"");
    let pty = Pty::spawn(&program, SIZE).unwrap();
    assert!(
        read_until(&mut pty.reader().unwrap(), &format!("name=-{name}."))
            .contains(&format!("name=-{name}."))
    );
}

#[test]
fn user_shell_is_the_value_of_shell() {
    assert_eq!(user_shell(Some("/usr/bin/fish".into())), "/usr/bin/fish");
}

#[test]
fn user_shell_is_the_default_shell_without_a_value() {
    assert_eq!(user_shell(None), DEFAULT_SHELL);
}

#[test]
fn user_shell_is_the_default_shell_for_an_empty_value() {
    assert_eq!(user_shell(Some(OsString::new())), DEFAULT_SHELL);
}

#[test]
fn size_of_a_terminal_is_its_window_size() {
    let (master, slave) = pair();
    tcsetwinsize(&master, SIZE.into()).unwrap();
    assert_eq!(Size::of(&slave).unwrap(), SIZE);
}

#[test]
fn applied_size_is_the_window_size_of_the_terminal() {
    let (_master, slave) = pair();
    SIZE.apply(&slave).unwrap();
    assert_eq!(Size::of(&slave).unwrap(), SIZE);
}

#[test]
fn size_applied_to_a_file_that_is_not_a_terminal_is_an_error() {
    assert!(SIZE.apply(File::open("/dev/null").unwrap()).is_err());
}

#[test]
fn size_of_a_file_that_is_not_a_terminal_is_an_error() {
    assert!(Size::of(File::open("/dev/null").unwrap()).is_err());
}
