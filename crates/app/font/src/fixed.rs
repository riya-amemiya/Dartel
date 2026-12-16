pub(crate) const ONE: i32 = 0x10000;

pub(crate) fn mul(a: i32, b: i32) -> i32 {
    let product = i64::from(a) * i64::from(b);
    ((product + 0x8000 - i64::from(product < 0)) >> 16) as i32
}

pub(crate) fn div(a: i32, b: i32) -> i32 {
    let negative = (a < 0) ^ (b < 0);
    let numerator = u64::from(a.unsigned_abs());
    let denominator = u64::from(b.unsigned_abs());
    let quotient = ((numerator << 16) + (denominator >> 1))
        .checked_div(denominator)
        .map_or(0x7FFF_FFFF_u32, |quotient| quotient as u32);
    if negative {
        (quotient as i32).wrapping_neg()
    } else {
        quotient as i32
    }
}

pub(crate) fn mul_div(value: i32, a: i32, b: i32) -> i32 {
    let negative = (value < 0) ^ (a < 0) ^ (b < 0);
    let value = u64::from(value.unsigned_abs());
    let a = u64::from(a.unsigned_abs());
    let b = u64::from(b.unsigned_abs());
    let result = value
        .wrapping_mul(a)
        .wrapping_add(b >> 1)
        .checked_div(b)
        .unwrap_or(0x7FFF_FFFF);
    if negative {
        (result as i32).wrapping_neg()
    } else {
        result as i32
    }
}

pub(crate) fn scale(size: f32, units_per_em: u16) -> Option<i32> {
    (size != 0.0 && units_per_em != 0).then(|| div((size * 64.0) as i32, i32::from(units_per_em)))
}

#[cfg(test)]
mod tests {
    use super::{div, mul, mul_div, scale};

    #[test]
    fn mul_rounds_half_away_from_zero() {
        assert_eq!(mul(3 << 16, 0x8000), 0x18000);
        assert_eq!(mul(1, 0x8000), 1);
        assert_eq!(mul(-1, 0x8000), -1);
        assert_eq!(mul(-3 << 16, 0x8000), -0x18000);
    }

    #[test]
    fn div_rounds_to_nearest_and_saturates_on_zero() {
        assert_eq!(div(1 << 16, 3 << 16), 0x5555);
        assert_eq!(div(2 << 16, 3 << 16), 0xAAAB);
        assert_eq!(div(-(2 << 16), 3 << 16), -0xAAAB);
        assert_eq!(div(5, 0), 0x7FFF_FFFF);
    }

    #[test]
    fn mul_div_keeps_the_sign_of_the_operands() {
        assert_eq!(mul_div(10, 3, 4), 8);
        assert_eq!(mul_div(-10, 3, 4), -8);
        assert_eq!(mul_div(10, -3, -4), 8);
    }

    #[test]
    fn scale_turns_pixels_per_em_into_twenty_six_dot_six_per_unit() {
        assert_eq!(scale(16.0, 1000), Some(67109));
        assert_eq!(scale(1000.0, 1000), Some(64 << 16));
        assert_eq!(scale(16.0, 0), None);
    }
}
