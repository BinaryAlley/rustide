//! Unit tests for [`TreeSitterDocumentClassifier`].

use std::{iter, sync::Arc};

use proptest::{collection, prelude::*, sample};
use rustide_text::{ByteOffset, TextBuffer, TextChange, TextEdit, TextSnapshot, TextVersion};

use crate::{
    Classification, ClassificationUpdate, ClassifiedSpan, Classifier, Preprocessed, SyntaxExtension, TreeSitterClassifier, fixtures::FakeSyntaxExtension,
};

/// Every classification the queries in these tests capture.
const CLASSIFICATIONS: [Classification; 10] = [
    Classification::new("comment"),
    Classification::new("string"),
    Classification::new("string.verbatim"),
    Classification::new("string.escape"),
    Classification::new("type"),
    Classification::new("type.class"),
    Classification::new("number"),
    Classification::new("keyword"),
    Classification::new("keyword.control"),
    Classification::new("variable"),
];

/// A highlight query of our own for C#, capturing comments, strings and their escapes, types, numbers and keywords.
const QUERY: &str = r#"(comment) @comment
(string_literal) @string
(verbatim_string_literal) @string.verbatim
(escape_sequence) @string.escape
(predefined_type) @type
(integer_literal) @number
["class" "namespace" "if" "return"] @keyword
(class_declaration name: (identifier) @type.class)
"#;

/// A C# file of our own with comments, strings with escapes, a verbatim string, numbers and keywords.
const SAMPLE: &str = "namespace Shelves\n{\n    // Holds the books.\n    class Shelf\n    {\n        string name = \"oak\\tpine\";\n        int count = 12;\n        /* The books,\n           in order. */\n        string path = @\"C:\\books\";\n\n        int Fill(int amount)\n        {\n            if (amount > 0)\n            {\n                return count + amount;\n            }\n            return 0;\n        }\n    }\n}\n";

/// The texts the property test inserts: they open and close comments and strings, which changes classifications far
/// from the edit, as well as plain text and line breaks.
const INSERTIONS: [&str; 16] = ["", "x", " ", "/*", "*/", "//", "\"", "@\"", "\\", "\n", "{", "}", ";", "int ", "12", "class "];

/// A C# file of our own in which the lines that start with `#` are for the extension to hide: one of them would open
/// a block comment that a later line comment closes, if the grammar saw it.
const HIDING_SAMPLE: &str = "class Shelf\n{\n#/* hidden\n    int count = 1; // note */\n#endif\n    string name = \"oak\";\n}\n";

/// A highlight query of our own whose second pattern classifies everything from the identifier `rest` to the end of the
/// text as a comment.
const EXTENDS_TO_END_QUERY: &str = "(integer_literal) @number\n((identifier) @comment (#eq? @comment \"rest\") (#set! extends-to-end))";

/// A C# file of our own with a number before and a number after the identifier [`EXTENDS_TO_END_QUERY`] extends from.
const EXTENDS_TO_END_SAMPLE: &str = "class Shelf\n{\n    int first = 1;\n    int rest;\n    int last = 2;\n}\n";

/// An edit given by where it starts: the first occurrence of a text, then how many bytes it removes from there and
/// the text it inserts.
type AnchoredEdit = (&'static str, usize, &'static str);

/// Returns the update's spans as (start, end, classification name).
fn spans_of(update: &ClassificationUpdate) -> Vec<(usize, usize, &'static str)> {
    update.spans.iter().map(|span| (span.range.start.get(), span.range.end.get(), span.classification.name())).collect()
}

/// Returns the classification of each byte of a text of `length` bytes that `update` classified in full.
fn classification_of_each_byte(length: usize, update: &ClassificationUpdate) -> Vec<Option<&'static str>> {
    let mut bytes = vec![None; length];
    for span in &update.spans {
        for byte in bytes.iter_mut().take(span.range.end.get()).skip(span.range.start.get()) {
            *byte = Some(span.classification.name());
        }
    }
    bytes
}

