use std::fmt::Write as _;
use std::io::{self, Write};
use std::str;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    pub width: u16,
    pub height: u16,
    pub timestamp: u64,
    pub env: Vec<(String, String)>,
}

#[derive(Debug)]
pub struct Cast<W> {
    file: W,
    carry: Vec<u8>,
}

#[must_use]
pub fn quote(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for character in text.chars() {
        match character {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            '\t' => quoted.push_str("\\t"),
            '\u{8}' => quoted.push_str("\\b"),
            '\u{c}' => quoted.push_str("\\f"),
            '\0'..='\u{1f}' | '\u{7f}'..='\u{9f}' => {
                write!(quoted, "\\u{:04x}", u32::from(character)).ok();
            }
            _ => quoted.push(character),
        }
    }
    quoted.push('"');
    quoted
}

#[must_use]
pub fn decode(bytes: &[u8]) -> (String, &[u8]) {
    let mut text = String::with_capacity(bytes.len());
    let mut rest = bytes;
    loop {
        match str::from_utf8(rest) {
            Ok(valid) => {
                text.push_str(valid);
                return (text, &[]);
            }
            Err(error) => {
                let (valid, after) = rest.split_at(error.valid_up_to());
                text.push_str(str::from_utf8(valid).unwrap_or_default());
                match error.error_len() {
                    Some(length) => {
                        text.push(char::REPLACEMENT_CHARACTER);
                        rest = &after[length..];
                    }
                    None => return (text, after),
                }
            }
        }
    }
}

#[must_use]
pub fn seconds(time: Duration) -> String {
    format!("{}.{:06}", time.as_secs(), time.subsec_micros())
}

#[must_use]
pub fn header_line(header: &Header) -> String {
    let env = header
        .env
        .iter()
        .map(|(name, value)| format!("{}: {}", quote(name), quote(value)))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "{{\"version\": 2, \"width\": {}, \"height\": {}, \"timestamp\": {}, \"env\": {{{env}}}}}\n",
        header.width, header.height, header.timestamp
    )
}

#[must_use]
pub fn event_line(time: Duration, code: char, data: &str) -> String {
    format!("[{}, \"{code}\", {}]\n", seconds(time), quote(data))
}

impl<W: Write> Cast<W> {
    pub fn new(mut file: W, header: &Header) -> io::Result<Cast<W>> {
        file.write_all(header_line(header).as_bytes())?;
        Ok(Cast {
            file,
            carry: Vec::new(),
        })
    }

    pub fn output(&mut self, time: Duration, bytes: &[u8]) -> io::Result<()> {
        self.carry.extend_from_slice(bytes);
        let (text, rest) = decode(&self.carry);
        self.carry = rest.to_vec();
        if text.is_empty() {
            return Ok(());
        }
        self.file.write_all(event_line(time, 'o', &text).as_bytes())
    }

    pub fn resize(&mut self, time: Duration, cols: u16, lines: u16) -> io::Result<()> {
        self.file
            .write_all(event_line(time, 'r', &format!("{cols}x{lines}")).as_bytes())
    }

    pub fn finish(mut self, time: Duration) -> io::Result<W> {
        if !self.carry.is_empty() {
            self.file.write_all(
                event_line(time, 'o', &char::REPLACEMENT_CHARACTER.to_string()).as_bytes(),
            )?;
        }
        self.file.flush()?;
        Ok(self.file)
    }
}
