use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use dartel_find::run;

fn scratch(name: &str) -> PathBuf {
    let path = env::temp_dir().join(format!("dartel-find-{}-{name}", std::process::id()));
    if path.exists() {
        fs::remove_dir_all(&path).unwrap();
    }
    fs::create_dir_all(&path).unwrap();
    path.canonicalize().unwrap()
}

fn tree(name: &str) -> PathBuf {
    let dir = scratch(name);
    fs::write(dir.join("alpha.txt"), "").unwrap();
    dir
}

fn arguments(words: &[&str]) -> Vec<OsString> {
    words.iter().map(OsString::from).collect()
}

fn text(path: &Path) -> &str {
    path.to_str().unwrap()
}

#[test]
fn quiet_search_exits_with_zero_when_a_name_matches() {
    let dir = tree("match");
    assert_eq!(
        run(&arguments(&["-q", "alpha", text(&dir)])),
        ExitCode::SUCCESS
    );
}

#[test]
fn quiet_search_exits_with_one_when_no_name_matches() {
    let dir = tree("miss");
    assert_eq!(
        run(&arguments(&["-q", "beta", text(&dir)])),
        ExitCode::from(1)
    );
}

#[test]
fn first_word_without_options_is_a_pattern_and_not_a_path() {
    let dir = tree("pattern");
    assert_eq!(run(&arguments(&["zzz", text(&dir)])), ExitCode::SUCCESS);
}

#[test]
fn find_expression_after_a_path_is_read_as_find_syntax() {
    let dir = tree("expression");
    assert_eq!(
        run(&arguments(&[text(&dir), "-name", "zzz"])),
        ExitCode::SUCCESS
    );
}

#[test]
fn unknown_option_exits_with_two() {
    assert_eq!(run(&arguments(&["--no-such-option"])), ExitCode::from(2));
}

#[test]
fn missing_path_exits_with_one() {
    let dir = scratch("missing");
    assert_eq!(
        run(&arguments(&["-q", "alpha", text(&dir.join("nothing"))])),
        ExitCode::from(1)
    );
}
