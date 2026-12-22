use std::io::Write;

use super::sgr::ATTRS;
use super::{Color, Rgb, Term};

const MAX_REQUEST_BYTES: usize = 4096;

const CAPABILITIES: [(&str, Option<&str>); 12] = [
    ("TN", Some("xterm-256color")),
    ("name", Some("xterm-256color")),
    ("Co", Some("256")),
    ("colors", Some("256")),
    ("Tc", None),
    ("RGB", Some("8/8/8")),
    ("setrgbf", Some(r"\E[38;2;%p1%d;%p2%d;%p3%dm")),
    ("setrgbb", Some(r"\E[48;2;%p1%d;%p2%d;%p3%dm")),
    ("Su", None),
    ("Smulx", Some(r"\E[4:%p1%dm")),
    (
        "Setulc",
        Some(r"\E[58:2::%p1%{65536}%/%d:%p1%{256}%/%{255}%&%d:%p1%{255}%&%dm"),
    ),
    ("indn", Some(r"\E[%p1%dS")),
];

#[derive(Clone, Copy, Debug)]
pub(super) enum Subject {
    Capabilities,
    Setting,
}

#[derive(Clone, Debug)]
pub(super) struct Request {
    subject: Subject,
    body: Vec<u8>,
}

fn decoded(digits: &[u8]) -> Option<Vec<u8>> {
    let (pairs, []) = digits.as_chunks::<2>() else {
        return None;
    };
    pairs
        .iter()
        .map(|pair| {
            let [high, low] = pair.map(|digit| char::from(digit).to_digit(16));
            u8::try_from(high? << 4 | low?).ok()
        })
        .collect()
}

impl Term {
    pub(super) fn request_begin(&mut self, subject: Subject) {
        self.outbox.request = Some(Request {
            subject,
            body: Vec::new(),
        });
    }

    pub(super) fn request_feed(&mut self, bytes: &[u8]) {
        if let Some(Request { body, .. }) = &mut self.outbox.request {
            body.extend_from_slice(&bytes[..bytes.len().min(MAX_REQUEST_BYTES + 1 - body.len())]);
        }
    }

    pub(super) fn request_end(&mut self) {
        let Some(Request { subject, mut body }) = self.outbox.request.take() else {
            return;
        };
        if body.len() > MAX_REQUEST_BYTES {
            body.clear();
        }
        match subject {
            Subject::Capabilities => {
                for name in body.split(|&byte| byte == b';') {
                    self.report_capability(name);
                }
            }
            Subject::Setting => self.report_setting(&body),
        }
    }

    fn report_capability(&mut self, name: &[u8]) {
        let reply = &mut self.outbox.reply;
        let Some(decoded) = decoded(name) else {
            reply.extend_from_slice(b"\x1bP0+r\x1b\\");
            return;
        };
        let found = CAPABILITIES
            .iter()
            .find(|(known, _)| known.as_bytes() == decoded);
        let _ = write!(reply, "\x1bP{}+r", u8::from(found.is_some()));
        reply.extend_from_slice(name);
        if let Some((_, Some(value))) = found {
            reply.push(b'=');
            for byte in value.bytes() {
                let _ = write!(reply, "{byte:02x}");
            }
        }
        reply.extend_from_slice(b"\x1b\\");
    }

    fn report_setting(&mut self, setting: &[u8]) {
        match setting {
            b"m" => self.report_rendition(),
            b"r" => {
                let _ = write!(
                    self.outbox.reply,
                    "\x1bP1$r{};{}r\x1b\\",
                    self.top + 1,
                    self.bottom + 1
                );
            }
            b" q" => {
                let style = self.cursor_style();
                let _ = write!(self.outbox.reply, "\x1bP1$r{style} q\x1b\\");
            }
            _ => self.outbox.reply.extend_from_slice(b"\x1bP0$r\x1b\\"),
        }
    }

    fn report_rendition(&mut self) {
        let style = self.pen.style;
        self.outbox.reply.extend_from_slice(b"\x1bP1$r0");
        for (attr, code) in ATTRS {
            if style.attrs.contains(attr) {
                let _ = write!(self.outbox.reply, ";{code}");
            }
        }
        self.report_color(38, style.foreground);
        self.report_color(48, style.background);
        self.report_color(58, style.underline);
        self.outbox.reply.extend_from_slice(b"m\x1b\\");
    }

    fn report_color(&mut self, code: u8, color: Color) {
        let index = color.bits() as u8;
        let Rgb { r, g, b } = self.palette.resolve(color, Rgb::default());
        let _ = if color == Color::DEFAULT {
            Ok(())
        } else if color == Color::indexed(index) {
            write!(self.outbox.reply, ";{code}:5:{index}")
        } else {
            write!(self.outbox.reply, ";{code}:2::{r}:{g}:{b}")
        };
    }
}
