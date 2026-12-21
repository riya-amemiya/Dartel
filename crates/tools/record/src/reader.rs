use std::str;
use std::time::Duration;

use hc_internal::json::{Value, parse};

use crate::Error;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Output(String),
    Input(String),
    Marker(String),
    Resize { cols: u16, lines: u16 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub time: Duration,
    pub kind: Kind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recording {
    pub width: u16,
    pub height: u16,
    pub events: Vec<Event>,
}

fn number(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::Number(number)) => Some(number.as_f64()),
        _ => None,
    }
}

fn count(value: Option<&Value>) -> Option<u16> {
    match number(value) {
        Some(number) if number.fract() == 0.0 && (0.0..=f64::from(u16::MAX)).contains(&number) => {
            Some(number as u16)
        }
        _ => None,
    }
}

fn header(value: Value) -> Result<(u16, u16), &'static str> {
    let Value::Object(entries) = value else {
        return Err("the header is not an object");
    };
    if number(entries.get("version")) != Some(2.0) {
        return Err("the header does not name version 2");
    }
    let width = count(entries.get("width")).ok_or("the width is not a number of columns")?;
    let height = count(entries.get("height")).ok_or("the height is not a number of lines")?;
    Ok((width, height))
}

fn size(data: &str) -> Option<(u16, u16)> {
    let (cols, lines) = data.split_once('x')?;
    let number = |text: &str| {
        text.bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| text.parse().ok())
            .flatten()
    };
    Some((number(cols)?, number(lines)?))
}

fn event(value: Value, previous: Duration) -> Result<(Duration, Option<Event>), &'static str> {
    let Value::Array(items) = value else {
        return Err("the event is not an array");
    };
    let [time, code, data] =
        <[Value; 3]>::try_from(items).map_err(|_| "the event does not hold three elements")?;
    let Value::Number(seconds) = time else {
        return Err("the time is not a number of seconds");
    };
    let time = Duration::try_from_secs_f64(seconds.as_f64())
        .map_err(|_| "the time is not a number of seconds")?;
    if time < previous {
        return Err("the time is earlier than the time of the line before");
    }
    let Value::String(code) = code else {
        return Err("the event code is not a string");
    };
    let Value::String(data) = data else {
        return Err("the event data is not a string");
    };
    let kind = match code.as_str() {
        "o" => Kind::Output(data),
        "i" => Kind::Input(data),
        "m" => Kind::Marker(data),
        "r" => {
            let (cols, lines) = size(&data).ok_or("the size is not COLSxROWS")?;
            Kind::Resize { cols, lines }
        }
        _ => return Ok((time, None)),
    };
    Ok((time, Some(Event { time, kind })))
}

pub fn read(bytes: &[u8]) -> Result<Recording, Error> {
    let body = bytes.strip_suffix(b"\n").unwrap_or(bytes);
    let mut recording = Recording {
        width: 0,
        height: 0,
        events: Vec::new(),
    };
    let mut previous = Duration::ZERO;
    for (index, line) in body.split(|&byte| byte == b'\n').enumerate() {
        let damaged = |reason| Error::Damaged {
            line: index + 1,
            reason,
        };
        let text = str::from_utf8(line).map_err(|_| damaged("the line is not UTF-8"))?;
        let value = parse(text).map_err(|_| damaged("the line is not valid JSON"))?;
        if index == 0 {
            (recording.width, recording.height) = header(value).map_err(damaged)?;
        } else {
            let (time, known) = event(value, previous).map_err(damaged)?;
            previous = time;
            recording.events.extend(known);
        }
    }
    Ok(recording)
}
