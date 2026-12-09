use std::fmt;

use crate::from_toml::{host, unknown_key};
use crate::hosts::written;
use crate::to_toml::{listed, quoted};
use crate::toml::{self, Table, Value};
use crate::{Config, Host, Parsed};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub key: String,
    pub before: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dropped {
    pub key: String,
    pub current: String,
    pub loaded: String,
}

impl fmt::Display for Dropped {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "the load replaces `{}` = {}, changed in the settings window, with {}",
            self.key, self.current, self.loaded
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    Text,
    Number,
    List,
    Hosts,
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
            Value::Array(items) if items.iter().any(|item| matches!(item, Value::Table(_))) => (
                written(&items.iter().filter_map(host).collect::<Vec<_>>()),
                Form::Hosts,
            ),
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
        Form::Hosts => value.to_owned(),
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

    #[must_use]
    pub fn tracked(mut self, previous: &Config) -> Config {
        let before = previous.settings();
        let mut changes = previous.changes.clone();
        for after in self.settings() {
            let Some(old) = before.iter().find(|setting| setting.key == after.key) else {
                continue;
            };
            if old.value == after.value {
                continue;
            }
            match changes.iter().position(|change| change.key == after.key) {
                Some(index) if changes[index].before == after.value => {
                    changes.remove(index);
                }
                Some(_) => {}
                None => changes.push(Change {
                    key: after.key,
                    before: old.value.clone(),
                }),
            }
        }
        self.changes = changes;
        self
    }

    #[must_use]
    pub fn dropped(&self, loaded: &Config) -> Vec<Dropped> {
        if self.changes.is_empty() {
            return Vec::new();
        }
        let next = loaded.settings();
        self.settings()
            .into_iter()
            .filter(|setting| self.changes.iter().any(|change| change.key == setting.key))
            .filter_map(|current| {
                let after = next.iter().find(|setting| setting.key == current.key)?;
                (after.value != current.value).then(|| Dropped {
                    current: literal(current.form, &current.value),
                    loaded: literal(after.form, &after.value),
                    key: current.key,
                })
            })
            .collect()
    }

    pub fn with(&self, key: &str, value: &str) -> Result<Parsed, toml::Error> {
        self.assign(key, |form| literal(form, value))
    }

    pub fn with_items(&self, key: &str, items: &[String]) -> Result<Parsed, toml::Error> {
        self.assign(key, |_| listed(items))
    }

    pub fn with_hosts(&self, hosts: &[Host]) -> Result<Parsed, toml::Error> {
        self.assign("remote.hosts", |_| written(hosts))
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
