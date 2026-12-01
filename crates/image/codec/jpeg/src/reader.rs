pub(super) struct Reader<'a> {
    data: &'a [u8],
    end: usize,
    clean: Vec<u8>,
    length: usize,
    at: usize,
    pub(super) bits: u64,
    pub(super) count: u32,
}

impl<'a> Reader<'a> {
    pub(super) fn new(data: &'a [u8], start: usize) -> Reader<'a> {
        let mut reader = Reader {
            data,
            end: start,
            clean: Vec::new(),
            length: 0,
            at: 0,
            bits: 0,
            count: 0,
        };
        reader.begin(start);
        reader
    }

    fn begin(&mut self, mut start: usize) {
        self.clean.clear();
        loop {
            let rest = self.data.get(start..).unwrap_or_default();
            let words = rest
                .as_chunks::<8>()
                .0
                .iter()
                .take_while(|&&word| {
                    let word = u64::from_ne_bytes(word);
                    (!word).wrapping_sub(0x0101_0101_0101_0101) & word & 0x8080_8080_8080_8080 == 0
                })
                .count();
            let run = 8 * words
                + rest[8 * words..]
                    .iter()
                    .take_while(|&&byte| byte != 0xFF)
                    .count();
            self.clean.extend_from_slice(&rest[..run]);
            start += run;
            if !matches!(rest[run..], [0xFF, 0, ..]) {
                break;
            }
            self.clean.push(0xFF);
            start += 2;
        }
        self.end = start;
        self.length = self.clean.len();
        self.clean.extend_from_slice(&[0; 16]);
        (self.at, self.bits, self.count) = (0, 0, 0);
    }

    fn intact(&self) -> Option<()> {
        (8 * self.at <= 8 * self.length + self.count as usize).then_some(())
    }

    pub(super) fn fill(&mut self) -> Option<()> {
        let word = self.clean.get(self.at..)?.first_chunk::<8>()?;
        self.bits |= u64::from_be_bytes(*word) >> self.count;
        self.at += (63 - self.count as usize) / 8;
        self.count |= 0x38;
        Some(())
    }

    pub(super) fn skip(&mut self, length: u32) {
        self.bits <<= length;
        self.count -= length;
    }

    pub(super) fn take(&mut self, length: u32) -> Option<u32> {
        if self.count < length {
            self.fill()?;
        }
        let value = (self.bits >> 1 >> (63 - length)) as u32;
        self.skip(length);
        Some(value)
    }

    pub(super) fn bit(&mut self) -> Option<bool> {
        self.take(1).map(|bit| bit == 1)
    }

    pub(super) fn value(&mut self, size: u32) -> Option<i32> {
        Some(extend(self.take(size)? as i32, size))
    }

    pub(super) fn restart(&mut self, index: usize) -> Option<()> {
        self.intact()?;
        let rest = self.data.get(self.end..).unwrap_or_default();
        let fills = rest.iter().take_while(|&&byte| byte == 0xFF).count();
        (fills > 0 && rest.get(fills).map(|&byte| usize::from(byte)) == Some(0xD0 + index))
            .then_some(())?;
        self.begin(self.end + fills + 1);
        Some(())
    }

    pub(super) fn finish(&self) -> Option<usize> {
        self.intact().map(|()| self.end)
    }
}

pub(super) fn extend(raw: i32, size: u32) -> i32 {
    raw + ((raw - ((1 << size) >> 1)) >> 31 & (1 - (1 << size)))
}
