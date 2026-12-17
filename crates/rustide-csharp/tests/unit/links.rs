//! Unit tests for the web addresses of comments and strings.

use crate::links::link_ranges;

#[test]
fn link_ranges_when_text_has_addresses_should_return_each_without_trailing_punctuation() {
    // Arrange
    let text = "see https://example.com/a?b=1. and http://example.org)";

    // Act
    let ranges = link_ranges(text);

    // Assert
    let found: Vec<&str> = ranges.iter().filter_map(|range| text.get(range.clone())).collect();
    assert_eq!(found, ["https://example.com/a?b=1", "http://example.org"]);
}

#[test]
fn link_ranges_when_http_is_part_of_a_word_or_has_no_address_should_return_nothing() {
    // Arrange
    let cases = [("inside a word", "xhttps://example.com"), ("only the scheme", "https:// alone"), ("no scheme", "httpclient")];

    for (case, text) in cases {
        // Act
        let ranges = link_ranges(text);

        // Assert
        assert!(ranges.is_empty(), "case: {case}: {ranges:?}");
    }
}
