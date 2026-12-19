//! Unit tests for [`KnownText`].

use rustide_text::{TextSnapshot, TextVersion};

use super::KnownText;

#[test]
fn is_when_asked_for_a_text_should_know_its_own_only() {
    for kept in [KnownText::of("one Total\r\n"), KnownText::Document(TextSnapshot::new("one Total\r\n", TextVersion::default()))] {
        for (text, expected) in [("one Total\r\n", true), ("one Total\n", false), ("one Totel\r\n", false), ("", false), ("one Total\r\n ", false)] {
            // Act
            let is_known = kept.is(text);

            // Assert
            assert_eq!(is_known, expected, "{kept:?}: {text:?}");
        }
    }
}
