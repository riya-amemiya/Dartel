use std::ops::RangeInclusive;

use dartel_color::Rgb;

use crate::keys::{Action, Fault, Shortcut, chord};
use crate::toml::{self, Entry, Table, Value};
use crate::{
    COLUMNS, Config, CursorShape, FALLBACK_NAMES, FONT_SIZE, LINES, Language, Meta, NAME_BYTES,
    PADDING, SCROLLBACK, SHADES,
};

fn shortcut(section: &str, entry: &Entry<'_>) -> Result<Option<Shortcut>, toml::Error> {
    let text = text(section, entry)?;
    if text.is_empty() {
        return Ok(None);
    }
    chord(text).map(Some).map_err(|fault| match fault {
        Fault::Shape => invalid(section, entry, "a shortcut such as \"ctrl+shift+c\""),
        Fault::Modifier(name) => invalid(
            section,
            entry,
            &format!("a shortcut whose modifiers are cmd, ctrl, shift, or alt, not `{name}`"),
        ),
        Fault::Key(name) => invalid(
            section,
            entry,
            &format!("a shortcut that ends in a known key, not `{name}`"),
        ),
    })
}

fn invalid(section: &str, entry: &Entry<'_>, expected: &str) -> toml::Error {
    toml::Error {
        line: entry.line,
        message: format!("`{section}{}` must be {expected}", entry.key),
    }
}

fn unknown(section: &str, entry: &Entry<'_>) -> toml::Error {
    toml::Error {
        line: entry.line,
        message: format!("unknown key `{section}{}`", entry.key),
    }
}

fn table<'t, 'a>(section: &str, entry: &'t Entry<'a>) -> Result<&'t Table<'a>, toml::Error> {
    match &entry.value {
        Value::Table(table) => Ok(table),
        _ => Err(invalid(section, entry, "a table")),
    }
}

