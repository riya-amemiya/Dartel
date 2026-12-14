#![cfg(unix)]

use std::cell::RefCell;
use std::env;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, ErrorKind, Write};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{self, ExitStatus};
use std::sync::atomic::{AtomicUsize, Ordering};

use dartel_remote::autostart::{
    Error, LABEL, Plan, Step, UNIT, agent, install, installed, launchctl, plan, plist, systemctl,
    unit, user_unit,
};

const EXECUTABLE: &str = "/Applications/Dartel.app/Contents/MacOS/dartel";

static SCRATCH: AtomicUsize = AtomicUsize::new(0);

struct Refusing;

impl Write for Refusing {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(ErrorKind::BrokenPipe.into())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn scratch() -> PathBuf {
    let directory = env::temp_dir().join(format!(
        "dartel-autostart-{}-{}",
        process::id(),
        SCRATCH.fetch_add(1, Ordering::Relaxed)
    ));
    if directory.exists() {
        fs::remove_dir_all(&directory).unwrap();
    }
    fs::create_dir_all(&directory).unwrap();
    directory
}

fn step(program: &'static str, arguments: &[&str], required: bool) -> Step {
    Step {
        program,
        arguments: arguments.iter().map(|word| (*word).to_owned()).collect(),
        required,
    }
}

fn status(code: i32) -> ExitStatus {
    ExitStatus::from_raw(code << 8)
}

fn planned(file: PathBuf, steps: Vec<Step>) -> Plan {
    Plan {
        file,
        text: "text\n".to_owned(),
        steps,
    }
}

fn three() -> Vec<Step> {
    vec![
        step("first", &["a"], true),
        step("second", &["b"], false),
        step("third", &["c", "d"], true),
    ]
}

fn ran(plan: &Plan, codes: &[i32]) -> (Result<(), Error>, Vec<String>, Vec<u8>) {
    let seen = RefCell::new(Vec::new());
    let mut output = Vec::new();
    let result = install(
        plan,
        |step| {
            let mut seen = seen.borrow_mut();
            let code = codes[seen.len()];
            seen.push(step.to_string());
            Ok(status(code))
        },
        &mut output,
    );
    (result, seen.into_inner(), output)
}

#[test]
fn plist_runs_the_executable_with_serve_foreground_at_load() {
    assert_eq!(
        plist(Path::new(EXECUTABLE)),
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{LABEL}</string>
    <key>ProgramArguments</key>
    <array>
        <string>{EXECUTABLE}</string>
        <string>serve</string>
        <string>--foreground</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
</dict>
</plist>
"#
        )
    );
}

#[test]
fn plist_escapes_the_markup_characters_of_the_path() {
    assert!(
        plist(Path::new("/Apps/A&B <new>/dartel"))
            .contains("<string>/Apps/A&amp;B &lt;new&gt;/dartel</string>")
    );
}

#[test]
fn plist_escapes_the_quotes_of_the_path() {
    assert!(
        plist(Path::new("/Apps/\"A\" 'B'/dartel"))
            .contains("<string>/Apps/&quot;A&quot; &#39;B&#39;/dartel</string>")
    );
}

#[test]
fn plist_label_names_the_serve_agent_of_dartel() {
    assert_eq!(LABEL, "com.tokidux.dartel.serve");
}

#[test]
fn unit_runs_the_executable_with_serve_foreground_for_the_default_target() {
    assert_eq!(
        unit(Path::new("/usr/local/bin/dartel")),
        "[Unit]
Description=Dartel remote host

[Service]
ExecStart=\"/usr/local/bin/dartel\" serve --foreground

[Install]
WantedBy=default.target
"
    );
}

#[test]
fn unit_quotes_spaces_and_escapes_quotes_backslashes_percents_and_dollars() {
    assert!(
        unit(Path::new("/opt/my apps/\"d\\\" 100%$/dartel")).contains(
            "ExecStart=\"/opt/my apps/\\\"d\\\\\\\" 100%%$$/dartel\" serve --foreground\n"
        )
    );
}

