//! Unit tests for [`CSharpSemanticClassifier`].

use std::{
    env,
    task::{Context, Waker},
};

use rustide_host_protocol::{
    CancelRequestNotification, ClassifiedRange, ClassifyOutcome, ClassifyRequest, ClassifyResponse, DocumentChange, DocumentChangedNotification,
    DocumentClosedNotification, DocumentOpenedNotification, MessageFromHost, MessageToHost, Utf16Offset,
};
use rustide_syntax::{Classification, ClassifiedSpan, SemanticClassifier, SemanticError};
use rustide_text::{ByteOffset, TextBuffer, TextChange, TextEdit, TextSnapshot, TextVersion};
use rustide_workspace::fixtures::FakeLanguageHost;

use crate::CSharpSemanticClassifier;

#[test]
fn open_document_when_called_should_send_the_text_and_its_version_to_the_host() {
    // Arrange
    let path = env::temp_dir().join("Shelf.cs");
    let cases = [("C# text", "class Shelf { }\n"), ("an empty text", ""), ("text with multi-byte characters", "// é𝄞\nclass A { }")];

    for (case, text) in cases {
        let fake_host = FakeLanguageHost::default();
        let classifier = CSharpSemanticClassifier::new(fake_host.client());
        let snapshot = TextSnapshot::new(text, TextVersion::new(3));

        // Act
        let _document = classifier.open_document(&path, &snapshot);

        // Assert
        let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
        host.send_ready().expect("the client reads the host's messages");
        let message = host.receive();
        assert_eq!(
            message,
            Some(MessageToHost::DocumentOpenedNotification(DocumentOpenedNotification {
                path: path.to_string_lossy().into_owned(),
                version: 3,
                text: text.to_owned()
            })),
            "case: {case}"
        );
    }
}

/// Covers SYNTAX-004.
#[test]
fn update_when_change_follows_multi_byte_characters_should_send_its_utf16_range_in_the_previous_text() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let classifier = CSharpSemanticClassifier::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let mut document = classifier.open_document(&path, &TextSnapshot::new("// é𝄞\nclass A { }", TextVersion::new(1)));
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    host.receive().expect("the classifier opens the document");
    let changed = TextSnapshot::new("// é𝄞\nclass Bé { }", TextVersion::new(2));

    // Act
    document.update(&changed, Some(TextChange { start: ByteOffset::new(16), old_end: ByteOffset::new(17), new_end: ByteOffset::new(19) }));

    // Assert
    let message = host.receive();
    assert_eq!(
        message,
        Some(MessageToHost::DocumentChangedNotification(DocumentChangedNotification {
            path: path.to_string_lossy().into_owned(),
            version: 2,
            changes: vec![DocumentChange { start: Utf16Offset::new(13), end: Utf16Offset::new(14), text: "Bé".to_owned() }],
        }))
    );
}

/// Covers SYNTAX-004.
#[test]
fn update_when_change_inserts_at_offset_zero_should_send_an_empty_range_at_the_start() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let classifier = CSharpSemanticClassifier::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let mut document = classifier.open_document(&path, &TextSnapshot::new("class A { }", TextVersion::new(1)));
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    host.receive().expect("the classifier opens the document");
    let changed = TextSnapshot::new("// é\nclass A { }", TextVersion::new(2));

    // Act
    document.update(&changed, Some(TextChange { start: ByteOffset::new(0), old_end: ByteOffset::new(0), new_end: ByteOffset::new(6) }));

    // Assert
    let message = host.receive();
    assert_eq!(
        message,
        Some(MessageToHost::DocumentChangedNotification(DocumentChangedNotification {
            path: path.to_string_lossy().into_owned(),
            version: 2,
            changes: vec![DocumentChange { start: Utf16Offset::new(0), end: Utf16Offset::new(0), text: "// é\n".to_owned() }],
        }))
    );
}

