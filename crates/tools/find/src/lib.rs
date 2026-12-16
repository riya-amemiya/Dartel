use std::ffi::OsString;
use std::process::ExitCode;

use hc_internal::find::Positionals;

pub const NAME: &str = "dartel find";

#[must_use]
pub fn run(arguments: &[OsString]) -> ExitCode {
    hc_internal::find::run(arguments.to_vec(), NAME, Positionals::Pattern)
}
