//! Values as text.

use crate::gives;

#[test]
fn simple_values() {
    gives(&[
        ("\"as it is: \\\"\\n\\\"\"", "as it is: \"\n\""),
        (
            "\"{1} {2.0} {true} {\"a{\"b\"}\"} {()}\"",
            "1 2.0 true ab ()",
        ),
        ("\"żółw 🐢\"", "żółw 🐢"),
    ]);
}
