use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;

#[cfg(target_os = "macos")]
const OPENER: &str = "open";
#[cfg(not(target_os = "macos"))]
const OPENER: &str = "xdg-open";

fn launch(target: &OsStr) {
    if let Ok(mut child) = Command::new(OPENER)
        .arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        let _ = thread::Builder::new()
            .name("dartel-open".into())
            .spawn(move || child.wait());
    }
}

pub fn url(url: &str) {
    launch(url.as_ref());
}

fn hex(byte: u8) -> Option<u8> {
    char::from(byte).to_digit(16).map(|digit| digit as u8)
}

fn decoded(text: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text;
    while let [first, tail @ ..] = rest {
        if let [b'%', high, low, after @ ..] = rest
            && let (Some(high), Some(low)) = (hex(*high), hex(*low))
        {
            bytes.push(high << 4 | low);
            rest = after;
        } else {
            bytes.push(*first);
            rest = tail;
        }
    }
    bytes
}

pub fn local_file(url: &str, host: &str) -> Option<PathBuf> {
    let rest = url
        .get(..7)
        .filter(|scheme| scheme.eq_ignore_ascii_case("file://"))
        .map(|scheme| &url[scheme.len()..])?;
    let (named, path) = rest.split_at(rest.find('/')?);
    (named.is_empty()
        || named.eq_ignore_ascii_case("localhost")
        || named.eq_ignore_ascii_case(host))
    .then(|| PathBuf::from(OsString::from_vec(decoded(path.as_bytes()))))
}

pub fn file(path: &Path) {
    if path.exists() {
        launch(path.as_os_str());
    }
}

pub fn resolve(text: &str, directory: Option<&Path>, home: Option<&Path>) -> Option<PathBuf> {
    let expanded = dartel_config::expand(text, home);
    let resolved = if expanded.is_absolute() {
        Some(expanded)
    } else {
        directory.map(|directory| directory.join(expanded))
    };
    resolved.filter(|path| path.exists())
}

pub fn path(text: &str, directory: Option<&Path>, home: Option<&Path>) {
    if let Some(path) = resolve(text, directory, home) {
        launch(path.as_os_str());
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::local_file;

    #[test]
    fn file_url_with_an_empty_host_is_a_local_path() {
        assert_eq!(
            local_file("file:///tmp/a.txt", "box"),
            Some(PathBuf::from("/tmp/a.txt"))
        );
    }

    #[test]
    fn file_url_on_localhost_is_a_local_path() {
        assert_eq!(
            local_file("file://localhost/tmp/a.txt", "box"),
            Some(PathBuf::from("/tmp/a.txt"))
        );
    }

    #[test]
    fn file_url_on_this_host_is_a_local_path() {
        assert_eq!(
            local_file("file://box/tmp/a.txt", "box"),
            Some(PathBuf::from("/tmp/a.txt"))
        );
    }

    #[test]
    fn file_url_on_another_host_is_not_a_local_path() {
        assert_eq!(local_file("file://other/tmp/a.txt", "box"), None);
    }

    #[test]
    fn file_url_without_a_path_is_not_a_local_path() {
        assert_eq!(local_file("file://box", "box"), None);
    }

    #[test]
    fn percent_encoded_bytes_are_decoded() {
        assert_eq!(
            local_file("file://box/tmp/a%20b%2Fc.txt", "box"),
            Some(PathBuf::from("/tmp/a b/c.txt"))
        );
    }

    #[test]
    fn percent_encoded_non_ascii_bytes_form_the_path() {
        assert_eq!(
            local_file("file://box/tmp/%E6%97%A5.txt", "box"),
            Some(PathBuf::from("/tmp/\u{65e5}.txt"))
        );
    }

    #[test]
    fn percent_without_two_hex_digits_stays_as_it_is() {
        assert_eq!(
            local_file("file://box/tmp/100%/a%4.txt%", "box"),
            Some(PathBuf::from("/tmp/100%/a%4.txt%"))
        );
    }

    #[test]
    fn url_that_is_not_file_is_not_a_local_path() {
        assert_eq!(local_file("https://box/tmp/a.txt", "box"), None);
    }
}
