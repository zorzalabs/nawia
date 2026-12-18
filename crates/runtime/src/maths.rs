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
