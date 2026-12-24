//! Unit tests for [`colored_spans`].

use rustide_syntax::Classification;
use rustide_text::{ByteOffset, TextVersion};

use crate::{VersionedSpan, classification_map::SpansOfLine, colored_spans::colored_spans};

/// A span: where it starts and ends, what it is, and the version it has been so since.
type Piece = (usize, usize, Classification, u64);

/// Returns a line with the spans `pieces`, that an update for version `answered` was about.
fn line(answered: u64, pieces: &[Piece]) -> SpansOfLine {
    let spans = pieces.iter().map(|(start, end, classification, version)| VersionedSpan {
        range: ByteOffset::new(*start)..ByteOffset::new(*end),
        classification: *classification,
        version: TextVersion::new(*version),
    });
    SpansOfLine { spans: spans.collect(), answered: TextVersion::new(answered) }
}

/// Covers SYNTAX-003 and SYNTAX-004.
#[test]
fn colored_spans_when_the_passes_disagree_should_believe_the_syntax_pass_only_about_what_an_edit_made() {
    // Arrange
    let (local, keyword, comment) = (Classification::VARIABLE_LOCAL, Classification::KEYWORD, Classification::COMMENT);
    let (string, escape) = (Classification::STRING, Classification::STRING_ESCAPE);
    let (operator, overloaded) = (Classification::OPERATOR, Classification::OPERATOR_OVERLOADED);
    let cases = [
        ("a keyword that was one before", line(2, &[(0, 1, keyword, 1)]), line(1, &[(0, 1, local, 1)]), vec![(0, 1, "variable.local")]),
        ("a keyword that an edit made", line(2, &[(0, 3, keyword, 2)]), line(1, &[(0, 3, local, 1)]), vec![(0, 3, "keyword")]),
        ("a keyword by meaning", line(2, &[]), line(1, &[(0, 3, keyword, 1)]), vec![(0, 3, "keyword")]),
        ("a kind of name", line(2, &[(0, 3, Classification::TYPE, 2)]), line(1, &[(0, 3, local, 1)]), vec![(0, 3, "variable.local")]),
        ("a comment over a part of a name", line(2, &[(2, 9, comment, 2)]), line(1, &[(0, 4, local, 1)]), vec![(0, 2, "variable.local"), (2, 9, "comment")]),
        (
            "a comment inside a name",
            line(2, &[(2, 4, comment, 2)]),
            line(1, &[(0, 6, local, 1)]),
            vec![(0, 2, "variable.local"), (2, 4, "comment"), (4, 6, "variable.local")],
        ),
        (
            "an answer for the text with the comment",
            line(2, &[(0, 9, comment, 2)]),
            line(2, &[(3, 5, local, 2)]),
            vec![(0, 3, "comment"), (3, 5, "variable.local"), (5, 9, "comment")],
        ),
        (
            "a string that became longer",
            line(2, &[(0, 9, string, 2)]),
            line(1, &[(3, 5, escape, 1)]),
            vec![(0, 3, "string"), (3, 5, "string.escape"), (5, 9, "string")],
        ),
        (
            "an operator that is still one",
            line(2, &[(0, 2, operator, 2)]),
            line(1, &[(0, 1, overloaded, 1)]),
            vec![(0, 1, "operator.overloaded"), (1, 2, "operator")],
        ),
        ("a comment that is gone", line(2, &[]), line(1, &[(0, 9, comment, 1)]), vec![]),
        ("a string of which a part is left", line(2, &[(0, 4, string, 1)]), line(1, &[(0, 9, string, 1)]), vec![(0, 4, "string")]),
        ("a string before the syntax pass came", line(0, &[]), line(1, &[(0, 9, string, 1)]), vec![(0, 9, "string")]),
    ];

    for (case, syntax, semantic, expected) in cases {
        // Act
        let spans = colored_spans(&syntax, &semantic);

        // Assert
        let colored: Vec<_> = spans.iter().map(|span| (span.range.start.get(), span.range.end.get(), span.classification.name())).collect();
        assert_eq!(colored, expected, "case: {case}");
    }
}
