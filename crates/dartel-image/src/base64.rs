const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn letters(first: u8, second: u8, third: u8) -> [u8; 4] {
    let value = u32::from_be_bytes([0, first, second, third]);
    [18, 12, 6, 0].map(|shift| ALPHABET[(value >> shift & 63) as usize])
}

#[must_use]
pub fn encode(bytes: &[u8]) -> Vec<u8> {
    let (triples, rest) = bytes.as_chunks::<3>();
    let mut text = Vec::with_capacity(bytes.len().div_ceil(3) * 4);
    for &[first, second, third] in triples {
        text.extend_from_slice(&letters(first, second, third));
    }
    match *rest {
        [first] => {
            text.extend_from_slice(&letters(first, 0, 0)[..2]);
            text.extend_from_slice(b"==");
        }
        [first, second] => {
            text.extend_from_slice(&letters(first, second, 0)[..3]);
            text.push(b'=');
        }
        _ => {}
    }
    text
}

fn sextet(byte: u8) -> Option<u32> {
    Some(u32::from(match byte {
        b'A'..=b'Z' => byte - b'A',
        b'a'..=b'z' => byte - b'a' + 26,
        b'0'..=b'9' => byte - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => return None,
    }))
}

#[must_use]
pub fn decode(text: &[u8]) -> Option<Vec<u8>> {
    let text = match text {
        [rest @ .., b'=', b'='] | [rest @ .., b'='] => rest,
        _ => text,
    };
    let mut bytes = Vec::with_capacity(text.len() / 4 * 3 + 2);
    for chunk in text.chunks(4) {
        let value = chunk
            .iter()
            .try_fold(0, |value, &byte| Some(value << 6 | sextet(byte)?))?;
        match chunk.len() {
            4 => bytes.extend_from_slice(&value.to_be_bytes()[1..]),
            3 => bytes.extend_from_slice(&(value << 6).to_be_bytes()[1..3]),
            2 => bytes.push((value >> 4) as u8),
            _ => return None,
        }
    }
    Some(bytes)
}
