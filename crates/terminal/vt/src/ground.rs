use hc_internal::grep::bytes::{Decoded, decode};

use super::{CHAR_BATCH, Parser, Perform, State, scan};

impl Parser {
    pub(super) fn resume_multibyte<P: Perform>(
        &mut self,
        performer: &mut P,
        bytes: &[u8],
    ) -> usize {
        let mut index = 0;
        while self.pending_len > 0 && index < bytes.len() {
            self.pending[usize::from(self.pending_len)] = bytes[index];
            self.pending_len += 1;
            index += 1;
            match decode(&self.pending[..usize::from(self.pending_len)]) {
                Decoded::Char(c, _) => {
                    performer.print(c);
                    self.pending_len = 0;
                }
                Decoded::Invalid(_) => {
                    performer.print(char::REPLACEMENT_CHARACTER);
                    self.pending_len = 0;
                    index -= 1;
                }
                Decoded::Incomplete => {}
            }
        }
        index
    }

    #[inline]
    pub(super) fn ground<P: Perform>(&mut self, performer: &mut P, bytes: &[u8]) -> usize {
        let mut index = 0;
        while let Some(&byte) = bytes.get(index) {
            match byte {
                0x20..=0x7E => {
                    let run = scan::printable_run(&bytes[index..]);
                    performer.print_ascii(&bytes[index..index + run]);
                    index += run;
                }
                0x1B => {
                    self.enter_escape();
                    if bytes.get(index + 1) != Some(&b'[') {
                        return index + 1;
                    }
                    self.state = State::CsiEntry;
                    index += 2 + self.csi(performer, &bytes[index + 2..]);
                    if self.state != State::Ground {
                        return index;
                    }
                }
                0x7F => index += 1,
                0x00..=0x1F => {
                    performer.execute(byte);
                    index += 1;
                }
                _ => index += self.multibyte(performer, &bytes[index..]),
            }
        }
        index
    }

    #[inline]
    pub(super) fn csi<P: Perform>(&mut self, performer: &mut P, bytes: &[u8]) -> usize {
        let mut current = self.current;
        let mut entered = false;
        for (index, &byte) in bytes.iter().enumerate() {
            match byte {
                b'0'..=b'9' => {
                    current = current
                        .saturating_mul(10)
                        .saturating_add(u16::from(byte - b'0'));
                    entered = true;
                }
                b';' | b':' => {
                    if self.params.is_full() {
                        self.ignoring = true;
                    } else {
                        self.params.push(current, self.sub_pending);
                    }
                    current = 0;
                    self.sub_pending = byte == b':';
                    entered = true;
                }
                _ => {
                    self.enter_params(current, entered);
                    if matches!(byte, 0x40..=0x7E) {
                        self.dispatch_csi(performer, byte);
                    } else {
                        self.step(performer, byte);
                    }
                    return index + 1;
                }
            }
        }
        self.enter_params(current, entered);
        bytes.len()
    }

    #[inline]
    fn enter_params(&mut self, current: u16, entered: bool) {
        self.current = current;
        if entered {
            self.param_seen = true;
            self.state = State::CsiParam;
        }
    }

    fn multibyte<P: Perform>(&mut self, performer: &mut P, bytes: &[u8]) -> usize {
        let mut chars = ['\0'; CHAR_BATCH];
        let mut count = 0;
        let mut index = 0;
        while index < bytes.len() && bytes[index] >= 0x80 {
            let (c, len) = match decode(&bytes[index..]) {
                Decoded::Char(c, len) => (c, len),
                Decoded::Invalid(len) => (char::REPLACEMENT_CHARACTER, len),
                Decoded::Incomplete => {
                    performer.print_chars(&chars[..count]);
                    self.pending_len = (bytes.len() - index) as u8;
                    self.pending[..bytes.len() - index].copy_from_slice(&bytes[index..]);
                    return bytes.len();
                }
            };
            chars[count] = c;
            count += 1;
            index += len;
            if count == CHAR_BATCH {
                performer.print_chars(&chars);
                count = 0;
            }
        }
        performer.print_chars(&chars[..count]);
        index
    }
}