/// Returns the classification of each byte after `change` turned the text `earlier` classified into a text of
/// `length` bytes and `update` was applied over it, as the editor does: the earlier classifications outside the changed
/// range move with the text, and the update replaces everything in its range.
fn classification_after_update(
    earlier: &[Option<&'static str>],
    change: TextChange,
    length: usize,
    update: &ClassificationUpdate,
) -> Vec<Option<&'static str>> {
    let inserted = change.new_end.get() - change.start.get();
    let mut bytes: Vec<Option<&'static str>> = earlier.iter().take(change.start.get()).copied().collect();
    bytes.extend(iter::repeat_n(None, inserted));
    bytes.extend(earlier.iter().skip(change.old_end.get()).copied());
    bytes.resize(length, None);
    for byte in bytes.iter_mut().take(update.range.end.get()).skip(update.range.start.get()) {
        *byte = None;
    }
    for span in &update.spans {
        for byte in bytes.iter_mut().take(span.range.end.get()).skip(span.range.start.get()) {
            *byte = Some(span.classification.name());
        }
    }
    bytes
}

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
fn classify_when_first_called_should_classify_the_whole_text_by_the_captured_nodes() {
    // Arrange
    let text = "class Shelf\n{\n    void Fill()\n    {\n        if (ready) { Count = 1; } // done\n    }\n}\n";
    let classifier =
        TreeSitterClassifier::new(tree_sitter_c_sharp::LANGUAGE, "(comment) @comment\n\"if\" @keyword.control", &CLASSIFICATIONS).expect("the query is valid");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(text, TextVersion::default());
    let keyword = text.find("if").expect("the text has an if");
    let comment = text.find("// done").expect("the text has a comment");

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    assert_eq!(update.range, ByteOffset::new(0)..snapshot.length());
    assert_eq!(spans_of(&update), [(keyword, keyword + 2, "keyword.control"), (comment, comment + "// done".len(), "comment")]);
}

#[test]
fn classify_when_no_capture_covers_the_text_should_return_no_span() {
    // Arrange
    let classifier = TreeSitterClassifier::new(tree_sitter_c_sharp::LANGUAGE, "(comment) @comment", &CLASSIFICATIONS).expect("the query is valid");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new("class Shelf\n{\n    int count;\n}\n", TextVersion::default());

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    assert_eq!(update, ClassificationUpdate { range: ByteOffset::new(0)..snapshot.length(), spans: Vec::new() });
}

#[test]
fn classify_when_captures_nest_should_let_the_innermost_win() {
    // Arrange
    let text = "class Shelf\n{\n    string name = \"a\\tb\";\n}\n";
    let opening = text.find('"').expect("the text has a string");
    let cases = [
        ("outer pattern first", "(string_literal) @string\n(escape_sequence) @string.escape"),
        ("inner pattern first", "(escape_sequence) @string.escape\n(string_literal) @string"),
    ];

    for (case, query) in cases {
        let classifier = TreeSitterClassifier::new(tree_sitter_c_sharp::LANGUAGE, query, &CLASSIFICATIONS).expect("the query is valid");
        let mut document = classifier.start_document();
        let snapshot = TextSnapshot::new(text, TextVersion::default());

        // Act
        let update = document.classify(&snapshot, None);

        // Assert
        let expected = [(opening, opening + 2, "string"), (opening + 2, opening + 4, "string.escape"), (opening + 4, opening + 6, "string")];
        assert_eq!(spans_of(&update), expected, "case: {case}");
    }
}

#[test]
fn classify_when_patterns_capture_the_same_node_should_let_the_first_pattern_win() {
    // Arrange
    let text = "class Shelf\n{\n}\n";
    let name = text.find("Shelf").expect("the text has a class name");
    let cases = [
        ("class name pattern first", "(class_declaration name: (identifier) @type.class)\n(identifier) @variable", "type.class"),
        ("identifier pattern first", "(identifier) @variable\n(class_declaration name: (identifier) @type.class)", "variable"),
    ];

    for (case, query, expected) in cases {
        let classifier = TreeSitterClassifier::new(tree_sitter_c_sharp::LANGUAGE, query, &CLASSIFICATIONS).expect("the query is valid");
        let mut document = classifier.start_document();
        let snapshot = TextSnapshot::new(text, TextVersion::default());

        // Act
        let update = document.classify(&snapshot, None);

        // Assert
        assert_eq!(spans_of(&update), [(name, name + "Shelf".len(), expected)], "case: {case}");
    }
}

#[test]
fn classify_when_another_document_was_classified_first_should_classify_only_its_own_text() {
    // Arrange
    let classifier = TreeSitterClassifier::new(tree_sitter_c_sharp::LANGUAGE, "(comment) @comment", &CLASSIFICATIONS).expect("the query is valid");
    let mut first = classifier.start_document();
    let mut second = classifier.start_document();
    first.classify(&TextSnapshot::new("// one\nclass A { }\n", TextVersion::default()), None);
    let text = "class B { }\n// two\n";
    let comment = text.find("// two").expect("the text has a comment");

    // Act
    let update = second.classify(&TextSnapshot::new(text, TextVersion::default()), None);

    // Assert
    assert_eq!(spans_of(&update), [(comment, comment + "// two".len(), "comment")]);
}

