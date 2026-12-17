//! Unit tests for the markup of documentation comments.

use rustide_syntax::Classification;

use crate::documentation_markup::markup_ranges;

#[test]
fn markup_ranges_when_a_tag_has_attributes_should_return_their_names_and_quoted_values() {
    // Arrange
    let text = r#"/// <param name="size" lang='x'>The size.</param>"#;

    // Act
    let ranges = markup_ranges(text);

    // Assert
    let found: Vec<(&str, Classification)> = ranges.iter().filter_map(|(range, kind)| text.get(range.clone()).map(|part| (part, *kind))).collect();
    let attribute = Classification::COMMENT_DOCUMENTATION_ATTRIBUTE;
    assert_eq!(found, [("name", attribute), (r#""size""#, attribute), ("lang", attribute), ("'x'", attribute)]);
}

#[test]
fn markup_ranges_when_text_has_cdata_and_xml_comments_should_return_only_the_cdata_content() {
    // Arrange
    let text = "/// <![CDATA[a < b]]> <!-- x=\"y\" -->";

    // Act
    let ranges = markup_ranges(text);

    // Assert
    let found: Vec<&str> = ranges.iter().filter_map(|(range, _)| text.get(range.clone())).collect();
    assert_eq!(found, ["a < b"]);
}

#[test]
fn markup_ranges_when_markup_is_unterminated_should_stop_at_the_text_end() {
    // Arrange
    let cases = ["/// <see cref=\"Shelf", "/// <![CDATA[open", "/// <!-- open", "/// <a b='"];

    for text in cases {
        // Act
        let ranges = markup_ranges(text);

        // Assert
        assert!(ranges.iter().all(|(range, _)| range.end <= text.len()), "case: {text}: {ranges:?}");
    }
}
