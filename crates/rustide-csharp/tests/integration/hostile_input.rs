//! Hostile-input tests for [`rustide_csharp::CSharpClassifier`]: C# texts and edits that no well-behaved caller produces.

use rustide_csharp::CSharpClassifier;
use rustide_syntax::{ClassificationUpdate, Classifier};
use rustide_text::{ByteOffset, TextBuffer, TextEdit, TextSnapshot, TextVersion};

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
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let cases = [
        ("an empty text", String::new()),
        ("NUL characters in code, a comment, a string and a directive", "class A\0 { string s = \"a\0b\"; } // a\0b\n#if X\0\nint x;\n#endif\n".to_owned()),
        ("directives without the `#if` they close", "#endif\n#else\nclass A { }\n#elif B\n#endregion\n".to_owned()),
        ("an `#if` without its `#endif`", "#if FEATURE\nclass A { int count = 1; }\n".to_owned()),
        ("an `#else` after an `#else`", "#if A\nint x;\n#else\nint y;\n#else\nint z;\n#endif\n".to_owned()),
        ("an `#elif` after an `#else`", "#if A\nint x;\n#else\nint y;\n#elif B\nint z;\n#endif\n".to_owned()),
        ("a condition that does not parse", "#if (A && || !\nclass A { }\n#elif )(\n#endif\n".to_owned()),
        ("directives without their arguments", "#define\n#undef\n#if\n#elif\n#region\n#pragma\n#nullable\n#endif\n".to_owned()),
        ("a directive in the middle of a line", "class A { #if B\n int x; #endif }\n".to_owned()),
        ("`#if` nested 1,000 deep and closed", format!("{}int x;\n{}", "#if A\n".repeat(1_000), "#endif\n".repeat(1_000))),
        ("`#if` nested 1,000 deep and never closed", format!("{}int x;\n", "#if !A\n".repeat(1_000))),
        ("generics nested 1,000 deep", format!("class A {{ {}int{} field; }}\n", "List<".repeat(1_000), ">".repeat(1_000))),
        ("unclosed generics 1,000 deep", format!("class A {{ {}int field; }}\n", "List<".repeat(1_000))),
        (
            "characters of two, three and four bytes",
            "// \u{e9}\u{4e2d}\u{1d11e} https://\u{4f8b}.jp/\u{30d1}\u{30b9}\nclass \u{e9}t\u{e9} { string s = \"\u{1f980}\\t\u{e9}\"; }\n".to_owned(),
        ),
        ("combining characters in a name", "class Cafe\u{301} { int cafe\u{301} = 1; }\n".to_owned()),
        ("a byte-order mark", "\u{feff}#define A\nclass A { int count = 1; }\n".to_owned()),
        ("CRLF line endings with directives", "#define A\r\n#if A\r\nint x;\r\n#else\r\nint y;\r\n#endif\r\n".to_owned()),
        ("CR-only line endings with directives", "#define A\r#if A\rint x;\r#else\rint y;\r#endif\r".to_owned()),
        ("an unterminated raw string", "class A { string s = \"\"\"\n text\n".to_owned()),
        ("an unterminated interpolation hole", "class A { string s = $\"{count + \n int x = 1; }\n".to_owned()),
        ("an unterminated block comment holding a directive", "/* open\n#if A\nint x;\n".to_owned()),
        ("broken documentation comment markup", "/// <summary <![CDATA[ <!-- \"\n/// </ = \"unclosed &amp\n/// <see cref=\"\nclass A { }\n".to_owned()),
        ("a web address prefix with no address", "// https://\nstring s = \"http://\";\n".to_owned()),
        ("one line of 1 MB of code", format!("class A {{ void M() {{ {} }} }}\n", "int a = 1; ".repeat(100_000))),
        ("one line of 1 MB in a string", format!("class A {{ string s = \"{}\"; }}\n", "xy\\t".repeat(1 << 18))),
        ("a web address of 1 MB in a comment", format!("// https://{}\nclass A {{ }}\n", "a".repeat(1 << 20))),
    ];

    for (case, text) in cases {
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
fn classify_when_edits_open_and_break_directives_should_return_well_formed_updates() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let mut buffer = TextBuffer::new("#define A\nclass Shelf\n{\n#if A\n    int count = 1;\n#endif\n    string name = \"oak\";\n}\n");
    document.classify(&buffer.snapshot(), None);
    let edits = [
        ("an `#if` without `#endif` at the start", TextEdit::insert(ByteOffset::new(0), "#if B\n")),
        ("the `#define` taken away", TextEdit::delete(ByteOffset::new(6)..ByteOffset::new(16))),
        ("an unterminated string", TextEdit::insert(ByteOffset::new(20), "\"")),
        ("an unterminated block comment", TextEdit::insert(ByteOffset::new(30), "/*")),
        ("NUL characters", TextEdit::insert(ByteOffset::new(12), "\0\0")),
        ("a four-byte character", TextEdit::insert(ByteOffset::new(14), "\u{1d11e}")),
        ("everything deleted", TextEdit::delete(ByteOffset::new(0)..ByteOffset::new(40))),
    ];

    for (case, edit) in edits {
        let before = buffer.snapshot();
        let length = before.length();
        let edit = TextEdit::new(edit.range.start.min(length)..edit.range.end.min(length), edit.text);
        let edited = buffer.apply(&[edit]).expect("the edit is clamped to the text and its ASCII characters");
        let change = buffer.changed_since(before.version()).expect("the version is the buffer's own");

        // Act
        let update = document.classify(&edited, change);

        // Assert
        assert_eq!(malformation_of(&update, &edited), None, "case: {case}");
    }
}