#[test]
fn classify_when_text_was_inserted_should_return_an_update_covering_the_change() {
    // Arrange
    let classifier = TreeSitterClassifier::new(tree_sitter_c_sharp::LANGUAGE, QUERY, &CLASSIFICATIONS).expect("the query is valid");
    let mut document = classifier.start_document();
    let mut buffer = TextBuffer::new(SAMPLE);
    document.classify(&buffer.snapshot(), None);
    let offset = SAMPLE.find("12;").expect("the sample has a number");
    let snapshot = buffer.apply(&[TextEdit::insert(ByteOffset::new(offset), "3")]).expect("a valid edit");
    let change = TextChange { start: ByteOffset::new(offset), old_end: ByteOffset::new(offset), new_end: ByteOffset::new(offset + 1) };

    // Act
    let update = document.classify(&snapshot, Some(change));

    // Assert
    assert_eq!(malformation_of(&update, &snapshot), None);
    assert!(update.range.start <= change.start && update.range.end >= change.new_end, "{:?} covers {change:?}", update.range);
    assert!(spans_of(&update).contains(&(offset, offset + 3, "number")), "the longer number is classified: {update:?}");
}

#[test]
fn classify_when_an_edit_opens_a_block_comment_should_reclassify_the_lines_after_it() {
    // Arrange
    let text = "class Shelf\n{\n    int a;\n    int b;\n    int c;\n    int d; /* end */\n}\n";
    let classifier = TreeSitterClassifier::new(tree_sitter_c_sharp::LANGUAGE, QUERY, &CLASSIFICATIONS).expect("the query is valid");
    let mut document = classifier.start_document();
    let mut buffer = TextBuffer::new(text);
    let earlier = classification_of_each_byte(text.len(), &document.classify(&buffer.snapshot(), None));
    let offset = text.find("int a;").expect("the text has a first field") + "int a;".len();
    let snapshot = buffer.apply(&[TextEdit::insert(ByteOffset::new(offset), "/*")]).expect("a valid edit");
    let change = TextChange { start: ByteOffset::new(offset), old_end: ByteOffset::new(offset), new_end: ByteOffset::new(offset + 2) };
    let fresh = classifier.start_document().classify(&snapshot, None);
    let third_field = snapshot.to_text().find("int c;").expect("the edited text still has the third field");

    // Act
    let update = document.classify(&snapshot, Some(change));

    // Assert
    let updated = classification_after_update(&earlier, change, snapshot.length().get(), &update);
    assert_eq!(updated, classification_of_each_byte(snapshot.length().get(), &fresh), "the update gives what classifying from scratch gives");
    assert_eq!(updated.get(third_field).copied().flatten(), Some("comment"), "the field after the opened comment is now inside it");
}

#[test]
fn classify_when_a_later_call_has_no_change_should_classify_the_whole_text() {
    // Arrange
    let classifier = TreeSitterClassifier::new(tree_sitter_c_sharp::LANGUAGE, QUERY, &CLASSIFICATIONS).expect("the query is valid");
    let mut document = classifier.start_document();
    document.classify(&TextSnapshot::new("// first\nclass A { }\n", TextVersion::default()), None);
    let snapshot = TextSnapshot::new(SAMPLE, TextVersion::default().next());
    let fresh = classifier.start_document().classify(&snapshot, None);

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    assert_eq!(update, fresh);
    assert_eq!(update.range, ByteOffset::new(0)..snapshot.length());
}

#[test]
fn classify_when_a_capture_is_a_helper_should_classify_nothing_by_it() {
    // Arrange
    let text = "class Shelf\n{\n    int count;\n    string name;\n}\n";
    let query = "(variable_declaration type: (_) @_type (variable_declarator name: (identifier) @variable) (#eq? @_type \"int\"))";
    let classifier = TreeSitterClassifier::new(tree_sitter_c_sharp::LANGUAGE, query, &CLASSIFICATIONS).expect("the query is valid");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(text, TextVersion::default());
    let count = text.find("count").expect("the text has an int field");

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    assert_eq!(spans_of(&update), [(count, count + "count".len(), "variable")]);
}

#[test]
fn classify_when_a_pattern_uses_has_ancestor_should_classify_only_nodes_under_one_of_the_kinds() {
    // Arrange
    let text = "class Shelf\n{\n    int count;\n    int Size => count;\n    void Fill() { count = 1; }\n}\n";
    let query = "((identifier) @variable (#has-ancestor? @variable method_declaration property_declaration))";
    let classifier = TreeSitterClassifier::new(tree_sitter_c_sharp::LANGUAGE, query, &CLASSIFICATIONS).expect("the query is valid");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(text, TextVersion::default());
    let size = text.find("Size").expect("the text has a property");
    let count_in_property = text.find("count;\n    void").expect("the property reads the field");
    let fill = text.find("Fill").expect("the text has a method");
    let count_in_method = text.find("count = 1").expect("the method writes the field");

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let expected = [
        (size, size + "Size".len(), "variable"),
        (count_in_property, count_in_property + "count".len(), "variable"),
        (fill, fill + "Fill".len(), "variable"),
        (count_in_method, count_in_method + "count".len(), "variable"),
    ];
    assert_eq!(spans_of(&update), expected);
}

