use std::net::IpAddr;
use std::ops::RangeInclusive;

use dartel_color::Rgb;

use crate::keys::{Action, Fault, KEY_NAMES, MODIFIER_NAMES, Shortcut, chord};
use crate::to_toml::quoted;
use crate::toml::{self, Entry, Table, Value};
use crate::{
    ARGUMENT_BYTES, ARGUMENTS, Ambiguous, CELL, COLUMNS, Config, CursorShape, FALLBACK_NAMES,
    FEATURES, FONT_SIZE, FontFeature, HOST_BYTES, HOSTS, Hold, Host, Issue, LANGUAGE_CODES, LINES,
    Language, Ligatures, Meta, NAME_BYTES, PADDING, PORT, Parsed, SCROLLBACK, SHADES, Scope,
    Warning, split_host,
};

#[derive(Default)]
struct Report {
    errors: Vec<toml::Error>,
    warnings: Vec<Warning>,
}

impl Report {
    fn fail(&mut self, error: toml::Error) {
        self.errors.push(error);
    }

    fn set<T>(&mut self, field: &mut T, outcome: Result<T, toml::Error>) {
        match outcome {
            Ok(value) => *field = value,
            Err(error) => self.fail(error),
        }
    }

    fn table<'t, 'a>(&mut self, section: &str, entry: &'t Entry<'a>) -> Option<&'t Table<'a>> {
        if let Value::Table(table) = &entry.value {
            Some(table)
        } else {
            self.fail(invalid(section, entry, "a table"));
            None
        }
    }

    fn alpha(&mut self, section: &str, entry: &Entry<'_>) {
        if matches!(&entry.value, Value::String(text)
            if text.len() == 9 && !text[7..].eq_ignore_ascii_case("ff"))
        {
            self.warnings.push(Warning {
                line: Some(entry.line),
                issue: Issue::Alpha {
                    key: format!("{section}{}", entry.key),
                },
            });
        }
    }

    fn color(&mut self, field: &mut Rgb, section: &str, entry: &Entry<'_>) {
        let outcome = color(section, entry);
        if outcome.is_ok() {
            self.alpha(section, entry);
        }
        self.set(field, outcome);
    }

    fn ink(&mut self, field: &mut Option<Rgb>, section: &str, entry: &Entry<'_>) {
        let outcome = ink(section, entry);
        if outcome.is_ok() {
            self.alpha(section, entry);
        }
        self.set(field, outcome);
    }
}

pub(crate) fn edits(first: &str, second: &str, swaps: bool) -> usize {
    let first: Vec<char> = first.chars().collect();
    let second: Vec<char> = second.chars().collect();
    let mut rows: Vec<Vec<usize>> = vec![(0..=second.len()).collect()];
    for (i, &left) in first.iter().enumerate() {
        let mut row = vec![i + 1; second.len() + 1];
        for (j, &right) in second.iter().enumerate() {
            let above = &rows[i];
            let swapped = swaps && i > 0 && j > 0 && left == second[j - 1] && first[i - 1] == right;
            row[j + 1] = (above[j + 1] + 1)
                .min(row[j] + 1)
                .min(above[j] + usize::from(left != right))
                .min(if swapped {
                    rows[i - 1][j - 1] + 1
                } else {
                    usize::MAX
                });
        }
        rows.push(row);
    }
    rows[first.len()][second.len()]
}

pub(crate) fn closest<'n>(name: &str, known: impl IntoIterator<Item = &'n str>) -> Option<&'n str> {
    let name = name.to_lowercase();
    known
        .into_iter()
        .map(|candidate| (edits(&name, candidate, true), candidate))
        .filter(|(distance, candidate)| *distance <= candidate.chars().count().div_ceil(3))
        .min_by_key(|(distance, _)| *distance)
        .map(|(_, candidate)| candidate)
}

pub(crate) fn unknown_key<'n>(
    section: &str,
    key: &str,
    known: impl IntoIterator<Item = &'n str>,
) -> String {
    closest(key, known).map_or_else(
        || format!("unknown key `{section}{key}`"),
        |name| format!("unknown key `{section}{key}`, did you mean `{section}{name}`?"),
    )
}

