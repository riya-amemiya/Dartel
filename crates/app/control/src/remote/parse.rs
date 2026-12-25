use std::borrow::Cow;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::time::Duration;

use dartel_config::{Named, Shortcut, split_host};
use hc_internal::args::{Reader, Token};

use super::{Command, Options};
use crate::{Connecting, Opening, Request, Running, Splitting, Until};

const FLAGS: [&str; 12] = [
    "enter",
    "keys",
    "paste",
    "output",
    "json",
    "visible",
    "selection",
    "position",
    "background",
    "below",
    "password",
    "help",
];
const PARTS: [&str; 4] = ["output", "json", "visible", "selection"];

fn options<'a>(
    command: &str,
    arguments: &'a [OsString],
    allowed: &[&str],
    fixed: usize,
) -> Result<Options<'a>, String> {
    let mut options = Options::default();
    let mut reader = Reader::new(arguments);
    while let Some(token) = reader.next() {
        let word = reader.word().unwrap_or_default();
        let refusal = || format!("`{}` is not an option of {command}", word.to_string_lossy());
        match token {
            Ok(Token::Long(name)) => {
                let name = Some(name)
                    .filter(|name| *name == "help" || allowed.contains(name))
                    .filter(|_| reader.attached().is_none())
                    .ok_or_else(refusal)?;
                if FLAGS.contains(&name) {
                    options.flags.push(name);
                    continue;
                }
                let Some(Cow::Borrowed(value)) = reader.value() else {
                    return Err(format!("`--{name}` needs a value"));
                };
                match name {
                    "socket" => options.socket = Some(value),
                    "lines" => options.lines = Some(value),
                    "since" => options.since = Some(value),
                    "command" => options.command = Some(value),
                    "cwd" => options.cwd = Some(value),
                    "text" => options.text = Some(value),
                    "idle" => options.idle = Some(value),
                    _ => options.timeout = Some(value),
                }
            }
            Err(_) if word.as_bytes().starts_with(b"--") => return Err(refusal()),
            _ => {
                reader.attached();
                options.words.push(word);
                if options.words.len() > fixed {
                    options
                        .words
                        .extend(reader.rest().iter().map(OsString::as_os_str));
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

fn position(word: &OsStr) -> Result<u32, String> {
    word.to_str()
        .and_then(|text| text.parse().ok())
        .ok_or_else(|| format!("`{}` is not a position", word.to_string_lossy()))
}

fn command(word: &OsStr) -> Result<u64, String> {
    word.to_str()
        .and_then(|text| text.parse().ok())
        .ok_or_else(|| {
            format!(
                "`{}` is not the number of a command",
                word.to_string_lossy()
            )
        })
}

fn seconds(word: &OsStr) -> Result<Duration, String> {
    word.to_str()
        .and_then(|text| text.parse().ok())
        .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok())
        .ok_or_else(|| format!("`{}` is not a number of seconds", word.to_string_lossy()))
}

fn line(word: &OsStr) -> Result<String, String> {
    word.to_str()
        .filter(|text| !text.is_empty() && !text.contains(char::is_control))
        .map(str::to_owned)
        .ok_or_else(|| format!("`{}` is not one line of text", word.to_string_lossy()))
}

fn directory(word: &OsStr) -> Result<PathBuf, String> {
    std::path::absolute(word)
        .ok()
        .filter(|path| path.is_dir())
        .ok_or_else(|| format!("`{}` is not a directory", word.to_string_lossy()))
}

fn near(session: Option<&OsStr>) -> Option<u64> {
    session
        .and_then(OsStr::to_str)
        .and_then(|id| id.parse().ok())
}

fn address(word: &OsStr) -> Result<(String, Option<u16>), String> {
    word.to_str()
        .ok_or_else(|| format!("`{}` is not a host", word.to_string_lossy()))
        .and_then(split_host)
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

fn key(word: &OsStr) -> Result<Shortcut, String> {
    word.to_str()
        .ok_or_else(|| format!("`{}` is not the name of a key", word.to_string_lossy()))
        .and_then(str::parse)
}

fn sent(options: &Options<'_>) -> Result<Request, String> {
    let (enter, keys, paste) = (
        options.has("enter"),
        options.has("keys"),
        options.has("paste"),
    );
    match options.words.as_slice() {
        _ if keys && paste => Err("send takes --keys or --paste, not both".to_owned()),
        [id, names @ ..] if keys && (enter || !names.is_empty()) => Ok(Request::Keys {
            id: identifier(id)?,
            keys: names
                .iter()
                .map(|name| key(name))
                .chain(enter.then(|| Ok(Named::Enter.into())))
                .collect::<Result<_, _>>()?,
        }),
        _ if keys => Err("send --keys takes a tab id and the names of the keys".to_owned()),
        [id, text @ ..] if paste && !text.is_empty() => Ok(Request::Paste {
            id: identifier(id)?,
            text: String::from_utf8_lossy(&typed(text, false)).into_owned(),
            enter,
        }),
        _ if paste => Err("send --paste takes a tab id and the text to paste".to_owned()),
        [id, text @ ..] if enter || !text.is_empty() => Ok(Request::Send {
            id: identifier(id)?,
            text: typed(text, enter),
        }),
        _ => Err("send takes a tab id and the text to type".to_owned()),
    }
}

fn parts(options: &Options<'_>) -> usize {
    PARTS.iter().filter(|part| options.has(part)).count()
        + usize::from(options.lines.is_some())
        + usize::from(options.since.is_some())
        + usize::from(options.command.is_some())
}

fn reading(id: u64, options: &Options<'_>) -> Result<Request, String> {
    let lines = options.lines.map(count).transpose()?;
    Ok(match (options.since, options.command) {
        (Some(since), _) => Request::Since {
            id,
            position: position(since)?,
        },
        (_, Some(number)) => Request::Command {
            id,
            number: command(number)?,
        },
        _ if options.has("output") => Request::Output { id },
        _ if options.has("json") => Request::Screen { id },
        _ if options.has("visible") => Request::Visible { id },
        _ if options.has("selection") => Request::Selection { id: Some(id) },
        _ if options.has("position") => Request::Position { id, lines },
        _ => Request::Read { id, lines },
    })
}

fn grammar(name: &str) -> Result<(&'static [&'static str], usize), String> {
    match name {
        "list" | "stats" | "history" | "screenshot" | "focus" | "close" | "connect" => {
            Ok((&["socket"], usize::MAX))
        }
        "read" => Ok((
            &[
                "socket",
                "lines",
                "since",
                "position",
                "output",
                "command",
                "json",
                "visible",
                "selection",
            ],
            usize::MAX,
        )),
        "send" => Ok((&["socket", "enter", "keys", "paste"], 1)),
        "open" => Ok((&["socket", "cwd", "background"], 0)),
        "split" => Ok((&["socket", "cwd", "background", "below"], 1)),
        "run" => Ok((&["socket", "timeout"], 1)),
        "wait" => Ok((
            &["socket", "timeout", "text", "idle", "password"],
            usize::MAX,
        )),
        "title" => Ok((&["socket"], 1)),
        _ => Err(format!("`{name}` is not a command")),
    }
}

pub(super) fn help(arguments: &[OsString]) -> Option<&'static str> {
    let (name, rest) = arguments.split_first()?;
    let name = name.to_str()?;
    let (allowed, fixed) = grammar(name).ok()?;
    options(name, rest, allowed, fixed)
        .ok()
        .filter(|options| options.has("help"))
        .and(super::help::text(name))
}

pub(super) fn parse(arguments: &[OsString], session: Option<&OsStr>) -> Result<Command, String> {
    let (name, rest) = arguments.split_first().ok_or("a command is missing")?;
    let name = name.to_str().unwrap_or_default();
    let (allowed, fixed) = grammar(name)?;
    let options = options(name, rest, allowed, fixed)?;
    let request = match (name, options.words.as_slice()) {
        ("list", []) => Request::List,
        ("stats", []) => Request::Stats,
        ("read", _) if parts(&options) > 1 => {
            return Err(
                "read takes only one of --lines, --since, --output, --command, --json, --visible, and --selection"
                    .to_owned(),
            );
        }
        ("read", _)
            if options.has("position")
                && parts(&options) > usize::from(options.lines.is_some()) =>
        {
            return Err("read takes --position alone or with --lines".to_owned());
        }
        ("read", []) if options.has("selection") => Request::Selection { id: None },
        ("read", [id]) => reading(identifier(id)?, &options)?,
        ("history", [id]) => Request::History {
            id: identifier(id)?,
        },
        ("screenshot", [id, _]) => Request::Screenshot {
            id: identifier(id)?,
        },
        ("send", _) => sent(&options)?,
        ("open", command) => Request::Open(Opening {
            directory: options.cwd.map(directory).transpose()?,
            near: near(session),
            background: options.has("background"),
            input: typed(command, !command.is_empty()),
        }),
        ("split", [id, command @ ..]) => Request::Split(Splitting {
            id: identifier(id)?,
            below: options.has("below"),
            background: options.has("background"),
            directory: options.cwd.map(directory).transpose()?,
            input: typed(command, !command.is_empty()),
        }),
        ("run", [id, command @ ..]) if !typed(command, false).trim_ascii().is_empty() => {
            Request::Run(Running {
                id: identifier(id)?,
                command: typed(command, false),
                timeout: options.timeout.map(seconds).transpose()?,
            })
        }
        ("wait", [id]) => Request::Wait {
            id: identifier(id)?,
            timeout: options.timeout.map(seconds).transpose()?,
            until: Until {
                text: options.text.map(line).transpose()?,
                idle: options.idle.map(seconds).transpose()?,
                password: options.has("password"),
            },
        },
        ("focus", [id]) => Request::Focus {
            id: identifier(id)?,
        },
        ("close", [id]) => Request::Close {
            id: identifier(id)?,
        },
        ("title", [id, text @ ..]) => Request::Title {
            id: identifier(id)?,
            text: String::from_utf8_lossy(&typed(text, false)).into_owned(),
        },
        ("connect", [word]) => {
            let (host, port) = address(word)?;
            Request::Connect(Connecting {
                host,
                port,
                near: near(session),
            })
        }
        ("connect", _) => return Err("connect takes one host".to_owned()),
        ("list" | "stats", _) => return Err(format!("{name} takes no arguments")),
        ("split", _) => return Err("split takes a tab id and the command to type".to_owned()),
        ("run", _) => return Err("run takes a tab id and the command to run".to_owned()),
        ("screenshot", _) => {
            return Err("screenshot takes a tab id and the file to write".to_owned());
        }
        ("title", _) => return Err("title takes a tab id and the words of the title".to_owned()),
        _ => return Err(format!("{name} takes one tab id")),
    };
    Ok(Command {
        socket: options.socket.map(PathBuf::from),
        request,
        file: options
            .words
            .get(1)
            .filter(|_| name == "screenshot")
            .map(PathBuf::from),
    })
}

#[cfg(test)]
mod tests {
    use std::env;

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

    fn helped(arguments: &[&str]) -> Option<&'static str> {
        help(&arguments.iter().map(OsString::from).collect::<Vec<_>>())
    }

    #[test]
    fn list_takes_no_arguments() {
        assert_eq!(request(&["list"]), Request::List);
        assert_eq!(refusal(&["list", "1"]), "list takes no arguments");
    }

    #[test]
    fn stats_takes_no_arguments() {
        assert_eq!(request(&["stats"]), Request::Stats);
        assert_eq!(refusal(&["stats", "1"]), "stats takes no arguments");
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
    fn read_with_visible_asks_for_the_rows_the_tab_shows() {
        assert_eq!(
            request(&["read", "3", "--visible"]),
            Request::Visible { id: 3 }
        );
    }

    #[test]
    fn read_with_a_command_number_asks_for_the_output_of_that_command() {
        assert_eq!(
            request(&["read", "3", "--command", "12"]),
            Request::Command { id: 3, number: 12 }
        );
    }

    #[test]
    fn read_refuses_a_command_that_is_not_a_number() {
        assert_eq!(
            refusal(&["read", "3", "--command", "ls"]),
            "`ls` is not the number of a command"
        );
    }

    #[test]
    fn history_takes_one_tab_id() {
        assert_eq!(request(&["history", "3"]), Request::History { id: 3 });
    }

    #[test]
    fn history_needs_one_id() {
        assert_eq!(refusal(&["history"]), "history takes one tab id");
        assert_eq!(refusal(&["history", "1", "2"]), "history takes one tab id");
        assert_eq!(refusal(&["history", "x"]), "`x` is not a tab id");
    }

    #[test]
    fn read_with_json_asks_for_the_screen() {
        assert_eq!(request(&["read", "3", "--json"]), Request::Screen { id: 3 });
    }

    #[test]
    fn read_with_selection_asks_for_the_selected_text_of_the_tab() {
        assert_eq!(
            request(&["read", "--selection", "3"]),
            Request::Selection { id: Some(3) }
        );
    }

    #[test]
    fn read_with_selection_and_no_id_asks_for_the_last_selection_of_every_tab() {
        assert_eq!(
            request(&["read", "--selection"]),
            Request::Selection { id: None }
        );
    }

    #[test]
    fn read_with_the_same_option_twice_asks_for_it_once() {
        assert_eq!(
            request(&["read", "3", "--output", "--output"]),
            Request::Output { id: 3 }
        );
    }

    #[test]
    fn read_refuses_two_parts_of_a_tab_together() {
        for arguments in [
            ["read", "3", "--output", "--lines", "2"].as_slice(),
            &["read", "3", "--json", "--lines", "2"],
            &["read", "3", "--json", "--output"],
            &["read", "3", "--visible", "--lines", "2"],
            &["read", "3", "--visible", "--output"],
            &["read", "3", "--since", "12", "--lines", "2"],
            &["read", "3", "--since", "12", "--output"],
            &["read", "--selection", "--visible"],
            &["read", "3", "--command", "1", "--lines", "2"],
            &["read", "3", "--command", "1", "--output"],
            &["read", "3", "--command", "1", "--json"],
        ] {
            assert_eq!(
                refusal(arguments),
                "read takes only one of --lines, --since, --output, --command, --json, --visible, and --selection"
            );
        }
    }

    #[test]
    fn read_with_position_keeps_the_line_count() {
        assert_eq!(
            request(&["read", "3", "--position"]),
            Request::Position { id: 3, lines: None }
        );
        assert_eq!(
            request(&["read", "3", "--position", "--lines", "40"]),
            Request::Position {
                id: 3,
                lines: Some(40)
            }
        );
    }

    #[test]
    fn read_with_since_carries_the_position() {
        assert_eq!(
            request(&["read", "3", "--since", "12"]),
            Request::Since {
                id: 3,
                position: 12
            }
        );
    }

    #[test]
    fn read_refuses_position_with_another_part_than_lines() {
        for arguments in [
            ["read", "3", "--position", "--since", "12"].as_slice(),
            &["read", "3", "--position", "--output"],
            &["read", "3", "--position", "--json"],
            &["read", "3", "--position", "--visible"],
            &["read", "--position", "--selection"],
        ] {
            assert_eq!(
                refusal(arguments),
                "read takes --position alone or with --lines"
            );
        }
    }

    #[test]
    fn read_refuses_a_position_that_is_not_a_number() {
        for position in ["-1", "x", "4294967296"] {
            assert_eq!(
                refusal(&["read", "3", "--since", position]),
                format!("`{position}` is not a position")
            );
        }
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
        assert_eq!(refusal(&["read", "--visible"]), "read takes one tab id");
        assert_eq!(refusal(&["read", "1", "2"]), "read takes one tab id");
        assert_eq!(refusal(&["read", "x"]), "`x` is not a tab id");
    }

    #[test]
    fn screenshot_asks_for_the_tab_and_keeps_the_file() {
        let command = parsed(&["screenshot", "3", "a b.png"]).unwrap();
        assert_eq!(command.request, Request::Screenshot { id: 3 });
        assert_eq!(command.file, Some(PathBuf::from("a b.png")));
    }

    #[test]
    fn screenshot_keeps_a_file_name_that_is_not_utf8() {
        let name = OsStr::from_bytes(b"\xFF.png");
        let command = parse(&["screenshot".into(), "3".into(), name.into()], None).unwrap();
        assert_eq!(command.file, Some(PathBuf::from(name)));
    }

    #[test]
    fn screenshot_takes_a_file_that_starts_with_dashes_after_a_double_dash() {
        assert_eq!(
            parsed(&["screenshot", "3", "--", "--a.png"]).unwrap().file,
            Some(PathBuf::from("--a.png"))
        );
    }

    #[test]
    fn screenshot_needs_one_id_and_one_file() {
        for arguments in [
            ["screenshot"].as_slice(),
            &["screenshot", "1"],
            &["screenshot", "1", "a.png", "b.png"],
        ] {
            assert_eq!(
                refusal(arguments),
                "screenshot takes a tab id and the file to write"
            );
        }
        assert_eq!(
            refusal(&["screenshot", "a.png", "1"]),
            "`a.png` is not a tab id"
        );
    }

    #[test]
    fn command_that_saves_nothing_has_no_file() {
        assert_eq!(parsed(&["title", "3", "a.png"]).unwrap().file, None);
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

    fn keys(names: &[&str]) -> Request {
        Request::Keys {
            id: 2,
            keys: names.iter().map(|name| name.parse().unwrap()).collect(),
        }
    }

    #[test]
    fn send_with_keys_reads_the_words_as_key_names() {
        assert_eq!(
            request(&["send", "2", "--keys", "ctrl+c", "Up", "f5"]),
            keys(&["ctrl+c", "up", "f5"])
        );
    }

    #[test]
    fn send_with_keys_and_enter_ends_with_the_enter_key() {
        assert_eq!(
            request(&["send", "2", "--keys", "--enter", "down"]),
            keys(&["down", "enter"])
        );
        assert_eq!(
            request(&["send", "2", "--keys", "--enter"]),
            keys(&["enter"])
        );
    }

    #[test]
    fn send_with_keys_refuses_a_word_that_names_no_key() {
        assert_eq!(
            refusal(&["send", "2", "--keys", "up", "entr"]),
            "`entr` is not the name of a key, did you mean `enter`?"
        );
        assert_eq!(
            refusal(&["send", "2", "--keys", "up", "--enter"]),
            "`--enter` is not the name of a key, did you mean `enter`?"
        );
    }

    #[test]
    fn send_with_keys_refuses_a_name_that_is_not_utf8() {
        assert_eq!(
            parse(
                &[
                    OsString::from("send"),
                    OsString::from("2"),
                    OsString::from("--keys"),
                    OsString::from(OsStr::from_bytes(b"a\xFFb")),
                ],
                None
            )
            .unwrap_err(),
            "`a\u{fffd}b` is not the name of a key"
        );
    }

    #[test]
    fn send_with_keys_needs_a_key() {
        assert_eq!(
            refusal(&["send", "2", "--keys"]),
            "send --keys takes a tab id and the names of the keys"
        );
    }

    #[test]
    fn send_with_paste_joins_the_words_with_single_spaces() {
        assert_eq!(
            request(&["send", "2", "--paste", "one\ntwo", "three"]),
            Request::Paste {
                id: 2,
                text: "one\ntwo three".to_owned(),
                enter: false
            }
        );
    }

    #[test]
    fn send_with_paste_and_enter_asks_for_the_enter_key_after_the_text() {
        assert_eq!(
            request(&["send", "2", "--paste", "--enter", "ls"]),
            Request::Paste {
                id: 2,
                text: "ls".to_owned(),
                enter: true
            }
        );
    }

    #[test]
    fn send_with_paste_needs_text() {
        assert_eq!(
            refusal(&["send", "2", "--paste", "--enter"]),
            "send --paste takes a tab id and the text to paste"
        );
    }

    #[test]
    fn send_refuses_keys_and_paste_together() {
        assert_eq!(
            refusal(&["send", "2", "--keys", "--paste", "up"]),
            "send takes --keys or --paste, not both"
        );
    }

    #[test]
    fn open_writes_the_command_followed_by_a_carriage_return() {
        assert_eq!(
            request(&["open", "--", "echo", "hello"]),
            Request::Open(Opening {
                directory: None,
                near: None,
                background: false,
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
                background: false,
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
                background: false,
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
                background: false,
                input: b"pwd\r".to_vec()
            })
        );
    }

    #[test]
    fn open_in_the_background_keeps_the_directory_and_the_command() {
        let directory = env::temp_dir();
        assert_eq!(
            request(&[
                "open",
                "--background",
                "--cwd",
                directory.to_str().unwrap(),
                "pwd"
            ]),
            Request::Open(Opening {
                directory: Some(directory),
                near: None,
                background: true,
                input: b"pwd\r".to_vec()
            })
        );
    }

    #[test]
    fn open_reads_background_after_the_command_starts_as_a_word() {
        assert_eq!(
            request(&["open", "sleep", "--background"]),
            Request::Open(Opening {
                directory: None,
                near: None,
                background: false,
                input: b"sleep --background\r".to_vec()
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

    fn waiting(until: Until) -> Request {
        Request::Wait {
            id: 4,
            timeout: None,
            until,
        }
    }

    fn running(id: u64, command: &[u8], timeout: Option<Duration>) -> Request {
        Request::Run(Running {
            id,
            command: command.to_vec(),
            timeout,
        })
    }

    #[test]
    fn run_joins_the_words_of_the_command_with_single_spaces() {
        assert_eq!(
            request(&["run", "2", "echo", "a  b", "c"]),
            running(2, b"echo a  b c", None)
        );
    }

    #[test]
    fn run_takes_a_timeout_before_the_command() {
        assert_eq!(
            request(&["run", "2", "--timeout", "1.5", "make"]),
            running(2, b"make", Some(Duration::from_millis(1500)))
        );
    }

    #[test]
    fn run_keeps_option_words_after_the_command_starts() {
        assert_eq!(
            request(&["run", "2", "wait", "--timeout", "3"]),
            running(2, b"wait --timeout 3", None)
        );
    }

    #[test]
    fn run_reads_words_after_a_double_dash_as_the_command() {
        assert_eq!(
            request(&["run", "2", "--", "--version"]),
            running(2, b"--version", None)
        );
    }

    #[test]
    fn run_needs_a_tab_id_and_a_command_that_is_not_blank() {
        for arguments in [["run"].as_slice(), &["run", "2"], &["run", "2", " ", "\n"]] {
            assert_eq!(
                refusal(arguments),
                "run takes a tab id and the command to run"
            );
        }
        assert_eq!(refusal(&["run", "x", "ls"]), "`x` is not a tab id");
    }

    #[test]
    fn run_refuses_a_timeout_that_is_not_a_number() {
        assert_eq!(
            refusal(&["run", "2", "--timeout", "soon", "ls"]),
            "`soon` is not a number of seconds"
        );
    }

    #[test]
    fn split_without_options_opens_the_pane_on_the_right() {
        assert_eq!(
            request(&["split", "3"]),
            Request::Split(Splitting {
                id: 3,
                below: false,
                background: false,
                directory: None,
                input: Vec::new()
            })
        );
    }

    #[test]
    fn split_takes_the_side_the_directory_and_the_command() {
        let directory = env::temp_dir();
        assert_eq!(
            request(&[
                "split",
                "--below",
                "3",
                "--background",
                "--cwd",
                directory.to_str().unwrap(),
                "echo",
                "hello"
            ]),
            Request::Split(Splitting {
                id: 3,
                below: true,
                background: true,
                directory: Some(directory),
                input: b"echo hello\r".to_vec()
            })
        );
    }

    #[test]
    fn split_reads_an_option_after_the_command_starts_as_a_word() {
        assert_eq!(
            request(&["split", "3", "sleep", "--below"]),
            Request::Split(Splitting {
                id: 3,
                below: false,
                background: false,
                directory: None,
                input: b"sleep --below\r".to_vec()
            })
        );
    }

    #[test]
    fn split_needs_a_tab_id() {
        assert_eq!(
            refusal(&["split"]),
            "split takes a tab id and the command to type"
        );
        assert_eq!(refusal(&["split", "ls"]), "`ls` is not a tab id");
    }

    #[test]
    fn split_refuses_a_missing_directory() {
        assert_eq!(
            refusal(&["split", "3", "--cwd", "/nonexistent/dartel-directory"]),
            "`/nonexistent/dartel-directory` is not a directory"
        );
    }

    #[test]
    fn wait_takes_a_timeout_in_seconds() {
        assert_eq!(
            request(&["wait", "4", "--timeout", "1.5"]),
            Request::Wait {
                id: 4,
                timeout: Some(Duration::from_millis(1500)),
                until: Until::default()
            }
        );
        assert_eq!(request(&["wait", "4"]), waiting(Until::default()));
    }

    #[test]
    fn wait_takes_a_text_with_its_spaces() {
        assert_eq!(
            request(&["wait", "4", "--text", " ready in "]),
            waiting(Until {
                text: Some(" ready in ".to_owned()),
                ..Until::default()
            })
        );
    }

    #[test]
    fn wait_takes_a_text_that_starts_with_dashes() {
        assert_eq!(
            request(&["wait", "4", "--text", "--More--"]),
            waiting(Until {
                text: Some("--More--".to_owned()),
                ..Until::default()
            })
        );
    }

    #[test]
    fn wait_refuses_an_empty_text() {
        assert_eq!(
            refusal(&["wait", "4", "--text", ""]),
            "`` is not one line of text"
        );
    }

    #[test]
    fn wait_refuses_a_text_with_a_control_character() {
        for text in ["a\nb", "a\tb", "\x1b[1m"] {
            assert_eq!(
                refusal(&["wait", "4", "--text", text]),
                format!("`{text}` is not one line of text")
            );
        }
    }

    #[test]
    fn wait_refuses_a_text_that_is_not_utf8() {
        assert_eq!(
            parse(
                &[
                    OsString::from("wait"),
                    OsString::from("4"),
                    OsString::from("--text"),
                    OsString::from(OsStr::from_bytes(b"a\xFFb")),
                ],
                None
            )
            .unwrap_err(),
            "`a\u{fffd}b` is not one line of text"
        );
    }

    #[test]
    fn wait_takes_an_idle_time_in_seconds() {
        assert_eq!(
            request(&["wait", "4", "--idle", "0.5"]),
            waiting(Until {
                idle: Some(Duration::from_millis(500)),
                ..Until::default()
            })
        );
    }

    #[test]
    fn wait_refuses_an_idle_time_that_is_not_a_number() {
        assert_eq!(
            refusal(&["wait", "4", "--idle", "soon"]),
            "`soon` is not a number of seconds"
        );
    }

    #[test]
    fn wait_takes_every_condition_together() {
        assert_eq!(
            request(&[
                "wait",
                "--password",
                "4",
                "--idle",
                "2",
                "--text",
                "ready",
                "--timeout",
                "60"
            ]),
            Request::Wait {
                id: 4,
                timeout: Some(Duration::from_secs(60)),
                until: Until {
                    text: Some("ready".to_owned()),
                    idle: Some(Duration::from_secs(2)),
                    password: true
                }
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
        assert_eq!(refusal(&["focus"]), "focus takes one tab id");
        assert_eq!(refusal(&["focus", "1", "2"]), "focus takes one tab id");
        assert_eq!(refusal(&["focus", "x"]), "`x` is not a tab id");
    }

    #[test]
    fn close_takes_one_tab_id() {
        assert_eq!(request(&["close", "5"]), Request::Close { id: 5 });
    }

    #[test]
    fn close_needs_one_id() {
        assert_eq!(refusal(&["close"]), "close takes one tab id");
        assert_eq!(refusal(&["close", "1", "2"]), "close takes one tab id");
        assert_eq!(refusal(&["close", "-1"]), "`-1` is not a tab id");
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
            parse(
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
        assert_eq!(
            refusal(&["title"]),
            "title takes a tab id and the words of the title"
        );
        assert_eq!(refusal(&["title", "x", "name"]), "`x` is not a tab id");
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
            parse(
                &[OsString::from("connect"), OsString::from("box")],
                Some(OsStr::new("4"))
            )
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
        assert_eq!(refusal(&["connect"]), "connect takes one host");
        assert_eq!(refusal(&["connect", "a", "b"]), "connect takes one host");
    }

    #[test]
    fn every_command_takes_a_socket() {
        for arguments in [
            ["list", "--socket", "/tmp/s.sock"].as_slice(),
            &["stats", "--socket", "/tmp/s.sock"],
            &["read", "1", "--socket", "/tmp/s.sock"],
            &["history", "1", "--socket", "/tmp/s.sock"],
            &["screenshot", "1", "--socket", "/tmp/s.sock", "a.png"],
            &["send", "1", "--socket", "/tmp/s.sock", "x"],
            &["open", "--socket", "/tmp/s.sock"],
            &["split", "1", "--socket", "/tmp/s.sock"],
            &["run", "1", "--socket", "/tmp/s.sock", "x"],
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
        for (arguments, message) in [
            (
                ["focus", "1", "--enter"],
                "`--enter` is not an option of focus",
            ),
            (
                ["history", "1", "--command"],
                "`--command` is not an option of history",
            ),
            (
                ["close", "1", "--output"],
                "`--output` is not an option of close",
            ),
            (
                ["title", "1", "--lines"],
                "`--lines` is not an option of title",
            ),
            (
                ["screenshot", "1", "--json"],
                "`--json` is not an option of screenshot",
            ),
            (
                ["connect", "--background", "box"],
                "`--background` is not an option of connect",
            ),
            (
                ["open", "--below", "ls"],
                "`--below` is not an option of open",
            ),
        ] {
            assert_eq!(refusal(&arguments), message);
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
    fn option_with_a_joined_value_is_refused() {
        assert_eq!(
            refusal(&["read", "1", "--lines=4"]),
            "`--lines=4` is not an option of read"
        );
    }

    #[test]
    fn flag_with_a_joined_value_is_refused() {
        assert_eq!(
            refusal(&["send", "2", "--enter=1", "ls"]),
            "`--enter=1` is not an option of send"
        );
    }

    #[test]
    fn send_reads_a_word_with_one_dash_before_the_text_as_text() {
        assert_eq!(
            request(&["send", "2", "-la", "--enter"]),
            Request::Send {
                id: 2,
                text: b"-la --enter".to_vec()
            }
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
    fn every_command_prints_a_help_that_starts_with_its_usage() {
        for command in super::super::COMMANDS {
            assert!(
                helped(&[command, "--help"])
                    .unwrap()
                    .starts_with(&format!("Usage: dartel {command} "))
            );
        }
    }

    #[test]
    fn help_after_the_tab_id_or_another_option_asks_for_the_help() {
        for arguments in [
            ["read", "3", "--help"].as_slice(),
            &["read", "--lines", "4", "--help"],
            &["screenshot", "3", "a.png", "--help"],
            &["send", "2", "--help"],
            &["run", "2", "--timeout", "4", "--help"],
            &["title", "2", "--help"],
            &["open", "--cwd", "/", "--help"],
        ] {
            assert!(helped(arguments).is_some());
        }
    }

    #[test]
    fn help_inside_the_typed_text_is_text() {
        assert_eq!(helped(&["send", "2", "ls", "--help"]), None);
        assert_eq!(helped(&["open", "man", "--help"]), None);
        assert_eq!(helped(&["run", "2", "man", "--help"]), None);
        assert_eq!(helped(&["title", "2", "logs", "--help"]), None);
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
        assert_eq!(helped(&["open", "--", "--help"]), None);
        assert_eq!(helped(&["send", "2", "--", "--help"]), None);
    }

    #[test]
    fn help_of_an_unknown_command_is_not_printed() {
        assert_eq!(helped(&["lists", "--help"]), None);
        assert_eq!(helped(&[]), None);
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
