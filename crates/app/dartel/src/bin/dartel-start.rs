use std::process::ExitCode;

fn main() -> ExitCode {
    ExitCode::from(dartel_pty::start())
}