pub(crate) fn hint(name: Option<&str>) -> String {
    name.map_or_default(|name| format!(", did you mean `{name}`?"))
}

fn shortcut(section: &str, entry: &Entry<'_>) -> Result<Option<Shortcut>, toml::Error> {
    let text = text(section, entry)?;
    if text.is_empty() {
        return Ok(None);
    }
    let shortcut = chord(text).map_err(|fault| match fault {
        Fault::Shape => invalid(section, entry, "a shortcut such as \"ctrl+shift+c\""),
        Fault::Modifier(name) => invalid(
            section,
            entry,
            &format!(
                "a shortcut whose modifiers are cmd, ctrl, shift, or alt, not `{name}`{}",
                hint(closest(name, MODIFIER_NAMES.map(|(known, _)| known)))
            ),
        ),
        Fault::Key(name) => invalid(
            section,
            entry,
            &format!(
                "a shortcut that ends in a known key, not `{name}`{}",
                hint(closest(name, KEY_NAMES.map(|(known, _)| known)))
            ),
        ),
    })?;
    if shortcut.typing() {
        return Err(invalid(
            section,
            entry,
            &format!(
                "a shortcut with cmd, ctrl, or alt, because `{shortcut}` would take a key from typing"
            ),
        ));
    }
    Ok(Some(shortcut))
}

fn invalid(section: &str, entry: &Entry<'_>, expected: &str) -> toml::Error {
    toml::Error {
        line: entry.line,
        message: format!("`{section}{}` must be {expected}", entry.key),
    }
}

fn unknown(section: &str, entry: &Entry<'_>) -> toml::Error {
    let settings = Config::default().settings();
    toml::Error {
        line: entry.line,
        message: unknown_key(
            section,
            &entry.key,
            settings
                .iter()
                .filter_map(|setting| setting.key.strip_prefix(section)?.split('.').next()),
        ),
    }
}

fn text<'t>(section: &str, entry: &'t Entry<'_>) -> Result<&'t str, toml::Error> {
    match &entry.value {
        Value::String(text) => Ok(text),
        _ => Err(invalid(section, entry, "a string")),
    }
}

fn owned(section: &str, entry: &Entry<'_>) -> Result<String, toml::Error> {
    text(section, entry).map(str::to_owned)
}

fn family(section: &str, entry: &Entry<'_>) -> Result<String, toml::Error> {
    match text(section, entry)? {
        "" => Err(invalid(
            section,
            entry,
            "a font family name, not an empty string",
        )),
        family => Ok(family.to_owned()),
    }
}

fn number(
    section: &str,
    entry: &Entry<'_>,
    range: &RangeInclusive<f64>,
) -> Result<f64, toml::Error> {
    match entry.value {
        Value::Float(value) if range.contains(&value) => Ok(value),
        Value::Integer(value) if range.contains(&(value as f64)) => Ok(value as f64),
        _ => Err(invalid(
            section,
            entry,
            &format!("a number from {} to {}", range.start(), range.end()),
        )),
    }
}

fn boolean(section: &str, entry: &Entry<'_>) -> Result<bool, toml::Error> {
    match entry.value {
        Value::Boolean(value) => Ok(value),
        _ => Err(invalid(section, entry, "true or false")),
    }
}

fn language(section: &str, entry: &Entry<'_>) -> Result<Language, toml::Error> {
    let Value::String(text) = &entry.value else {
        return Err(invalid(section, entry, "\"en\" or \"ja\""));
    };
    Language::ALL
        .into_iter()
        .find(|language| language.code() == text)
        .ok_or_else(|| {
            invalid(
                section,
                entry,
                &closest(text, LANGUAGE_CODES).map_or_else(
                    || "\"en\" or \"ja\"".to_owned(),
                    |code| format!("\"en\" or \"ja\", did you mean \"{code}\"?"),
                ),
            )
        })
}

fn meta(section: &str, entry: &Entry<'_>) -> Result<Meta, toml::Error> {
    match &entry.value {
        Value::String(text) => Meta::ALL.into_iter().find(|meta| meta.code() == text),
        _ => None,
    }
    .ok_or_else(|| invalid(section, entry, "\"left\", \"right\", \"both\", or \"none\""))
}

