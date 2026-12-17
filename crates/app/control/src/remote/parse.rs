use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use dartel_config::split_host;
use hc_internal::args::{
    self, Action, HYPHEN, Matches, REQUIRED, Spec, Value, flag, opt, positional,
};

use super::Command;
use crate::{Connecting, Opening, Request};

const HEADING: &str = "Commands for a running Dartel, while its control socket is open";

const SOCKET: Spec = opt("socket", "socket", "PATH")
    .bits(HYPHEN)
    .kind(args::Kind::Path);

const HELP: Spec = flag("help", "help").act(Action::Help);

const ID: Spec = positional("ID", 1).bits(REQUIRED);

const TEXT: Spec = positional("TEXT", 2)
    .append()
    .bits(HYPHEN)
    .kind(args::Kind::Path);

static LISTED: &[Spec] = &[SOCKET, HELP];

static TAB: &[Spec] = &[SOCKET, HELP, ID];

static READING: &[Spec] = &[
    opt("lines", "lines", "N")
        .bits(HYPHEN)
        .conflicts(&["output"]),
    flag("output", "output"),
    SOCKET,
    HELP,
    ID,
];

static SENDING: &[Spec] = &[flag("enter", "enter"), SOCKET, HELP, ID, TEXT];

static OPENING: &[Spec] = &[
    opt("cwd", "cwd", "DIR").bits(HYPHEN).kind(args::Kind::Path),
    SOCKET,
    HELP,
    positional("COMMAND", 1)
        .append()
        .bits(HYPHEN)
        .kind(args::Kind::Path),
];

static WAITING: &[Spec] = &[
    opt("timeout", "timeout", "SECONDS").bits(HYPHEN),
    SOCKET,
    HELP,
    ID,
];

static TITLED: &[Spec] = &[SOCKET, HELP, ID, TEXT];

static CONNECTING: &[Spec] = &[
    SOCKET,
    HELP,
    Spec {
        value: "HOST[:PORT]",
        ..positional("HOST", 1).bits(REQUIRED)
    },
];

pub static LIST: args::Command =
    args::Command::new("list", "Print the tabs of every window", LISTED).heading(HEADING);

pub static READ: args::Command =
    args::Command::new("read", "Print the text of a tab", READING).heading(HEADING);

pub static SEND: args::Command =
    args::Command::new("send", "Type text into a tab", SENDING).heading(HEADING);

pub static OPEN: args::Command = args::Command::new("open", "Open a tab", OPENING).heading(HEADING);

pub static WAIT: args::Command =
    args::Command::new("wait", "Wait until the command in a tab ends", WAITING).heading(HEADING);

pub static FOCUS: args::Command =
    args::Command::new("focus", "Bring a tab to the front", TAB).heading(HEADING);

pub static CLOSE: args::Command = args::Command::new("close", "Close a tab", TAB).heading(HEADING);

pub static TITLE: args::Command =
    args::Command::new("title", "Set the title of a tab", TITLED).heading(HEADING);

pub static CONNECT: args::Command = args::Command::new(
    "connect",
    "Open a tab on a shell of another machine",
    CONNECTING,
)
.heading(HEADING);

pub static COMMANDS: [&args::Command; 9] = [
    &LIST, &READ, &SEND, &OPEN, &WAIT, &FOCUS, &CLOSE, &TITLE, &CONNECT,
];

fn identifier(text: &str) -> Result<u64, String> {
    text.parse()
        .map_err(|_| format!("`{text}` is not a tab id"))
}

fn count(text: &str) -> Result<usize, String> {
    text.parse()
        .map_err(|_| format!("`{text}` is not a number of lines"))
}

fn seconds(text: &str) -> Result<Duration, String> {
    text.parse()
        .ok()
        .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok())
        .ok_or_else(|| format!("`{text}` is not a number of seconds"))
}

fn directory(path: &Path) -> Result<PathBuf, String> {
    std::path::absolute(path)
        .ok()
        .filter(|absolute| absolute.is_dir())
        .ok_or_else(|| format!("`{}` is not a directory", path.display()))
}

fn near(session: Option<&OsStr>) -> Option<u64> {
    session
        .and_then(OsStr::to_str)
        .and_then(|id| id.parse().ok())
}

fn typed(words: &[PathBuf], enter: bool) -> Vec<u8> {
    let mut bytes = words
        .iter()
        .map(|word| word.as_os_str().as_bytes())
        .collect::<Vec<_>>()
        .join(&b' ');
    if enter {
        bytes.push(b'\r');
    }
    bytes
}

