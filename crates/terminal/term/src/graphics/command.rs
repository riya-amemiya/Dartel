use std::io::Write;

use hc_internal::base64;

use super::decode::{Job, Payload};
use super::{Command, MAX_UPLOAD};
use crate::Term;

impl Command {
    fn parse(control: &[u8]) -> Command {
        let mut command = Command {
            action: b't',
            format: 32,
            medium: b'd',
            delete: b'a',
            ..Command::default()
        };
        for pair in control.split(|&byte| byte == b',') {
            let [key, b'=', value @ ..] = pair else {
                continue;
            };
            let number = std::str::from_utf8(value)
                .ok()
                .and_then(|text| text.parse::<i64>().ok())
                .unwrap_or(0);
            let count = number.clamp(0, i64::from(u32::MAX)) as u32;
            let signed = number.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
            let letter = value.first().copied().unwrap_or(0);
            match key {
                b'a' => command.action = letter,
                b'q' => command.quiet = count,
                b'f' => command.format = count,
                b't' => command.medium = letter,
                b'o' => command.compression = letter,
                b'm' => command.more = count == 1,
                b's' => command.width = count,
                b'v' => command.height = count,
                b'i' => command.id = count,
                b'I' => command.number = count,
                b'p' => command.placement = count,
                b'x' => command.x = count,
                b'y' => command.y = count,
                b'w' => command.w = count,
                b'h' => command.h = count,
                b'X' => command.offset[0] = count,
                b'Y' => command.offset[1] = count,
                b'c' => command.columns = count,
                b'r' => command.rows = count,
                b'C' => command.stay = count == 1,
                b'U' => command.unicode = count != 0,
                b'P' => command.parent = count,
                b'Q' => command.parent_placement = count,
                b'H' => command.shift[0] = signed,
                b'V' => command.shift[1] = signed,
                b'd' => command.delete = letter,
                b'z' => command.depth = signed,
                b'S' => command.size = count,
                b'O' => command.start = count,
                _ => {}
            }
        }
        command
    }
}

pub(super) fn append(buffer: &mut Vec<u8>, bytes: &[u8], limit: usize) {
    buffer.extend_from_slice(&bytes[..bytes.len().min(limit.saturating_sub(buffer.len()))]);
}

impl Term {
    pub(crate) fn graphics_command(&mut self, payload: &[u8]) {
        let split = payload
            .iter()
            .position(|&byte| byte == b';')
            .unwrap_or(payload.len());
        let command = self.graphics.admit(Command::parse(&payload[..split]));
        let data = payload.get(split + 1..).unwrap_or(&[]);
        if let Some((first, buffer)) = self.graphics.upload.take()
            && command.action != b'd'
        {
            let buffer = buffer
                .zip(base64::decode(data).ok())
                .map(|(mut buffer, bytes)| {
                    append(&mut buffer, &bytes, MAX_UPLOAD);
                    buffer
                });
            if command.more {
                self.graphics.upload = Some((first, buffer));
            } else {
                self.receive(
                    &Command {
                        quiet: first.quiet.max(command.quiet),
                        ..first
                    },
                    Payload::Bytes(buffer),
                );
            }
            return;
        }
        if command.id != 0 && command.number != 0 {
            self.answer(
                &command,
                command.id,
                Err("EINVAL:an image id and an image number were both given"),
            );
            return;
        }
        match command.action {
            b't' | b'T' | b'q' | b'f' if command.more => {
                self.graphics.upload = Some((command, base64::decode(data).ok()));
            }
            b't' | b'T' | b'q' | b'f' => self.receive(&command, Payload::Text(data.to_vec())),
            b'p' => self.put(&command),
            b'd' => self.delete(&command),
            b'a' => {
                let id = self.target(&command);
                if let Err(message) = self.steer(&command, id) {
                    self.answer(&command, id, Err(message));
                }
            }
            b'c' => {
                let id = self.target(&command);
                let result = self.compose_frames(&command, id);
                self.answer(&command, id, result);
            }
            _ => self.answer(&command, command.id, Err("EINVAL:unsupported action")),
        }
    }

    fn receive(&mut self, command: &Command, payload: Payload) {
        if command.action == b'f' {
            self.add_frame(command, payload);
        } else {
            self.defer(Job::Transmit {
                command: *command,
                payload,
            });
        }
    }

    pub(super) fn target(&self, command: &Command) -> u32 {
        if command.id == 0 {
            self.graphics
                .numbers
                .get(&command.number)
                .copied()
                .unwrap_or(0)
        } else {
            command.id
        }
    }

    pub(super) fn answer(&mut self, command: &Command, id: u32, result: Result<(), &'static str>) {
        if (id == 0 && command.number == 0)
            || command.quiet >= 2
            || (command.quiet == 1 && result.is_ok())
        {
            return;
        }
        let _ = write!(self.outbox.reply, "\x1b_Gi={id}");
        if command.number != 0 {
            let _ = write!(self.outbox.reply, ",I={}", command.number);
        }
        if command.placement != 0 && matches!(command.action, b'T' | b'p') {
            let _ = write!(self.outbox.reply, ",p={}", command.placement);
        }
        let _ = write!(self.outbox.reply, ";{}\x1b\\", result.err().unwrap_or("OK"));
    }
}

#[cfg(test)]
mod tests {
    use super::append;

    #[test]
    fn append_stops_at_the_limit() {
        let mut buffer = vec![1, 2];
        append(&mut buffer, &[3, 4, 5], 4);
        assert_eq!(buffer, [1, 2, 3, 4]);
    }

    #[test]
    fn append_adds_nothing_past_the_limit() {
        let mut buffer = vec![1, 2, 3];
        append(&mut buffer, &[4], 2);
        assert_eq!(buffer, [1, 2, 3]);
    }
}
