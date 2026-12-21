use super::{MAX_OSC_BYTES, MAX_OSC_PARAMS, Parser, Perform, State};

impl Parser {
    fn gather(&mut self, bytes: &[u8]) -> usize {
        let run = bytes
            .iter()
            .position(|&byte| byte < 0x20)
            .unwrap_or(bytes.len());
        self.osc
            .extend_from_slice(&bytes[..run.min(MAX_OSC_BYTES.saturating_sub(self.osc.len()))]);
        run
    }

    pub(super) fn string<P: Perform>(&mut self, performer: &mut P, bytes: &[u8]) -> usize {
        match self.state {
            State::OscString => self.osc_string(performer, bytes),
            State::ApcString => self.apc_string(performer, bytes),
            _ => self.dcs_passthrough(performer, bytes),
        }
    }

    fn apc_string<P: Perform>(&mut self, performer: &mut P, bytes: &[u8]) -> usize {
        let run = self.gather(bytes);
        let Some(&byte) = bytes.get(run) else {
            return run;
        };
        match byte {
            0x1B => {
                performer.apc_dispatch(&self.osc);
                self.enter_escape();
            }
            0x18 | 0x1A => {
                self.state = State::Ground;
                performer.execute(byte);
            }
            _ => {}
        }
        run + 1
    }

    fn dcs_passthrough<P: Perform>(&mut self, performer: &mut P, bytes: &[u8]) -> usize {
        let run = bytes
            .iter()
            .position(|&byte| matches!(byte, 0x18 | 0x1A | 0x1B | 0x7F))
            .unwrap_or(bytes.len());
        if run > 0 {
            performer.put(&bytes[..run]);
        }
        let Some(&byte) = bytes.get(run) else {
            return run;
        };
        self.step(performer, byte);
        run + 1
    }

    fn osc_string<P: Perform>(&mut self, performer: &mut P, bytes: &[u8]) -> usize {
        let run = self.gather(bytes);
        let Some(&byte) = bytes.get(run) else {
            return run;
        };
        match byte {
            0x07 => {
                self.state = State::Ground;
                self.dispatch_osc(performer, true);
            }
            0x1B => {
                self.dispatch_osc(performer, false);
                self.enter_escape();
            }
            0x18 | 0x1A => {
                self.state = State::Ground;
                performer.execute(byte);
            }
            _ => {}
        }
        run + 1
    }

    fn dispatch_osc<P: Perform>(&self, performer: &mut P, bell_terminated: bool) {
        let mut params: [&[u8]; MAX_OSC_PARAMS] = [&[]; MAX_OSC_PARAMS];
        let mut count = 0;
        let mut rest = self.osc.as_slice();
        while count < MAX_OSC_PARAMS - 1
            && let Some(split) = rest.iter().position(|&byte| byte == b';')
        {
            params[count] = &rest[..split];
            rest = &rest[split + 1..];
            count += 1;
        }
        params[count] = rest;
        performer.osc_dispatch(&params[..=count], bell_terminated);
    }
}
