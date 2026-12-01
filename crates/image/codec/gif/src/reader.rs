#[derive(Clone, Copy)]
pub(super) struct Reader<'a> {
    pub(super) rest: &'a [u8],
}

impl<'a> Reader<'a> {
    pub(super) fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, tail) = self.rest.split_first_chunk::<N>()?;
        self.rest = tail;
        Some(*head)
    }

    fn bytes(&mut self, count: usize) -> Option<&'a [u8]> {
        let (head, tail) = self.rest.split_at_checked(count)?;
        self.rest = tail;
        Some(head)
    }

    pub(super) fn block(&mut self) -> Option<&'a [u8]> {
        let [length] = self.take()?;
        self.bytes(usize::from(length))
    }

    pub(super) fn skip(&mut self) -> Option<()> {
        while !self.block()?.is_empty() {}
        Some(())
    }

    pub(super) fn colors(&mut self, packed: u8) -> Option<&'a [u8]> {
        if packed & 0x80 == 0 {
            Some(&[])
        } else {
            self.bytes(3 << (1 + (packed & 7)))
        }
    }

    pub(super) fn passage(&mut self) -> Option<bool> {
        match self.take()? {
            [0x21] => {
                self.take::<1>()?;
                self.skip()?;
                Some(false)
            }
            [0x2C] => {
                let [.., packed] = self.take::<9>()?;
                self.colors(packed)?;
                self.take::<1>()?;
                self.skip()?;
                Some(true)
            }
            _ => None,
        }
    }
}
