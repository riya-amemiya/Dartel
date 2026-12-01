use super::{MAX_INTERMEDIATES, Parser, Perform, State};

impl Parser {
    pub(super) fn step<P: Perform>(&mut self, performer: &mut P, byte: u8) {
        match byte {
            0x18 | 0x1A => {
                self.leave(performer);
                self.state = State::Ground;
                performer.execute(byte);
            }
            0x1B => {
                self.leave(performer);
                self.enter_escape();
            }
            _ => match self.state {
                State::Escape => self.escape(performer, byte),
                State::EscapeIntermediate => self.escape_intermediate(performer, byte),
                State::CsiEntry => self.csi_entry(performer, byte),
                State::CsiParam => self.csi_param(performer, byte),
                State::CsiIntermediate => self.csi_intermediate(performer, byte),
                State::CsiIgnore => self.csi_ignore(performer, byte),
                State::DcsEntry => self.dcs_entry(performer, byte),
                State::DcsParam => self.dcs_param(performer, byte),
                State::DcsIntermediate => self.dcs_intermediate(performer, byte),
                State::Ground
                | State::OscString
                | State::ApcString
                | State::DcsPassthrough
                | State::DcsIgnore
                | State::SosPmString => {}
            },
        }
    }

    fn leave<P: Perform>(&self, performer: &mut P) {
        if self.state == State::DcsPassthrough {
            performer.unhook();
        }
    }

    pub(super) fn enter_escape(&mut self) {
        self.state = State::Escape;
        self.params.clear();
        self.current = 0;
        self.param_seen = false;
        self.sub_pending = false;
        self.intermediate_len = 0;
        self.ignoring = false;
    }

    fn collected(&self) -> &[u8] {
        &self.intermediates[..usize::from(self.intermediate_len)]
    }

    fn collect(&mut self, byte: u8) {
        if usize::from(self.intermediate_len) == MAX_INTERMEDIATES {
            self.ignoring = true;
        } else {
            self.intermediates[usize::from(self.intermediate_len)] = byte;
            self.intermediate_len += 1;
        }
    }

    fn param(&mut self, byte: u8) {
        self.param_seen = true;
        match byte {
            b';' => {
                self.push_param();
                self.sub_pending = false;
            }
            b':' => {
                self.push_param();
                self.sub_pending = true;
            }
            _ => {
                self.current = self
                    .current
                    .saturating_mul(10)
                    .saturating_add(u16::from(byte - b'0'));
            }
        }
    }

    fn push_param(&mut self) {
        if self.params.is_full() {
            self.ignoring = true;
        } else {
            self.params.push(self.current, self.sub_pending);
        }
        self.current = 0;
    }

    fn finish_params(&mut self) {
        if self.param_seen {
            self.push_param();
        }
    }

    fn dispatch_esc<P: Perform>(&mut self, performer: &mut P, byte: u8) {
        self.state = State::Ground;
        performer.esc_dispatch(self.collected(), self.ignoring, byte);
    }

    pub(super) fn dispatch_csi<P: Perform>(&mut self, performer: &mut P, action: u8) {
        self.finish_params();
        self.state = State::Ground;
        performer.csi_dispatch(&self.params, self.collected(), self.ignoring, action);
    }

    fn hook<P: Perform>(&mut self, performer: &mut P, action: u8) {
        self.finish_params();
        self.state = State::DcsPassthrough;
        performer.hook(&self.params, self.collected(), self.ignoring, action);
    }

    fn escape<P: Perform>(&mut self, performer: &mut P, byte: u8) {
        match byte {
            0x00..=0x1F => performer.execute(byte),
            0x20..=0x2F => {
                self.collect(byte);
                self.state = State::EscapeIntermediate;
            }
            b'P' => self.state = State::DcsEntry,
            b'X' | b'^' => self.state = State::SosPmString,
            b'_' => {
                self.osc.clear();
                self.state = State::ApcString;
            }
            b'[' => self.state = State::CsiEntry,
            b']' => {
                self.osc.clear();
                self.state = State::OscString;
            }
            0x30..=0x7E => self.dispatch_esc(performer, byte),
            _ => {}
        }
    }

    fn escape_intermediate<P: Perform>(&mut self, performer: &mut P, byte: u8) {
        match byte {
            0x00..=0x1F => performer.execute(byte),
            0x20..=0x2F => self.collect(byte),
            0x30..=0x7E => self.dispatch_esc(performer, byte),
            _ => {}
        }
    }

    fn csi_entry<P: Perform>(&mut self, performer: &mut P, byte: u8) {
        match byte {
            0x00..=0x1F => performer.execute(byte),
            0x20..=0x2F => {
                self.collect(byte);
                self.state = State::CsiIntermediate;
            }
            0x30..=0x3B => {
                self.param(byte);
                self.state = State::CsiParam;
            }
            0x3C..=0x3F => {
                self.collect(byte);
                self.state = State::CsiParam;
            }
            0x40..=0x7E => self.dispatch_csi(performer, byte),
            _ => {}
        }
    }

    fn csi_param<P: Perform>(&mut self, performer: &mut P, byte: u8) {
        match byte {
            0x00..=0x1F => performer.execute(byte),
            0x20..=0x2F => {
                self.collect(byte);
                self.state = State::CsiIntermediate;
            }
            0x30..=0x3B => self.param(byte),
            0x3C..=0x3F => self.state = State::CsiIgnore,
            0x40..=0x7E => self.dispatch_csi(performer, byte),
            _ => {}
        }
    }

    fn csi_intermediate<P: Perform>(&mut self, performer: &mut P, byte: u8) {
        match byte {
            0x00..=0x1F => performer.execute(byte),
            0x20..=0x2F => self.collect(byte),
            0x30..=0x3F => self.state = State::CsiIgnore,
            0x40..=0x7E => self.dispatch_csi(performer, byte),
            _ => {}
        }
    }

    fn csi_ignore<P: Perform>(&mut self, performer: &mut P, byte: u8) {
        match byte {
            0x00..=0x1F => performer.execute(byte),
            0x40..=0x7E => self.state = State::Ground,
            _ => {}
        }
    }

    fn dcs_entry<P: Perform>(&mut self, performer: &mut P, byte: u8) {
        match byte {
            0x20..=0x2F => {
                self.collect(byte);
                self.state = State::DcsIntermediate;
            }
            0x30..=0x39 | 0x3B => {
                self.param(byte);
                self.state = State::DcsParam;
            }
            0x3A => self.state = State::DcsIgnore,
            0x3C..=0x3F => {
                self.collect(byte);
                self.state = State::DcsParam;
            }
            0x40..=0x7E => self.hook(performer, byte),
            _ => {}
        }
    }

    fn dcs_param<P: Perform>(&mut self, performer: &mut P, byte: u8) {
        match byte {
            0x20..=0x2F => {
                self.collect(byte);
                self.state = State::DcsIntermediate;
            }
            0x30..=0x39 | 0x3B => self.param(byte),
            0x3A | 0x3C..=0x3F => self.state = State::DcsIgnore,
            0x40..=0x7E => self.hook(performer, byte),
            _ => {}
        }
    }

    fn dcs_intermediate<P: Perform>(&mut self, performer: &mut P, byte: u8) {
        match byte {
            0x20..=0x2F => self.collect(byte),
            0x30..=0x3F => self.state = State::DcsIgnore,
            0x40..=0x7E => self.hook(performer, byte),
            _ => {}
        }
    }
}
