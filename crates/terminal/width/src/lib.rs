mod tables;

use tables::{BLOCKS, LEAVES, NARROW, WIDE};

#[must_use]
#[inline]
pub fn width(c: char) -> Option<usize> {
    lookup(c, &NARROW)
}

#[must_use]
#[inline]
pub fn width_cjk(c: char) -> Option<usize> {
    lookup(c, &WIDE)
}

#[inline]
fn lookup(c: char, blocks: &[u8; BLOCKS]) -> Option<usize> {
    match c {
        '\0'..='\u{1F}' | '\u{7F}'..='\u{9F}' => None,
        ' '..='\u{7E}' => Some(1),
        _ => {
            let cp = c as usize;
            let leaf = &LEAVES[usize::from(blocks[cp >> 7])];
            Some(usize::from((leaf[(cp >> 2) & 0x1F] >> ((cp & 3) << 1)) & 3))
        }
    }
}
