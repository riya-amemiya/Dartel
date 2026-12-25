use std::ffi::OsString;
use std::fs;
use std::io::{self, BufRead, BufReader, ErrorKind, Write};
use std::net::Shutdown;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

use dartel_config::Locations;

use crate::{Reply, Report, Request};

fn pick(names: Vec<OsString>) -> Result<OsString, usize> {
    let mut candidates: Vec<OsString> = names
        .into_iter()
        .filter(|name| {
            name.as_bytes().starts_with(b"control-") && name.as_bytes().ends_with(b".sock")
        })
        .collect();
    match candidates.len() {
        1 => Ok(candidates.remove(0)),
        found => Err(found),
    }
}

pub(super) fn socket(
    explicit: Option<PathBuf>,
    variable: Option<OsString>,
    locations: Option<&Locations>,
) -> Result<PathBuf, String> {
    if let Some(path) = explicit.or_else(|| {
        variable
            .filter(|variable| !variable.is_empty())
            .map(PathBuf::from)
    }) {
        return Ok(path);
    }
    let directory = locations
        .and_then(|locations| locations.state.parent())
        .ok_or("the home directory is unknown, so set DARTEL_SOCKET")?;
    let names = fs::read_dir(directory).map_or_default(|entries| {
        entries
            .filter_map(|entry| entry.ok().map(|entry| entry.file_name()))
            .collect()
    });
    pick(names)
        .map(|name| directory.join(name))
        .map_err(|found| match found {
            0 => format!(
                "no control socket was found in {}, so turn on control.enabled or set DARTEL_SOCKET",
                directory.display()
            ),
            found => format!(
                "{found} control sockets were found in {}, so set DARTEL_SOCKET or pass --socket",
                directory.display()
            ),
        })
}

fn failed(path: &Path, error: &io::Error) -> String {
    format!("the control socket {} failed: {error}", path.display())
}

fn malformed() -> String {
    "the reply of the control socket is malformed".to_owned()
}

fn ask(path: &Path, request: &Request) -> Result<BufReader<UnixStream>, String> {
    let mut stream = UnixStream::connect(path).map_err(|error| {
        format!(
            "the control socket {} is not open ({error}), so turn on control.enabled in the settings",
            path.display()
        )
    })?;
    stream
        .write_all(&request.encode())
        .and_then(|()| stream.shutdown(Shutdown::Write))
        .map_err(|error| failed(path, &error))?;
    Ok(BufReader::new(stream))
}

pub(super) fn exchange(path: &Path, request: &Request) -> Result<Reply, String> {
    receive(ask(path, request)?)
        .map_err(|error| failed(path, &error))?
        .ok_or_else(malformed)
}

pub(super) fn follow(
    path: &Path,
    request: &Request,
    out: &mut impl Write,
) -> Result<Reply, String> {
    let mut stream = ask(path, request)?;
    let reply = head(&mut stream)
        .map_err(|error| failed(path, &error))?
        .ok_or_else(malformed)?;
    if matches!(reply, Reply::Success(_)) {
        pour(&mut stream, out).map_err(|error| error.to_string())?;
    }
    Ok(reply)
}

fn pour(stream: &mut impl BufRead, out: &mut impl Write) -> io::Result<()> {
    match io::copy(stream, out) {
        Err(error) if error.kind() != ErrorKind::BrokenPipe => Err(error),
        _ => Ok(()),
    }
}

fn head(stream: &mut impl BufRead) -> io::Result<Option<Reply>> {
    let mut line = Vec::new();
    stream.read_until(b'\n', &mut line)?;
    Ok(Reply::decode(&line))
}

fn receive(mut stream: impl BufRead) -> io::Result<Option<Reply>> {
    let mut reply = head(&mut stream)?;
    match &mut reply {
        Some(
            Reply::Success(payload)
            | Reply::Lost(payload)
            | Reply::Ended(payload)
            | Reply::Timeout(payload)
            | Reply::Report(Report {
                output: payload, ..
            }),
        ) => {
            stream.read_to_end(payload)?;
        }
        Some(Reply::Failure(_)) | None => {}
    }
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::Outcome;

    fn names(names: &[&str]) -> Vec<OsString> {
        names.iter().map(OsString::from).collect()
    }

    #[test]
    fn receive_reads_the_payload_after_the_first_line() {
        let payload = b"one\ntwo\n".to_vec();
        for reply in [
            Reply::Success(payload.clone()),
            Reply::Lost(payload.clone()),
            Reply::Ended(payload.clone()),
            Reply::Timeout(payload.clone()),
            Reply::Report(Report {
                outcome: Outcome::Ended(Some(1)),
                elapsed: Duration::from_millis(1234),
                cut: false,
                output: payload,
            }),
        ] {
            assert_eq!(receive(reply.encode().as_slice()).unwrap(), Some(reply));
        }
    }

    #[test]
    fn receive_takes_the_message_of_a_failure() {
        assert_eq!(
            receive(b"error tab 3 is closed\n".as_slice()).unwrap(),
            Some(Reply::Failure("tab 3 is closed".to_owned()))
        );
    }

    #[test]
    fn receive_refuses_a_reply_without_a_first_line() {
        assert_eq!(receive(b"".as_slice()).unwrap(), None);
        assert_eq!(receive(b"ok".as_slice()).unwrap(), None);
    }

    struct Refusing(ErrorKind);

    impl Write for Refusing {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(self.0.into())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn pour_copies_everything_after_the_first_line() {
        let mut stream = b"ok\none\ntwo\n".as_slice();
        let mut out = Vec::new();
        assert_eq!(head(&mut stream).unwrap(), Some(Reply::Success(Vec::new())));
        pour(&mut stream, &mut out).unwrap();
        assert_eq!(out, b"one\ntwo\n");
    }

    #[test]
    fn pour_ends_without_an_error_when_nothing_reads_its_lines() {
        assert!(
            pour(
                &mut b"one\n".as_slice(),
                &mut Refusing(ErrorKind::BrokenPipe)
            )
            .is_ok()
        );
    }

    #[test]
    fn pour_fails_when_the_lines_cannot_be_written() {
        let error = pour(
            &mut b"one\n".as_slice(),
            &mut Refusing(ErrorKind::StorageFull),
        );
        assert_eq!(error.unwrap_err().kind(), ErrorKind::StorageFull);
    }

    #[test]
    fn explicit_socket_wins_over_the_variable() {
        assert_eq!(
            socket(
                Some(PathBuf::from("/a.sock")),
                Some(OsString::from("/b.sock")),
                None
            ),
            Ok(PathBuf::from("/a.sock"))
        );
    }

    #[test]
    fn socket_variable_names_the_socket() {
        assert_eq!(
            socket(None, Some(OsString::from("/b.sock")), None),
            Ok(PathBuf::from("/b.sock"))
        );
    }

    #[test]
    fn socket_without_a_home_asks_for_the_variable() {
        assert_eq!(
            socket(None, Some(OsString::new()), None),
            Err("the home directory is unknown, so set DARTEL_SOCKET".to_owned())
        );
    }

    #[test]
    fn pick_takes_the_only_control_socket() {
        assert_eq!(
            pick(names(&["settings.bin", "control-41.sock", "crash.log"])),
            Ok(OsString::from("control-41.sock"))
        );
    }

    #[test]
    fn pick_counts_the_control_sockets_unless_there_is_one() {
        assert_eq!(pick(names(&["settings.bin", "control.sock"])), Err(0));
        assert_eq!(pick(names(&["control-1.sock", "control-2.sock"])), Err(2));
    }
}
