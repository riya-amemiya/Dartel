use std::borrow::Cow;

use crate::Value;

fn grouped(digits: &str, digit: impl Fn(u8) -> bool) -> bool {
    !digits.is_empty()
        && digits
            .split('_')
            .all(|group| !group.is_empty() && group.bytes().all(&digit))
}

fn plain(token: &str) -> Cow<'_, str> {
    if token.contains('_') {
        Cow::Owned(token.replace('_', ""))
    } else {
        Cow::Borrowed(token)
    }
}

fn radix(digits: &str, base: u32) -> Option<Value<'static>> {
    grouped(digits, |byte| char::from(byte).is_digit(base))
        .then(|| plain(digits))
        .and_then(|digits| i64::from_str_radix(&digits, base).ok())
        .map(Value::Integer)
}

pub(super) fn number(token: &str) -> Option<Value<'static>> {
    for (prefix, base) in [("0x", 16), ("0o", 8), ("0b", 2)] {
        if let Some(digits) = token.strip_prefix(prefix) {
            return radix(digits, base);
        }
    }
    let unsigned = token.strip_prefix(['+', '-']).unwrap_or(token);
    let (mantissa, exponent) = match unsigned.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => (mantissa, Some(exponent)),
        None => (unsigned, None),
    };
    let (whole, fraction) = match mantissa.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (mantissa, None),
    };
    let decimal = |digits: &str| grouped(digits, |byte| byte.is_ascii_digit());
    if !decimal(whole)
        || (whole.len() > 1 && whole.starts_with('0'))
        || fraction.is_some_and(|fraction| !decimal(fraction))
        || exponent
            .is_some_and(|exponent| !decimal(exponent.strip_prefix(['+', '-']).unwrap_or(exponent)))
    {
        return None;
    }
    if fraction.is_none() && exponent.is_none() {
        plain(token).parse().ok().map(Value::Integer)
    } else {
        plain(token).parse().ok().map(Value::Float)
    }
}