#[test]
fn unit_name_is_dartel_serve() {
    assert_eq!(UNIT, "dartel-serve.service");
}

#[test]
fn agent_lies_under_library_launch_agents_of_the_home_directory() {
    assert_eq!(
        agent(Path::new("/Users/ada")),
        Path::new("/Users/ada/Library/LaunchAgents/com.tokidux.dartel.serve.plist")
    );
}

#[test]
fn user_unit_lies_under_xdg_config_home() {
    assert_eq!(
        user_unit(Path::new("/home/ada"), Some(OsStr::new("/xdg/config"))),
        Path::new("/xdg/config/systemd/user/dartel-serve.service")
    );
}

#[test]
fn user_unit_lies_under_dot_config_without_xdg_config_home() {
    assert_eq!(
        user_unit(Path::new("/home/ada"), None),
        Path::new("/home/ada/.config/systemd/user/dartel-serve.service")
    );
}

#[test]
fn user_unit_ignores_an_empty_or_relative_xdg_config_home() {
    for value in ["", "config"] {
        assert_eq!(
            user_unit(Path::new("/home/ada"), Some(OsStr::new(value))),
            Path::new("/home/ada/.config/systemd/user/dartel-serve.service")
        );
    }
}

#[test]
fn launchctl_boots_out_an_old_agent_and_then_bootstraps_the_file() {
    assert_eq!(
        launchctl(501, Path::new("/Users/ada/Library/LaunchAgents/a.plist")),
        [
            step(
                "launchctl",
                &[
                    "bootout",
                    "gui/501",
                    "/Users/ada/Library/LaunchAgents/a.plist"
                ],
                false
            ),
            step(
                "launchctl",
                &[
                    "bootstrap",
                    "gui/501",
                    "/Users/ada/Library/LaunchAgents/a.plist"
                ],
                true
            ),
        ]
    );
}

#[test]
fn systemctl_reloads_the_units_and_then_enables_and_starts_the_unit() {
    assert_eq!(
        systemctl(),
        [
            step("systemctl", &["--user", "daemon-reload"], true),
            step(
                "systemctl",
                &["--user", "enable", "--now", "dartel-serve.service"],
                true
            ),
        ]
    );
}

#[cfg(target_os = "macos")]
#[test]
fn plan_writes_a_launch_agent_on_macos() {
    let plan = plan(Path::new("/Users/ada"), None, Path::new(EXECUTABLE));
    assert_eq!(plan.file, agent(Path::new("/Users/ada")));
    assert_eq!(plan.text, plist(Path::new(EXECUTABLE)));
    assert_eq!(
        plan.steps,
        launchctl(rustix::process::getuid().as_raw(), &plan.file)
    );
}

#[cfg(not(target_os = "macos"))]
#[test]
fn plan_writes_a_systemd_user_unit_on_linux() {
    let plan = plan(
        Path::new("/home/ada"),
        Some(OsStr::new("/xdg/config")),
        Path::new("/usr/bin/dartel"),
    );
    assert_eq!(
        plan.file,
        user_unit(Path::new("/home/ada"), Some(OsStr::new("/xdg/config")))
    );
    assert_eq!(plan.text, unit(Path::new("/usr/bin/dartel")));
    assert_eq!(plan.steps, systemctl());
}

#[test]
fn install_writes_the_file_runs_every_step_in_order_and_names_the_file() {
    let directory = scratch();
    let file = directory.join("dartel-serve.service");
    let (result, seen, output) = ran(&planned(file.clone(), three()), &[0, 0, 0]);
    assert!(result.is_ok());
    assert_eq!(seen, ["first a", "second b", "third c d"]);
    assert_eq!(fs::read_to_string(&file).unwrap(), "text\n");
    assert_eq!(
        String::from_utf8(output).unwrap(),
        format!("{}\n", installed(&file))
    );
}

#[test]
fn installed_names_the_file_that_starts_the_host() {
    assert_eq!(
        installed(Path::new(
            "/home/ada/.config/systemd/user/dartel-serve.service"
        )),
        "the host starts at login from /home/ada/.config/systemd/user/dartel-serve.service"
    );
}

