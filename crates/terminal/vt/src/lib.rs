mod ground;
mod machine;
mod params;
pub mod scan;
mod strings;

pub use params::{MAX_PARAMS, Params, ParamsIter};

pub const MAX_INTERMEDIATES: usize = 2;
pub const MAX_OSC_PARAMS: usize = 16;
pub const MAX_OSC_BYTES: usize = 16 * 1024 * 1024;

const CHAR_BATCH: usize = 32;

pub trait Perform {
    fn print(&mut self, c: char);

    fn print_ascii(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.print(char::from(byte));
        }
    }

    fn print_chars(&mut self, chars: &[char]) {
        for &c in chars {
            self.print(c);
        }
    }

    fn execute(&mut self, byte: u8);

    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], ignore: bool, action: u8);

    fn esc_dispatch(&mut self, intermediates: &[u8], ignore: bool, byte: u8);

    fn osc_dispatch(&mut self, params: &[&[u8]], bell_terminated: bool);

    fn hook(&mut self, _params: &Params, _intermediates: &[u8], _ignore: bool, _action: u8) {}

    fn put(&mut self, _bytes: &[u8]) {}

    fn unhook(&mut self) {}

    fn apc_dispatch(&mut self, _payload: &[u8]) {}

    fn paused(&self) -> bool {
        false
    }

    fn resume(&mut self) {}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Ground,
    Escape,
    EscapeIntermediate,
    CsiEntry,
    CsiParam,
    CsiIntermediate,
    CsiIgnore,
    DcsEntry,
    DcsParam,
    DcsIntermediate,
    DcsPassthrough,
    DcsIgnore,
    OscString,
    ApcString,
    SosPmString,
}

#[derive(Clone, Debug)]
pub struct Parser {
    state: State,
    params: Params,
    current: u16,
    param_seen: bool,
    sub_pending: bool,
    intermediates: [u8; MAX_INTERMEDIATES],
    intermediate_len: u8,
    ignoring: bool,
    osc: Vec<u8>,
    pending: [u8; 4],
    pending_len: u8,
}

impl Default for Parser {
    fn default() -> Parser {
        Parser::new()
    }
}

impl Parser {
    #[must_use]
    pub fn new() -> Parser {
        Parser {
            state: State::Ground,
            params: Params::default(),
            current: 0,
            param_seen: false,
            sub_pending: false,
            intermediates: [0; MAX_INTERMEDIATES],
            intermediate_len: 0,
            ignoring: false,
            osc: Vec::new(),
            pending: [0; 4],
            pending_len: 0,
        }
    }

    pub fn advance<P: Perform>(&mut self, performer: &mut P, bytes: &[u8]) {
        let mut index = self.advance_until_paused(performer, bytes);
        while performer.paused() {
            performer.resume();
            index += self.advance_until_paused(performer, &bytes[index..]);
        }
    }

    pub fn advance_until_paused<P: Perform>(&mut self, performer: &mut P, bytes: &[u8]) -> usize {
        let mut index = self.resume_multibyte(performer, bytes);
        while index < bytes.len() {
            index += match self.state {
                State::Ground => self.ground(performer, &bytes[index..]),
                State::CsiEntry | State::CsiParam => self.csi(performer, &bytes[index..]),
                State::OscString | State::DcsPassthrough | State::ApcString => {
                    let run = self.string(performer, &bytes[index..]);
                    if performer.paused() {
                        return index + run;
                    }
                    run
                }
                _ => {
                    self.step(performer, bytes[index]);
                    1
                }
            };
        }
        index
    }
}
