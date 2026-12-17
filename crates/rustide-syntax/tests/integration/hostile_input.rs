//! Hostile-input tests for [`rustide_syntax::TreeSitterClassifier`]: texts that no well-behaved caller produces.

use rustide_syntax::{Classification, ClassificationUpdate, Classifier, TreeSitterClassifier};
use rustide_text::{ByteOffset, TextBuffer, TextChange, TextEdit, TextSnapshot, TextVersion};

/// Every classification [`QUERY`] captures.
const CLASSIFICATIONS: [Classification; 6] = [
    Classification::new("comment"),
    Classification::new("string"),
    Classification::new("string.escape"),
    Classification::new("type"),
    Classification::new("number"),
    Classification::new("keyword"),
];

/// A highlight query of our own for C#.
const QUERY: &str = r#"(comment) @comment
(string_literal) @string
(escape_sequence) @string.escape
(predefined_type) @type
(integer_literal) @number
["class" "if" "return"] @keyword
"#;

/// Returns why `update` is not well formed for `snapshot`, or `None` when it is: its range inside the text, its spans
/// in order, not empty, not overlapping, inside the range and on character boundaries.
fn malformation_of(update: &ClassificationUpdate, snapshot: &TextSnapshot) -> Option<String> {
    if update.range.start > update.range.end || update.range.end > snapshot.length() {
        return Some(format!("range {:?} is not inside the text of {} bytes", update.range, snapshot.length()));
    }
    let mut previous_end = update.range.start;
    for span in &update.spans {
        if span.range.start < previous_end || span.range.start >= span.range.end || span.range.end > update.range.end {
            return Some(format!("span {span:?} is empty, out of order, overlapping or outside {:?}", update.range));
        }
        if !snapshot.is_character_boundary(span.range.start) || !snapshot.is_character_boundary(span.range.end) {
            return Some(format!("span {span:?} is not on character boundaries"));
        }
        previous_end = span.range.end;
    }
    None
}

#[test]
fn classify_when_the_text_is_hostile_should_return_a_well_formed_update_of_the_whole_text() {
    // Arrange
    let cases = [
        ("NUL characters", "class A\0 { } // a\0b\n".to_owned()),
        ("characters of two, three and four bytes", "// \u{e9}\u{4e2d}\u{1d11e}\nclass A { string s = \"\u{1f980}\\t\u{e9}\"; }\n".to_owned()),
        ("CRLF line endings", "class A\r\n{\r\n    // note\r\n    int count = 1;\r\n}\r\n".to_owned()),
        ("CR-only line endings", "class A\r{\r    // note\r    int count = 1;\r}\r".to_owned()),
        ("mixed line endings", "class A\r\n{\r    // note\n    int count = 1;\r\n}\n".to_owned()),
        ("a byte-order mark", "\u{feff}class A { int count = 1; }\n".to_owned()),
        ("an unterminated string", "class A\n{\n    string s = \"never closed\n    int count = 1;\n}\n".to_owned()),
        ("an unterminated block comment", "class A\n{\n    /* never closed\n    int count = 1;\n}\n".to_owned()),
        ("a lone escape at the end", "class A { string s = \"\\".to_owned()),
        ("braces nested 1,000 deep", format!("class A {{ void M() {}{} }}", "{".repeat(1_000), "}".repeat(1_000))),
        ("unbalanced braces 1,000 deep", format!("class A {{ void M() {}", "{ if (x) ".repeat(1_000))),
        ("one line of 1 MB", format!("class A {{ string s = \"{}\"; int count = 1; }} // end", "xy\\t".repeat(1 << 18))),
    ];

    for (case, text) in cases {
        let classifier = TreeSitterClassifier::new(tree_sitter_c_sharp::LANGUAGE, QUERY, &CLASSIFICATIONS).expect("the query is valid");
        let mut document = classifier.start_document();
        let snapshot = TextSnapshot::new(&text, TextVersion::default());

        // Act
        let update = document.classify(&snapshot, None);

        // Assert
        assert_eq!(malformation_of(&update, &snapshot), None, "case: {case}");
        assert_eq!(update.range, ByteOffset::new(0)..snapshot.length(), "case: {case}: the first update covers the whole text");
    }
}

#[test]
fn classify_when_the_text_starts_empty_should_classify_what_is_typed_into_it() {
    // Arrange
    let classifier = TreeSitterClassifier::new(tree_sitter_c_sharp::LANGUAGE, QUERY, &CLASSIFICATIONS).expect("the query is valid");
    let mut document = classifier.start_document();
    let mut buffer = TextBuffer::new("");
    let empty = document.classify(&buffer.snapshot(), None);
    let snapshot = buffer.apply(&[TextEdit::insert(ByteOffset::new(0), "// typed")]).expect("inserting into an empty text is valid");
    let change = TextChange { start: ByteOffset::new(0), old_end: ByteOffset::new(0), new_end: snapshot.length() };

    // Act
    let update = document.classify(&snapshot, Some(change));

    // Assert
    assert_eq!(empty, ClassificationUpdate { range: ByteOffset::new(0)..ByteOffset::new(0), spans: Vec::new() });
    assert_eq!(malformation_of(&update, &snapshot), None);
    let spans: Vec<_> = update.spans.iter().map(|span| (span.range.clone(), span.classification.name())).collect();
    assert_eq!(spans, [(ByteOffset::new(0)..snapshot.length(), "comment")]);
}

#[test]
fn classify_when_the_whole_text_is_deleted_should_leave_no_span() {
    // Arrange
    let classifier = TreeSitterClassifier::new(tree_sitter_c_sharp::LANGUAGE, QUERY, &CLASSIFICATIONS).expect("the query is valid");
    let mut document = classifier.start_document();
    let mut buffer = TextBuffer::new("// a comment\nclass A { int count = 1; }\n");
    let before = buffer.snapshot();
    let first = document.classify(&before, None);
    let snapshot = buffer.apply(&[TextEdit::delete(ByteOffset::new(0)..before.length())]).expect("the whole text is a valid range");
    let change = TextChange { start: ByteOffset::new(0), old_end: before.length(), new_end: ByteOffset::new(0) };

    // Act
    let update = document.classify(&snapshot, Some(change));

    // Assert
    assert!(!first.spans.is_empty(), "the text had classifications before it was deleted");
    assert_eq!(update, ClassificationUpdate { range: ByteOffset::new(0)..ByteOffset::new(0), spans: Vec::new() });
}
