//! Maths with Ints that never wraps around.

/// The biggest number that can be multiplied with any other one up to this size
/// without a check.
const SMALL: i64 = i32::MAX as i64;

/// `a * b`, if it fits. The slow way needs 128 bits, which is many instructions
/// in WebAssembly, so small numbers take a shortcut.
pub fn multiply(a: i64, b: i64) -> Option<i64> {
    let is_small = |n: i64| (-SMALL..=SMALL).contains(&n);
    match is_small(a) && is_small(b) {
        true => Some(a.wrapping_mul(b)),
        false => a.checked_mul(b),
    }
}

/// Whether a product that doesn't fit is too big, and not too small.
pub fn is_product_positive(a: i64, b: i64) -> bool {
    (a > 0) == (b > 0)
}

/// `base` multiplied with itself `exponent` times, if that fits. The exponent
/// is not negative. The interpreter has the same function.
///
/// It squares the base again and again, and uses the squares that the bits of
/// the exponent ask for, so a big exponent needs only a few steps.
pub fn power(base: i64, exponent: i64) -> Option<i64> {
    let (mut result, mut square, mut rest) = (1_i64, base, exponent);
    loop {
        if rest & 1 == 1 {
            result = result.checked_mul(square)?;
        }
        rest >>= 1;
        if rest == 0 {
            return Some(result);
        }
        // A square that doesn't fit is still needed, so the result can't fit
        // either.
        square = square.checked_mul(square)?;
    }
}

/// Whether a power that doesn't fit is too big, and not too small.
pub fn is_power_positive(base: i64, exponent: i64) -> bool {
    base > 0 || exponent % 2 == 0
}

/// Reads a Float the way a program writes it, also with a sign or without a
/// point. Rust allows more: `.5`, `1.` and words such as `infinity`. A number
/// that is too big doesn't fit, just like a too big Int. The interpreter has
/// the same function.
pub fn parse_float(text: &str) -> Option<f64> {
    let is_digit = |c: char| c.is_ascii_digit();
    let has_digits_around =
        |(before, after): (&str, &str)| before.ends_with(is_digit) && after.starts_with(is_digit);
    let is_number = text.chars().all(|c| is_digit(c) || "+-.eE".contains(c))
        && text.split_once('.').is_none_or(has_digits_around);
    let number: Option<f64> = text.parse().ok().filter(|_| is_number);
    number.filter(|number| number.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floats_as_programs_write_them() {
        assert_eq!(parse_float("-1.5e3"), Some(-1500.0));
        assert_eq!(parse_float("7"), Some(7.0));
        for text in ["", ".5", "1.", "inf", "NaN", "1e999", " 1", "1.2.3", "0x10"] {
            assert_eq!(parse_float(text), None, "{text}");
        }
    }

    #[test]
    fn powers() {
        assert_eq!(power(2, 62), Some(1 << 62));
        assert_eq!(power(2, 63), None);
        assert_eq!(power(-2, 63), Some(i64::MIN));
        assert_eq!(power(-2, 64), None);
        assert_eq!(power(0, 0), Some(1));
        assert_eq!(power(-1, i64::MAX), Some(-1));
        assert_eq!(power(3, 39), 3_i64.checked_pow(39));
        assert_eq!(power(3, 40), None);
        assert_eq!(power(i64::MAX, 2), None);
        for base in -20..20_i64 {
            for exponent in 0..70 {
                assert_eq!(power(base, exponent), base.checked_pow(exponent as u32));
            }
        }
        assert!(is_power_positive(10, 19) && !is_power_positive(-10, 19));
        assert!(is_power_positive(-10, 20));
    }

    #[test]
    fn the_shortcut_changes_nothing() {
        let edges = [0, 1, 2, SMALL - 1, SMALL, SMALL + 1, i64::MAX, i64::MAX / 2];
        let all = || edges.iter().flat_map(|&n| [n, -n, -n - 1]);
        for a in all() {
            for b in all() {
                assert_eq!(multiply(a, b), a.checked_mul(b), "{a} * {b}");
            }
        }
    }
}