#[test]
fn classify_when_has_ancestor_names_the_kind_of_the_captured_node_should_not_count_the_node_itself() {
    // Arrange
    let text = "class Outer\n{\n    class Inner\n    {\n    }\n}\n";
    let query = "((class_declaration) @type.class (#has-ancestor? @type.class class_declaration))";
    let classifier = TreeSitterClassifier::new(tree_sitter_c_sharp::LANGUAGE, query, &CLASSIFICATIONS).expect("the query is valid");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(text, TextVersion::default());
    let inner = text.find("class Inner").expect("the text has a nested class");
    let inner_end = text.find("}\n}").expect("the nested class closes before the outer one") + 1;

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    assert_eq!(spans_of(&update), [(inner, inner_end, "type.class")]);
}

#[test]
fn classify_when_a_pattern_sets_extends_to_end_should_classify_from_its_capture_to_the_end_over_every_other_capture() {
    // Arrange
    let classifier = TreeSitterClassifier::new(tree_sitter_c_sharp::LANGUAGE, EXTENDS_TO_END_QUERY, &CLASSIFICATIONS).expect("the query is valid");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(EXTENDS_TO_END_SAMPLE, TextVersion::default());
    let first = EXTENDS_TO_END_SAMPLE.find("1;").expect("the sample has a number before the capture");
    let rest = EXTENDS_TO_END_SAMPLE.find("rest").expect("the sample has the extending capture");

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    assert_eq!(spans_of(&update), [(first, first + 1, "number"), (rest, EXTENDS_TO_END_SAMPLE.len(), "comment")]);
}

#[test]
fn classify_when_an_extends_to_end_capture_exists_should_run_each_update_to_the_end_of_the_text() {
    // Arrange
    let rust_sample = EXTENDS_TO_END_SAMPLE.replace("rest", "rust");
    let cases = [
        ("an edit before the capture", EXTENDS_TO_END_SAMPLE.to_owned(), "1;", 0, "2"),
        ("an edit after the capture", EXTENDS_TO_END_SAMPLE.to_owned(), "2;", 0, "3"),
        ("an edit that makes the capture appear", rust_sample, "ust;", 1, "e"),
    ];

    for (case, text, anchor, removed, inserted) in cases {
        let classifier = TreeSitterClassifier::new(tree_sitter_c_sharp::LANGUAGE, EXTENDS_TO_END_QUERY, &CLASSIFICATIONS).expect("the query is valid");
        let mut document = classifier.start_document();
        let mut buffer = TextBuffer::new(&text);
        let earlier = classification_of_each_byte(text.len(), &document.classify(&buffer.snapshot(), None));
        let earlier_version = buffer.version();
        let start = text.find(anchor).expect("the text has the anchor");
        let snapshot = buffer.apply(&[TextEdit::new(ByteOffset::new(start)..ByteOffset::new(start + removed), inserted)]).expect("a valid edit");
        let change = buffer.changed_since(earlier_version).expect("the earlier version is the buffer's own").expect("the edit changed the text");
        let fresh = classifier.start_document().classify(&snapshot, None);

        // Act
        let update = document.classify(&snapshot, Some(change));

        // Assert
        assert_eq!(update.range.end, snapshot.length(), "case: {case}");
        let updated = classification_after_update(&earlier, change, snapshot.length().get(), &update);
        assert_eq!(updated, classification_of_each_byte(snapshot.length().get(), &fresh), "case: {case}");
    }
}

#[test]
fn classify_when_an_extends_to_end_capture_goes_away_should_run_the_first_update_after_it_to_the_end_of_the_text() {
    // Arrange
    let classifier = TreeSitterClassifier::new(tree_sitter_c_sharp::LANGUAGE, EXTENDS_TO_END_QUERY, &CLASSIFICATIONS).expect("the query is valid");
    let mut document = classifier.start_document();
    let mut buffer = TextBuffer::new(EXTENDS_TO_END_SAMPLE);
    let earlier = classification_of_each_byte(EXTENDS_TO_END_SAMPLE.len(), &document.classify(&buffer.snapshot(), None));
    let earlier_version = buffer.version();
    let vowel = EXTENDS_TO_END_SAMPLE.find("rest").expect("the sample has the extending capture") + 1;
    let snapshot = buffer.apply(&[TextEdit::new(ByteOffset::new(vowel)..ByteOffset::new(vowel + 1), "u")]).expect("a valid edit");
    let change = buffer.changed_since(earlier_version).expect("the earlier version is the buffer's own").expect("the edit changed the text");
    let fresh = classifier.start_document().classify(&snapshot, None);

    // Act
    let update = document.classify(&snapshot, Some(change));

    // Assert
    assert_eq!(update.range.end, snapshot.length());
    let updated = classification_after_update(&earlier, change, snapshot.length().get(), &update);
    assert_eq!(updated, classification_of_each_byte(snapshot.length().get(), &fresh));
}

