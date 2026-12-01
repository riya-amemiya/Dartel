use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use dartel_config::Locations;

use crate::control::{Opening, Reply, Request};

pub const COMMANDS: [&str; 5] = ["list", "read", "send", "open", "wait"];
const FLAGS: [&str; 2] = ["enter", "output"];

#[derive(Debug, PartialEq, Eq)]
struct Command {
    socket: Option<PathBuf>,
    request: Request,
}

#[derive(Default)]
struct Options<'a> {
    socket: Option<&'a OsStr>,
    lines: Option<&'a OsStr>,
    cwd: Option<&'a OsStr>,
    timeout: Option<&'a OsStr>,
    output: bool,
    enter: bool,
    words: Vec<&'a OsStr>,
}

fn options<'a>(
    command: &str,
    arguments: &'a [OsString],
    allowed: &[&str],
    fixed: usize,
) -> Result<Options<'a>, String> {
    let mut options = Options::default();
    let mut rest = arguments.iter().map(OsString::as_os_str);
    while let Some(argument) = rest.next() {
        let name = argument
            .as_bytes()
            .strip_prefix(b"--")
            .filter(|_| options.words.len() <= fixed);
        match name {
            None => options.words.push(argument),
            Some(b"") => options.words.extend(rest.by_ref()),
            Some(name) => {
                let name = str::from_utf8(name)
                    .ok()
                    .filter(|name| allowed.contains(name))
                    .ok_or_else(|| {
                        format!(
                            "`{}` is not an option of {command}",
                            argument.to_string_lossy()
                        )
                    })?;
                if FLAGS.contains(&name) {
                    options.output |= name == "output";
                    options.enter |= name == "enter";
                    continue;
                }
                let value = Some(
                    rest.next()
                        .ok_or_else(|| format!("`--{name}` needs a value"))?,
                );
                match name {
                    "socket" => options.socket = value,
                    "lines" => options.lines = value,
                    "cwd" => options.cwd = value,
                    _ => options.timeout = value,
                }
            }
        }
    }
    Ok(options)
}

fn identifier(word: &OsStr) -> Result<u64, String> {
    word.to_str()
        .and_then(|text| text.parse().ok())
        .ok_or_else(|| format!("`{}` is not a tab id", word.to_string_lossy()))
}

fn count(word: &OsStr) -> Result<usize, String> {
    word.to_str()
        .and_then(|text| text.parse().ok())
        .ok_or_else(|| format!("`{}` is not a number of lines", word.to_string_lossy()))
}

fn seconds(word: &OsStr) -> Result<Duration, String> {
    word.to_str()
        .and_then(|text| text.parse().ok())
        .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok())
        .ok_or_else(|| format!("`{}` is not a number of seconds", word.to_string_lossy()))
}

fn directory(word: &OsStr) -> Result<PathBuf, String> {
    std::path::absolute(word)
        .ok()
        .filter(|path| path.is_dir())
        .ok_or_else(|| format!("`{}` is not a directory", word.to_string_lossy()))
}

fn typed(words: &[&OsStr], enter: bool) -> Vec<u8> {
    let mut bytes = words
        .iter()
        .map(|word| word.as_bytes())
        .collect::<Vec<_>>()
        .join(&b' ');
    if enter {
        bytes.push(b'\r');
    }
    bytes
}

fn parse(arguments: &[OsString], session: Option<&OsStr>) -> Result<Command, String> {
    let (name, rest) = arguments.split_first().ok_or("a command is missing")?;
    let name = name.to_str().unwrap_or_default();
    let (allowed, fixed): (&[&str], usize) = match name {
        "list" => (&["socket"], usize::MAX),
        "read" => (&["socket", "lines", "output"], usize::MAX),
        "send" => (&["socket", "enter"], 1),
        "open" => (&["socket", "cwd"], 0),
        "wait" => (&["socket", "timeout"], usize::MAX),
        _ => return Err(format!("`{name}` is not a command")),
    };
    let options = options(name, rest, allowed, fixed)?;
    let request = match (name, options.words.as_slice()) {
        ("list", []) => Request::List,
        ("read", [id]) => match (options.output, options.lines) {
            (true, Some(_)) => return Err("read takes --lines or --output, not both".to_owned()),
            (true, None) => Request::Output {
                id: identifier(id)?,
            },
            (false, lines) => Request::Read {
                id: identifier(id)?,
                lines: lines.map(count).transpose()?,
            },
        },
        ("send", [id, text @ ..]) if !text.is_empty() || options.enter => Request::Send {
            id: identifier(id)?,
            text: typed(text, options.enter),
        },
        ("open", command) => Request::Open(Opening {
            directory: options.cwd.map(directory).transpose()?,
            near: session
                .and_then(OsStr::to_str)
                .and_then(|id| id.parse().ok()),
            input: typed(command, !command.is_empty()),
        }),
        ("wait", [id]) => Request::Wait {
            id: identifier(id)?,
            timeout: options.timeout.map(seconds).transpose()?,
        },
        ("list", _) => return Err("list takes no arguments".to_owned()),
        ("send", _) => return Err("send takes a tab id and the text to type".to_owned()),
        _ => return Err(format!("{name} takes one tab id")),
    };
    Ok(Command {
        socket: options.socket.map(PathBuf::from),
        request,
    })
}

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

