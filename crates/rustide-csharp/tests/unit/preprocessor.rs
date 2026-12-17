//! Unit tests for C#'s conditional compilation.

use rustide_syntax::Classification;
use rustide_text::{TextSnapshot, TextVersion};

use crate::preprocessor::preprocess;

/// Returns the text of each span of `classification` in `text`'s preprocessing.
fn texts_of(text: &str, classification: Classification) -> Vec<String> {
    let preprocessed = preprocess(&TextSnapshot::new(text, TextVersion::default()));
    preprocessed
        .spans
        .iter()
        .filter(|span| span.classification == classification)
        .filter_map(|span| text.get(span.range.start.get()..span.range.end.get()))
        .map(str::to_owned)
        .collect()
}

#[test]
fn preprocess_when_conditions_combine_symbols_should_leave_out_the_branches_not_taken() {
    // Arrange
    let text = "#define A\n#if A && !B\nint one;\n#elif A\nint two;\n#else\nint three;\n#endif\n#if (A || B) == false\nint four;\n#endif\n";

    // Act
    let inactive = texts_of(text, Classification::INACTIVE);

    // Assert
    assert_eq!(inactive, ["int two;", "int three;", "int four;"]);
}

#[test]
fn preprocess_when_text_has_no_directives_should_parse_the_whole_text() {
    // Act
    let preprocessed = preprocess(&TextSnapshot::new("class Shelf { }\n", TextVersion::default()));

    // Assert
    assert!(preprocessed.parsed.is_empty() && preprocessed.spans.is_empty(), "unexpected split: {preprocessed:?}");
}

#[test]
fn preprocess_when_directives_have_keyword_arguments_should_classify_them_as_keywords() {
    // Arrange
    let text = "#nullable enable\n#pragma warning disable CS0168\n#region Shelves\n";

    // Act
    let keywords = texts_of(text, Classification::PREPROCESSOR_KEYWORD);
    let plain = texts_of(text, Classification::PREPROCESSOR_TEXT);

    // Assert
    assert_eq!(keywords, ["#nullable enable", "#pragma warning disable", "#region"]);
    assert_eq!(plain, ["CS0168", "Shelves"]);
}
