const NO_ERR: i32 = 0;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    safe fn EnableSecureEventInput() -> i32;
    safe fn DisableSecureEventInput() -> i32;
    safe fn IsSecureEventInputEnabled() -> u8;
}

#[derive(Default)]
pub struct Secure {
    wanted: bool,
    held: bool,
}

impl Secure {
    pub fn wanted(&self) -> bool {
        self.wanted
    }

    pub fn toggle(&mut self) {
        self.wanted = !self.wanted;
    }

    pub fn follow(&mut self, active: bool) {
        let hold = self.wanted && active;
        if hold == self.held {
            return;
        }
        if !hold {
            self.held = DisableSecureEventInput() != NO_ERR;
            return;
        }
        let enabled = EnableSecureEventInput() == NO_ERR;
        self.held = enabled && IsSecureEventInputEnabled() != 0;
        if enabled && !self.held {
            DisableSecureEventInput();
        }
        self.wanted = self.held;
    }

    pub fn release(&mut self) {
        self.wanted = false;
        self.follow(false);
    }
}

impl Drop for Secure {
    fn drop(&mut self) {
        self.release();
    }
}
