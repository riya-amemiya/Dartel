use std::ffi::OsString;
use std::fmt::Display;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread;

use hc_internal::grep::printer::termcolor::{Ansi, NoColor, WriteColor};
use hc_internal::grep::printer::{
    ColorSpecs, HyperlinkConfig, HyperlinkEnvironment, HyperlinkFormat, Standard, StandardBuilder,
    default_color_specs,
};
use hc_internal::grep::regex::{RegexMatcher, RegexMatcherBuilder};
use hc_internal::grep::searcher::{BinaryDetection, Searcher};
use hc_internal::walker::{FileType, WalkBuilder, WalkState, tree_threads};

pub const USAGE: &str = "usage: dartel grep [-i] [-F] [--] PATTERN [PATH...]";

pub const HELP: &str = r"Usage: dartel grep [-i] [-F] [--] PATTERN [PATH...]

Search the files under each PATH, or under the current directory, for lines
that match the regular expression PATTERN, and print each line as
path:line:text. No running Dartel is needed.

Hidden files and the files that .ignore names, and inside a Git repository
.gitignore, are skipped, and a file stops being searched at its first NUL byte.
Files are searched on several threads, so the order of the files can change
from one run to the next, and the lines of one file always come out together.

When standard output is a terminal, the path and the line number of each match
are an OSC 8 link to the file, and the path, the line number, and the match are
colored. In a pipe the output is plain text.

Options:
  -i      Ignore case
  -F      Take PATTERN as a fixed string instead of a regular expression
  --      End the options, so PATTERN can start with -
  --help  Print this help

Exit status:
  0  A line matched
  1  No line matched
  2  An error, such as a bad pattern or a path that does not exist, with one
     line on standard error
";

pub const LINK_FORMAT: &str = "file://{host}{path}";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub pattern: String,
    pub paths: Vec<PathBuf>,
    pub ignore_case: bool,
    pub fixed: bool,
    pub help: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Output {
    Plain,
    Terminal { host: String },
}

pub fn parse(arguments: &[OsString]) -> Result<Options, String> {
    read(arguments, Options::default())
}

fn read(arguments: &[OsString], options: Options) -> Result<Options, String> {
    match arguments {
        [first, rest @ ..] if first.as_os_str() == "--" => finish(rest, &options),
        [first, rest @ ..] if first.as_os_str() == "-i" => read(
            rest,
            Options {
                ignore_case: true,
                ..options
            },
        ),
        [first, rest @ ..] if first.as_os_str() == "-F" => read(
            rest,
            Options {
                fixed: true,
                ..options
            },
        ),
        [first, ..] if first.as_os_str() == "--help" => Ok(Options {
            help: true,
            ..options
        }),
        [first, ..] if first.len() > 1 && first.as_encoded_bytes().starts_with(b"-") => {
            Err(format!("unknown option {}", first.display()))
        }
        _ => finish(arguments, &options),
    }
}

fn finish(arguments: &[OsString], options: &Options) -> Result<Options, String> {
    let [pattern, paths @ ..] = arguments else {
        return Err("no pattern was given".to_owned());
    };
    let pattern = pattern
        .to_str()
        .ok_or_else(|| "the pattern is not UTF-8".to_owned())?;
    Ok(Options {
        pattern: pattern.to_owned(),
        paths: paths.iter().map(PathBuf::from).collect(),
        ..*options
    })
}

pub fn run(
    arguments: &[OsString],
    output: &Output,
    out: &mut (dyn Write + Send),
    errors: &mut (dyn Write + Send),
) -> u8 {
    match parse(arguments) {
        Ok(options) if options.help => match out.write_all(HELP.as_bytes()) {
            Err(error) if error.kind() != ErrorKind::BrokenPipe => {
                let _ = writeln!(errors, "dartel grep: {error}");
                2
            }
            _ => 0,
        },
        Ok(options) => search(&options, output, out, errors),
        Err(message) => {
            let _ = writeln!(errors, "dartel grep: {message}\n{USAGE}");
            2
        }
    }
}