fn shape(section: &str, entry: &Entry<'_>) -> Result<CursorShape, toml::Error> {
    match &entry.value {
        Value::String(text) => CursorShape::ALL
            .into_iter()
            .find(|shape| shape.name() == text),
        _ => None,
    }
    .ok_or_else(|| invalid(section, entry, "\"block\", \"bar\", or \"underline\""))
}

fn hold(section: &str, entry: &Entry<'_>) -> Result<Hold, toml::Error> {
    match &entry.value {
        Value::String(text) => Hold::ALL.into_iter().find(|hold| hold.name() == text),
        _ => None,
    }
    .ok_or_else(|| invalid(section, entry, "\"never\", \"non-zero\", or \"always\""))
}

fn scope(section: &str, entry: &Entry<'_>) -> Result<Scope, toml::Error> {
    match &entry.value {
        Value::String(text) => Scope::ALL.into_iter().find(|scope| scope.name() == text),
        _ => None,
    }
    .ok_or_else(|| invalid(section, entry, "\"read\", \"opened\", or \"all\""))
}

fn integer(
    section: &str,
    entry: &Entry<'_>,
    range: &RangeInclusive<i64>,
) -> Result<i64, toml::Error> {
    match entry.value {
        Value::Integer(value) if range.contains(&value) => Ok(value),
        _ => Err(invalid(
            section,
            entry,
            &format!("an integer from {} to {}", range.start(), range.end()),
        )),
    }
}

fn address(section: &str, entry: &Entry<'_>) -> Result<IpAddr, toml::Error> {
    match &entry.value {
        Value::String(text) => text.parse().ok(),
        _ => None,
    }
    .ok_or_else(|| {
        invalid(
            section,
            entry,
            "an IPv4 or IPv6 address such as \"0.0.0.0\" or \"::\"",
        )
    })
}

fn color(section: &str, entry: &Entry<'_>) -> Result<Rgb, toml::Error> {
    match &entry.value {
        Value::String(text) if text.starts_with('#') => Rgb::parse(text),
        _ => None,
    }
    .ok_or_else(|| invalid(section, entry, "a color such as \"#212733\""))
}

fn ink(section: &str, entry: &Entry<'_>) -> Result<Option<Rgb>, toml::Error> {
    match &entry.value {
        Value::String(text) if text.is_empty() => Some(None),
        Value::String(text) if text.starts_with('#') => Rgb::parse(text).map(Some),
        _ => None,
    }
    .ok_or_else(|| {
        invalid(
            section,
            entry,
            "a color such as \"#212733\", or \"\" for the color of the text",
        )
    })
}

fn strings(
    section: &str,
    entry: &Entry<'_>,
    most: usize,
    bytes: &RangeInclusive<usize>,
) -> Result<Vec<String>, toml::Error> {
    match &entry.value {
        Value::Array(items) if items.len() <= most => items
            .iter()
            .map(|item| match item {
                Value::String(text) if bytes.contains(&text.len()) => Some(text.to_string()),
                _ => None,
            })
            .collect(),
        _ => None,
    }
    .ok_or_else(|| {
        invalid(
            section,
            entry,
            &format!(
                "an array of at most {most} strings of {} to {} bytes",
                bytes.start(),
                bytes.end()
            ),
        )
    })
}

fn names(section: &str, entry: &Entry<'_>) -> Result<Vec<String>, toml::Error> {
    let names = strings(section, entry, FALLBACK_NAMES, &NAME_BYTES)?;
    match names
        .iter()
        .enumerate()
        .find(|(index, name)| names[..*index].contains(name))
    {
        Some((_, name)) => Err(invalid(
            section,
            entry,
            &format!(
                "an array that names each font once, not {} more than once",
                quoted(name)
            ),
        )),
        None => Ok(names),
    }
}

