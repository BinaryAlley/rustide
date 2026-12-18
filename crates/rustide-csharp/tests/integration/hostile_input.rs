//! Hostile-input tests for [`rustide_csharp::CSharpClassifier`] and [`rustide_csharp::CSharpLanguageService`]: C# texts, edits and host answers
//! that no well-behaved caller or host produces.

use std::{
    env,
    task::{Context, Waker},
};

use rustide_csharp::{CSharpClassifier, CSharpLanguageService};
use rustide_host_protocol::{
    CompletionCommitOutcome, CompletionCommitResponse, CompletionOutcome, CompletionResponse, DocumentChange, MessageFromHost, MessageToHost, Utf16Offset,
};
use rustide_language::{CompletionCommit, CompletionItemId, CompletionList, CompletionTrigger, LanguageService};
use rustide_syntax::{ClassificationUpdate, Classifier};
use rustide_text::{ByteOffset, TextBuffer, TextEdit, TextSnapshot, TextVersion};
use rustide_workspace::fixtures::FakeLanguageHost;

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

/// Returns why `list` is not well formed for `snapshot`, or `None` when it is: made for that version, its span ordered,
/// inside the text and on character boundaries.
fn list_malformation_of(list: &CompletionList, snapshot: &TextSnapshot) -> Option<String> {
    if list.version != snapshot.version() {
        return Some(format!("version {:?} is not the version asked about, {:?}", list.version, snapshot.version()));
    }
    if list.span.start > list.span.end || list.span.end > snapshot.length() {
        return Some(format!("span {:?} is not inside the text of {} bytes", list.span, snapshot.length()));
    }
    if !snapshot.is_character_boundary(list.span.start) || !snapshot.is_character_boundary(list.span.end) {
        return Some(format!("span {:?} is not on character boundaries", list.span));
    }
    None
}

/// Returns why `commit` is not well formed for `snapshot`, or `None` when it is: made for that version, its edits in order,
/// not overlapping, inside the text and on character boundaries, and its caret on a character boundary of the edited text.
fn commit_malformation_of(commit: &CompletionCommit, snapshot: &TextSnapshot) -> Option<String> {
    if commit.version != snapshot.version() {
        return Some(format!("version {:?} is not the version asked about, {:?}", commit.version, snapshot.version()));
    }
    let mut edited_text = String::new();
    let mut copied_until = ByteOffset::new(0);
    for edit in &commit.edits {
        if edit.range.start < copied_until || edit.range.start > edit.range.end || edit.range.end > snapshot.length() {
            return Some(format!("edit {edit:?} is out of order, overlapping, inverted or outside the text of {} bytes", snapshot.length()));
        }
        if !snapshot.is_character_boundary(edit.range.start) || !snapshot.is_character_boundary(edit.range.end) {
            return Some(format!("edit {edit:?} is not on character boundaries"));
        }
        let Ok(kept) = snapshot.text_in(copied_until..edit.range.start) else { return Some(format!("the text before edit {edit:?} cannot be read")) };
        edited_text.push_str(&kept);
        edited_text.push_str(&edit.text);
        copied_until = edit.range.end;
    }
    let Ok(rest) = snapshot.text_in(copied_until..snapshot.length()) else { return Some("the text after the last edit cannot be read".to_owned()) };
    edited_text.push_str(&rest);
    match commit.caret {
        Some(caret) if !edited_text.is_char_boundary(caret.get()) => Some(format!("caret {caret:?} is not on a character boundary of {edited_text:?}")),
        Some(_) | None => None,
    }
}

#[test]
fn complete_when_host_answers_with_offsets_that_do_not_fit_the_text_should_return_a_well_formed_list_or_an_error() {
    // Arrange
    let path = env::temp_dir().join("Hostile.cs");
    let cases = [
        ("an end past the text", 0, u32::MAX),
        ("a start and an end at the largest offset", u32::MAX, u32::MAX),
        ("a start after the end", 3, 1),
        ("a start inside a surrogate pair", 2, 3),
        ("an end inside a surrogate pair", 0, 2),
    ];

    for (case, start, end) in cases {
        let fake_host = FakeLanguageHost::default();
        let service = CSharpLanguageService::new(fake_host.client());
        let snapshot = TextSnapshot::new("a\u{1d11e}b", TextVersion::new(3));
        let mut document = service.open_document(&path, &snapshot);
        let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
        host.send_ready().expect("the client reads the host's messages");
        let mut completion = document.complete(&snapshot, snapshot.length(), CompletionTrigger::Invoked);
        assert!(completion.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "case: {case}: the host has not answered yet");
        let Some(MessageToHost::CompletionRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::CompletionRequest(_))) else {
            panic!("case: {case}: the document asks the host for the list");
        };
        let entries = Vec::new();
        let outcome = CompletionOutcome::Completed { start: Utf16Offset::new(start), end: Utf16Offset::new(end), entries, is_suggestion_mode_required: false };
        host.send(&MessageFromHost::CompletionResponse(CompletionResponse { request_id: request.request_id, outcome }))
            .expect("the client reads the host's messages");

        // Act
        let result = fake_host.wait_for(completion);

        // Assert
        let result = result.expect("the answer arrives");
        if let Ok(Some(list)) = &result {
            assert_eq!(list_malformation_of(list, &snapshot), None, "case: {case}");
        }
    }
}

#[test]
fn commit_completion_when_host_answers_with_edits_that_do_not_fit_the_text_should_return_well_formed_edits_or_an_error() {
    // Arrange
    let path = env::temp_dir().join("Hostile.cs");
    let change = |start: u32, end: u32| DocumentChange { start: Utf16Offset::new(start), end: Utf16Offset::new(end), text: "x\u{e9}\u{1d11e}".to_owned() };
    let cases = [
        ("an edit past the text", vec![change(0, u32::MAX)], None),
        ("an inverted edit", vec![change(3, 1)], None),
        ("an edit starting inside a surrogate pair", vec![change(2, 3)], None),
        ("overlapping edits", vec![change(0, 3), change(1, 4)], None),
        ("edits out of order", vec![change(3, 4), change(0, 1)], None),
        ("a caret past the edited text", Vec::new(), Some(u32::MAX)),
        ("a caret inside a surrogate pair of the edited text", Vec::new(), Some(2)),
    ];

    for (case, edits, caret) in cases {
        let fake_host = FakeLanguageHost::default();
        let service = CSharpLanguageService::new(fake_host.client());
        let snapshot = TextSnapshot::new("a\u{1d11e}b", TextVersion::new(3));
        let mut document = service.open_document(&path, &snapshot);
        let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
        host.send_ready().expect("the client reads the host's messages");
        let mut commit = document.commit_completion(&snapshot, CompletionItemId::new(1), None);
        assert!(commit.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "case: {case}: the host has not answered yet");
        let Some(MessageToHost::CompletionCommitRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::CompletionCommitRequest(_)))
        else {
            panic!("case: {case}: the document asks the host for the edits");
        };
        let outcome = CompletionCommitOutcome::Committed { edits, caret: caret.map(Utf16Offset::new) };
        host.send(&MessageFromHost::CompletionCommitResponse(CompletionCommitResponse { request_id: request.request_id, outcome }))
            .expect("the client reads the host's messages");

        // Act
        let result = fake_host.wait_for(commit);

        // Assert
        let result = result.expect("the answer arrives");
        if let Ok(committed) = &result {
            assert_eq!(commit_malformation_of(committed, &snapshot), None, "case: {case}");
        }
    }
}