#[test]
fn classify_when_the_extension_adds_nothing_should_classify_as_without_an_extension() {
    // Arrange
    let without_extension = TreeSitterClassifier::new(tree_sitter_c_sharp::LANGUAGE, QUERY, &CLASSIFICATIONS).expect("the query is valid");
    let snapshot = TextSnapshot::new(SAMPLE, TextVersion::default());
    let expected = without_extension.start_document().classify(&snapshot, None);
    let whole_text = Preprocessed { parsed: vec![ByteOffset::new(0)..snapshot.length()], spans: Vec::new(), shape: Vec::new() };
    let empty_parsed_list = Preprocessed { parsed: Vec::new(), spans: Vec::new(), shape: vec!["no directives".to_owned()] };
    let cases = [("the fake's defaults", None), ("an empty parsed list", Some(empty_parsed_list)), ("one parsed range over the whole text", Some(whole_text))];

    for (case, preprocessed) in cases {
        let extension = Arc::new(FakeSyntaxExtension::default());
        if let Some(preprocessed) = preprocessed {
            extension.preprocess_as(preprocessed);
        }
        let as_extension: Arc<dyn SyntaxExtension> = extension;
        let classifier =
            TreeSitterClassifier::with_extension(tree_sitter_c_sharp::LANGUAGE, QUERY, &CLASSIFICATIONS, Some(as_extension)).expect("the query is valid");
        let mut document = classifier.start_document();

        // Act
        let update = document.classify(&snapshot, None);

        // Assert
        assert_eq!(update, expected, "case: {case}");
    }
}

#[test]
fn classify_when_the_extension_hides_lines_should_parse_the_rest_as_if_they_were_not_there() {
    // Arrange
    let text = "class Shelf\n{\n#hide /* not a comment\n    int count = 1; // note\n}\n";
    let extension = Arc::new(FakeSyntaxExtension::default());
    extension.hide_lines_starting_with("#", Classification::PREPROCESSOR_KEYWORD);
    let as_extension: Arc<dyn SyntaxExtension> = extension;
    let classifier = TreeSitterClassifier::with_extension(
        tree_sitter_c_sharp::LANGUAGE,
        "(comment) @comment\n(integer_literal) @number",
        &CLASSIFICATIONS,
        Some(as_extension),
    )
    .expect("the query is valid");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(text, TextVersion::default());
    let hidden = text.find("#hide").expect("the text has a hidden line");
    let hidden_end = text.find(" comment\n").expect("the hidden line ends with a word") + " comment".len();
    let one = text.find("1;").expect("the text has a number");
    let note = text.find("// note").expect("the text has a comment");

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let expected = [(hidden, hidden_end, "preprocessor.keyword"), (one, one + 1, "number"), (note, note + "// note".len(), "comment")];
    assert_eq!(spans_of(&update), expected);
}

#[test]
fn classify_when_the_extension_parses_nothing_should_return_only_its_own_spans() {
    // Arrange
    let text = "class Shelf { int count = 1; } // note\n";
    let extension = Arc::new(FakeSyntaxExtension::default());
    extension.preprocess_as(Preprocessed {
        parsed: vec![ByteOffset::new(0)..ByteOffset::new(0)],
        spans: vec![ClassifiedSpan { range: ByteOffset::new(0)..ByteOffset::new(text.len()), classification: Classification::INACTIVE }],
        shape: Vec::new(),
    });
    let as_extension: Arc<dyn SyntaxExtension> = extension;
    let classifier =
        TreeSitterClassifier::with_extension(tree_sitter_c_sharp::LANGUAGE, QUERY, &CLASSIFICATIONS, Some(as_extension)).expect("the query is valid");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(text, TextVersion::default());

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    assert_eq!(spans_of(&update), [(0, text.len(), "inactive")]);
}