fn features(section: &str, entry: &Entry<'_>) -> Result<Vec<FontFeature>, toml::Error> {
    let shape = || {
        invalid(
            section,
            entry,
            &format!(
                "an array of at most {FEATURES} OpenType features such as \"zero\", \"-calt\", or \"cv01=2\""
            ),
        )
    };
    let items = match &entry.value {
        Value::Array(items) if items.len() <= FEATURES => items,
        _ => return Err(shape()),
    };
    let mut features: Vec<FontFeature> = Vec::with_capacity(items.len());
    for item in items {
        let feature = match item {
            Value::String(text) => FontFeature::parse(text),
            _ => None,
        }
        .ok_or_else(shape)?;
        if features.iter().any(|kept| kept.tag == feature.tag) {
            return Err(invalid(
                section,
                entry,
                &format!(
                    "an array that names each feature once, not {} more than once",
                    quoted(&feature.name())
                ),
            ));
        }
        features.push(feature);
    }
    Ok(features)
}

pub(crate) fn host(item: &Value<'_>) -> Option<Host> {
    let Value::Table(table) = item else {
        return None;
    };
    match (
        table.entries().len(),
        table.get("name"),
        table.get("address"),
    ) {
        (2, Some(Value::String(name)), Some(Value::String(address)))
            if HOST_BYTES.contains(&name.len()) && HOST_BYTES.contains(&address.len()) =>
        {
            Some(Host {
                name: name.to_string(),
                address: address.to_string(),
            })
        }
        _ => None,
    }
}

fn hosts(section: &str, entry: &Entry<'_>) -> Result<Vec<Host>, toml::Error> {
    let shape = || {
        invalid(
            section,
            entry,
            &format!(
                "an array of at most {HOSTS} tables, each with a `name` and an `address` of {} to {} bytes",
                HOST_BYTES.start(),
                HOST_BYTES.end()
            ),
        )
    };
    let items = match &entry.value {
        Value::Array(items) if items.len() <= HOSTS => items,
        _ => return Err(shape()),
    };
    let mut hosts: Vec<Host> = Vec::with_capacity(items.len());
    for item in items {
        let host = host(item).ok_or_else(shape)?;
        if let Err(reason) = split_host(&host.address) {
            return Err(invalid(
                section,
                entry,
                &format!("an array of hosts whose addresses `dartel connect` takes, but {reason}"),
            ));
        }
        if hosts.iter().any(|kept| kept.name == host.name) {
            return Err(invalid(
                section,
                entry,
                &format!(
                    "an array that names each host once, not {} more than once",
                    quoted(&host.name)
                ),
            ));
        }
        hosts.push(host);
    }
    Ok(hosts)
}

impl Config {
    pub fn from_toml(text: &str) -> Result<Parsed, Vec<toml::Error>> {
        let mut config = Config::default();
        let warnings = config.merge(text)?;
        Ok(Parsed { config, warnings })
    }

    pub(crate) fn merge(&mut self, text: &str) -> Result<Vec<Warning>, Vec<toml::Error>> {
        let document = toml::parse(text).map_err(|error| vec![error])?;
        let mut report = Report::default();
        for entry in document.entries() {
            let read: fn(&mut Config, &Table<'_>, &mut Report) = match &*entry.key {
                "interface" => Config::interface,
                "control" => Config::control,
                "clipboard" => Config::clipboard,
                "paste" => Config::pasting,
                "font" => Config::font,
                "window" => Config::window,
                "scrollback" => Config::history,
                "keyboard" => Config::keyboard,
                "cursor" => Config::cursor,
                "shell" => Config::shell,
                "mouse" => Config::mouse,
                "remote" => Config::remote,
                "colors" => Config::colors,
                "keys" => Config::keys,
                _ => {
                    report.fail(unknown("", entry));
                    continue;
                }
            };
            if let Some(table) = report.table("", entry) {
                read(self, table, &mut report);
            }
        }
        report.errors.sort_by_key(|error| error.line);
        report.warnings.sort_by_key(|warning| warning.line);
        if report.errors.is_empty() {
            Ok(report.warnings)
        } else {
            Err(report.errors)
        }
    }

    fn interface(&mut self, table: &Table<'_>, report: &mut Report) {
        for entry in table.entries() {
            match &*entry.key {
                "language" => report.set(&mut self.language, language("interface.", entry)),
                _ => report.fail(unknown("interface.", entry)),
            }
        }
    }

