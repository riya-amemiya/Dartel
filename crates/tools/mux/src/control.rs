use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::time::Duration;

use hc_internal::args::{Reader, Token};

use crate::help::{MUX, OPEN, READ, SEND, WAIT};
use crate::wire::Take;
use crate::{Error, Request, named};

const TEXT: usize = 1_000_000;

struct Grammar {
    help: &'static str,
    flags: &'static [&'static str],
    values: &'static [&'static str],
    fixed: usize,
}

#[derive(Default)]
struct Options<'a> {
    flags: Vec<&'a str>,
    values: Vec<(&'a str, &'a OsStr)>,
    words: Vec<&'a OsStr>,
}

impl<'a> Options<'a> {
    fn has(&self, name: &str) -> bool {
        self.flags.contains(&name)
    }

    fn value(&self, name: &str) -> Option<&'a OsStr> {
        self.values
            .iter()
            .rev()
            .find(|(given, _)| *given == name)
            .map(|(_, value)| *value)
    }
}

fn grammar(command: &str) -> Option<Grammar> {
    match command {
        "open" => Some(Grammar {
            help: OPEN,
            flags: &[],
            values: &["name", "cwd"],
            fixed: 0,
        }),
        "read" => Some(Grammar {
            help: READ,
            flags: &["output"],
            values: &["lines"],
            fixed: usize::MAX,
        }),
        "send" => Some(Grammar {
            help: SEND,
            flags: &["enter"],
            values: &[],
            fixed: 1,
        }),
        "wait" => Some(Grammar {
            help: WAIT,
            flags: &[],
            values: &["timeout"],
            fixed: usize::MAX,
        }),
        _ => None,
    }
}

fn options<'a>(
    command: &str,
    grammar: &Grammar,
    arguments: &'a [OsString],
) -> Result<Options<'a>, String> {
    let mut options = Options::default();
    let mut reader = Reader::new(arguments);
    while let Some(token) = reader.next() {
        let word = reader.word().unwrap_or_default();
        let name = match token {
            Ok(Token::Long(name)) => name,
            Err(_) if word.as_bytes().starts_with(b"--") => "",
            _ => {
                reader.attached();
                options.words.push(word);
                if options.words.len() > grammar.fixed {
                    options
                        .words
                        .extend(reader.rest().iter().map(OsString::as_os_str));
                }
                continue;
            }
        };
        let attached = reader.attached().is_some();
        if !attached && (name == "help" || grammar.flags.contains(&name)) {
            options.flags.push(name);
        } else if !attached && grammar.values.contains(&name) {
            reader
                .value()
                .ok_or_else(|| format!("`--{name}` needs a value"))?;
            options
                .values
                .push((name, reader.word().unwrap_or_default()));
        } else {
            return Err(format!(
                "`{}` is not an option of {command}",
                word.to_string_lossy()
            ));
        }
    }
    Ok(options)
}

fn session(word: &OsStr) -> Result<String, Error> {
    word.to_str()
        .ok_or_else(|| {
            Error::Argument(format!(
                "`{}` is not a session name",
                word.to_string_lossy()
            ))
        })
        .and_then(named)
}

fn count(word: &OsStr) -> Result<u32, Error> {
    word.to_str()
        .and_then(|text| text.parse::<usize>().ok())
        .map(|count| u32::try_from(count).unwrap_or(u32::MAX))
        .ok_or_else(|| {
            Error::Argument(format!(
                "`{}` is not a number of lines",
                word.to_string_lossy()
            ))
        })
}

fn seconds(word: &OsStr) -> Result<Duration, Error> {
    word.to_str()
        .and_then(|text| text.parse().ok())
        .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok())
        .ok_or_else(|| {
            Error::Argument(format!(
                "`{}` is not a number of seconds",
                word.to_string_lossy()
            ))
        })
}

fn typed(words: &[&OsStr], enter: bool) -> Result<Vec<u8>, Error> {
    let mut bytes = words
        .iter()
        .map(|word| word.as_bytes())
        .collect::<Vec<_>>()
        .join(&b' ');
    if enter {
        bytes.push(b'\r');
    }
    if bytes.len() > TEXT {
        return Err(Error::Argument(format!(
            "the text is longer than {TEXT} bytes"
        )));
    }
    Ok(bytes)
}

fn request(command: &str, grammar: &Grammar, arguments: &[OsString]) -> Result<Request, Error> {
    let options = options(command, grammar, arguments).map_err(Error::Argument)?;
    match (command, options.words.as_slice()) {
        ("open", words) => Ok(Request::Open {
            name: options
                .value("name")
                .map(session)
                .transpose()?
                .unwrap_or_default(),
            directory: options.value("cwd").map(PathBuf::from),
            input: typed(words, !words.is_empty())?,
        }),
        ("read", [name]) => Ok(Request::Read {
            name: session(name)?,
            take: match (options.has("output"), options.value("lines")) {
                (true, Some(_)) => {
                    return Err(Error::Argument(
                        "read takes --lines or --output, not both".to_owned(),
                    ));
                }
                (true, None) => Take::Output,
                (false, Some(lines)) => Take::Lines(count(lines)?),
                (false, None) => Take::Screen,
            },
        }),
        ("send", [name, words @ ..]) if !words.is_empty() || options.has("enter") => {
            Ok(Request::Send {
                name: session(name)?,
                bytes: typed(words, options.has("enter"))?,
            })
        }
        ("send", _) => Err(Error::Argument(
            "send takes a session name and the text to type".to_owned(),
        )),
        ("wait", [name]) => Ok(Request::Wait {
            name: session(name)?,
            timeout: options.value("timeout").map(seconds).transpose()?,
        }),
        _ => Err(Error::Argument(format!("{command} takes one session name"))),
    }
}

pub(crate) fn help(words: &[OsString]) -> Option<&'static str> {
    let (command, arguments) = words.split_first()?;
    let command = command.to_str()?;
    let Some(grammar) = grammar(command) else {
        return words.iter().any(|word| word == "--help").then_some(MUX);
    };
    options(command, &grammar, arguments)
        .is_ok_and(|options| options.has("help"))
        .then_some(grammar.help)
}

pub(crate) fn parse(words: &[OsString]) -> Option<Result<Request, Error>> {
    let (command, arguments) = words.split_first()?;
    let command = command.to_str()?;
    Some(request(command, &grammar(command)?, arguments))
}