#[test]
fn classify_when_the_extension_has_its_own_spans_should_take_them_as_they_are_without_refining_them() {
    // Arrange
    let text = "class Shelf\n{\n#hide LINK\n    int count = 1; // see LINK\n}\n";
    let extension = Arc::new(FakeSyntaxExtension::default());
    extension.hide_lines_starting_with("#", Classification::PREPROCESSOR_KEYWORD);
    extension.refine_word("LINK", Classification::LINK);
    let as_extension: Arc<dyn SyntaxExtension> = Arc::<FakeSyntaxExtension>::clone(&extension);
    let classifier = TreeSitterClassifier::with_extension(tree_sitter_c_sharp::LANGUAGE, "(comment) @comment", &CLASSIFICATIONS, Some(as_extension))
        .expect("the query is valid");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(text, TextVersion::default());
    let hidden = text.find("#hide").expect("the text has a hidden line");
    let comment = text.find("// see").expect("the text has a comment");

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let refined_ranges: Vec<(usize, usize)> = extension.refined_spans().iter().map(|(span, _)| (span.range.start.get(), span.range.end.get())).collect();
    assert_eq!(refined_ranges, [(comment, comment + "// see LINK".len())], "only the query's span is refined");
    assert!(spans_of(&update).contains(&(hidden, hidden + "#hide LINK".len(), "preprocessor.keyword")), "the extension's span is whole: {update:?}");
}

#[test]
fn classify_when_refine_splits_a_span_should_replace_the_span_with_the_refined_spans() {
    // Arrange
    let text = "class Shelf { } // see LINK here\n";
    let extension = Arc::new(FakeSyntaxExtension::default());
    extension.refine_word("LINK", Classification::LINK);
    let as_extension: Arc<dyn SyntaxExtension> = extension;
    let classifier = TreeSitterClassifier::with_extension(tree_sitter_c_sharp::LANGUAGE, "(comment) @comment", &CLASSIFICATIONS, Some(as_extension))
        .expect("the query is valid");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(text, TextVersion::default());
    let comment = text.find("// see").expect("the text has a comment");
    let link = text.find("LINK").expect("the comment has a link");
    let comment_end = text.find('\n').expect("the comment ends the line");

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    assert_eq!(spans_of(&update), [(comment, link, "comment"), (link, link + "LINK".len(), "link"), (link + "LINK".len(), comment_end, "comment")]);
}

#[test]
fn classify_when_refine_adds_nothing_should_drop_the_span() {
    // Arrange
    let text = "class Shelf { int count = 12; } // note\n";
    let extension = Arc::new(FakeSyntaxExtension::default());
    extension.drop_spans_classified_as(Classification::COMMENT);
    let as_extension: Arc<dyn SyntaxExtension> = extension;
    let classifier = TreeSitterClassifier::with_extension(
        tree_sitter_c_sharp::LANGUAGE,
        "(comment) @comment\n(integer_literal) @number",
        &CLASSIFICATIONS,
        Some(as_extension),
    )
    .expect("the query is valid");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(text, TextVersion::default());
    let number = text.find("12").expect("the text has a number");

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    assert_eq!(spans_of(&update), [(number, number + 2, "number")]);
}

