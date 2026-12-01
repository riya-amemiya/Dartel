mod date;
mod number;
mod strings;
mod tables;

use std::borrow::Cow;

use crate::{Error, Kind, Table, Value, failure};
use date::{is_date, is_datetime};
use number::number;
use tables::{dotted, open, pass};

const MAX_DEPTH: usize = 64;

struct Parser<'a> {
    input: &'a str,
    at: usize,
    line: usize,
}

impl<'a> Parser<'a> {
    fn bytes(&self) -> &'a [u8] {
        self.input.as_bytes()
    }

    fn peek(&self) -> Option<u8> {
        self.bytes().get(self.at).copied()
    }

    fn follows(&self, text: &str) -> bool {
        self.bytes()[self.at..].starts_with(text.as_bytes())
    }

    fn eat(&mut self, byte: u8) -> bool {
        let found = self.peek() == Some(byte);
        self.at += usize::from(found);
        found
    }

    fn error<T>(&self, message: impl Into<String>) -> Result<T, Error> {
        failure(self.line, message)
    }

    fn skip_blank(&mut self) {
        while let Some(b' ' | b'\t') = self.peek() {
            self.at += 1;
        }
    }

    fn newline(&mut self) -> bool {
        let width = match self.peek() {
            Some(b'\n') => 1,
            Some(b'\r') if self.follows("\r\n") => 2,
            _ => return false,
        };
        self.at += width;
        self.line += 1;
        true
    }

    fn comment(&mut self) -> Result<(), Error> {
        loop {
            match self.peek() {
                None | Some(b'\n') => return Ok(()),
                Some(b'\r') if self.follows("\r\n") => return Ok(()),
                Some(0..=8 | 10..=31 | 127) => {
                    return self.error("a comment contains a control character");
                }
                Some(_) => self.at += 1,
            }
        }
    }

    fn skip_filler(&mut self) -> Result<(), Error> {
        loop {
            self.skip_blank();
            if self.peek() == Some(b'#') {
                self.comment()?;
            } else if !self.newline() {
                return Ok(());
            }
        }
    }

    fn finish_line(&mut self) -> Result<(), Error> {
        self.skip_blank();
        if self.peek() == Some(b'#') {
            self.comment()?;
        }
        if self.newline() || self.peek().is_none() {
            Ok(())
        } else {
            self.error("expected the end of the line")
        }
    }

    fn key(&mut self) -> Result<Cow<'a, str>, Error> {
        match self.peek() {
            Some(b'"') => {
                self.at += 1;
                self.basic_line()
            }
            Some(b'\'') => {
                self.at += 1;
                self.literal_line()
            }
            _ => {
                let start = self.at;
                while let Some(b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-') = self.peek()
                {
                    self.at += 1;
                }
                if self.at == start {
                    return self.error("expected a key");
                }
                Ok(Cow::Borrowed(&self.input[start..self.at]))
            }
        }
    }

    fn header<'t>(&mut self, root: &'t mut Table<'a>) -> Result<&'t mut Table<'a>, Error> {
        let line = self.line;
        self.at += 1;
        let array = self.eat(b'[');
        let mut table = root;
        loop {
            self.skip_blank();
            let key = self.key()?;
            self.skip_blank();
            if self.eat(b'.') {
                table = pass(table, key, line)?;
            } else if self.eat(b']') && (!array || self.eat(b']')) {
                return open(table, key, line, array);
            } else {
                return self.error("expected `]` after the table name");
            }
        }
    }

    fn pair(&mut self, table: &mut Table<'a>, depth: usize) -> Result<(), Error> {
        let line = self.line;
        let mut table = table;
        let mut key = self.key()?;
        loop {
            self.skip_blank();
            if !self.eat(b'.') {
                break;
            }
            self.skip_blank();
            table = dotted(table, key, line)?;
            key = self.key()?;
        }
        if !self.eat(b'=') {
            return self.error("expected `=` after the key");
        }
        if table.find(&key).is_some() {
            return failure(line, format!("key `{key}` is defined twice"));
        }
        self.skip_blank();
        let value = self.value(depth)?;
        table.insert(key, line, value, Kind::Value);
        Ok(())
    }

    fn value(&mut self, depth: usize) -> Result<Value<'a>, Error> {
        match self.peek() {
            Some(b'"') => self.basic().map(Value::String),
            Some(b'\'') => self.literal().map(Value::String),
            Some(b'[') => self.array(depth),
            Some(b'{') => self.inline(depth),
            _ => self.scalar(),
        }
    }

    fn array(&mut self, depth: usize) -> Result<Value<'a>, Error> {
        if depth == MAX_DEPTH {
            return self.error("values are nested too deeply");
        }
        self.at += 1;
        let mut items = Vec::new();
        loop {
            self.skip_filler()?;
            if self.eat(b']') {
                return Ok(Value::Array(items));
            }
            items.push(self.value(depth + 1)?);
            self.skip_filler()?;
            if !self.eat(b',') && self.peek() != Some(b']') {
                return self.error("expected `,` or `]` in an array");
            }
        }
    }

    fn inline(&mut self, depth: usize) -> Result<Value<'a>, Error> {
        if depth == MAX_DEPTH {
            return self.error("values are nested too deeply");
        }
        self.at += 1;
        let mut table = Table::default();
        self.skip_blank();
        if self.eat(b'}') {
            return Ok(Value::Table(table));
        }
        loop {
            self.skip_blank();
            self.pair(&mut table, depth + 1)?;
            self.skip_blank();
            if self.eat(b'}') {
                return Ok(Value::Table(table));
            }
            if !self.eat(b',') {
                return self.error("expected `,` or `}` in an inline table");
            }
        }
    }

    fn word(&mut self) {
        while let Some(b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'+' | b'-' | b'_' | b'.' | b':') =
            self.peek()
        {
            self.at += 1;
        }
    }

    fn scalar(&mut self) -> Result<Value<'a>, Error> {
        let start = self.at;
        self.word();
        if is_date(&self.bytes()[start..self.at])
            && self.peek() == Some(b' ')
            && self
                .bytes()
                .get(self.at + 1)
                .is_some_and(u8::is_ascii_digit)
        {
            self.at += 1;
            self.word();
        }
        let token = &self.input[start..self.at];
        match token {
            "" => self.error("expected a value"),
            "true" => Ok(Value::Boolean(true)),
            "false" => Ok(Value::Boolean(false)),
            "inf" | "+inf" => Ok(Value::Float(f64::INFINITY)),
            "-inf" => Ok(Value::Float(f64::NEG_INFINITY)),
            "nan" | "+nan" | "-nan" => Ok(Value::Float(f64::NAN)),
            _ => number(token)
                .or_else(|| is_datetime(token).then_some(Value::Datetime(token)))
                .map_or_else(|| self.error(format!("`{token}` is not a valid value")), Ok),
        }
    }
}

pub fn parse(input: &str) -> Result<Table<'_>, Error> {
    let mut parser = Parser {
        input,
        at: 0,
        line: 1,
    };
    let mut root = Table::default();
    let mut current = &mut root;
    loop {
        parser.skip_blank();
        match parser.peek() {
            None => return Ok(root),
            Some(b'[') => current = parser.header(&mut root)?,
            Some(b'\n' | b'\r' | b'#') => {}
            Some(_) => parser.pair(current, 0)?,
        }
        parser.finish_line()?;
    }
}
