#[derive(Clone, Copy)]
pub(super) struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    pub(super) hold: u64,
    count: u32,
}

impl<'a> Bits<'a> {
    pub(super) fn new(data: &'a [u8]) -> Bits<'a> {
        Bits {
            data,
            at: 0,
            hold: 0,
            count: 0,
        }
    }

    fn fill(&mut self) {
        if let Some(word) = self.data.get(self.at..).and_then(<[u8]>::first_chunk::<8>) {
            self.hold |= u64::from_le_bytes(*word) << self.count;
            self.at += (63 - self.count as usize) >> 3;
            self.count |= 0x38;
        } else {
            self.tail();
        }
    }

    #[cold]
    fn tail(&mut self) {
        while self.count <= 56 {
            self.hold |= u64::from(self.data.get(self.at).copied().unwrap_or(0)) << self.count;
            self.at += 1;
            self.count += 8;
        }
    }

    pub(super) fn skip(&mut self, length: u32) {
        self.hold >>= length;
        self.count -= length;
    }

    pub(super) fn ensure(&mut self, length: u32) {
        if self.count < length {
            self.fill();
        }
    }

    pub(super) fn take(&mut self, length: u32) -> usize {
        self.ensure(length);
        let value = self.hold & ((1 << length) - 1);
        self.skip(length);
        value as usize
    }

    pub(super) fn overrun(&self) -> bool {
        self.at * 8 > self.data.len() * 8 + self.count as usize
    }
}