fn text<'t>(section: &str, entry: &'t Entry<'_>) -> Result<&'t str, toml::Error> {
    match &entry.value {
        Value::String(text) => Ok(text),
        _ => Err(invalid(section, entry, "a string")),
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
    match &entry.value {
        Value::String(text) => Language::ALL
            .into_iter()
            .find(|language| language.code() == text),
        _ => None,
    }
    .ok_or_else(|| invalid(section, entry, "\"en\" or \"ja\""))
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

fn color(section: &str, entry: &Entry<'_>) -> Result<Rgb, toml::Error> {
    match &entry.value {
        Value::String(text) if text.starts_with('#') => Rgb::parse(text),
        _ => None,
    }
    .ok_or_else(|| invalid(section, entry, "a color such as \"#212733\""))
}

fn names(section: &str, entry: &Entry<'_>) -> Result<Vec<String>, toml::Error> {
    match &entry.value {
        Value::Array(items) if items.len() <= FALLBACK_NAMES => items
            .iter()
            .map(|item| match item {
                Value::String(name) if NAME_BYTES.contains(&name.len()) => Some(name.to_string()),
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
                "an array of at most {FALLBACK_NAMES} strings of {} to {} bytes",
                NAME_BYTES.start(),
                NAME_BYTES.end()
            ),
        )
    })
}

impl Config {
    pub fn from_toml(text: &str) -> Result<Config, toml::Error> {
        let mut config = Config::default();
        config.merge(text)?;
        Ok(config)
    }

    pub(crate) fn merge(&mut self, text: &str) -> Result<(), toml::Error> {
        for entry in toml::parse(text)?.entries() {
            match &*entry.key {
                "interface" => self.interface(table("", entry)?)?,
                "control" => self.control(table("", entry)?)?,
                "clipboard" => self.clipboard(table("", entry)?)?,
                "font" => self.font(table("", entry)?)?,
                "window" => self.window(table("", entry)?)?,
                "scrollback" => self.history(table("", entry)?)?,
                "keyboard" => self.keyboard(table("", entry)?)?,
                "cursor" => self.cursor(table("", entry)?)?,
                "colors" => self.colors(table("", entry)?)?,
                "keys" => self.keys(table("", entry)?)?,
                _ => return Err(unknown("", entry)),
            }
        }
        Ok(())
    }

    fn interface(&mut self, table: &Table<'_>) -> Result<(), toml::Error> {
        for entry in table.entries() {
            match &*entry.key {
                "language" => self.language = language("interface.", entry)?,
                _ => return Err(unknown("interface.", entry)),
            }
        }
        Ok(())
    }

    fn control(&mut self, table: &Table<'_>) -> Result<(), toml::Error> {
        for entry in table.entries() {
            match &*entry.key {
                "enabled" => self.control = boolean("control.", entry)?,
                _ => return Err(unknown("control.", entry)),
            }
        }
        Ok(())
    }

    fn clipboard(&mut self, table: &Table<'_>) -> Result<(), toml::Error> {
        for entry in table.entries() {
            match &*entry.key {
                "read" => self.clipboard_read = boolean("clipboard.", entry)?,
                _ => return Err(unknown("clipboard.", entry)),
            }
        }
        Ok(())
    }

    fn font(&mut self, table: &Table<'_>) -> Result<(), toml::Error> {
        for entry in table.entries() {
            match &*entry.key {
                "family" => text("font.", entry)?.clone_into(&mut self.font_family),
                "fallback" => self.font_fallback = names("font.", entry)?,
                "size" => self.font_size = number("font.", entry, &FONT_SIZE)?,
                _ => return Err(unknown("font.", entry)),
            }
        }
        Ok(())
    }

    fn window(&mut self, table: &Table<'_>) -> Result<(), toml::Error> {
        for entry in table.entries() {
            match &*entry.key {
                "columns" => self.columns = integer("window.", entry, &COLUMNS)? as u16,
                "lines" => self.lines = integer("window.", entry, &LINES)? as u16,
                "padding" => self.padding = number("window.", entry, &PADDING)?,
                _ => return Err(unknown("window.", entry)),
            }
        }
        Ok(())
    }

    fn history(&mut self, table: &Table<'_>) -> Result<(), toml::Error> {
        for entry in table.entries() {
            match &*entry.key {
                "lines" => self.scrollback = integer("scrollback.", entry, &SCROLLBACK)? as u32,
                _ => return Err(unknown("scrollback.", entry)),
            }
        }
        Ok(())
    }

    fn keyboard(&mut self, table: &Table<'_>) -> Result<(), toml::Error> {
        for entry in table.entries() {
            match &*entry.key {
                "option-as-meta" => self.option_as_meta = meta("keyboard.", entry)?,
                _ => return Err(unknown("keyboard.", entry)),
            }
        }
        Ok(())
    }

    fn cursor(&mut self, table: &Table<'_>) -> Result<(), toml::Error> {
        for entry in table.entries() {
            match &*entry.key {
                "shape" => self.cursor_shape = shape("cursor.", entry)?,
                "blink" => self.cursor_blink = boolean("cursor.", entry)?,
                _ => return Err(unknown("cursor.", entry)),
            }
        }
        Ok(())
    }

    fn colors(&mut self, colors: &Table<'_>) -> Result<(), toml::Error> {
        for entry in colors.entries() {
            match &*entry.key {
                "foreground" => self.foreground = color("colors.", entry)?,
                "background" => self.background = color("colors.", entry)?,
                "cursor" => self.cursor = color("colors.", entry)?,
                "normal" => self.shades("colors.normal.", table("colors.", entry)?, 0)?,
                "bright" => self.shades("colors.bright.", table("colors.", entry)?, 8)?,
                _ => return Err(unknown("colors.", entry)),
            }
        }
        Ok(())
    }

    fn shades(
        &mut self,
        section: &str,
        shades: &Table<'_>,
        offset: usize,
    ) -> Result<(), toml::Error> {
        for entry in shades.entries() {
            let index = SHADES
                .iter()
                .position(|name| *name == entry.key)
                .ok_or_else(|| unknown(section, entry))?;
            self.ansi[offset + index] = color(section, entry)?;
        }
        Ok(())
    }

    fn keys(&mut self, table: &Table<'_>) -> Result<(), toml::Error> {
        let mut assigned = Vec::new();
        for entry in table.entries() {
            let action = Action::ALL
                .into_iter()
                .find(|action| action.name() == entry.key)
                .ok_or_else(|| unknown("keys.", entry))?;
            self.keys.set(action, shortcut("keys.", entry)?);
            assigned.push((action, entry));
        }
        for (action, entry) in assigned.into_iter().rev() {
            if let Some(holder) = self.keys.holder(action) {
                return Err(invalid(
                    "keys.",
                    entry,
                    &format!("a shortcut that `keys.{}` does not use", holder.name()),
                ));
            }
        }
        Ok(())
    }
}
