//! Unit tests for placing a `using` directive among others that were put in at the same place (COMPLETION-185 in specs/editor/completion-list.md).

use rustide_text::{ByteOffset, TextEdit, TextSnapshot, TextVersion};

use super::place_among_directives;

/// Returns what `place_among_directives` makes of `marked`, in which two `¦` are around what was put in since: the text with the directive, or `None` when it
/// does not place it.
fn placed(marked: &str, added: &str) -> Option<String> {
    let start = marked.find('¦').unwrap_or_default();
    let end = marked.rfind('¦').map_or(start, |place| place - '¦'.len_utf8());
    let mut text = marked.replace('¦', "");
    let snapshot = TextSnapshot::new(&text, TextVersion::default());
    let directive = place_among_directives(&snapshot, ByteOffset::new(start)..ByteOffset::new(end), added)?;
    if let Some(TextEdit { range, text: line }) = directive.edit {
        text.insert_str(range.start.get(), &line);
    }
    Some(text)
}

/// Covers COMPLETION-185.
#[test]
fn place_among_directives_when_directives_are_there_should_keep_them_sorted() {
    // Arrange
    let cases = [
        ("before", "¦using B;\n\n¦class", "using A;\n\n", "using A;\nusing B;\n\nclass"),
        ("behind", "¦using B;\n\n¦class", "using C;\n\n", "using B;\nusing C;\n\nclass"),
        ("between two", "¦using A;\nusing C;\n\n¦class", "using b;\n\n", "using A;\nusing b;\nusing C;\n\nclass"),
        ("there already", "¦using A;\nusing C;\n\n¦class", "using C;\n\n", "using A;\nusing C;\n\nclass"),
        ("the end of a longer name", "¦using X.A;\n\n¦class", "using A;\n\n", "using A;\nusing X.A;\n\nclass"),
        ("behind the keyword", "using ¦A;\nusing ¦C;\n", "B;\nusing ", "using A;\nusing B;\nusing C;\n"),
        ("behind the keyword, there already", "using ¦A;\nusing ¦C;\n", "A;\nusing ", "using A;\nusing C;\n"),
        ("other line breaks", "¦using B;\r\n\r\n¦class", "using A;\r\n\r\n", "using A;\r\nusing B;\r\n\r\nclass"),
        ("not first in the file", "// x\n¦using System;\n¦class", "using A;\n", "// x\nusing System;\nusing A;\nclass"),
    ];

    for (case, marked, added, expected) in cases {
        // Act
        let text = placed(marked, added);

        // Assert
        assert_eq!(text.as_deref(), Some(expected), "case: {case}");
    }
}

/// Covers COMPLETION-185: what is not a directive that only imports a namespace is left to stand where it comes.
#[test]
fn place_among_directives_when_something_else_is_put_in_should_not_place_it() {
    // Arrange
    let cases = [
        ("nothing put in since", "¦¦class", "using A;\n"),
        ("an alias", "¦using B;\n¦class", "using A = C;\n"),
        ("an alias there", "¦using B = C;\n¦class", "using A;\n"),
        ("typed text there", "¦using B;\nx¦class", "using A;\n"),
        ("typed text behind the keyword", "using x¦A;\nusing ¦C;\n", "B;\nusing "),
        ("two directives", "¦using B;\n¦class", "using A;\nusing C;\n"),
        ("no directive", "¦using B;\n¦class", "int a;\n"),
        ("no name", "¦using B;\n¦class", "using ;\n"),
        ("nothing", "¦using B;\n¦class", ""),
    ];

    for (case, marked, added) in cases {
        // Act
        let text = placed(marked, added);

        // Assert
        assert_eq!(text, None, "case: {case}");
    }
}