fn socket(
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

fn exchange(path: &Path, request: &Request) -> Result<Reply, String> {
    let failed =
        |error: io::Error| format!("the control socket {} failed: {error}", path.display());
    let mut stream = UnixStream::connect(path).map_err(|error| {
        format!(
            "the control socket {} is not open ({error}), so turn on control.enabled in the settings",
            path.display()
        )
    })?;
    stream.write_all(&request.encode()).map_err(failed)?;
    stream.shutdown(Shutdown::Write).map_err(failed)?;
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).map_err(failed)?;
    Reply::decode(&bytes).ok_or_else(|| "the reply of the control socket is malformed".to_owned())
}

fn print(payload: &[u8], code: ExitCode) -> ExitCode {
    match io::stdout().write_all(payload) {
        Ok(()) => code,
        Err(error) => {
            eprintln!("dartel: {error}");
            ExitCode::FAILURE
        }
    }
}

pub fn run(arguments: &[OsString]) -> ExitCode {
    let reply = parse(arguments, env::var_os("DARTEL_SESSION").as_deref()).and_then(|command| {
        exchange(
            &socket(
                command.socket,
                env::var_os("DARTEL_SOCKET"),
                Locations::from_env().as_ref(),
            )?,
            &command.request,
        )
    });
    match reply {
        Ok(Reply::Success(payload)) => print(&payload, ExitCode::SUCCESS),
        Ok(Reply::Timeout(payload)) => print(&payload, ExitCode::from(2)),
        Ok(Reply::Failure(message)) | Err(message) => {
            eprintln!("dartel: {message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(arguments: &[&str]) -> Result<Command, String> {
        parse(
            &arguments.iter().map(OsString::from).collect::<Vec<_>>(),
            None,
        )
    }

    fn request(arguments: &[&str]) -> Request {
        parsed(arguments).unwrap().request
    }

    fn refusal(arguments: &[&str]) -> String {
        parsed(arguments).unwrap_err()
    }

    fn names(names: &[&str]) -> Vec<OsString> {
        names.iter().map(OsString::from).collect()
    }

    #[test]
    fn list_takes_no_arguments() {
        assert_eq!(request(&["list"]), Request::List);
        assert_eq!(refusal(&["list", "1"]), "list takes no arguments");
    }

    #[test]
    fn read_defaults_to_the_screen_lines() {
        assert_eq!(
            request(&["read", "3"]),
            Request::Read { id: 3, lines: None }
        );
    }

    #[test]
    fn read_takes_a_line_count_before_or_after_the_id() {
        for arguments in [
            ["read", "3", "--lines", "40"],
            ["read", "--lines", "40", "3"],
        ] {
            assert_eq!(
                request(&arguments),
                Request::Read {
                    id: 3,
                    lines: Some(40)
                }
            );
        }
    }

    #[test]
    fn read_with_output_asks_for_the_last_output() {
        assert_eq!(
            request(&["read", "3", "--output"]),
            Request::Output { id: 3 }
        );
    }

    #[test]
    fn read_refuses_lines_and_output_together() {
        assert_eq!(
            refusal(&["read", "3", "--output", "--lines", "2"]),
            "read takes --lines or --output, not both"
        );
    }

    #[test]
    fn read_refuses_a_line_count_that_is_not_a_number() {
        assert_eq!(
            refusal(&["read", "3", "--lines", "-1"]),
            "`-1` is not a number of lines"
        );
    }

    #[test]
    fn read_needs_one_id() {
        assert_eq!(refusal(&["read"]), "read takes one tab id");
        assert_eq!(refusal(&["read", "1", "2"]), "read takes one tab id");
        assert_eq!(refusal(&["read", "x"]), "`x` is not a tab id");
    }

    #[test]
    fn send_joins_the_words_with_single_spaces() {
        assert_eq!(
            request(&["send", "2", "echo", "a  b", "c"]),
            Request::Send {
                id: 2,
                text: b"echo a  b c".to_vec()
            }
        );
    }

    #[test]
    fn send_with_enter_ends_the_text_with_a_carriage_return() {
        assert_eq!(
            request(&["send", "2", "--enter", "ls"]),
            Request::Send {
                id: 2,
                text: b"ls\r".to_vec()
            }
        );
    }

    #[test]
    fn send_with_enter_alone_sends_a_carriage_return() {
        assert_eq!(
            request(&["send", "2", "--enter"]),
            Request::Send {
                id: 2,
                text: b"\r".to_vec()
            }
        );
    }

    #[test]
    fn send_keeps_option_words_after_the_text_starts() {
        assert_eq!(
            request(&["send", "2", "ls", "--enter", "-l"]),
            Request::Send {
                id: 2,
                text: b"ls --enter -l".to_vec()
            }
        );
    }

    #[test]
    fn send_reads_words_after_a_double_dash_as_text() {
        assert_eq!(
            request(&["send", "2", "--", "--help"]),
            Request::Send {
                id: 2,
                text: b"--help".to_vec()
            }
        );
    }

    #[test]
    fn send_keeps_control_characters_and_newlines() {
        assert_eq!(
            request(&["send", "2", "\x03", "a\nb"]),
            Request::Send {
                id: 2,
                text: b"\x03 a\nb".to_vec()
            }
        );
    }

    #[test]
    fn send_needs_text_or_enter() {
        assert_eq!(
            refusal(&["send", "2"]),
            "send takes a tab id and the text to type"
        );
        assert_eq!(
            refusal(&["send"]),
            "send takes a tab id and the text to type"
        );
    }

    #[test]
    fn open_writes_the_command_followed_by_a_carriage_return() {
        assert_eq!(
            request(&["open", "--", "echo", "hello"]),
            Request::Open(Opening {
                directory: None,
                near: None,
                input: b"echo hello\r".to_vec()
            })
        );
    }

    #[test]
    fn open_without_a_command_writes_nothing() {
        assert_eq!(
            request(&["open"]),
            Request::Open(Opening {
                directory: None,
                near: None,
                input: Vec::new()
            })
        );
    }

    #[test]
    fn open_takes_the_window_of_the_session_variable() {
        assert_eq!(
            parse(&[OsString::from("open")], Some(OsStr::new("7")))
                .unwrap()
                .request,
            Request::Open(Opening {
                directory: None,
                near: Some(7),
                input: Vec::new()
            })
        );
    }

    #[test]
    fn open_ignores_a_session_variable_that_is_not_a_number() {
        assert_eq!(
            parse(&[OsString::from("open")], Some(OsStr::new("x")))
                .unwrap()
                .request,
            request(&["open"])
        );
    }

    #[test]
    fn open_takes_an_existing_directory() {
        let directory = env::temp_dir();
        assert_eq!(
            request(&["open", "--cwd", directory.to_str().unwrap(), "pwd"]),
            Request::Open(Opening {
                directory: Some(directory),
                near: None,
                input: b"pwd\r".to_vec()
            })
        );
    }

    #[test]
    fn open_refuses_a_missing_directory() {
        assert_eq!(
            refusal(&["open", "--cwd", "/nonexistent/dartel-directory"]),
            "`/nonexistent/dartel-directory` is not a directory"
        );
    }

    #[test]
    fn wait_takes_a_timeout_in_seconds() {
        assert_eq!(
            request(&["wait", "4", "--timeout", "1.5"]),
            Request::Wait {
                id: 4,
                timeout: Some(Duration::from_millis(1500))
            }
        );
        assert_eq!(
            request(&["wait", "4"]),
            Request::Wait {
                id: 4,
                timeout: None
            }
        );
    }

    #[test]
    fn wait_refuses_a_negative_timeout() {
        assert_eq!(
            refusal(&["wait", "4", "--timeout", "-1"]),
            "`-1` is not a number of seconds"
        );
    }

    #[test]
    fn every_command_takes_a_socket() {
        for arguments in [
            ["list", "--socket", "/tmp/s.sock"].as_slice(),
            &["read", "1", "--socket", "/tmp/s.sock"],
            &["send", "1", "--socket", "/tmp/s.sock", "x"],
            &["open", "--socket", "/tmp/s.sock"],
            &["wait", "--socket", "/tmp/s.sock", "1"],
        ] {
            assert_eq!(
                parsed(arguments).unwrap().socket,
                Some(PathBuf::from("/tmp/s.sock"))
            );
        }
    }

    #[test]
    fn option_of_another_command_is_refused() {
        assert_eq!(
            refusal(&["wait", "1", "--enter"]),
            "`--enter` is not an option of wait"
        );
    }

    #[test]
    fn option_without_its_value_is_refused() {
        assert_eq!(
            refusal(&["read", "1", "--lines"]),
            "`--lines` needs a value"
        );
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

    #[test]
    fn typed_words_are_joined_by_single_spaces() {
        assert_eq!(
            typed(&[OsStr::new("a"), OsStr::new(""), OsStr::new("b")], false),
            b"a  b"
        );
        assert_eq!(typed(&[], true), b"\r");
    }
}