/// Covers SYNTAX-004.
#[test]
fn update_when_document_was_empty_should_send_the_inserted_text() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let classifier = CSharpSemanticClassifier::new(fake_host.client());
    let path = env::temp_dir().join("Empty.cs");
    let mut document = classifier.open_document(&path, &TextSnapshot::new("", TextVersion::new(1)));
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    host.receive().expect("the classifier opens the document");

    // Act
    document.update(
        &TextSnapshot::new("é𝄞", TextVersion::new(2)),
        Some(TextChange { start: ByteOffset::new(0), old_end: ByteOffset::new(0), new_end: ByteOffset::new(6) }),
    );

    // Assert
    host.receive().expect("the classifier sends the change");
    assert_eq!(host.mirrored_document(&path.to_string_lossy()), Some((2, "é𝄞".to_owned())));
}

/// Covers SYNTAX-004.
#[test]
fn update_when_change_deletes_up_to_the_end_should_send_a_range_that_ends_at_the_previous_texts_end() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let classifier = CSharpSemanticClassifier::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let mut document = classifier.open_document(&path, &TextSnapshot::new("a𝄞b", TextVersion::new(1)));
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    host.receive().expect("the classifier opens the document");

    // Act
    document.update(
        &TextSnapshot::new("a", TextVersion::new(2)),
        Some(TextChange { start: ByteOffset::new(1), old_end: ByteOffset::new(6), new_end: ByteOffset::new(1) }),
    );

    // Assert
    let message = host.receive();
    assert_eq!(
        message,
        Some(MessageToHost::DocumentChangedNotification(DocumentChangedNotification {
            path: path.to_string_lossy().into_owned(),
            version: 2,
            changes: vec![DocumentChange { start: Utf16Offset::new(1), end: Utf16Offset::new(4), text: String::new() }],
        }))
    );
}

/// Covers SYNTAX-004.
#[test]
fn update_when_one_version_holds_several_edits_should_bring_the_host_to_the_new_text() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let classifier = CSharpSemanticClassifier::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let mut buffer = TextBuffer::new("é class A { int 𝄞; }");
    let mut document = classifier.open_document(&path, &buffer.snapshot());
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    host.receive().expect("the classifier opens the document");
    let opened_version = buffer.version();
    let changed = buffer
        .apply(&[
            TextEdit::delete(ByteOffset::new(0)..ByteOffset::new(2)),
            TextEdit::new(ByteOffset::new(9)..ByteOffset::new(10), "Bü"),
            TextEdit::insert(ByteOffset::new(21), "x"),
        ])
        .expect("the edits are in order and on character boundaries");
    let change = buffer.changed_since(opened_version).expect("the opened version is not newer than the buffer");

    // Act
    document.update(&changed, change);

    // Assert
    host.receive().expect("the classifier sends the change");
    assert_eq!(host.mirrored_document(&path.to_string_lossy()), Some((changed.version().get(), " class Bü { int 𝄞x; }".to_owned())));
}

/// Covers SYNTAX-004.
#[test]
fn update_when_change_is_unknown_should_bring_the_host_to_the_new_text() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let classifier = CSharpSemanticClassifier::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let mut document = classifier.open_document(&path, &TextSnapshot::new("class A { }", TextVersion::new(1)));
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    host.receive().expect("the classifier opens the document");

    // Act
    document.update(&TextSnapshot::new("struct 𝄞 { }", TextVersion::new(2)), None);

    // Assert
    host.receive().expect("the classifier sends the new text");
    assert_eq!(host.mirrored_document(&path.to_string_lossy()), Some((2, "struct 𝄞 { }".to_owned())));
}

