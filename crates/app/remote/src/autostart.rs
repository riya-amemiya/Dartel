use std::ffi::OsStr;
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitStatus;

pub const LABEL: &str = "com.tokidux.dartel.serve";
pub const UNIT: &str = "dartel-serve.service";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub program: &'static str,
    pub arguments: Vec<String>,
    pub required: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub file: PathBuf,
    pub text: String,
    pub steps: Vec<Step>,
}

#[derive(Debug)]
pub enum Error {
    Write(PathBuf, io::Error),
    Run(String, io::Error),
    Failed(String, ExitStatus),
    Output(io::Error),
}

impl fmt::Display for Step {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.program)?;
        for argument in &self.arguments {
            write!(formatter, " {argument}")?;
        }
        Ok(())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Write(path, error) => {
                write!(
                    formatter,
                    "{} could not be written: {error}",
                    path.display()
                )
            }
            Error::Run(step, error) => write!(formatter, "{step} could not run: {error}"),
            Error::Failed(step, status) => write!(formatter, "{step} failed with {status}"),
            Error::Output(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for Error {}

fn quoted(text: &str) -> String {
    let text = text
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('%', "%%")
        .replace('$', "$$");
    format!("\"{text}\"")
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[must_use]
pub fn plist(executable: &Path) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{LABEL}</string>
    <key>ProgramArguments</key>
    <array>
        <string>{}</string>
        <string>serve</string>
        <string>--foreground</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
</dict>
</plist>
"#,
        escaped(&executable.to_string_lossy())
    )
}

#[must_use]
pub fn unit(executable: &Path) -> String {
    format!(
        "[Unit]
Description=Dartel remote host

[Service]
ExecStart={} serve --foreground

[Install]
WantedBy=default.target
",
        quoted(&executable.to_string_lossy())
    )
}

#[must_use]
pub fn agent(home: &Path) -> PathBuf {
    home.join("Library/LaunchAgents")
        .join(format!("{LABEL}.plist"))
}

#[must_use]
pub fn user_unit(home: &Path, config_home: Option<&OsStr>) -> PathBuf {
    config_home
        .map(Path::new)
        .filter(|path| path.is_absolute())
        .map_or_else(|| home.join(".config"), Path::to_path_buf)
        .join("systemd/user")
        .join(UNIT)
}

#[must_use]
pub fn launchctl(uid: u32, file: &Path) -> Vec<Step> {
    let domain = format!("gui/{uid}");
    let file = file.to_string_lossy().into_owned();
    vec![
        Step {
            program: "launchctl",
            arguments: vec!["bootout".into(), domain.clone(), file.clone()],
            required: false,
        },
        Step {
            program: "launchctl",
            arguments: vec!["bootstrap".into(), domain, file],
            required: true,
        },
    ]
}

#[must_use]
pub fn systemctl() -> Vec<Step> {
    vec![
        Step {
            program: "systemctl",
            arguments: vec!["--user".into(), "daemon-reload".into()],
            required: true,
        },
        Step {
            program: "systemctl",
            arguments: vec![
                "--user".into(),
                "enable".into(),
                "--now".into(),
                UNIT.into(),
            ],
            required: true,
        },
    ]
}

#[cfg(target_os = "macos")]
#[must_use]
pub fn plan(home: &Path, _config_home: Option<&OsStr>, executable: &Path) -> Plan {
    let file = agent(home);
    Plan {
        text: plist(executable),
        steps: launchctl(rustix::process::getuid().as_raw(), &file),
        file,
    }
}

#[cfg(not(target_os = "macos"))]
#[must_use]
pub fn plan(home: &Path, config_home: Option<&OsStr>, executable: &Path) -> Plan {
    Plan {
        file: user_unit(home, config_home),
        text: unit(executable),
        steps: systemctl(),
    }
}

#[must_use]
pub fn installed(file: &Path) -> String {
    format!("the host starts at login from {}", file.display())
}

pub fn install(
    plan: &Plan,
    mut run: impl FnMut(&Step) -> io::Result<ExitStatus>,
    mut output: impl Write,
) -> Result<(), Error> {
    let written = |error| Error::Write(plan.file.clone(), error);
    if let Some(parent) = plan.file.parent() {
        fs::create_dir_all(parent).map_err(written)?;
    }
    fs::write(&plan.file, &plan.text).map_err(written)?;
    for step in &plan.steps {
        let status = run(step).map_err(|error| Error::Run(step.to_string(), error))?;
        if step.required && !status.success() {
            return Err(Error::Failed(step.to_string(), status));
        }
    }
    writeln!(output, "{}", installed(&plan.file))
        .and_then(|()| output.flush())
        .map_err(Error::Output)
}
