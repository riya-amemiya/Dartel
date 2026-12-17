use std::arch::x86_64::{
    _mm_and_si128, _mm_cmpgt_epi8, _mm_cmplt_epi8, _mm_movemask_epi8, _mm_set_epi64x, _mm_set1_epi8,
};

use super::scalar;

const LANES: usize = 16;

#[inline]
pub(super) fn printable_run(bytes: &[u8]) -> usize {
    unsafe { run(bytes) }
}

#[inline]
#[target_feature(enable = "sse2")]
fn run(bytes: &[u8]) -> usize {
    let (chunks, tail) = bytes.as_chunks::<LANES>();
    for (index, chunk) in chunks.iter().enumerate() {
        let value = u128::from_le_bytes(*chunk);
        let lanes = _mm_set_epi64x((value >> 64) as i64, value as i64);
        let rejected = !_mm_movemask_epi8(_mm_and_si128(
            _mm_cmpgt_epi8(lanes, _mm_set1_epi8(0x1F)),
            _mm_cmplt_epi8(lanes, _mm_set1_epi8(0x7F)),
        )) & 0xFFFF;
        if rejected != 0 {
            return index * LANES + rejected.trailing_zeros() as usize;
        }
    }
    chunks.len() * LANES + scalar::printable_run(tail)
}