fn text(matches: &mut Matches, id: &str) -> Option<String> {
    matches.one(id).and_then(Value::text)
}

fn tab(matches: &mut Matches) -> Result<u64, String> {
    identifier(&text(matches, "ID").unwrap_or_default())
}

pub(super) fn parse(
    word: &str,
    mut matches: Matches,
    session: Option<&OsStr>,
) -> Result<Command, String> {
    let socket = matches.paths("socket").pop();
    let request = match word {
        "list" => Request::List,
        "read" if matches.has("output") => Request::Output {
            id: tab(&mut matches)?,
        },
        "read" => Request::Read {
            id: tab(&mut matches)?,
            lines: text(&mut matches, "lines")
                .as_deref()
                .map(count)
                .transpose()?,
        },
        "send" => {
            let enter = matches.has("enter");
            let words = matches.paths("TEXT");
            if words.is_empty() && !enter {
                return Err("send takes a tab id and the text to type".to_owned());
            }
            Request::Send {
                id: tab(&mut matches)?,
                text: typed(&words, enter),
            }
        }
        "open" => {
            let command = matches.paths("COMMAND");
            Request::Open(Opening {
                directory: matches
                    .paths("cwd")
                    .first()
                    .map(|path| directory(path))
                    .transpose()?,
                near: near(session),
                input: typed(&command, !command.is_empty()),
            })
        }
        "wait" => Request::Wait {
            id: tab(&mut matches)?,
            timeout: text(&mut matches, "timeout")
                .as_deref()
                .map(seconds)
                .transpose()?,
        },
        "focus" => Request::Focus {
            id: tab(&mut matches)?,
        },
        "close" => Request::Close {
            id: tab(&mut matches)?,
        },
        "title" => Request::Title {
            id: tab(&mut matches)?,
            text: String::from_utf8_lossy(&typed(&matches.paths("TEXT"), false)).into_owned(),
        },
        _ => {
            let (host, port) = split_host(&text(&mut matches, "HOST").unwrap_or_default())?;
            Request::Connect(Connecting {
                host,
                port,
                near: near(session),
            })
        }
    };
    Ok(Command { socket, request })
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::ffi::OsString;

    use hc_internal::args::Stop;
    use hc_internal::args::help::{self, Paint};

    use super::*;

    fn table(word: &OsString) -> &'static args::Command {
        COMMANDS
            .into_iter()
            .find(|command| word == command.name)
            .unwrap()
    }

    fn matched(arguments: &[OsString]) -> Result<Matches, Stop> {
        let (word, rest) = arguments.split_first().unwrap();
        args::parse(
            table(word),
            &format!("dartel {}", word.display()),
            rest.to_vec(),
        )
    }

    fn words(arguments: &[&str]) -> Vec<OsString> {
        arguments.iter().map(OsString::from).collect()
    }

    fn within(arguments: &[OsString], session: Option<&OsStr>) -> Result<Command, String> {
        let Ok(matches) = matched(arguments) else {
            panic!("{arguments:?} was refused");
        };
        parse(table(&arguments[0]).name, matches, session)
    }

    fn parsed(arguments: &[&str]) -> Result<Command, String> {
        within(&words(arguments), None)
    }

    fn request(arguments: &[&str]) -> Request {
        parsed(arguments).unwrap().request
    }

    fn refusal(arguments: &[&str]) -> String {
        parsed(arguments).unwrap_err()
    }

    fn refused(arguments: &[&str]) -> bool {
        matches!(matched(&words(arguments)), Err(Stop::Error(_)))
    }

    fn helped(arguments: &[&str]) -> bool {
        matches!(matched(&words(arguments)), Err(Stop::Help { .. }))
    }

    #[test]
    fn list_takes_no_arguments() {
        assert_eq!(request(&["list"]), Request::List);
        assert!(refused(&["list", "1"]));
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
        assert!(refused(&["read", "3", "--output", "--lines", "2"]));
        assert!(refused(&["read", "3", "--lines", "2", "--output"]));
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
        assert!(refused(&["read"]));
        assert!(refused(&["read", "1", "2"]));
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
        assert!(refused(&["send"]));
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
            within(&words(&["open"]), Some(OsStr::new("7")))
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
            within(&words(&["open"]), Some(OsStr::new("x")))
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
    fn focus_takes_one_tab_id() {
        assert_eq!(request(&["focus", "3"]), Request::Focus { id: 3 });
    }

    #[test]
    fn focus_needs_one_id() {
        assert!(refused(&["focus"]));
        assert!(refused(&["focus", "1", "2"]));
        assert_eq!(refusal(&["focus", "x"]), "`x` is not a tab id");
    }

    #[test]
    fn close_takes_one_tab_id() {
        assert_eq!(request(&["close", "5"]), Request::Close { id: 5 });
    }

    #[test]
    fn close_needs_one_id() {
        assert!(refused(&["close"]));
        assert!(refused(&["close", "1", "2"]));
        assert!(refused(&["close", "-1"]));
        assert_eq!(refusal(&["close", "x"]), "`x` is not a tab id");
    }

    #[test]
    fn title_joins_the_words_with_single_spaces() {
        assert_eq!(
            request(&["title", "2", "build", "a  b", "c"]),
            Request::Title {
                id: 2,
                text: "build a  b c".to_owned()
            }
        );
    }

    #[test]
    fn title_without_words_asks_for_an_empty_title() {
        assert_eq!(
            request(&["title", "2"]),
            Request::Title {
                id: 2,
                text: String::new()
            }
        );
    }

    #[test]
    fn title_keeps_option_words_after_the_text_starts() {
        assert_eq!(
            request(&["title", "2", "logs", "--socket", "x"]),
            Request::Title {
                id: 2,
                text: "logs --socket x".to_owned()
            }
        );
    }

    #[test]
    fn title_replaces_bytes_that_are_not_utf8() {
        assert_eq!(
            within(
                &[
                    OsString::from("title"),
                    OsString::from("2"),
                    OsString::from(OsStr::from_bytes(b"a\xFFb")),
                ],
                None
            )
            .unwrap()
            .request,
            Request::Title {
                id: 2,
                text: "a\u{fffd}b".to_owned()
            }
        );
    }

    #[test]
    fn title_needs_a_tab_id() {
        assert!(refused(&["title"]));
        assert_eq!(refusal(&["title", "x", "name"]), "`x` is not a tab id");
    }

    #[test]
    fn title_takes_a_dash_word_that_is_no_option_of_title_as_text() {
        assert_eq!(
            request(&["title", "1", "--lines"]),
            Request::Title {
                id: 1,
                text: "--lines".to_owned()
            }
        );
    }

    fn connect(host: &str, port: Option<u16>) -> Request {
        Request::Connect(Connecting {
            host: host.to_owned(),
            port,
            near: None,
        })
    }

    #[test]
    fn connect_without_a_port_leaves_it_to_the_window() {
        assert_eq!(request(&["connect", "box"]), connect("box", None));
    }

    #[test]
    fn connect_takes_a_port_after_a_colon() {
        assert_eq!(
            request(&["connect", "box.local:2200"]),
            connect("box.local", Some(2200))
        );
    }

    #[test]
    fn connect_takes_an_ipv6_address_in_brackets_with_a_port() {
        assert_eq!(
            request(&["connect", "[fe80::1]:2200"]),
            connect("fe80::1", Some(2200))
        );
    }

    #[test]
    fn connect_takes_an_ipv6_address_in_brackets_without_a_port() {
        assert_eq!(request(&["connect", "[::1]"]), connect("::1", None));
    }

    #[test]
    fn connect_reads_an_ipv6_address_without_brackets_as_a_host_without_a_port() {
        assert_eq!(request(&["connect", "::1"]), connect("::1", None));
    }

    #[test]
    fn connect_takes_the_window_of_the_session_variable() {
        assert_eq!(
            within(&words(&["connect", "box"]), Some(OsStr::new("4")))
                .unwrap()
                .request,
            Request::Connect(Connecting {
                host: "box".to_owned(),
                port: None,
                near: Some(4)
            })
        );
    }

    #[test]
    fn connect_refuses_a_port_that_is_not_a_number() {
        assert_eq!(refusal(&["connect", "box:ssh"]), "`ssh` is not a port");
    }

    #[test]
    fn connect_refuses_port_zero() {
        assert_eq!(refusal(&["connect", "box:0"]), "`0` is not a port");
    }

    #[test]
    fn connect_refuses_a_port_above_65535() {
        assert_eq!(refusal(&["connect", "box:65536"]), "`65536` is not a port");
    }

    #[test]
    fn connect_refuses_an_empty_port() {
        assert_eq!(refusal(&["connect", "box:"]), "`` is not a port");
    }

    #[test]
    fn connect_refuses_an_empty_host() {
        assert_eq!(refusal(&["connect", ":22"]), "`:22` is not a host");
        assert_eq!(refusal(&["connect", "[]:22"]), "`[]:22` is not a host");
    }

    #[test]
    fn connect_refuses_an_unclosed_bracket() {
        assert_eq!(refusal(&["connect", "[::1"]), "`[::1` is not a host");
    }

    #[test]
    fn connect_refuses_text_after_the_bracket_that_is_no_port() {
        assert_eq!(refusal(&["connect", "[::1]x"]), "`[::1]x` is not a host");
    }

    #[test]
    fn connect_refuses_a_host_with_a_space_or_a_control_character() {
        assert_eq!(refusal(&["connect", "a b"]), "`a b` is not a host");
        assert_eq!(refusal(&["connect", "a\tb"]), "`a\tb` is not a host");
    }

    #[test]
    fn connect_refuses_a_host_that_starts_with_a_hash() {
        assert_eq!(refusal(&["connect", "#box"]), "`#box` is not a host");
    }

    #[test]
    fn connect_needs_one_host() {
        assert!(refused(&["connect"]));
        assert!(refused(&["connect", "a", "b"]));
    }

    #[test]
    fn every_command_takes_a_socket() {
        for arguments in [
            ["list", "--socket", "/tmp/s.sock"].as_slice(),
            &["read", "1", "--socket", "/tmp/s.sock"],
            &["send", "1", "--socket", "/tmp/s.sock", "x"],
            &["open", "--socket", "/tmp/s.sock"],
            &["wait", "--socket", "/tmp/s.sock", "1"],
            &["focus", "1", "--socket", "/tmp/s.sock"],
            &["close", "--socket", "/tmp/s.sock", "1"],
            &["title", "1", "--socket", "/tmp/s.sock", "x"],
            &["connect", "--socket", "/tmp/s.sock", "box"],
        ] {
            assert_eq!(
                parsed(arguments).unwrap().socket,
                Some(PathBuf::from("/tmp/s.sock"))
            );
        }
    }

    #[test]
    fn option_of_another_command_is_refused_by_the_new_commands() {
        for arguments in [["focus", "1", "--enter"], ["close", "1", "--output"]] {
            assert!(refused(&arguments), "{arguments:?}");
        }
    }

    #[test]
    fn option_of_another_command_is_refused() {
        assert!(refused(&["wait", "1", "--enter"]));
    }

    #[test]
    fn option_without_its_value_is_refused() {
        assert!(refused(&["read", "1", "--lines"]));
    }

    #[test]
    fn every_command_prints_a_help_that_starts_with_the_usage_of_its_table() {
        for command in COMMANDS {
            let name = format!("dartel {}", command.name);
            let table = help::render(command, &name, false, 0, Paint::new(false));
            let usage = table
                .lines()
                .find(|line| line.starts_with("Usage: "))
                .unwrap();
            assert!(
                super::super::help(command.name)
                    .unwrap()
                    .starts_with(&format!("{usage}\n")),
                "{name}"
            );
        }
    }

    #[test]
    fn help_after_the_tab_id_or_another_option_asks_for_the_help() {
        for arguments in [
            ["read", "3", "--help"].as_slice(),
            &["read", "--lines", "4", "--help"],
            &["send", "2", "--help"],
            &["title", "2", "--help"],
            &["open", "--cwd", "/", "--help"],
        ] {
            assert!(helped(arguments), "{arguments:?}");
        }
    }

    #[test]
    fn help_inside_the_typed_text_is_text() {
        assert!(!helped(&["send", "2", "ls", "--help"]));
        assert!(!helped(&["open", "man", "--help"]));
        assert!(!helped(&["title", "2", "logs", "--help"]));
        assert_eq!(
            request(&["send", "2", "ls", "--help"]),
            Request::Send {
                id: 2,
                text: b"ls --help".to_vec()
            }
        );
    }

    #[test]
    fn help_after_a_double_dash_is_a_word() {
        assert!(!helped(&["open", "--", "--help"]));
        assert!(!helped(&["send", "2", "--", "--help"]));
    }

    #[test]
    fn help_of_an_unknown_command_is_not_printed() {
        assert_eq!(super::super::help("lists"), None);
    }

    #[test]
    fn typed_words_are_joined_by_single_spaces() {
        assert_eq!(
            typed(
                &[PathBuf::from("a"), PathBuf::new(), PathBuf::from("b")],
                false
            ),
            b"a  b"
        );
        assert_eq!(typed(&[], true), b"\r");
    }
}
