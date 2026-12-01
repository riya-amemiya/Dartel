pub(super) struct Bool<'a> {
    data: &'a [u8],
    at: usize,
    value: u64,
    bits: i32,
    range: u32,
    pub(super) eof: bool,
}

impl<'a> Bool<'a> {
    pub(super) fn new(data: &'a [u8]) -> Bool<'a> {
        let mut reader = Bool {
            data,
            at: 0,
            value: 0,
            bits: -8,
            range: 254,
            eof: false,
        };
        reader.load();
        reader
    }

    fn load(&mut self) {
        if let Some(word) = self.data.get(self.at..).and_then(<[u8]>::first_chunk::<8>) {
            self.value = u64::from_be_bytes(*word) >> 8 | self.value << 56;
            self.at += 7;
            self.bits += 56;
        } else if let Some(&byte) = self.data.get(self.at) {
            self.value = self.value << 8 | u64::from(byte);
            self.at += 1;
            self.bits += 8;
        } else if self.eof {
            self.bits = 0;
        } else {
            self.value <<= 8;
            self.bits += 8;
            self.eof = true;
        }
    }

    #[inline]
    pub(super) fn bit(&mut self, probability: u8) -> bool {
        if self.bits < 0 {
            self.load();
        }
        let split = (self.range * u32::from(probability)) >> 8;
        let bit = (self.value >> self.bits) as u32 > split;
        let range = if bit {
            self.value -= u64::from(split + 1) << self.bits;
            self.range - split
        } else {
            split + 1
        };
        let shift = range.leading_zeros() - 24;
        self.range = (range << shift) - 1;
        self.bits -= shift as i32;
        bit
    }

    #[inline]
    pub(super) fn sign(&mut self, value: i32) -> i32 {
        if self.bits < 0 {
            self.load();
        }
        let split = self.range >> 1;
        let mask = (split.wrapping_sub((self.value >> self.bits) as u32) as i32) >> 31;
        self.value -= u64::from((split + 1) & mask as u32) << self.bits;
        self.bits -= 1;
        self.range = self.range.wrapping_add(mask as u32) | 1;
        (value ^ mask) - mask
    }

    pub(super) fn flag(&mut self) -> bool {
        self.bit(128)
    }

    pub(super) fn take(&mut self, bits: u32) -> u32 {
        (0..bits).fold(0, |value, _| value << 1 | u32::from(self.flag()))
    }

    fn signed(&mut self, bits: u32) -> i32 {
        let value = self.take(bits) as i32;
        if self.flag() { -value } else { value }
    }

    pub(super) fn optional(&mut self, bits: u32) -> i32 {
        if self.flag() { self.signed(bits) } else { 0 }
    }
}
