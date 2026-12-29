//! Unit tests for making the texts of strangers harmless.

use super::*;

/// Covers NUGET-080.
#[test]
fn harmless_line_when_characters_could_mislead_should_replace_them() {
    let cases = [
        ("a direction", "a\u{202e}b", "a\u{fffd}b"),
        ("an isolate", "\u{2066}a\u{2069}", "\u{fffd}a\u{fffd}"),
        ("a control character", "a\u{1b}[2Jb", "a\u{fffd}[2Jb"),
        ("a line break", "a\nb", "a b"),
        ("letters of any language", "\u{5d0}\u{5d1} \u{65e5}", "\u{5d0}\u{5d1} \u{65e5}"),
    ];
    for (name, text, expected) in cases {
        // Act
        let actual = harmless_line(text);

        // Assert
        assert_eq!(actual.as_ref(), expected, "{name}");
    }
}

/// Covers NUGET-080: a text of a megabyte is as quick to draw as any other.
#[test]
fn harmless_line_when_the_text_is_very_long_should_cut_it_off() {
    // Arrange
    let text = "x".repeat(1_000_000);

    // Act
    let line = harmless_line(&text);

    // Assert
    assert!(line.len() < 10_000, "{}", line.len());
}

/// Covers NUGET-088.
#[test]
fn short_count_when_the_count_is_large_should_cut_it_off_after_three_digits() {
    let cases =
        [(0, "0"), (999, "999"), (1_000, "1K"), (12_399, "12.3K"), (187_999_999, "187M"), (1_329_999_999, "1.32B"), (1_009_999, "1M"), (u64::MAX, "18446744T")];
    for (count, expected) in cases {
        // Act
        let actual = short_count(count);

        // Assert
        assert_eq!(actual, expected);
    }
}