/// Covers SYNTAX-004.
#[test]
fn update_when_called_for_successive_versions_should_send_each_relative_to_the_one_before() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let classifier = CSharpSemanticClassifier::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let mut document = classifier.open_document(&path, &TextSnapshot::new("ab", TextVersion::new(1)));
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    host.receive().expect("the classifier opens the document");
    document.update(
        &TextSnapshot::new("a𝄞b", TextVersion::new(2)),
        Some(TextChange { start: ByteOffset::new(1), old_end: ByteOffset::new(1), new_end: ByteOffset::new(5) }),
    );

    // Act
    document.update(
        &TextSnapshot::new("a𝄞bé", TextVersion::new(3)),
        Some(TextChange { start: ByteOffset::new(6), old_end: ByteOffset::new(6), new_end: ByteOffset::new(8) }),
    );

    // Assert
    host.receive_until(|message| matches!(message, MessageToHost::DocumentChangedNotification(changed) if changed.version == 3))
        .expect("the classifier sends both changes");
    assert_eq!(host.mirrored_document(&path.to_string_lossy()), Some((3, "a𝄞bé".to_owned())));
}

#[test]
fn drop_when_document_is_dropped_should_tell_the_host_it_was_closed() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let classifier = CSharpSemanticClassifier::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let document = classifier.open_document(&path, &TextSnapshot::new("class A { }", TextVersion::new(1)));
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    host.receive().expect("the classifier opens the document");

    // Act
    drop(document);

    // Assert
    let message = host.receive();
    assert_eq!(message, Some(MessageToHost::DocumentClosedNotification(DocumentClosedNotification { path: path.to_string_lossy().into_owned() })));
}

#[test]
fn classify_when_called_should_ask_the_host_about_the_utf16_range_of_that_version() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let classifier = CSharpSemanticClassifier::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("// é𝄞\nclass Shelf { }", TextVersion::new(4));
    let mut document = classifier.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    host.receive().expect("the classifier opens the document");

    // Act
    let mut classification = document.classify(&snapshot, ByteOffset::new(10)..ByteOffset::new(25));

    // Assert
    assert!(classification.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let message = host.receive();
    assert!(
        matches!(&message, Some(MessageToHost::ClassifyRequest(ClassifyRequest { path: request_path, version: 4, start, end, .. }))
            if *request_path == path.to_string_lossy() && *start == Utf16Offset::new(7) && *end == Utf16Offset::new(22)),
        "received: {message:?}"
    );
}

/// Covers SYNTAX-004.
#[test]
fn classify_when_called_after_an_update_should_ask_about_the_updated_version() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let classifier = CSharpSemanticClassifier::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let mut document = classifier.open_document(&path, &TextSnapshot::new("class A { }", TextVersion::new(1)));
    let updated = TextSnapshot::new("class AB { }", TextVersion::new(2));
    document.update(&updated, Some(TextChange { start: ByteOffset::new(7), old_end: ByteOffset::new(7), new_end: ByteOffset::new(8) }));
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");

    // Act
    let mut classification = document.classify(&updated, ByteOffset::new(0)..updated.length());

    // Assert
    assert!(classification.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let message = host.receive_until(|message| matches!(message, MessageToHost::ClassifyRequest(_)));
    assert!(
        matches!(&message, Some(MessageToHost::ClassifyRequest(ClassifyRequest { version: 2, start, end, .. }))
            if *start == Utf16Offset::new(0) && *end == Utf16Offset::new(12)),
        "received: {message:?}"
    );
}

