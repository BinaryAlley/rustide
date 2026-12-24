//! Unit tests for [`follow_by_meaning`].

use std::ops::Range;

use rustide_syntax::Classification;
use rustide_text::{ByteOffset, TextBuffer, TextEdit, TextVersion};

use crate::{VersionedSpan, names_in_edits::follow_by_meaning};

/// Returns what each word of `words` is in `text`, after `edits`, as the text that is left of it with its place and classification.
fn followed(text: &str, words: &[(&str, Classification)], edits: &[TextEdit]) -> Vec<(usize, String, &'static str)> {
    let mut buffer = TextBuffer::new(text);
    let mut spans: Vec<VersionedSpan> = words
        .iter()
        .flat_map(|(word, classification)| text.match_indices(word).map(|(start, found)| (start, found.len(), *classification)))
        .map(|(start, length, classification)| VersionedSpan {
            range: ByteOffset::new(start)..ByteOffset::new(start + length),
            classification,
            version: TextVersion::default(),
        })
        .collect();
    spans.sort_by_key(|span| span.range.start);
    let after = buffer.apply(edits).expect("the edits are valid");
    let left = follow_by_meaning(spans, edits, &mut 0, &after);
    left.iter()
        .map(|span| (span.range.start.get(), after.text_in(span.range.clone()).expect("the span is in the text").into_owned(), span.classification.name()))
        .collect()
}

/// Returns the edit that puts `new_text` in the place of `range`.
fn edit(range: Range<usize>, new_text: &str) -> TextEdit {
    TextEdit::new(ByteOffset::new(range.start)..ByteOffset::new(range.end), new_text)
}

/// Covers SYNTAX-004.
#[test]
fn follow_by_meaning_when_a_name_is_edited_should_keep_what_is_one_name_together() {
    // Arrange
    let cases = [
        ("a letter in the middle", vec![edit(3..3, "é")], vec![(0, "couént"), (10, "total")]),
        ("a letter at the end", vec![edit(5..5, "_")], vec![(0, "count_"), (9, "total")]),
        ("a letter at the start", vec![edit(8..8, "q")], vec![(0, "count"), (8, "qtotal")]),
        ("the end replaced", vec![edit(3..5, "rse")], vec![(0, "course"), (9, "total")]),
        ("the start replaced", vec![edit(6..10, "vi")], vec![(0, "count"), (6, "vital")]),
        ("a part with more than a name", vec![edit(3..3, "x+y")], vec![(0, "coux"), (5, "ynt"), (11, "total")]),
        ("two edits at one place", vec![edit(5..5, "a"), edit(5..5, "b")], vec![(0, "countab"), (10, "total")]),
        ("a line break after a letter", vec![edit(3..3, "x"), edit(3..3, "\n")], vec![(0, "coux"), (5, "nt"), (10, "total")]),
        ("a letter in the place of all between", vec![edit(5..8, "x")], vec![(0, "countxtotal")]),
        ("all of a name", vec![edit(0..5, "sum")], vec![(6, "total")]),
        ("nothing beside a name", vec![edit(6..7, "-")], vec![(0, "count"), (8, "total")]),
    ];

    for (case, edits, expected) in cases {
        // Act
        let names = followed("count + total", &[("count", Classification::FIELD), ("total", Classification::FIELD)], &edits);

        // Assert
        let expected: Vec<_> = expected.into_iter().map(|(start, name)| (start, name.to_owned(), "field")).collect();
        assert_eq!(names, expected, "case: {case}");
    }
}

/// Covers SYNTAX-004.
#[test]
fn follow_by_meaning_when_something_else_than_a_name_is_edited_should_not_take_in_what_is_beside_it() {
    // Arrange
    let cases = [
        ("a letter after a keyword", edit(3..3, "x"), vec!["==", "\\n"]),
        ("the space after a keyword gone", edit(3..4, ""), vec!["==", "\\n"]),
        ("a keyword cut", edit(2..3, ""), vec!["==", "\\n"]),
        ("a space after a keyword", edit(3..3, " "), vec!["var", "==", "\\n"]),
        ("a sign cut", edit(7..7, "x"), vec!["var", "\\n"]),
        ("a letter after an escape", edit(12..12, "x"), vec!["var", "==", "\\n"]),
    ];

    for (case, edit, expected) in cases {
        // Act
        let words = [("var", Classification::KEYWORD), ("==", Classification::OPERATOR_OVERLOADED), ("\\n", Classification::STRING_ESCAPE)];
        let left = followed("var x == \"\\n\";", &words, &[edit]);

        // Assert
        assert_eq!(left.iter().map(|(_, text, _)| text.as_str()).collect::<Vec<_>>(), expected, "case: {case}");
    }
}
