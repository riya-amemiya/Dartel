pub(crate) fn u8(bytes: &[u8], at: usize) -> Option<u8> {
    bytes.get(at).copied()
}

pub(crate) fn u16(bytes: &[u8], at: usize) -> Option<u16> {
    bytes
        .get(at..)?
        .first_chunk()
        .map(|&pair| u16::from_be_bytes(pair))
}

pub(crate) fn i16(bytes: &[u8], at: usize) -> Option<i16> {
    bytes
        .get(at..)?
        .first_chunk()
        .map(|&pair| i16::from_be_bytes(pair))
}

pub(crate) fn u24(bytes: &[u8], at: usize) -> Option<u32> {
    bytes
        .get(at..)?
        .first_chunk()
        .map(|&[a, b, c]| u32::from_be_bytes([0, a, b, c]))
}

pub(crate) fn u32(bytes: &[u8], at: usize) -> Option<u32> {
    bytes
        .get(at..)?
        .first_chunk()
        .map(|&quad| u32::from_be_bytes(quad))
}

pub(crate) fn i32(bytes: &[u8], at: usize) -> Option<i32> {
    bytes
        .get(at..)?
        .first_chunk()
        .map(|&quad| i32::from_be_bytes(quad))
}
