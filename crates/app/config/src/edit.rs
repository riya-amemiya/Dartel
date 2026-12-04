use crate::from_toml::unknown_key;
use crate::to_toml::{listed, quoted};
use crate::toml::{self, Table, Value};
use crate::{Config, Parsed};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    Text,
    Number,
    List,
    Boolean,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setting {
    pub key: String,
    pub value: String,
    form: Form,
}

fn gather(section: &str, table: &Table<'_>, settings: &mut Vec<Setting>) {
    for entry in table.entries() {
        let key = format!("{section}{}", entry.key);
        let (value, form) = match &entry.value {
            Value::Table(inner) => {
                gather(&format!("{key}."), inner, settings);
                continue;
            }
            Value::String(text) => (text.to_string(), Form::Text),
            Value::Integer(number) => (number.to_string(), Form::Number),
            Value::Float(number) => (number.to_string(), Form::Number),
            Value::Array(items) => (
                items
                    .iter()
                    .filter_map(|item| match item {
                        Value::String(name) => Some(&**name),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join(", "),
                Form::List,
            ),
            Value::Boolean(value) => (value.to_string(), Form::Boolean),
            Value::Datetime(_) => continue,
        };
        settings.push(Setting { key, value, form });
    }
}

fn numeric(value: &str) -> bool {
    let digits = value.strip_prefix('-').unwrap_or(value);
    !digits.is_empty()
        && digits
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'.')
}

fn literal(form: Form, value: &str) -> String {
    match form {
        Form::Number if numeric(value) => value.to_owned(),
        Form::Boolean if value == "true" || value == "false" => value.to_owned(),
        Form::Text | Form::Number | Form::Boolean => quoted(value),
        Form::List => listed(
            &value
                .split(',')
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
                .collect::<Vec<_>>(),
        ),
    }
}

impl Config {
    #[must_use]
    pub fn settings(&self) -> Vec<Setting> {
        let mut settings = Vec::new();
        gather(
            "",
            &toml::parse(&self.to_toml()).unwrap_or_default(),
            &mut settings,
        );
        settings
    }

    pub fn with(&self, key: &str, value: &str) -> Result<Parsed, toml::Error> {
        self.assign(key, |form| literal(form, value))
    }

    pub fn with_items(&self, key: &str, items: &[String]) -> Result<Parsed, toml::Error> {
        self.assign(key, |_| listed(items))
    }

    fn assign(
        &self,
        key: &str,
        literal: impl FnOnce(Form) -> String,
    ) -> Result<Parsed, toml::Error> {
        let settings = self.settings();
        let (Some(setting), Some((section, name))) = (
            settings.iter().find(|setting| setting.key == key),
            key.rsplit_once('.'),
        ) else {
            return Err(toml::Error {
                line: 1,
                message: unknown_key("", key, settings.iter().map(|setting| &*setting.key)),
            });
        };
        let mut config = self.clone();
        let warnings = config
            .merge(&format!(
                "[{section}]\n{name} = {}\n",
                literal(setting.form)
            ))
            .map_err(|mut errors| errors.remove(0))?;
        Ok(Parsed { config, warnings })
    }
}