    fn control(&mut self, table: &Table<'_>, report: &mut Report) {
        for entry in table.entries() {
            match &*entry.key {
                "enabled" => report.set(&mut self.control, boolean("control.", entry)),
                "scope" => report.set(&mut self.control_scope, scope("control.", entry)),
                _ => report.fail(unknown("control.", entry)),
            }
        }
    }

    fn clipboard(&mut self, table: &Table<'_>, report: &mut Report) {
        for entry in table.entries() {
            match &*entry.key {
                "read" => report.set(&mut self.clipboard_read, boolean("clipboard.", entry)),
                _ => report.fail(unknown("clipboard.", entry)),
            }
        }
    }

    fn pasting(&mut self, table: &Table<'_>, report: &mut Report) {
        for entry in table.entries() {
            match &*entry.key {
                "confirm" => report.set(&mut self.paste.confirm, boolean("paste.", entry)),
                _ => report.fail(unknown("paste.", entry)),
            }
        }
    }

    fn font(&mut self, table: &Table<'_>, report: &mut Report) {
        for entry in table.entries() {
            match &*entry.key {
                "family" => report.set(&mut self.font_family, family("font.", entry)),
                "fallback" => report.set(&mut self.font_fallback, names("font.", entry)),
                "size" => report.set(&mut self.font_size, number("font.", entry, &FONT_SIZE)),
                "cell-height" => report.set(
                    &mut self.cell_height,
                    integer("font.", entry, &CELL).map(|pixels| pixels as i8),
                ),
                "cell-width" => report.set(
                    &mut self.cell_width,
                    integer("font.", entry, &CELL).map(|pixels| pixels as i8),
                ),
                "ligatures" => report.set(
                    &mut self.ligatures,
                    boolean("font.", entry).map(|on| Ligatures::ALL[usize::from(on)]),
                ),
                "features" => report.set(&mut self.font_features, features("font.", entry)),
                "ambiguous-wide" => report.set(
                    &mut self.ambiguous,
                    boolean("font.", entry).map(|on| Ambiguous::ALL[usize::from(on)]),
                ),
                _ => report.fail(unknown("font.", entry)),
            }
        }
    }

    fn window(&mut self, table: &Table<'_>, report: &mut Report) {
        for entry in table.entries() {
            match &*entry.key {
                "columns" => report.set(
                    &mut self.columns,
                    integer("window.", entry, &COLUMNS).map(|columns| columns as u16),
                ),
                "lines" => report.set(
                    &mut self.lines,
                    integer("window.", entry, &LINES).map(|lines| lines as u16),
                ),
                "padding" => report.set(&mut self.padding, number("window.", entry, &PADDING)),
                _ => report.fail(unknown("window.", entry)),
            }
        }
    }

    fn history(&mut self, table: &Table<'_>, report: &mut Report) {
        for entry in table.entries() {
            match &*entry.key {
                "lines" => report.set(
                    &mut self.scrollback,
                    integer("scrollback.", entry, &SCROLLBACK).map(|lines| lines as u32),
                ),
                _ => report.fail(unknown("scrollback.", entry)),
            }
        }
    }

    fn keyboard(&mut self, table: &Table<'_>, report: &mut Report) {
        for entry in table.entries() {
            match &*entry.key {
                "option-as-meta" => report.set(&mut self.option_as_meta, meta("keyboard.", entry)),
                _ => report.fail(unknown("keyboard.", entry)),
            }
        }
    }

    fn cursor(&mut self, table: &Table<'_>, report: &mut Report) {
        for entry in table.entries() {
            match &*entry.key {
                "shape" => report.set(&mut self.cursor_shape, shape("cursor.", entry)),
                "blink" => report.set(&mut self.cursor_blink, boolean("cursor.", entry)),
                _ => report.fail(unknown("cursor.", entry)),
            }
        }
    }

