use std::borrow::Cow;

use crate::{Entry, Error, Kind, Table, Value, failure};

fn innermost<'t, 'a>(value: &'t mut Value<'a>) -> Option<&'t mut Table<'a>> {
    match value {
        Value::Table(table) => Some(table),
        Value::Array(items) => match items.last_mut() {
            Some(Value::Table(table)) => Some(table),
            _ => None,
        },
        _ => None,
    }
}

pub(super) fn dotted<'t, 'a>(
    table: &'t mut Table<'a>,
    key: Cow<'a, str>,
    line: usize,
) -> Result<&'t mut Table<'a>, Error> {
    let index = table
        .find(&key)
        .unwrap_or_else(|| table.insert(key, line, Value::Table(Table::default()), Kind::Dotted));
    match &mut table.entries[index] {
        Entry {
            value: Value::Table(inner),
            kind: Kind::Dotted | Kind::Implicit,
            ..
        } => Ok(inner),
        Entry {
            key,
            kind: Kind::Header,
            ..
        } => failure(line, format!("table `{key}` is already defined")),
        Entry { key, .. } => failure(line, format!("key `{key}` is not a table")),
    }
}

pub(super) fn pass<'t, 'a>(
    table: &'t mut Table<'a>,
    key: Cow<'a, str>,
    line: usize,
) -> Result<&'t mut Table<'a>, Error> {
    let index = table
        .find(&key)
        .unwrap_or_else(|| table.insert(key, line, Value::Table(Table::default()), Kind::Implicit));
    let entry = &mut table.entries[index];
    match (entry.kind, innermost(&mut entry.value)) {
        (Kind::Implicit | Kind::Header | Kind::Dotted | Kind::Tables, Some(inner)) => Ok(inner),
        _ => failure(line, format!("key `{}` is not a table", entry.key)),
    }
}

pub(super) fn open<'t, 'a>(
    table: &'t mut Table<'a>,
    key: Cow<'a, str>,
    line: usize,
    array: bool,
) -> Result<&'t mut Table<'a>, Error> {
    let index = table.find(&key).unwrap_or_else(|| {
        if array {
            table.insert(key, line, Value::Array(Vec::new()), Kind::Tables)
        } else {
            table.insert(key, line, Value::Table(Table::default()), Kind::Implicit)
        }
    });
    let entry = &mut table.entries[index];
    match (&mut entry.value, entry.kind, array) {
        (Value::Table(inner), Kind::Implicit, false) => {
            entry.kind = Kind::Header;
            Ok(inner)
        }
        (Value::Array(items), Kind::Tables, true) => {
            items.push(Value::Table(Table::default()));
            match items.last_mut() {
                Some(Value::Table(inner)) => Ok(inner),
                _ => failure(line, format!("key `{}` is not a table", entry.key)),
            }
        }
        (Value::Table(_), Kind::Header | Kind::Dotted, false) => {
            failure(line, format!("table `{}` is defined twice", entry.key))
        }
        _ => failure(
            line,
            format!("key `{}` is already defined as another type", entry.key),
        ),
    }
}
