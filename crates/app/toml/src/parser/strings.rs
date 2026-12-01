use std::borrow::Cow;

use super::Parser;
use crate::Error;

impl<'a> Parser<'a> {
    fn escape(&mut self) -> Result<char, Error> {
        let escaped = self.peek();
        self.at += 1;
        match escaped {
            Some(b'b') => Ok('\u{8}'),
            Some(b't') => Ok('\t'),
            Some(b'n') => Ok('\n'),
            Some(b'f') => Ok('\u{c}'),
            Some(b'r') => Ok('\r'),
            Some(b'"') => Ok('"'),
            Some(b'\\') => Ok('\\'),
            Some(b'u') => self.unicode(4),
            Some(b'U') => self.unicode(8),
            _ => self.error("an escape sequence is not valid"),
        }
    }

    fn unicode(&mut self, digits: usize) -> Result<char, Error> {
        let scalar = self
            .input
            .get(self.at..self.at + digits)
            .filter(|hex| hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .and_then(|hex| u32::from_str_radix(hex, 16).ok())
            .and_then(char::from_u32);
        self.at += digits;
        scalar.map_or_else(|| self.error("a unicode escape is not valid"), Ok)
    }

    pub(super) fn basic(&mut self) -> Result<Cow<'a, str>, Error> {
        if self.follows("\"\"\"") {
            self.at += 3;
            self.multiline_basic()
        } else {
            self.at += 1;
            self.basic_line()
        }
    }

    pub(super) fn literal(&mut self) -> Result<Cow<'a, str>, Error> {
        if self.follows("'''") {
            self.at += 3;
            self.multiline_literal()
        } else {
            self.at += 1;
            self.literal_line()
        }
    }

    pub(super) fn basic_line(&mut self) -> Result<Cow<'a, str>, Error> {
        let mut owned: Option<String> = None;
        let mut from = self.at;
        loop {
            match self.peek() {
                Some(b'"') => {
                    let chunk = &self.input[from..self.at];
                    self.at += 1;
                    return Ok(owned.map_or(Cow::Borrowed(chunk), |text| Cow::Owned(text + chunk)));
                }
                Some(b'\\') => {
                    let chunk = &self.input[from..self.at];
                    self.at += 1;
                    let escaped = self.escape()?;
                    let text = owned.get_or_insert_default();
                    text.push_str(chunk);
                    text.push(escaped);
                    from = self.at;
                }
                None | Some(0..=8 | 10..=31 | 127) => {
                    return self.error("a string is not closed on its line");
                }
                Some(_) => self.at += 1,
            }
        }
    }

    pub(super) fn literal_line(&mut self) -> Result<Cow<'a, str>, Error> {
        let start = self.at;
        loop {
            match self.peek() {
                Some(b'\'') => {
                    self.at += 1;
                    return Ok(Cow::Borrowed(&self.input[start..self.at - 1]));
                }
                None | Some(0..=8 | 10..=31 | 127) => {
                    return self.error("a string is not closed on its line");
                }
                Some(_) => self.at += 1,
            }
        }
    }

    fn closing(&mut self, quote: u8) -> usize {
        let extra = self.bytes()[self.at + 3..]
            .iter()
            .take(2)
            .take_while(|&&byte| byte == quote)
            .count();
        self.at += 3 + extra;
        self.at - 3
    }

    fn continuation(&mut self) -> bool {
        let rest = &self.bytes()[self.at..];
        let blank = rest
            .iter()
            .take_while(|&&byte| byte == b' ' || byte == b'\t')
            .count();
        if !rest[blank..].starts_with(b"\n") && !rest[blank..].starts_with(b"\r\n") {
            return false;
        }
        loop {
            self.skip_blank();
            if !self.newline() {
                return true;
            }
        }
    }

    fn multiline_basic(&mut self) -> Result<Cow<'a, str>, Error> {
        self.newline();
        let mut owned: Option<String> = None;
        let mut from = self.at;
        loop {
            match self.peek() {
                Some(b'"') if self.follows("\"\"\"") => {
                    let end = self.closing(b'"');
                    let chunk = &self.input[from..end];
                    return Ok(owned.map_or(Cow::Borrowed(chunk), |text| Cow::Owned(text + chunk)));
                }
                Some(b'\\') => {
                    let chunk = &self.input[from..self.at];
                    self.at += 1;
                    let escaped = if self.continuation() {
                        None
                    } else {
                        Some(self.escape()?)
                    };
                    let text = owned.get_or_insert_default();
                    text.push_str(chunk);
                    text.extend(escaped);
                    from = self.at;
                }
                Some(b'\n' | b'\r') if self.newline() => {}
                None => return self.error("a multi-line string is not closed"),
                Some(0..=8 | 10..=31 | 127) => {
                    return self.error("a string contains a control character");
                }
                Some(_) => self.at += 1,
            }
        }
    }

    fn multiline_literal(&mut self) -> Result<Cow<'a, str>, Error> {
        self.newline();
        let start = self.at;
        loop {
            match self.peek() {
                Some(b'\'') if self.follows("'''") => {
                    let end = self.closing(b'\'');
                    return Ok(Cow::Borrowed(&self.input[start..end]));
                }
                Some(b'\n' | b'\r') if self.newline() => {}
                None => return self.error("a multi-line string is not closed"),
                Some(0..=8 | 10..=31 | 127) => {
                    return self.error("a string contains a control character");
                }
                Some(_) => self.at += 1,
            }
        }
    }
}