    fn shell(&mut self, table: &Table<'_>, report: &mut Report) {
        for entry in table.entries() {
            match &*entry.key {
                "program" => report.set(&mut self.program, owned("shell.", entry)),
                "arguments" => report.set(
                    &mut self.arguments,
                    strings("shell.", entry, ARGUMENTS, &ARGUMENT_BYTES),
                ),
                "directory" => report.set(&mut self.directory, owned("shell.", entry)),
                "hold" => report.set(&mut self.hold, hold("shell.", entry)),
                _ => report.fail(unknown("shell.", entry)),
            }
        }
    }

    fn mouse(&mut self, table: &Table<'_>, report: &mut Report) {
        for entry in table.entries() {
            match &*entry.key {
                "hide-while-typing" => {
                    report.set(&mut self.mouse.hide_while_typing, boolean("mouse.", entry));
                }
                _ => report.fail(unknown("mouse.", entry)),
            }
        }
    }

    fn remote(&mut self, table: &Table<'_>, report: &mut Report) {
        for entry in table.entries() {
            match &*entry.key {
                "port" => report.set(
                    &mut self.remote.port,
                    integer("remote.", entry, &PORT).map(|port| port as u16),
                ),
                "bind" => report.set(&mut self.remote.bind, address("remote.", entry)),
                "hosts" => report.set(&mut self.remote.hosts, hosts("remote.", entry)),
                _ => report.fail(unknown("remote.", entry)),
            }
        }
    }

    fn colors(&mut self, colors: &Table<'_>, report: &mut Report) {
        for entry in colors.entries() {
            match &*entry.key {
                "foreground" => report.color(&mut self.foreground, "colors.", entry),
                "background" => report.color(&mut self.background, "colors.", entry),
                "cursor" => report.color(&mut self.cursor, "colors.", entry),
                "normal" => {
                    if let Some(shades) = report.table("colors.", entry) {
                        self.shades("colors.normal.", shades, 0, report);
                    }
                }
                "bright" => {
                    if let Some(shades) = report.table("colors.", entry) {
                        self.shades("colors.bright.", shades, 8, report);
                    }
                }
                "selection" => {
                    if let Some(selection) = report.table("colors.", entry) {
                        self.selection(selection, report);
                    }
                }
                _ => report.fail(unknown("colors.", entry)),
            }
        }
    }

    fn selection(&mut self, table: &Table<'_>, report: &mut Report) {
        for entry in table.entries() {
            match &*entry.key {
                "background" => {
                    report.color(&mut self.selection_background, "colors.selection.", entry);
                }
                "foreground" => {
                    report.ink(&mut self.selection_foreground, "colors.selection.", entry);
                }
                _ => report.fail(unknown("colors.selection.", entry)),
            }
        }
    }

    fn shades(&mut self, section: &str, shades: &Table<'_>, offset: usize, report: &mut Report) {
        for entry in shades.entries() {
            match SHADES.iter().position(|name| *name == entry.key) {
                Some(index) => report.color(&mut self.ansi[offset + index], section, entry),
                None => report.fail(unknown(section, entry)),
            }
        }
    }

    fn keys(&mut self, table: &Table<'_>, report: &mut Report) {
        let mut assigned = Vec::new();
        for entry in table.entries() {
            let Some(action) = Action::ALL
                .into_iter()
                .find(|action| action.name() == entry.key)
            else {
                report.fail(unknown("keys.", entry));
                continue;
            };
            match shortcut("keys.", entry) {
                Ok(shortcut) => {
                    self.keys.set(action, shortcut);
                    assigned.push((action, entry));
                }
                Err(error) => {
                    self.keys.set(action, None);
                    report.fail(error);
                }
            }
        }
        for (index, (action, entry)) in assigned.iter().enumerate() {
            let later = &assigned[index + 1..];
            let holder = self.keys.get(*action).and_then(|shortcut| {
                Action::ALL.into_iter().find(|other| {
                    other != action
                        && self.keys.get(*other) == Some(shortcut)
                        && later.iter().all(|(next, _)| next != other)
                })
            });
            if let Some(holder) = holder {
                report.fail(invalid(
                    "keys.",
                    entry,
                    &format!("a shortcut that `keys.{}` does not use", holder.name()),
                ));
            }
        }
    }
}