#[test]
fn classify_when_the_query_gives_spans_should_pass_each_to_refine_with_its_text() {
    // Arrange
    let text = "class Shelf { int count = 12; } // note\n";
    let extension = Arc::new(FakeSyntaxExtension::default());
    let as_extension: Arc<dyn SyntaxExtension> = Arc::<FakeSyntaxExtension>::clone(&extension);
    let classifier = TreeSitterClassifier::with_extension(
        tree_sitter_c_sharp::LANGUAGE,
        "(comment) @comment\n(integer_literal) @number",
        &CLASSIFICATIONS,
        Some(as_extension),
    )
    .expect("the query is valid");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(text, TextVersion::default());
    let number = text.find("12").expect("the text has a number");
    let note = text.find("// note").expect("the text has a comment");

    // Act
    document.classify(&snapshot, None);

    // Assert
    let mut refined: Vec<(usize, usize, &'static str, String)> = extension
        .refined_spans()
        .into_iter()
        .map(|(span, span_text)| (span.range.start.get(), span.range.end.get(), span.classification.name(), span_text))
        .collect();
    refined.sort();
    assert_eq!(refined, [(number, number + 2, "number", "12".to_owned()), (note, note + "// note".len(), "comment", "// note".to_owned())]);
}

#[test]
fn classify_when_the_parser_skips_words_should_classify_them_as_the_extension_says() {
    // Arrange
    let text = "class A { int count = 1 beta gamma; }\n";
    let extension = Arc::new(FakeSyntaxExtension::default());
    extension.classify_skipped_word_as("beta", Classification::KEYWORD);
    let as_extension: Arc<dyn SyntaxExtension> = extension;
    let classifier = TreeSitterClassifier::with_extension(tree_sitter_c_sharp::LANGUAGE, "(integer_literal) @number", &CLASSIFICATIONS, Some(as_extension))
        .expect("the query is valid");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(text, TextVersion::default());
    let one = text.find("1 beta").expect("the text has a number");
    let beta = text.find("beta").expect("the text has a skipped word");

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    assert_eq!(spans_of(&update), [(one, one + 1, "number"), (beta, beta + "beta".len(), "keyword")]);
}

#[test]
fn classify_when_the_parser_skips_words_should_pass_each_skipped_word_to_the_extension() {
    // Arrange
    let extension = Arc::new(FakeSyntaxExtension::default());
    let as_extension: Arc<dyn SyntaxExtension> = Arc::<FakeSyntaxExtension>::clone(&extension);
    let classifier = TreeSitterClassifier::with_extension(tree_sitter_c_sharp::LANGUAGE, "(integer_literal) @number", &CLASSIFICATIONS, Some(as_extension))
        .expect("the query is valid");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new("class A { int count = 1 beta gamma; }\n", TextVersion::default());

    // Act
    document.classify(&snapshot, None);

    // Assert
    let mut skipped_words = extension.skipped_words();
    skipped_words.sort();
    assert_eq!(skipped_words, ["beta", "gamma"]);
}

#[test]
fn classify_when_an_error_node_has_children_should_pass_only_the_words_outside_them_to_the_extension() {
    // Arrange
    let extension = Arc::new(FakeSyntaxExtension::default());
    let as_extension: Arc<dyn SyntaxExtension> = Arc::<FakeSyntaxExtension>::clone(&extension);
    let classifier = TreeSitterClassifier::with_extension(tree_sitter_c_sharp::LANGUAGE, "(integer_literal) @number", &CLASSIFICATIONS, Some(as_extension))
        .expect("the query is valid");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new("class A\n{\n    string s = \"never closed\n    int count = 1;\n}\n", TextVersion::default());

    // Act
    document.classify(&snapshot, None);

    // Assert
    assert_eq!(extension.skipped_words(), ["int"]);
}

#[test]
fn classify_when_a_capture_covers_a_skipped_word_should_classify_it_by_the_capture() {
    // Arrange
    let text = "class A { int count = 1 beta gamma; }\n";
    let extension = Arc::new(FakeSyntaxExtension::default());
    extension.classify_skipped_word_as("beta", Classification::KEYWORD);
    let as_extension: Arc<dyn SyntaxExtension> = extension;
    let classifier = TreeSitterClassifier::with_extension(tree_sitter_c_sharp::LANGUAGE, "(ERROR) @comment", &CLASSIFICATIONS, Some(as_extension))
        .expect("the query is valid");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(text, TextVersion::default());
    let beta = text.find("beta").expect("the text has a skipped word");

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    assert_eq!(spans_of(&update), [(beta, beta + "beta gamma".len(), "comment")]);
}

#[test]
fn classify_when_the_edits_keep_the_extensions_shape_should_give_what_classifying_from_scratch_gives() {
    // Arrange
    let cases: [(&str, &[AnchoredEdit]); 3] = [
        ("a digit typed into a number", &[("1;", 0, "2")]),
        ("a comment deleted", &[("// note */", "// note */".len(), "")]),
        ("two edits far apart", &[("count", 0, "the"), ("\"oak\"", 1, "")]),
    ];

    for (case, edits) in cases {
        let extension = Arc::new(FakeSyntaxExtension::default());
        extension.hide_lines_starting_with("#", Classification::PREPROCESSOR_KEYWORD);
        let as_extension: Arc<dyn SyntaxExtension> = extension;
        let classifier =
            TreeSitterClassifier::with_extension(tree_sitter_c_sharp::LANGUAGE, QUERY, &CLASSIFICATIONS, Some(as_extension)).expect("the query is valid");
        let mut document = classifier.start_document();
        let mut buffer = TextBuffer::new(HIDING_SAMPLE);
        let earlier = classification_of_each_byte(HIDING_SAMPLE.len(), &document.classify(&buffer.snapshot(), None));
        let earlier_version = buffer.version();
        for (anchor, removed, inserted) in edits {
            let start = buffer.snapshot().to_text().find(anchor).expect("the text has the anchor");
            buffer.apply(&[TextEdit::new(ByteOffset::new(start)..ByteOffset::new(start + removed), *inserted)]).expect("a valid edit");
        }
        let snapshot = buffer.snapshot();
        let change = buffer.changed_since(earlier_version).expect("the earlier version is the buffer's own").expect("the edits changed the text");
        let fresh = classifier.start_document().classify(&snapshot, None);

        // Act
        let update = document.classify(&snapshot, Some(change));

        // Assert
        assert_eq!(malformation_of(&update, &snapshot), None, "case: {case}");
        let updated = classification_after_update(&earlier, change, snapshot.length().get(), &update);
        assert_eq!(updated, classification_of_each_byte(snapshot.length().get(), &fresh), "case: {case}, text: {:?}", snapshot.to_text());
    }
}

#[test]
fn classify_when_the_edits_change_the_extensions_shape_should_give_what_classifying_from_scratch_gives() {
    // Arrange
    let cases: [(&str, &[AnchoredEdit]); 4] = [
        ("a new hidden line", &[("    string", 0, "#region shelf\n")]),
        ("a hidden line's text changed", &[("#endif", "#endif".len(), "#endif // end")]),
        ("a hidden line no longer hidden", &[("#/*", 1, "")]),
        ("a parsed line now hidden", &[("    int count", 0, "#")]),
    ];

    for (case, edits) in cases {
        let extension = Arc::new(FakeSyntaxExtension::default());
        extension.hide_lines_starting_with("#", Classification::PREPROCESSOR_KEYWORD);
        let as_extension: Arc<dyn SyntaxExtension> = extension;
        let classifier =
            TreeSitterClassifier::with_extension(tree_sitter_c_sharp::LANGUAGE, QUERY, &CLASSIFICATIONS, Some(as_extension)).expect("the query is valid");
        let mut document = classifier.start_document();
        let mut buffer = TextBuffer::new(HIDING_SAMPLE);
        let earlier = classification_of_each_byte(HIDING_SAMPLE.len(), &document.classify(&buffer.snapshot(), None));
        let earlier_version = buffer.version();
        for (anchor, removed, inserted) in edits {
            let start = buffer.snapshot().to_text().find(anchor).expect("the text has the anchor");
            buffer.apply(&[TextEdit::new(ByteOffset::new(start)..ByteOffset::new(start + removed), *inserted)]).expect("a valid edit");
        }
        let snapshot = buffer.snapshot();
        let change = buffer.changed_since(earlier_version).expect("the earlier version is the buffer's own").expect("the edits changed the text");
        let fresh = classifier.start_document().classify(&snapshot, None);

        // Act
        let update = document.classify(&snapshot, Some(change));

        // Assert
        assert_eq!(malformation_of(&update, &snapshot), None, "case: {case}");
        let updated = classification_after_update(&earlier, change, snapshot.length().get(), &update);
        assert_eq!(updated, classification_of_each_byte(snapshot.length().get(), &fresh), "case: {case}, text: {:?}", snapshot.to_text());
    }
}

/// Returns a strategy for edits of a text, applied one after the other: each is a seed for where it starts, how many
/// bytes it removes, and the text it inserts. The test snaps the seeds into the text each edit applies to, so every
/// generated case is valid.
fn edits() -> impl Strategy<Value = Vec<(usize, usize, &'static str)>> {
    collection::vec((0..=4_096_usize, 0..=6_usize, sample::select(INSERTIONS.as_slice())), 1..=8)
}

proptest! {
    #[test]
    fn classify_when_edits_follow_each_other_should_give_what_classifying_from_scratch_gives(edits in edits()) {
        // Arrange
        let classifier = TreeSitterClassifier::new(tree_sitter_c_sharp::LANGUAGE, QUERY, &CLASSIFICATIONS).expect("the query is valid");
        let mut document = classifier.start_document();
        let mut buffer = TextBuffer::new(SAMPLE);
        let mut classified = classification_of_each_byte(SAMPLE.len(), &document.classify(&buffer.snapshot(), None));

        for (position_seed, removed, inserted) in edits {
            let length = buffer.snapshot().length().get();
            let start = position_seed % (length + 1);
            let end = (start + removed).min(length);
            let snapshot = buffer.apply(&[TextEdit::new(ByteOffset::new(start)..ByteOffset::new(end), inserted)]).expect("the sample and the insertions are ASCII");
            let change = TextChange { start: ByteOffset::new(start), old_end: ByteOffset::new(end), new_end: ByteOffset::new(start + inserted.len()) };
            let fresh = classifier.start_document().classify(&snapshot, None);

            // Act
            let update = document.classify(&snapshot, Some(change));

            // Assert
            prop_assert_eq!(malformation_of(&update, &snapshot), None);
            prop_assert!(update.range.start <= change.start && update.range.end >= change.new_end, "{:?} does not cover {:?}", update.range, change);
            classified = classification_after_update(&classified, change, snapshot.length().get(), &update);
            prop_assert_eq!(&classified, &classification_of_each_byte(snapshot.length().get(), &fresh), "text: {:?}", snapshot.to_text());
        }
    }
}
