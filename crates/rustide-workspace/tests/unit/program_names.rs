//! Unit tests for [`shown_program_name`].

use super::*;

/// Covers MEMPROF-148: each character that disguises a name is replaced by itself, and nothing else changes.
#[test]
fn shown_program_name_when_a_name_disguises_itself_should_have_a_replacement_for_each_character() {
    for (name, expected) in [
        ("Shop.Order", "Shop.Order"),
        ("Größe 注文", "Größe 注文"),
        ("two\r\nlines", "two\u{FFFD}\u{FFFD}lines"),
        ("\u{1b}[31mred\u{7}", "\u{FFFD}[31mred\u{FFFD}"),
        ("exe\u{202e}cod.\u{2067}\u{2028}", "exe\u{FFFD}cod.\u{FFFD}\u{FFFD}"),
        ("", ""),
    ] {
        assert_eq!(shown_program_name(name), expected);
    }
}

/// Covers MEMPROF-148: a name has at most 4,096 characters, however many bytes they take.
#[test]
fn shown_program_name_when_a_name_is_long_should_cut_it() {
    for (count, expected) in [(4_096, 4_096), (4_097, 4_096), (100_000, 4_096)] {
        assert_eq!(shown_program_name(&"ö".repeat(count)).chars().count(), expected);
    }
}