/// Covers SYNTAX-003.
#[test]
fn classify_when_host_classifies_should_return_byte_ranges_of_that_version_with_their_classifications() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let classifier = CSharpSemanticClassifier::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("// é𝄞\nclass Shelf { }", TextVersion::new(1));
    let mut document = classifier.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let requested = ByteOffset::new(0)..snapshot.length();
    let mut classification = document.classify(&snapshot, requested.clone());
    assert!(classification.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::ClassifyRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::ClassifyRequest(_))) else {
        panic!("the classifier asks the host to classify");
    };
    let ranges = vec![
        ClassifiedRange { start: Utf16Offset::new(3), length: 3, classification: "comment".to_owned() },
        ClassifiedRange { start: Utf16Offset::new(7), length: 5, classification: "keyword".to_owned() },
        ClassifiedRange { start: Utf16Offset::new(13), length: 5, classification: "type.class".to_owned() },
    ];
    host.send(&MessageFromHost::ClassifyResponse(ClassifyResponse { request_id: request.request_id, outcome: ClassifyOutcome::Classified { ranges } }))
        .expect("the client reads the host's messages");

    // Act
    let result = fake_host.wait_for(classification);

    // Assert
    let update = result.expect("the classification arrives").expect("the host classified the range");
    assert!(update.range.start <= requested.start && update.range.end >= requested.end, "the update covers the request: {update:?}");
    assert_eq!(
        update.spans,
        [
            ClassifiedSpan { range: ByteOffset::new(3)..ByteOffset::new(9), classification: Classification::COMMENT },
            ClassifiedSpan { range: ByteOffset::new(10)..ByteOffset::new(15), classification: Classification::KEYWORD },
            ClassifiedSpan { range: ByteOffset::new(16)..ByteOffset::new(21), classification: Classification::TYPE_CLASS },
        ]
    );
}

/// Covers SYNTAX-006.
#[test]
fn classify_when_a_classification_name_is_unknown_should_drop_its_range() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let classifier = CSharpSemanticClassifier::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("class Shelf { }", TextVersion::new(1));
    let mut document = classifier.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut classification = document.classify(&snapshot, ByteOffset::new(0)..snapshot.length());
    assert!(classification.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::ClassifyRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::ClassifyRequest(_))) else {
        panic!("the classifier asks the host to classify");
    };
    let ranges = vec![
        ClassifiedRange { start: Utf16Offset::new(0), length: 5, classification: "keyword".to_owned() },
        ClassifiedRange { start: Utf16Offset::new(6), length: 5, classification: "no.such.kind".to_owned() },
    ];
    host.send(&MessageFromHost::ClassifyResponse(ClassifyResponse { request_id: request.request_id, outcome: ClassifyOutcome::Classified { ranges } }))
        .expect("the client reads the host's messages");

    // Act
    let result = fake_host.wait_for(classification);

    // Assert
    let update = result.expect("the classification arrives").expect("the host classified the range");
    assert_eq!(update.spans, [ClassifiedSpan { range: ByteOffset::new(0)..ByteOffset::new(5), classification: Classification::KEYWORD }]);
}

/// Covers SYNTAX-003 and SYNTAX-005.
#[test]
fn classify_when_range_ends_at_the_text_end_should_cover_the_last_character() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let classifier = CSharpSemanticClassifier::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("var 𝄞", TextVersion::new(1));
    let mut document = classifier.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut classification = document.classify(&snapshot, ByteOffset::new(4)..snapshot.length());
    assert!(classification.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::ClassifyRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::ClassifyRequest(_))) else {
        panic!("the classifier asks the host to classify");
    };
    let ranges = vec![ClassifiedRange { start: Utf16Offset::new(4), length: 2, classification: "variable.local".to_owned() }];
    host.send(&MessageFromHost::ClassifyResponse(ClassifyResponse { request_id: request.request_id, outcome: ClassifyOutcome::Classified { ranges } }))
        .expect("the client reads the host's messages");

    // Act
    let result = fake_host.wait_for(classification);

    // Assert
    assert_eq!((request.start, request.end), (Utf16Offset::new(4), Utf16Offset::new(6)));
    let update = result.expect("the classification arrives").expect("the host classified the range");
    assert_eq!(update.spans, [ClassifiedSpan { range: ByteOffset::new(4)..ByteOffset::new(8), classification: Classification::VARIABLE_LOCAL }]);
}

