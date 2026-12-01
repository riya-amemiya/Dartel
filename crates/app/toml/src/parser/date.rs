fn shaped(text: &[u8], pattern: &[u8]) -> bool {
    text.len() == pattern.len()
        && text
            .iter()
            .zip(pattern)
            .all(|(byte, expected)| match expected {
                b'd' => byte.is_ascii_digit(),
                _ => byte == expected,
            })
}

fn field(digits: &[u8]) -> u32 {
    digits
        .iter()
        .fold(0, |value, digit| value * 10 + u32::from(digit - b'0'))
}

pub(super) fn is_date(text: &[u8]) -> bool {
    if !shaped(text, b"dddd-dd-dd") {
        return false;
    }
    let (year, month, day) = (field(&text[..4]), field(&text[5..7]), field(&text[8..]));
    let days = match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    };
    (1..=days).contains(&day)
}

fn is_time(text: &[u8]) -> bool {
    shaped(text, b"dd:dd:dd")
        && field(&text[..2]) < 24
        && field(&text[3..5]) < 60
        && field(&text[6..]) <= 60
}

fn is_offset(zone: &[u8]) -> bool {
    matches!(zone, b"Z" | b"z")
        || ((shaped(zone, b"+dd:dd") || shaped(zone, b"-dd:dd"))
            && field(&zone[1..3]) < 24
            && field(&zone[4..]) < 60)
}

pub(super) fn is_datetime(token: &str) -> bool {
    let bytes = token.as_bytes();
    if is_date(bytes) {
        return true;
    }
    let (dated, clock) = match bytes.split_at_checked(11) {
        Some((head, clock)) if is_date(&head[..10]) && matches!(head[10], b'T' | b't' | b' ') => {
            (true, clock)
        }
        _ => (false, bytes),
    };
    let Some((time, tail)) = clock.split_at_checked(8) else {
        return false;
    };
    let zone = match tail.split_first() {
        Some((b'.', fraction)) => {
            let digits = fraction
                .iter()
                .take_while(|byte| byte.is_ascii_digit())
                .count();
            if digits == 0 {
                return false;
            }
            &fraction[digits..]
        }
        _ => tail,
    };
    is_time(time) && (zone.is_empty() || (dated && is_offset(zone)))
}
