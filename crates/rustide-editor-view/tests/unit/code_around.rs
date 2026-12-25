//! Unit tests for [`CodeAround`].

use std::ops::Range;

use rustide_language::DescriptionPart;
use rustide_syntax::Classification;
use rustide_text::{TextSnapshot, TextVersion};
use rustide_workspace::SourcePosition;

use crate::code_around::CodeAround;

/// Returns the part of a line from the column `start` to the column `end`.
fn name(line: u32, start: u32, end: u32) -> Range<SourcePosition> {
    SourcePosition { line, column: Some(start) }..SourcePosition { line, column: Some(end) }
}

/// Returns the lines around `place` in `text` and the marked name in each line that has one.
fn lines_around(text: &str, place: &Range<SourcePosition>) -> Option<(Vec<String>, Vec<String>)> {
    let around = CodeAround::new(&TextSnapshot::new(text, TextVersion::default()), None, place, &[])?;
    let marked = around.lines.iter().filter_map(|line| line.text.get(line.name.clone()?)).map(str::to_owned).collect();
    Some((around.texts().map(str::to_owned).collect(), marked))
}

/// Covers FINDREF-011: up to three lines before and after the one with the name show, without the indentation that all of them have, and the name is marked.
#[test]
fn new_when_the_place_is_in_the_text_should_return_the_lines_around_it() {
    // Arrange
    let text = "one\n    two\n\n    if (x)\n        Shelf é𝄞name;\n    five\n    six\n    seven\neight\n";
    let cases = [
        ("in the middle", name(5, 18, 22), vec!["two", "", "if (x)", "    Shelf é𝄞name;", "five", "six", "seven"], "name"),
        ("in the first line", name(1, 1, 4), vec!["one", "    two", "", "    if (x)"], "one"),
        ("near the end", name(9, 1, 6), vec!["    five", "    six", "    seven", "eight", ""], "eight"),
        ("behind the end of the line", name(1, 3, 90), vec!["one", "    two", "", "    if (x)"], "e"),
    ];

    for (case, place, expected, expected_name) in cases {
        // Act
        let shown = lines_around(text, &place);

        // Assert
        let expected_lines = expected.into_iter().map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(shown, Some((expected_lines, vec![expected_name.to_owned()])), "case: {case}");
    }
}

/// Covers FINDREF-011: a place behind the end of the text, as in a file that was changed on the disk, has no lines, and neither has a line 0.
#[test]
fn new_when_the_place_is_not_in_the_text_should_return_nothing() {
    for line in [0, 3, u32::MAX] {
        // Act
        let shown = lines_around("one\ntwo", &name(line, 1, 2));

        // Assert
        assert_eq!(shown, None, "line {line}");
    }
}

/// Covers FINDREF-011: the line of the result has the colors that the language service gave it, as long as it has the same text.
#[test]
fn new_when_the_code_has_parts_should_color_the_line_with_them() {
    // Arrange
    let snapshot = TextSnapshot::new("{\n    Shelf first;\n}", TextVersion::default());
    let part = |text: &str, classification| DescriptionPart { text: text.to_owned(), classification };
    let parts = [part("Shelf", Some(Classification::TYPE_CLASS)), part(" first;", None)];
    let others = [part("Other", Some(Classification::TYPE_CLASS))];

    // Act
    let colored = [&parts[..], &others[..]].map(|code| CodeAround::new(&snapshot, None, &name(2, 5, 10), code));

    // Assert
    let classified = colored.map(|around| around.map_or_else(Vec::new, |shown| shown.lines.into_iter().flat_map(|line| line.classifications).collect()));
    assert_eq!(classified, [vec![(4..9, Classification::TYPE_CLASS)], Vec::new()]);
}