#[test]
fn classify_when_document_is_empty_should_ask_about_an_empty_range_and_return_no_spans() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let classifier = CSharpSemanticClassifier::new(fake_host.client());
    let path = env::temp_dir().join("Empty.cs");
    let snapshot = TextSnapshot::new("", TextVersion::new(1));
    let mut document = classifier.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut classification = document.classify(&snapshot, ByteOffset::new(0)..ByteOffset::new(0));
    assert!(classification.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::ClassifyRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::ClassifyRequest(_))) else {
        panic!("the classifier asks the host to classify");
    };
    host.send(&MessageFromHost::ClassifyResponse(ClassifyResponse {
        request_id: request.request_id,
        outcome: ClassifyOutcome::Classified { ranges: Vec::new() },
    }))
    .expect("the client reads the host's messages");

    // Act
    let result = fake_host.wait_for(classification);

    // Assert
    assert_eq!((request.start, request.end), (Utf16Offset::new(0), Utf16Offset::new(0)));
    let update = result.expect("the classification arrives").expect("the host classified the range");
    assert!(update.spans.is_empty(), "spans: {:?}", update.spans);
}

#[test]
fn classify_when_host_cancels_should_return_outdated() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let classifier = CSharpSemanticClassifier::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("class Shelf { }", TextVersion::new(1));
    let mut document = classifier.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut classification = document.classify(&snapshot, ByteOffset::new(0)..snapshot.length());
    assert!(classification.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::ClassifyRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::ClassifyRequest(_))) else {
        panic!("the classifier asks the host to classify");
    };
    host.send(&MessageFromHost::ClassifyResponse(ClassifyResponse { request_id: request.request_id, outcome: ClassifyOutcome::Cancelled }))
        .expect("the client reads the host's messages");

    // Act
    let result = fake_host.wait_for(classification);

    // Assert
    assert_eq!(result, Some(Err(SemanticError::Outdated)));
}

#[test]
fn classify_when_host_fails_should_return_failed_with_its_message() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let classifier = CSharpSemanticClassifier::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("class Shelf { }", TextVersion::new(1));
    let mut document = classifier.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut classification = document.classify(&snapshot, ByteOffset::new(0)..snapshot.length());
    assert!(classification.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::ClassifyRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::ClassifyRequest(_))) else {
        panic!("the classifier asks the host to classify");
    };
    host.send(&MessageFromHost::ClassifyResponse(ClassifyResponse {
        request_id: request.request_id,
        outcome: ClassifyOutcome::Failed { message: "no compilation for é".to_owned() },
    }))
    .expect("the client reads the host's messages");

    // Act
    let result = fake_host.wait_for(classification);

    // Assert
    assert_eq!(result, Some(Err(SemanticError::Failed { message: "no compilation for é".to_owned() })));
}

#[test]
fn classify_when_host_stops_before_answering_should_return_unavailable() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let classifier = CSharpSemanticClassifier::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("class Shelf { }", TextVersion::new(1));
    let mut document = classifier.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut classification = document.classify(&snapshot, ByteOffset::new(0)..snapshot.length());
    assert!(classification.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    host.receive_until(|message| matches!(message, MessageToHost::ClassifyRequest(_))).expect("the classifier asks the host to classify");
    host.exit();

    // Act
    let result = fake_host.wait_for(classification);

    // Assert
    assert!(matches!(result, Some(Err(SemanticError::Unavailable { .. }))), "unexpected result: {result:?}");
}

#[test]
fn classify_when_answer_is_dropped_before_it_arrives_should_cancel_the_request() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let classifier = CSharpSemanticClassifier::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("class Shelf { }", TextVersion::new(1));
    let mut document = classifier.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut classification = document.classify(&snapshot, ByteOffset::new(0)..snapshot.length());
    assert!(classification.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::ClassifyRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::ClassifyRequest(_))) else {
        panic!("the classifier asks the host to classify");
    };

    // Act
    drop(classification);

    // Assert
    let message = host.receive();
    assert_eq!(message, Some(MessageToHost::CancelRequestNotification(CancelRequestNotification { request_id: request.request_id })));
}