pub fn search(
    options: &Options,
    output: &Output,
    out: &mut (dyn Write + Send),
    errors: &mut (dyn Write + Send),
) -> u8 {
    let shared = Shared {
        out: Mutex::new(out),
        errors: Mutex::new(errors),
        found: AtomicBool::new(false),
        failed: AtomicBool::new(false),
    };
    match RegexMatcherBuilder::new()
        .case_insensitive(options.ignore_case)
        .fixed_strings(options.fixed)
        .line_terminator(Some(b'\n'))
        .build_many(&[&options.pattern])
    {
        Ok(matcher) => match output {
            Output::Plain => walk(
                options,
                &matcher,
                &StandardBuilder::new().build(NoColor::new(Vec::new())),
                NoColor::get_mut,
                &shared,
            ),
            Output::Terminal { host } => walk(
                options,
                &matcher,
                &terminal(host).build(Ansi::new(Vec::new())),
                Ansi::get_mut,
                &shared,
            ),
        },
        Err(error) => shared.fail(&error),
    }
    shared.status()
}

struct Shared<'a> {
    out: Mutex<&'a mut (dyn Write + Send)>,
    errors: Mutex<&'a mut (dyn Write + Send)>,
    found: AtomicBool,
    failed: AtomicBool,
}

impl Shared<'_> {
    fn fail(&self, error: &dyn Display) {
        self.failed.store(true, Ordering::Relaxed);
        let mut errors = self.errors.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = writeln!(errors, "dartel grep: {error}");
    }

    fn status(&self) -> u8 {
        if self.failed.load(Ordering::Relaxed) {
            2
        } else {
            u8::from(!self.found.load(Ordering::Relaxed))
        }
    }
}

fn terminal(host: &str) -> StandardBuilder {
    let mut environment = HyperlinkEnvironment::new();
    environment.host(Some(host.to_owned()));
    let format: HyperlinkFormat = LINK_FORMAT.parse().unwrap_or_default();
    let mut builder = StandardBuilder::new();
    builder
        .color_specs(ColorSpecs::new(&default_color_specs()))
        .hyperlink(HyperlinkConfig::new(environment, format));
    builder
}

fn roots(options: &Options) -> Vec<PathBuf> {
    if options.paths.is_empty() {
        vec![PathBuf::from(".")]
    } else {
        options.paths.clone()
    }
}

fn shown(path: &Path, implicit: bool) -> &Path {
    if implicit {
        path.strip_prefix(".").unwrap_or(path)
    } else {
        path
    }
}

fn walk<W: WriteColor + Clone + Send>(
    options: &Options,
    matcher: &RegexMatcher,
    printer: &Standard<W>,
    bytes: fn(&mut W) -> &mut Vec<u8>,
    shared: &Shared<'_>,
) {
    let implicit = options.paths.is_empty();
    let roots = roots(options);
    let mut walker = WalkBuilder::new(&roots[0]);
    for root in &roots[1..] {
        walker.add(root);
    }
    walker.threads(thread::available_parallelism().map_or(1, |count| tree_threads(count.get())));
    let mut searcher = Searcher::new();
    searcher.set_binary_detection(BinaryDetection::quit(0));
    walker.build_parallel().run(|| {
        let matcher = matcher.clone();
        let mut searcher = searcher.clone();
        let mut printer = printer.clone();
        Box::new(move |entry| {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    shared.fail(&error);
                    return WalkState::Continue;
                }
            };
            if !entry.file_type().is_some_and(FileType::is_file) {
                return WalkState::Continue;
            }
            bytes(printer.get_mut()).clear();
            let mut sink = printer.sink_with_path(&matcher, shown(entry.path(), implicit));
            let outcome = searcher.search_path(&matcher, entry.path(), &mut sink);
            shared.found.fetch_or(sink.has_match(), Ordering::Relaxed);
            if let Err(error) = outcome {
                shared.fail(&format!("{}: {error}", entry.path().display()));
            }
            let lines = bytes(printer.get_mut());
            if lines.is_empty() {
                return WalkState::Continue;
            }
            let written = shared
                .out
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .write_all(lines);
            match written {
                Ok(()) => WalkState::Continue,
                Err(error) if error.kind() == ErrorKind::BrokenPipe => WalkState::Quit,
                Err(error) => {
                    shared.fail(&format!("{}: {error}", entry.path().display()));
                    WalkState::Continue
                }
            }
        })
    });
}