#[test]
fn install_creates_the_missing_directories_of_the_file() {
    let directory = scratch();
    let file = directory.join("systemd/user/dartel-serve.service");
    let (result, _, _) = ran(&planned(file.clone(), Vec::new()), &[]);
    assert!(result.is_ok());
    assert!(file.exists());
}

#[test]
fn install_replaces_an_older_file() {
    let directory = scratch();
    let file = directory.join("dartel-serve.service");
    fs::write(&file, "old\n").unwrap();
    let (result, _, _) = ran(&planned(file.clone(), Vec::new()), &[]);
    assert!(result.is_ok());
    assert_eq!(fs::read_to_string(&file).unwrap(), "text\n");
}

#[test]
fn install_goes_on_past_an_optional_step_that_fails() {
    let directory = scratch();
    let (result, seen, _) = ran(&planned(directory.join("a"), three()), &[0, 3, 0]);
    assert!(result.is_ok());
    assert_eq!(seen.len(), 3);
}

#[test]
fn install_stops_at_a_required_step_that_fails() {
    let directory = scratch();
    let (result, seen, output) = ran(&planned(directory.join("a"), three()), &[1, 0, 0]);
    assert!(matches!(
        result,
        Err(Error::Failed(step, status)) if step == "first a" && status.code() == Some(1)
    ));
    assert_eq!(seen, ["first a"]);
    assert_eq!(output, Vec::<u8>::new());
}

#[test]
fn install_reports_a_step_that_cannot_run() {
    let directory = scratch();
    let plan = planned(directory.join("a"), three());
    let result = install(
        &plan,
        |_| Err(io::Error::from(ErrorKind::NotFound)),
        io::sink(),
    );
    assert!(matches!(
        result,
        Err(Error::Run(step, error)) if step == "first a" && error.kind() == ErrorKind::NotFound
    ));
}

#[test]
fn install_reports_a_file_that_cannot_be_written() {
    let (result, seen, _) = ran(&planned(PathBuf::from("/"), three()), &[0, 0, 0]);
    assert!(matches!(result, Err(Error::Write(path, _)) if path == Path::new("/")));
    assert_eq!(seen, Vec::<String>::new());
}

#[test]
fn install_reports_a_directory_that_cannot_be_created() {
    let directory = scratch();
    fs::write(directory.join("blocked"), "").unwrap();
    let file = directory.join("blocked/user/dartel-serve.service");
    let (result, seen, _) = ran(&planned(file.clone(), three()), &[0, 0, 0]);
    assert!(matches!(result, Err(Error::Write(path, _)) if path == file));
    assert_eq!(seen, Vec::<String>::new());
}

#[test]
fn install_reports_an_output_that_fails() {
    let directory = scratch();
    let plan = planned(directory.join("a"), Vec::new());
    assert!(matches!(
        install(&plan, |_| Ok(status(0)), Refusing),
        Err(Error::Output(_))
    ));
}

#[test]
fn step_prints_its_program_and_arguments() {
    assert_eq!(
        step("systemctl", &["--user", "daemon-reload"], true).to_string(),
        "systemctl --user daemon-reload"
    );
    assert_eq!(step("true", &[], true).to_string(), "true");
}

#[test]
fn errors_name_the_file_or_the_step() {
    for (error, text) in [
        (
            Error::Write(PathBuf::from("/a.plist"), io::Error::other("read-only")),
            "/a.plist could not be written: read-only".to_owned(),
        ),
        (
            Error::Run(
                "launchctl bootstrap".to_owned(),
                io::Error::other("missing"),
            ),
            "launchctl bootstrap could not run: missing".to_owned(),
        ),
        (
            Error::Failed("systemctl --user daemon-reload".to_owned(), status(1)),
            format!("systemctl --user daemon-reload failed with {}", status(1)),
        ),
        (
            Error::Output(io::Error::other("closed")),
            "closed".to_owned(),
        ),
    ] {
        assert_eq!(error.to_string(), text);
    }
}
