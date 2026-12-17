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

#[cfg(test)]
mod tests {
    use super::*;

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
