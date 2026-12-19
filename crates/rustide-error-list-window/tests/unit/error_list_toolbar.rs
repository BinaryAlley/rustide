//! Unit tests for the texts of the Error List's toolbar (ERRORLIST-011).

use super::count_text;

#[test]
fn count_text_when_entries_are_counted_should_go_by_the_number_in_total() {
    for (shown, total, expected) in [
        (0, 0, "0 Errors"),
        (1, 1, "1 Error"),
        (0, 1, "0 of 1 Error"),
        (1, 2, "1 of 2 Errors"),
        (9_999, 9_999, "9999 Errors"),
        (10_000, 10_000, "10,000 Errors"),
        (999, 1_234_567, "999 of 1,234,567 Errors"),
    ] {
        assert_eq!(count_text(shown, total, ["Error", "Errors"]), expected);
    }
}
