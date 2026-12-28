//! Unit tests for [`CSharpLanguageService`].

use std::{
    env,
    task::{Context, Waker},
};

use rustide_host_protocol::{
    CancelRequestNotification, ClassifiedRange, ClassifyOutcome, ClassifyRequest, ClassifyResponse, CompletionCommitOutcome, CompletionCommitRequest,
    CompletionCommitResponse, CompletionDescriptionOutcome, CompletionDescriptionRequest, CompletionDescriptionResponse, CompletionEntry, CompletionEntryKind,
    CompletionInput, CompletionOutcome, CompletionRequest, CompletionResponse, CompletionTrigger as ProtocolCompletionTrigger, CountReferencesOutcome,
    CountReferencesRequest, CountReferencesResponse, DescribeSymbolOutcome, DescribeSymbolResponse, DescriptionPart as ProtocolDescriptionPart,
    DescriptionSection, DescriptionSectionKind, DocumentChange, DocumentChangedNotification, DocumentClosedNotification, DocumentOpenedNotification,
    EntryAccessibility, HighlightKind, HighlightSymbolOutcome, HighlightSymbolResponse, HighlightedRange, MessageFromHost, MessageToHost, RenameOutcome,
    RenamePlacesOutcome, RenamePlacesRequest, RenamePlacesResponse, RenameRequest, RenameResponse, SymbolDescription, SymbolLocation, SymbolLocationOutcome,
    SymbolLocationResponse, SymbolRelation as ProtocolSymbolRelation, Utf16Offset,
};
use rustide_language::{
    Accessibility, CompletionCommit, CompletionDescription, CompletionInsertion, CompletionItem, CompletionItemId, CompletionItemKind, CompletionTrigger,
    DescriptionPart, InformationSection, InformationSectionKind, LanguageService, LanguageServiceError, ReferenceCount, RenameChanges, RenamePlaces,
    RenameTarget, SymbolHighlight, SymbolHighlightKind, SymbolInformation, SymbolLocation as LanguageSymbolLocation, SymbolLocations, SymbolRelation,
};
use rustide_syntax::{Classification, ClassifiedSpan};
use rustide_text::{ByteOffset, TextBuffer, TextChange, TextEdit, TextSnapshot, TextVersion};
use rustide_workspace::fixtures::FakeLanguageHost;

use crate::CSharpLanguageService;

#[test]
fn open_document_when_called_should_send_the_text_and_its_version_to_the_host() {
    // Arrange
    let path = env::temp_dir().join("Shelf.cs");
    let cases = [("C# text", "class Shelf { }\n"), ("an empty text", ""), ("text with multi-byte characters", "// é𝄞\nclass A { }")];

    for (case, text) in cases {
        let fake_host = FakeLanguageHost::default();
        let classifier = CSharpLanguageService::new(fake_host.client());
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
    let classifier = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let mut document = classifier.open_document(&path, &TextSnapshot::new("// é𝄞\nclass A { }", TextVersion::new(1)));
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    host.receive().expect("the classifier opens the document");
    let changed = TextSnapshot::new("// é𝄞\nclass Bé { }", TextVersion::new(2));

    // Act
    document.update(&changed, Some(TextChange { start: ByteOffset::new(16), old_end: ByteOffset::new(17), new_end: ByteOffset::new(19) }.into()));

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
    let classifier = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let mut document = classifier.open_document(&path, &TextSnapshot::new("class A { }", TextVersion::new(1)));
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    host.receive().expect("the classifier opens the document");
    let changed = TextSnapshot::new("// é\nclass A { }", TextVersion::new(2));

    // Act
    document.update(&changed, Some(TextChange { start: ByteOffset::new(0), old_end: ByteOffset::new(0), new_end: ByteOffset::new(6) }.into()));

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
    let classifier = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Empty.cs");
    let mut document = classifier.open_document(&path, &TextSnapshot::new("", TextVersion::new(1)));
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    host.receive().expect("the classifier opens the document");

    // Act
    document.update(
        &TextSnapshot::new("é𝄞", TextVersion::new(2)),
        Some(TextChange { start: ByteOffset::new(0), old_end: ByteOffset::new(0), new_end: ByteOffset::new(6) }.into()),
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
    let classifier = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let mut document = classifier.open_document(&path, &TextSnapshot::new("a𝄞b", TextVersion::new(1)));
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    host.receive().expect("the classifier opens the document");

    // Act
    document.update(
        &TextSnapshot::new("a", TextVersion::new(2)),
        Some(TextChange { start: ByteOffset::new(1), old_end: ByteOffset::new(6), new_end: ByteOffset::new(1) }.into()),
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
    let classifier = CSharpLanguageService::new(fake_host.client());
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
    let change = buffer.changed_places_since(opened_version).expect("the opened version is not newer than the buffer");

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
    let classifier = CSharpLanguageService::new(fake_host.client());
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
    let classifier = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let mut document = classifier.open_document(&path, &TextSnapshot::new("ab", TextVersion::new(1)));
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    host.receive().expect("the classifier opens the document");
    document.update(
        &TextSnapshot::new("a𝄞b", TextVersion::new(2)),
        Some(TextChange { start: ByteOffset::new(1), old_end: ByteOffset::new(1), new_end: ByteOffset::new(5) }.into()),
    );

    // Act
    document.update(
        &TextSnapshot::new("a𝄞bé", TextVersion::new(3)),
        Some(TextChange { start: ByteOffset::new(6), old_end: ByteOffset::new(6), new_end: ByteOffset::new(8) }.into()),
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
    let classifier = CSharpLanguageService::new(fake_host.client());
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
    let classifier = CSharpLanguageService::new(fake_host.client());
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
    let classifier = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let mut document = classifier.open_document(&path, &TextSnapshot::new("class A { }", TextVersion::new(1)));
    let updated = TextSnapshot::new("class AB { }", TextVersion::new(2));
    document.update(&updated, Some(TextChange { start: ByteOffset::new(7), old_end: ByteOffset::new(7), new_end: ByteOffset::new(8) }.into()));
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
    let classifier = CSharpLanguageService::new(fake_host.client());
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
    let classifier = CSharpLanguageService::new(fake_host.client());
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
    let classifier = CSharpLanguageService::new(fake_host.client());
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
    let classifier = CSharpLanguageService::new(fake_host.client());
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
    let classifier = CSharpLanguageService::new(fake_host.client());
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
    assert_eq!(result, Some(Err(LanguageServiceError::Outdated)));
}

#[test]
fn classify_when_host_fails_should_return_failed_with_its_message() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let classifier = CSharpLanguageService::new(fake_host.client());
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
    assert_eq!(result, Some(Err(LanguageServiceError::Failed { message: "no compilation for é".to_owned() })));
}

#[test]
fn classify_when_host_stops_before_answering_should_return_unavailable() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let classifier = CSharpLanguageService::new(fake_host.client());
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
    assert!(matches!(result, Some(Err(LanguageServiceError::Unavailable { .. }))), "unexpected result: {result:?}");
}

#[test]
fn classify_when_answer_is_dropped_before_it_arrives_should_cancel_the_request() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let classifier = CSharpLanguageService::new(fake_host.client());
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

/// Covers REFHINT-030.
#[test]
fn count_references_when_called_should_ask_the_host_about_the_utf16_position_in_that_version() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("// é𝄞\nclass Shelf { }", TextVersion::new(4));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");

    // Act
    let mut counting = document.count_references(&snapshot, ByteOffset::new(16), 99);

    // Assert
    assert!(counting.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let message = host.receive_until(|message| matches!(message, MessageToHost::CountReferencesRequest(_)));
    assert!(
        matches!(&message, Some(MessageToHost::CountReferencesRequest(CountReferencesRequest { path: request_path, version: 4, position, limit: 99, .. }))
            if *request_path == path.to_string_lossy() && *position == Utf16Offset::new(13)),
        "received: {message:?}"
    );
}

/// Covers REFHINT-014 and REFHINT-030.
#[test]
fn count_references_when_called_after_an_update_should_ask_about_the_updated_version() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("class Shelf { }", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let updated = TextSnapshot::new("é class Shelf { }", TextVersion::new(2));
    document.update(&updated, Some(TextChange { start: ByteOffset::new(0), old_end: ByteOffset::new(0), new_end: ByteOffset::new(3) }.into()));

    // Act
    let mut counting = document.count_references(&updated, ByteOffset::new(9), 0);

    // Assert
    assert!(counting.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let message = host.receive_until(|message| matches!(message, MessageToHost::CountReferencesRequest(_)));
    assert!(
        matches!(&message, Some(MessageToHost::CountReferencesRequest(CountReferencesRequest { version: 2, position, limit: 0, .. }))
            if *position == Utf16Offset::new(8)),
        "received: {message:?}"
    );
}

/// Covers REFHINT-030.
#[test]
fn count_references_when_host_completes_should_return_the_number_and_whether_there_are_more() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("class Shelf { }", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let cases = [
        ("never used", Some(0), false, Some(ReferenceCount { count: 0, has_more: false })),
        ("used", Some(3), false, Some(ReferenceCount { count: 3, has_more: false })),
        ("used more often than the limit", Some(99), true, Some(ReferenceCount { count: 99, has_more: true })),
        ("nothing declared", None, false, None),
    ];

    for (case, count, has_more, expected) in cases {
        let mut counting = document.count_references(&snapshot, ByteOffset::new(6), 99);
        assert!(counting.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
        let Some(MessageToHost::CountReferencesRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::CountReferencesRequest(_)))
        else {
            panic!("the service asks the host to count");
        };
        host.send(&MessageFromHost::CountReferencesResponse(CountReferencesResponse {
            request_id: request.request_id,
            outcome: CountReferencesOutcome::Completed { count, has_more },
        }))
        .expect("the client reads the host's messages");

        // Act
        let result = fake_host.wait_for(counting);

        // Assert
        assert_eq!(result, Some(Ok(expected)), "case: {case}");
    }
}

/// Covers REFHINT-030 and REFHINT-031.
#[test]
fn count_references_when_host_does_not_complete_should_return_the_matching_error() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("class Shelf { }", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let cases = [
        ("cancelled", CountReferencesOutcome::Cancelled, LanguageServiceError::Outdated),
        (
            "failed",
            CountReferencesOutcome::Failed { message: "no compilation for é".to_owned() },
            LanguageServiceError::Failed { message: "no compilation for é".to_owned() },
        ),
    ];

    for (case, outcome, expected) in cases {
        let mut counting = document.count_references(&snapshot, ByteOffset::new(6), 99);
        assert!(counting.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
        let Some(MessageToHost::CountReferencesRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::CountReferencesRequest(_)))
        else {
            panic!("the service asks the host to count");
        };
        host.send(&MessageFromHost::CountReferencesResponse(CountReferencesResponse { request_id: request.request_id, outcome }))
            .expect("the client reads the host's messages");

        // Act
        let result = fake_host.wait_for(counting);

        // Assert
        assert_eq!(result, Some(Err(expected)), "case: {case}");
    }
}

/// Covers REFHINT-015.
#[test]
fn count_references_when_host_stops_before_answering_should_return_unavailable() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("class Shelf { }", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut counting = document.count_references(&snapshot, ByteOffset::new(6), 99);
    assert!(counting.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    host.receive_until(|message| matches!(message, MessageToHost::CountReferencesRequest(_))).expect("the service asks the host to count");
    host.exit();

    // Act
    let result = fake_host.wait_for(counting);

    // Assert
    assert!(matches!(result, Some(Err(LanguageServiceError::Unavailable { .. }))), "unexpected result: {result:?}");
}

/// Covers REFHINT-014.
#[test]
fn count_references_when_answer_is_dropped_before_it_arrives_should_cancel_the_request() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("class Shelf { }", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut counting = document.count_references(&snapshot, ByteOffset::new(6), 99);
    assert!(counting.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::CountReferencesRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::CountReferencesRequest(_))) else {
        panic!("the service asks the host to count");
    };

    // Act
    drop(counting);

    // Assert
    let message = host.receive();
    assert_eq!(message, Some(MessageToHost::CancelRequestNotification(CancelRequestNotification { request_id: request.request_id })));
}

/// Covers SYMHIGH-005 and SYMHIGH-030: the place goes out in UTF-16 with the version of the text, and the places come back in bytes.
#[test]
fn highlight_symbol_when_host_completes_should_ask_in_utf16_and_return_byte_ranges() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let opened = TextSnapshot::new("class Shelf; Shelf s;", TextVersion::new(3));
    let snapshot = TextSnapshot::new("/* é𝄞 */\nclass Shelf; Shelf s;", TextVersion::new(4));
    let mut document = service.open_document(&path, &opened);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    document.update(&snapshot, Some(TextChange { start: ByteOffset::new(0), old_end: ByteOffset::new(0), new_end: ByteOffset::new(13) }.into()));
    let definition = HighlightedRange { start: Utf16Offset::new(16), end: Utf16Offset::new(21), kind: HighlightKind::Definition };
    let reference = HighlightedRange { start: Utf16Offset::new(23), end: Utf16Offset::new(28), kind: HighlightKind::Reference };
    let cases = [
        (
            "places",
            vec![definition, reference],
            vec![
                SymbolHighlight { range: ByteOffset::new(19)..ByteOffset::new(24), kind: SymbolHighlightKind::Definition },
                SymbolHighlight { range: ByteOffset::new(26)..ByteOffset::new(31), kind: SymbolHighlightKind::Reference },
            ],
        ),
        ("no symbol", Vec::new(), Vec::new()),
    ];

    for (case, highlights, expected) in cases {
        let mut highlighting = document.highlight_symbol(&snapshot, ByteOffset::new(21));
        assert!(highlighting.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
        let Some(MessageToHost::HighlightSymbolRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::HighlightSymbolRequest(_)))
        else {
            panic!("the service asks the host for the places");
        };
        host.send(&MessageFromHost::HighlightSymbolResponse(HighlightSymbolResponse {
            request_id: request.request_id,
            outcome: HighlightSymbolOutcome::Completed { highlights },
        }))
        .expect("the client reads the host's messages");

        // Act
        let result = fake_host.wait_for(highlighting);

        // Assert
        assert_eq!(request.path, path.to_string_lossy(), "case: {case}");
        assert_eq!((request.version, request.position), (4, Utf16Offset::new(18)), "case: {case}");
        assert_eq!(result, Some(Ok(expected)), "case: {case}");
    }
}

/// Covers SYMHIGH-005: an answer that does not fit the text is refused, or the place is left out, and nothing crashes.
#[test]
fn highlight_symbol_when_a_range_does_not_fit_the_text_should_not_return_it() {
    // Arrange: 19 UTF-16 code units, with a character of two of them at 2.
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let text = "/*𝄞*/ class Shelf;";
    let snapshot = TextSnapshot::new(text, TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let cases = [
        ("ends behind the text", 13, 20),
        ("is behind the text", 100, 105),
        ("has the largest offsets", u32::MAX, u32::MAX),
        ("ends before it starts", 18, 13),
        ("starts inside a character", 3, 6),
        ("ends inside a character", 0, 3),
    ];

    for (case, start, end) in cases {
        let mut highlighting = document.highlight_symbol(&snapshot, ByteOffset::new(15));
        assert!(highlighting.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
        let Some(MessageToHost::HighlightSymbolRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::HighlightSymbolRequest(_)))
        else {
            panic!("the service asks the host for the places");
        };
        let highlights = vec![HighlightedRange { start: Utf16Offset::new(start), end: Utf16Offset::new(end), kind: HighlightKind::Reference }];
        host.send(&MessageFromHost::HighlightSymbolResponse(HighlightSymbolResponse {
            request_id: request.request_id,
            outcome: HighlightSymbolOutcome::Completed { highlights },
        }))
        .expect("the client reads the host's messages");

        // Act
        let result = fake_host.wait_for(highlighting);

        // Assert
        assert!(
            matches!(&result, Some(Err(_))) || matches!(&result, Some(Ok(found)) if found.is_empty()),
            "case: a range that {case}, unexpected result: {result:?}"
        );
    }
}

/// Covers SYMHIGH-005 and SYMHIGH-030.
#[test]
fn highlight_symbol_when_host_does_not_complete_should_return_the_matching_error() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("class Shelf { }", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let cases = [
        ("cancelled", HighlightSymbolOutcome::Cancelled, LanguageServiceError::Outdated),
        (
            "failed",
            HighlightSymbolOutcome::Failed { message: "no compilation for é".to_owned() },
            LanguageServiceError::Failed { message: "no compilation for é".to_owned() },
        ),
    ];

    for (case, outcome, expected) in cases {
        let mut highlighting = document.highlight_symbol(&snapshot, ByteOffset::new(6));
        assert!(highlighting.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
        let Some(MessageToHost::HighlightSymbolRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::HighlightSymbolRequest(_)))
        else {
            panic!("the service asks the host for the places");
        };
        host.send(&MessageFromHost::HighlightSymbolResponse(HighlightSymbolResponse { request_id: request.request_id, outcome }))
            .expect("the client reads the host's messages");

        // Act
        let result = fake_host.wait_for(highlighting);

        // Assert
        assert_eq!(result, Some(Err(expected)), "case: {case}");
    }
}

/// Covers SYMHIGH-005.
#[test]
fn highlight_symbol_when_host_stops_before_answering_should_return_unavailable() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("class Shelf { }", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut highlighting = document.highlight_symbol(&snapshot, ByteOffset::new(6));
    assert!(highlighting.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    host.receive_until(|message| matches!(message, MessageToHost::HighlightSymbolRequest(_))).expect("the service asks the host for the places");
    host.exit();

    // Act
    let result = fake_host.wait_for(highlighting);

    // Assert
    assert!(matches!(result, Some(Err(LanguageServiceError::Unavailable { .. }))), "unexpected result: {result:?}");
}

/// Covers SYMHIGH-005.
#[test]
fn highlight_symbol_when_answer_is_dropped_before_it_arrives_should_cancel_the_request() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("class Shelf { }", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut highlighting = document.highlight_symbol(&snapshot, ByteOffset::new(6));
    assert!(highlighting.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::HighlightSymbolRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::HighlightSymbolRequest(_))) else {
        panic!("the service asks the host for the places");
    };

    // Act
    drop(highlighting);

    // Assert
    let message = host.receive();
    assert_eq!(message, Some(MessageToHost::CancelRequestNotification(CancelRequestNotification { request_id: request.request_id })));
}

/// Returns a description with a section of each kind as the host sends it, and the same as the service is to return it.
fn described_shelf() -> (SymbolDescription, SymbolInformation) {
    let sent = |kind, text: &str, classification: Option<&str>| DescriptionSection {
        kind,
        parts: vec![
            ProtocolDescriptionPart { text: text.to_owned(), classification: classification.map(str::to_owned) },
            ProtocolDescriptionPart { text: " é𝄞\n  b".to_owned(), classification: None },
        ],
    };
    let received = |kind, text: &str, classification| InformationSection {
        kind,
        parts: vec![DescriptionPart { text: text.to_owned(), classification }, DescriptionPart { text: " é𝄞\n  b".to_owned(), classification: None }],
    };
    let description = SymbolDescription {
        start: Utf16Offset::new(16),
        end: Utf16Offset::new(21),
        entry_kind: Some(CompletionEntryKind::Class),
        accessibility: Some(EntryAccessibility::Internal),
        sections: vec![
            sent(DescriptionSectionKind::Signature, "class", Some("keyword")),
            sent(DescriptionSectionKind::Documentation, "Shelf", Some("type.class")),
            sent(DescriptionSectionKind::Remarks, "odd", Some("no.such.kind")),
            sent(DescriptionSectionKind::More, "Returns:", None),
        ],
    };
    let information = SymbolInformation {
        range: ByteOffset::new(19)..ByteOffset::new(24),
        kind: Some(CompletionItemKind::Class),
        accessibility: Some(Accessibility::Internal),
        sections: vec![
            received(InformationSectionKind::Signature, "class", Some(Classification::KEYWORD)),
            received(InformationSectionKind::Documentation, "Shelf", Some(Classification::TYPE_CLASS)),
            received(InformationSectionKind::Remarks, "odd", None),
            received(InformationSectionKind::More, "Returns:", None),
        ],
    };
    (description, information)
}

/// Covers SYMINFO-004, SYMINFO-040 and SYMINFO-041: the place goes out in UTF-16 with the version of the text, and the description
/// comes back with a range in bytes, its sections in order and their colors; an unknown classification is plain text.
#[test]
fn describe_symbol_when_host_answers_should_ask_in_utf16_and_return_the_matching_result() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let opened = TextSnapshot::new("class Shelf; Shelf s;", TextVersion::new(3));
    let snapshot = TextSnapshot::new("/* é𝄞 */\nclass Shelf; Shelf s;", TextVersion::new(4));
    let mut document = service.open_document(&path, &opened);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    document.update(&snapshot, Some(TextChange { start: ByteOffset::new(0), old_end: ByteOffset::new(0), new_end: ByteOffset::new(13) }.into()));
    let (description, information) = described_shelf();
    let cases = [
        ("a description", DescribeSymbolOutcome::Described { description: Some(description) }, Ok(Some(information))),
        ("nothing to describe", DescribeSymbolOutcome::Described { description: None }, Ok(None)),
        ("cancelled", DescribeSymbolOutcome::Cancelled, Err(LanguageServiceError::Outdated)),
        (
            "failed",
            DescribeSymbolOutcome::Failed { message: "no compilation for é".to_owned() },
            Err(LanguageServiceError::Failed { message: "no compilation for é".to_owned() }),
        ),
    ];

    for (case, outcome, expected) in cases {
        let mut describing = document.describe_symbol(&snapshot, ByteOffset::new(21));
        assert!(describing.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
        let Some(MessageToHost::DescribeSymbolRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::DescribeSymbolRequest(_)))
        else {
            panic!("the service asks the host for the description");
        };
        host.send(&MessageFromHost::DescribeSymbolResponse(DescribeSymbolResponse { request_id: request.request_id, outcome }))
            .expect("the client reads the host's messages");

        // Act
        let result = fake_host.wait_for(describing);

        // Assert
        assert_eq!(request.path, path.to_string_lossy(), "case: {case}");
        assert_eq!((request.version, request.position), (4, Utf16Offset::new(18)), "case: {case}");
        assert_eq!(result, Some(expected), "case: {case}");
    }
}

/// Covers SYMINFO-010 and SYMINFO-041.
#[test]
fn describe_symbol_when_the_symbol_has_a_kind_or_an_accessibility_should_return_the_same() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("class Shelf { }", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let kinds = [
        (None, None),
        (Some(CompletionEntryKind::Namespace), Some(CompletionItemKind::Namespace)),
        (Some(CompletionEntryKind::Class), Some(CompletionItemKind::Class)),
        (Some(CompletionEntryKind::Structure), Some(CompletionItemKind::Structure)),
        (Some(CompletionEntryKind::Interface), Some(CompletionItemKind::Interface)),
        (Some(CompletionEntryKind::Enum), Some(CompletionItemKind::Enum)),
        (Some(CompletionEntryKind::Delegate), Some(CompletionItemKind::Delegate)),
        (Some(CompletionEntryKind::Constant), Some(CompletionItemKind::Constant)),
        (Some(CompletionEntryKind::Field), Some(CompletionItemKind::Field)),
        (Some(CompletionEntryKind::Event), Some(CompletionItemKind::Event)),
        (Some(CompletionEntryKind::Property), Some(CompletionItemKind::Property)),
        (Some(CompletionEntryKind::Method), Some(CompletionItemKind::Method)),
        (Some(CompletionEntryKind::ExtensionMethod), Some(CompletionItemKind::ExtensionMethod)),
        (Some(CompletionEntryKind::LocalOrParameter), Some(CompletionItemKind::LocalOrParameter)),
        (Some(CompletionEntryKind::Keyword), Some(CompletionItemKind::Keyword)),
        (Some(CompletionEntryKind::Snippet), Some(CompletionItemKind::Snippet)),
        (Some(CompletionEntryKind::EnumMember), Some(CompletionItemKind::EnumMember)),
        (Some(CompletionEntryKind::Other), Some(CompletionItemKind::Other)),
    ];
    let accessibilities = [
        (None, None),
        (Some(EntryAccessibility::Public), Some(Accessibility::Public)),
        (Some(EntryAccessibility::Protected), Some(Accessibility::Protected)),
        (Some(EntryAccessibility::Internal), Some(Accessibility::Internal)),
        (Some(EntryAccessibility::Private), Some(Accessibility::Private)),
    ];
    let cases = kinds
        .map(|(entry_kind, kind)| (entry_kind, None, kind, None))
        .into_iter()
        .chain(accessibilities.map(|(entry_accessibility, accessibility)| (None, entry_accessibility, None, accessibility)));

    for (entry_kind, entry_accessibility, kind, accessibility) in cases {
        let outcome = DescribeSymbolOutcome::Described {
            description: Some(SymbolDescription {
                start: Utf16Offset::new(6),
                end: Utf16Offset::new(11),
                entry_kind,
                accessibility: entry_accessibility,
                sections: Vec::new(),
            }),
        };
        let mut describing = document.describe_symbol(&snapshot, ByteOffset::new(6));
        assert!(describing.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
        let Some(MessageToHost::DescribeSymbolRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::DescribeSymbolRequest(_)))
        else {
            panic!("the service asks the host for the description");
        };
        host.send(&MessageFromHost::DescribeSymbolResponse(DescribeSymbolResponse { request_id: request.request_id, outcome }))
            .expect("the client reads the host's messages");

        // Act
        let result = fake_host.wait_for(describing);

        // Assert
        let expected = SymbolInformation { range: ByteOffset::new(6)..ByteOffset::new(11), kind, accessibility, sections: Vec::new() };
        assert_eq!(result, Some(Ok(Some(expected))), "case: {entry_kind:?}, {entry_accessibility:?}");
    }
}

/// Covers SYMINFO-004: a description whose range does not fit the text is refused or left out, and nothing crashes.
#[test]
fn describe_symbol_when_the_range_does_not_fit_the_text_should_not_return_a_description() {
    // Arrange: 19 UTF-16 code units, with a character of two of them at 2.
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("/*𝄞*/ class Shelf;", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let cases = [
        ("ends behind the text", 13, 20),
        ("is behind the text", 100, 105),
        ("has the largest offsets", u32::MAX, u32::MAX),
        ("ends before it starts", 18, 13),
        ("starts inside a character", 3, 6),
        ("ends inside a character", 0, 3),
    ];

    for (case, start, end) in cases {
        let outcome = DescribeSymbolOutcome::Described {
            description: Some(SymbolDescription {
                start: Utf16Offset::new(start),
                end: Utf16Offset::new(end),
                entry_kind: None,
                accessibility: None,
                sections: Vec::new(),
            }),
        };
        let mut describing = document.describe_symbol(&snapshot, ByteOffset::new(15));
        assert!(describing.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
        let Some(MessageToHost::DescribeSymbolRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::DescribeSymbolRequest(_)))
        else {
            panic!("the service asks the host for the description");
        };
        host.send(&MessageFromHost::DescribeSymbolResponse(DescribeSymbolResponse { request_id: request.request_id, outcome }))
            .expect("the client reads the host's messages");

        // Act
        let result = fake_host.wait_for(describing);

        // Assert
        assert!(matches!(&result, Some(Err(_) | Ok(None))), "case: a range that {case}, unexpected result: {result:?}");
    }
}

/// Covers SYMINFO-004.
#[test]
fn describe_symbol_when_host_stops_before_answering_should_return_unavailable() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("class Shelf { }", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut describing = document.describe_symbol(&snapshot, ByteOffset::new(6));
    assert!(describing.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    host.receive_until(|message| matches!(message, MessageToHost::DescribeSymbolRequest(_))).expect("the service asks the host for the description");
    host.exit();

    // Act
    let result = fake_host.wait_for(describing);

    // Assert
    assert!(matches!(result, Some(Err(LanguageServiceError::Unavailable { .. }))), "unexpected result: {result:?}");
}

/// Covers SYMINFO-004.
#[test]
fn describe_symbol_when_answer_is_dropped_before_it_arrives_should_cancel_the_request() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("class Shelf { }", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut describing = document.describe_symbol(&snapshot, ByteOffset::new(6));
    assert!(describing.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::DescribeSymbolRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::DescribeSymbolRequest(_))) else {
        panic!("the service asks the host for the description");
    };

    // Act
    drop(describing);

    // Assert
    let message = host.receive();
    assert_eq!(message, Some(MessageToHost::CancelRequestNotification(CancelRequestNotification { request_id: request.request_id })));
}

#[test]
fn complete_when_called_should_send_one_request_for_the_path_version_utf16_caret_and_trigger() {
    // Arrange
    let path = env::temp_dir().join("Shelf.cs");
    let cases = [
        ("an ASCII text", "shelf.", 6, CompletionTrigger::Typed('.'), 6, ProtocolCompletionTrigger::Typed { character: '.' }),
        ("a two-byte character before the caret", "é.", 3, CompletionTrigger::Typed('.'), 2, ProtocolCompletionTrigger::Typed { character: '.' }),
        ("a four-byte character before the caret", "// é𝄞\ns.", 12, CompletionTrigger::Typed('.'), 9, ProtocolCompletionTrigger::Typed { character: '.' }),
        ("a caret before more text", "𝄞a.b", 6, CompletionTrigger::Typed('.'), 4, ProtocolCompletionTrigger::Typed { character: '.' }),
        (
            "a typed character outside the basic multilingual plane",
            "a𝄞",
            5,
            CompletionTrigger::Typed('𝄞'),
            3,
            ProtocolCompletionTrigger::Typed { character: '𝄞' },
        ),
        ("an invoked list", "// 𝄞\nsh", 10, CompletionTrigger::Invoked, 8, ProtocolCompletionTrigger::Invoked),
        ("an empty text", "", 0, CompletionTrigger::Invoked, 0, ProtocolCompletionTrigger::Invoked),
    ];

    for (case, text, caret, trigger, expected_position, expected_trigger) in cases {
        let fake_host = FakeLanguageHost::default();
        let service = CSharpLanguageService::new(fake_host.client());
        let snapshot = TextSnapshot::new(text, TextVersion::new(7));
        let mut document = service.open_document(&path, &snapshot);
        let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
        host.send_ready().expect("the client reads the host's messages");

        // Act
        let mut completion = document.complete(&snapshot, ByteOffset::new(caret), trigger);

        // Assert
        assert!(completion.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "case: {case}: the host has not answered yet");
        let Some(MessageToHost::CompletionRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::CompletionRequest(_))) else {
            panic!("case: {case}: the document asks the host for the list");
        };
        assert_eq!(
            request,
            CompletionRequest {
                request_id: request.request_id,
                path: path.to_string_lossy().into_owned(),
                version: 7,
                position: Utf16Offset::new(expected_position),
                trigger: expected_trigger,
                input: None,
            },
            "case: {case}"
        );
        // A later request marks the end of what the completion sent.
        let _classification = document.classify(&snapshot, ByteOffset::new(0)..ByteOffset::new(0));
        host.receive_until(|message| matches!(message, MessageToHost::ClassifyRequest(_))).expect("the document asks the host to classify");
        let request_count = host.received().iter().filter(|message| matches!(message, MessageToHost::CompletionRequest(_))).count();
        assert_eq!(request_count, 1, "case: {case}");
    }
}

#[test]
fn complete_when_called_after_an_update_should_ask_about_the_updated_version() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let mut document = service.open_document(&path, &TextSnapshot::new("shelf", TextVersion::new(1)));
    let updated = TextSnapshot::new("shelf.", TextVersion::new(2));
    document.update(&updated, Some(TextChange { start: ByteOffset::new(5), old_end: ByteOffset::new(5), new_end: ByteOffset::new(6) }.into()));
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");

    // Act
    let mut completion = document.complete(&updated, updated.length(), CompletionTrigger::Typed('.'));

    // Assert
    assert!(completion.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let message = host.receive_until(|message| matches!(message, MessageToHost::CompletionRequest(_)));
    assert!(
        matches!(&message, Some(MessageToHost::CompletionRequest(CompletionRequest { version: 2, position, .. })) if *position == Utf16Offset::new(6)),
        "received: {message:?}"
    );
}

/// Covers COMPLETION-065.
#[test]
fn complete_when_host_completes_should_return_the_list_of_that_version_with_its_span_in_bytes() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("// é𝄞\nshelf.Wa", TextVersion::new(6));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut completion = document.complete(&snapshot, snapshot.length(), CompletionTrigger::Typed('a'));
    assert!(completion.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::CompletionRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::CompletionRequest(_))) else {
        panic!("the document asks the host for the list");
    };
    let entries = vec![CompletionEntry {
        id: 7,
        display_text: "Water".to_owned(),
        display_suffix: String::new(),
        secondary_text: String::new(),
        filter_text: "Water".to_owned(),
        sort_text: "Water".to_owned(),
        kind: CompletionEntryKind::Method,
        accessibility: EntryAccessibility::Public,
        is_from_unimported_namespace: false,
        is_preselected: false,
        insertion_text: Some("Water".to_owned()),
    }];
    let outcome = CompletionOutcome::Completed { start: Utf16Offset::new(13), end: Utf16Offset::new(15), entries, is_suggestion_mode_required: false };
    host.send(&MessageFromHost::CompletionResponse(CompletionResponse { request_id: request.request_id, outcome }))
        .expect("the client reads the host's messages");

    // Act
    let result = fake_host.wait_for(completion);

    // Assert
    let list = result.expect("the list arrives").expect("the host completed").expect("the host offered an entry");
    assert_eq!(list.version, TextVersion::new(6));
    assert_eq!(list.span, ByteOffset::new(16)..ByteOffset::new(18));
    assert!(!list.is_suggestion_mode_required, "list: {list:?}");
    assert_eq!(list.items.iter().map(|item| item.id).collect::<Vec<_>>(), [CompletionItemId::new(7)]);
}

/// Covers COMPLETION-020, COMPLETION-025 and COMPLETION-065.
#[test]
fn complete_when_entry_has_insertion_text_should_carry_every_field_over_and_insert_that_text() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("shelf.Wa", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut completion = document.complete(&snapshot, snapshot.length(), CompletionTrigger::Typed('a'));
    assert!(completion.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::CompletionRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::CompletionRequest(_))) else {
        panic!("the document asks the host for the list");
    };
    let entries = vec![CompletionEntry {
        id: 7,
        display_text: "Water".to_owned(),
        display_suffix: String::new(),
        secondary_text: String::new(),
        filter_text: "Water".to_owned(),
        sort_text: "0Water".to_owned(),
        kind: CompletionEntryKind::Method,
        accessibility: EntryAccessibility::Private,
        is_from_unimported_namespace: false,
        is_preselected: true,
        insertion_text: Some("Water".to_owned()),
    }];
    let outcome = CompletionOutcome::Completed { start: Utf16Offset::new(6), end: Utf16Offset::new(8), entries, is_suggestion_mode_required: false };
    host.send(&MessageFromHost::CompletionResponse(CompletionResponse { request_id: request.request_id, outcome }))
        .expect("the client reads the host's messages");

    // Act
    let result = fake_host.wait_for(completion);

    // Assert
    let list = result.expect("the list arrives").expect("the host completed").expect("the host offered an entry");
    assert_eq!(
        list.items,
        [CompletionItem {
            id: CompletionItemId::new(7),
            display_text: "Water".to_owned(),
            display_suffix: String::new(),
            secondary_text: String::new(),
            filter_text: "Water".to_owned(),
            sort_text: "0Water".to_owned(),
            kind: CompletionItemKind::Method,
            accessibility: Accessibility::Private,
            is_from_unimported_namespace: false,
            is_preselected: true,
            insertion: CompletionInsertion::Text("Water".to_owned()),
        }]
    );
}

/// Covers COMPLETION-022 and COMPLETION-023.
#[test]
fn complete_when_entry_has_no_insertion_text_should_carry_every_field_over_as_a_complex_insertion() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("var q = new Pr", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut completion = document.complete(&snapshot, snapshot.length(), CompletionTrigger::Typed('r'));
    assert!(completion.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::CompletionRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::CompletionRequest(_))) else {
        panic!("the document asks the host for the list");
    };
    let entries = vec![CompletionEntry {
        id: 8,
        display_text: "PriorityQueue".to_owned(),
        display_suffix: "<>".to_owned(),
        secondary_text: "System.Collections.Generic".to_owned(),
        filter_text: "PriorityQueue".to_owned(),
        sort_text: "~PriorityQueue".to_owned(),
        kind: CompletionEntryKind::Class,
        accessibility: EntryAccessibility::Internal,
        is_from_unimported_namespace: true,
        is_preselected: false,
        insertion_text: None,
    }];
    let outcome = CompletionOutcome::Completed { start: Utf16Offset::new(12), end: Utf16Offset::new(14), entries, is_suggestion_mode_required: false };
    host.send(&MessageFromHost::CompletionResponse(CompletionResponse { request_id: request.request_id, outcome }))
        .expect("the client reads the host's messages");

    // Act
    let result = fake_host.wait_for(completion);

    // Assert
    let list = result.expect("the list arrives").expect("the host completed").expect("the host offered an entry");
    assert_eq!(
        list.items,
        [CompletionItem {
            id: CompletionItemId::new(8),
            display_text: "PriorityQueue".to_owned(),
            display_suffix: "<>".to_owned(),
            secondary_text: "System.Collections.Generic".to_owned(),
            filter_text: "PriorityQueue".to_owned(),
            sort_text: "~PriorityQueue".to_owned(),
            kind: CompletionItemKind::Class,
            accessibility: Accessibility::Internal,
            is_from_unimported_namespace: true,
            is_preselected: false,
            insertion: CompletionInsertion::Complex,
        }]
    );
}

/// Covers COMPLETION-120.
#[test]
fn complete_when_entries_have_every_kind_should_map_each_kind_one_to_one() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("x", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let kinds = [
        (CompletionEntryKind::Namespace, CompletionItemKind::Namespace),
        (CompletionEntryKind::Class, CompletionItemKind::Class),
        (CompletionEntryKind::Structure, CompletionItemKind::Structure),
        (CompletionEntryKind::Interface, CompletionItemKind::Interface),
        (CompletionEntryKind::Enum, CompletionItemKind::Enum),
        (CompletionEntryKind::Delegate, CompletionItemKind::Delegate),
        (CompletionEntryKind::Constant, CompletionItemKind::Constant),
        (CompletionEntryKind::Field, CompletionItemKind::Field),
        (CompletionEntryKind::Event, CompletionItemKind::Event),
        (CompletionEntryKind::Property, CompletionItemKind::Property),
        (CompletionEntryKind::Method, CompletionItemKind::Method),
        (CompletionEntryKind::ExtensionMethod, CompletionItemKind::ExtensionMethod),
        (CompletionEntryKind::LocalOrParameter, CompletionItemKind::LocalOrParameter),
        (CompletionEntryKind::Keyword, CompletionItemKind::Keyword),
        (CompletionEntryKind::Snippet, CompletionItemKind::Snippet),
        (CompletionEntryKind::EnumMember, CompletionItemKind::EnumMember),
        (CompletionEntryKind::Other, CompletionItemKind::Other),
    ];
    let entries = (0_u32..)
        .zip(&kinds)
        .map(|(id, (entry_kind, _))| CompletionEntry {
            id,
            display_text: format!("Name{id}"),
            display_suffix: String::new(),
            secondary_text: String::new(),
            filter_text: format!("Name{id}"),
            sort_text: format!("Name{id}"),
            kind: *entry_kind,
            accessibility: EntryAccessibility::Public,
            is_from_unimported_namespace: false,
            is_preselected: false,
            insertion_text: Some(format!("Name{id}")),
        })
        .collect();
    let mut completion = document.complete(&snapshot, snapshot.length(), CompletionTrigger::Invoked);
    assert!(completion.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::CompletionRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::CompletionRequest(_))) else {
        panic!("the document asks the host for the list");
    };
    let outcome = CompletionOutcome::Completed { start: Utf16Offset::new(0), end: Utf16Offset::new(1), entries, is_suggestion_mode_required: false };
    host.send(&MessageFromHost::CompletionResponse(CompletionResponse { request_id: request.request_id, outcome }))
        .expect("the client reads the host's messages");

    // Act
    let result = fake_host.wait_for(completion);

    // Assert
    let list = result.expect("the list arrives").expect("the host completed").expect("the host offered entries");
    let mut mapped: Vec<_> = list.items.iter().map(|item| (item.id.get(), item.kind)).collect();
    mapped.sort_by_key(|(id, _)| *id);
    assert_eq!(mapped, (0_u32..).zip(kinds.map(|(_, item_kind)| item_kind)).collect::<Vec<_>>());
}

/// Covers COMPLETION-121.
#[test]
fn complete_when_entries_have_every_accessibility_should_map_each_accessibility_one_to_one() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("x", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let accessibilities = [
        (EntryAccessibility::Public, Accessibility::Public),
        (EntryAccessibility::Protected, Accessibility::Protected),
        (EntryAccessibility::Internal, Accessibility::Internal),
        (EntryAccessibility::Private, Accessibility::Private),
    ];
    let entries = (0_u32..)
        .zip(&accessibilities)
        .map(|(id, (entry_accessibility, _))| CompletionEntry {
            id,
            display_text: format!("Name{id}"),
            display_suffix: String::new(),
            secondary_text: String::new(),
            filter_text: format!("Name{id}"),
            sort_text: format!("Name{id}"),
            kind: CompletionEntryKind::Field,
            accessibility: *entry_accessibility,
            is_from_unimported_namespace: false,
            is_preselected: false,
            insertion_text: Some(format!("Name{id}")),
        })
        .collect();
    let mut completion = document.complete(&snapshot, snapshot.length(), CompletionTrigger::Invoked);
    assert!(completion.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::CompletionRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::CompletionRequest(_))) else {
        panic!("the document asks the host for the list");
    };
    let outcome = CompletionOutcome::Completed { start: Utf16Offset::new(0), end: Utf16Offset::new(1), entries, is_suggestion_mode_required: false };
    host.send(&MessageFromHost::CompletionResponse(CompletionResponse { request_id: request.request_id, outcome }))
        .expect("the client reads the host's messages");

    // Act
    let result = fake_host.wait_for(completion);

    // Assert
    let list = result.expect("the list arrives").expect("the host completed").expect("the host offered entries");
    let mut mapped: Vec<_> = list.items.iter().map(|item| (item.id.get(), item.accessibility)).collect();
    mapped.sort_by_key(|(id, _)| *id);
    assert_eq!(mapped, (0_u32..).zip(accessibilities.map(|(_, item_accessibility)| item_accessibility)).collect::<Vec<_>>());
}

/// Covers COMPLETION-009.
#[test]
fn complete_when_host_requires_suggestion_mode_should_keep_it() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("Plot p", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut completion = document.complete(&snapshot, snapshot.length(), CompletionTrigger::Typed('p'));
    assert!(completion.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::CompletionRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::CompletionRequest(_))) else {
        panic!("the document asks the host for the list");
    };
    let entries = vec![CompletionEntry {
        id: 1,
        display_text: "plot1".to_owned(),
        display_suffix: String::new(),
        secondary_text: String::new(),
        filter_text: "plot1".to_owned(),
        sort_text: "plot1".to_owned(),
        kind: CompletionEntryKind::LocalOrParameter,
        accessibility: EntryAccessibility::Public,
        is_from_unimported_namespace: false,
        is_preselected: false,
        insertion_text: Some("plot1".to_owned()),
    }];
    let outcome = CompletionOutcome::Completed { start: Utf16Offset::new(5), end: Utf16Offset::new(6), entries, is_suggestion_mode_required: true };
    host.send(&MessageFromHost::CompletionResponse(CompletionResponse { request_id: request.request_id, outcome }))
        .expect("the client reads the host's messages");

    // Act
    let result = fake_host.wait_for(completion);

    // Assert
    let list = result.expect("the list arrives").expect("the host completed").expect("the host offered an entry");
    assert!(list.is_suggestion_mode_required, "list: {list:?}");
}

/// Covers COMPLETION-008.
#[test]
fn complete_when_host_offers_no_entries_should_return_none() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("// a comment", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut completion = document.complete(&snapshot, snapshot.length(), CompletionTrigger::Typed('t'));
    assert!(completion.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::CompletionRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::CompletionRequest(_))) else {
        panic!("the document asks the host for the list");
    };
    let outcome =
        CompletionOutcome::Completed { start: Utf16Offset::new(5), end: Utf16Offset::new(12), entries: Vec::new(), is_suggestion_mode_required: false };
    host.send(&MessageFromHost::CompletionResponse(CompletionResponse { request_id: request.request_id, outcome }))
        .expect("the client reads the host's messages");

    // Act
    let result = fake_host.wait_for(completion);

    // Assert
    assert_eq!(result, Some(Ok(None)));
}

#[test]
fn complete_when_host_cancels_should_return_outdated() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("shelf.", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut completion = document.complete(&snapshot, snapshot.length(), CompletionTrigger::Typed('.'));
    assert!(completion.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::CompletionRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::CompletionRequest(_))) else {
        panic!("the document asks the host for the list");
    };
    host.send(&MessageFromHost::CompletionResponse(CompletionResponse { request_id: request.request_id, outcome: CompletionOutcome::Cancelled }))
        .expect("the client reads the host's messages");

    // Act
    let result = fake_host.wait_for(completion);

    // Assert
    assert_eq!(result, Some(Err(LanguageServiceError::Outdated)));
}

#[test]
fn complete_when_host_fails_should_return_failed_with_its_message() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("shelf.", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut completion = document.complete(&snapshot, snapshot.length(), CompletionTrigger::Typed('.'));
    assert!(completion.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::CompletionRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::CompletionRequest(_))) else {
        panic!("the document asks the host for the list");
    };
    host.send(&MessageFromHost::CompletionResponse(CompletionResponse {
        request_id: request.request_id,
        outcome: CompletionOutcome::Failed { message: "no compilation for é".to_owned() },
    }))
    .expect("the client reads the host's messages");

    // Act
    let result = fake_host.wait_for(completion);

    // Assert
    assert_eq!(result, Some(Err(LanguageServiceError::Failed { message: "no compilation for é".to_owned() })));
}

#[test]
fn complete_when_host_stops_before_answering_should_return_unavailable() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("shelf.", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut completion = document.complete(&snapshot, snapshot.length(), CompletionTrigger::Typed('.'));
    assert!(completion.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    host.receive_until(|message| matches!(message, MessageToHost::CompletionRequest(_))).expect("the document asks the host for the list");
    host.exit();

    // Act
    let result = fake_host.wait_for(completion);

    // Assert
    assert!(matches!(result, Some(Err(LanguageServiceError::Unavailable { .. }))), "unexpected result: {result:?}");
}

#[test]
fn complete_when_answer_is_dropped_before_it_arrives_should_cancel_the_request() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("shelf.", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut completion = document.complete(&snapshot, snapshot.length(), CompletionTrigger::Typed('.'));
    assert!(completion.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::CompletionRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::CompletionRequest(_))) else {
        panic!("the document asks the host for the list");
    };

    // Act
    drop(completion);

    // Assert
    let message = host.receive();
    assert_eq!(message, Some(MessageToHost::CancelRequestNotification(CancelRequestNotification { request_id: request.request_id })));
}

/// Covers IMMEDIATE-030: the request has the place in the document and the input with its caret, both in UTF-16 code units.
#[test]
fn complete_input_when_called_should_send_one_request_with_the_place_and_the_input() {
    // Arrange
    let path = env::temp_dir().join("Shelf.cs");
    let typed = ProtocolCompletionTrigger::Typed { character: '.' };
    let cases = [
        ("ASCII texts", "int depth;\nWater();", 11, 11, "name.", 5, 5, CompletionTrigger::Typed('.'), typed),
        ("characters of several units before the place", "// é𝄞\nWater();", 10, 7, "a", 1, 1, CompletionTrigger::Typed('.'), typed),
        ("characters of several units before the caret", "Water();", 0, 0, "\"é𝄞\".b", 9, 6, CompletionTrigger::Typed('.'), typed),
        ("an empty input", "Water();", 0, 0, "", 0, 0, CompletionTrigger::Invoked, ProtocolCompletionTrigger::Invoked),
    ];

    for (case, text, place, expected_position, input, caret, expected_caret, trigger, expected_trigger) in cases {
        let fake_host = FakeLanguageHost::default();
        let service = CSharpLanguageService::new(fake_host.client());
        let snapshot = TextSnapshot::new(text, TextVersion::new(7));
        let mut document = service.open_document(&path, &snapshot);
        let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
        host.send_ready().expect("the client reads the host's messages");
        let line = TextSnapshot::new(input, TextVersion::new(40));

        // Act
        let mut completion = document.complete_input(&snapshot, ByteOffset::new(place), &line, ByteOffset::new(caret), trigger);

        // Assert
        assert!(completion.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "case: {case}: the host has not answered yet");
        // A later request marks the end of what the completion sent.
        let _classification = document.classify(&snapshot, ByteOffset::new(0)..ByteOffset::new(0));
        host.receive_until(|message| matches!(message, MessageToHost::ClassifyRequest(_))).expect("the document asks the host to classify");
        let received = host.received();
        let requests: Vec<_> =
            received.iter().filter_map(|message| if let MessageToHost::CompletionRequest(request) = message { Some(request.clone()) } else { None }).collect();
        let [request] = requests.as_slice() else {
            panic!("case: {case}: the document asks the host once: {requests:?}");
        };
        let expected = CompletionRequest {
            request_id: request.request_id,
            path: path.to_string_lossy().into_owned(),
            version: 7,
            position: Utf16Offset::new(expected_position),
            trigger: expected_trigger,
            input: Some(CompletionInput { text: input.to_owned(), caret: Utf16Offset::new(expected_caret) }),
        };
        assert_eq!(request, &expected, "case: {case}");
    }
}

/// Covers IMMEDIATE-030: the list belongs to the input, with its version and the word in its bytes.
#[test]
fn complete_input_when_host_completes_should_return_the_list_of_the_input_with_its_span_in_bytes() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let snapshot = TextSnapshot::new("// é𝄞é𝄞é𝄞\nWater();", TextVersion::new(6));
    let mut document = service.open_document(&env::temp_dir().join("Shelf.cs"), &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let input = TextSnapshot::new("\"é𝄞\" + de", TextVersion::new(40));
    let mut completion = document.complete_input(&snapshot, ByteOffset::new(22), &input, input.length(), CompletionTrigger::Typed('e'));
    assert!(completion.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::CompletionRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::CompletionRequest(_))) else {
        panic!("the document asks the host for the list");
    };
    let entries = vec![CompletionEntry {
        id: 7,
        display_text: "depth".to_owned(),
        display_suffix: String::new(),
        secondary_text: String::new(),
        filter_text: "depth".to_owned(),
        sort_text: "depth".to_owned(),
        kind: CompletionEntryKind::LocalOrParameter,
        accessibility: EntryAccessibility::Public,
        is_from_unimported_namespace: false,
        is_preselected: false,
        insertion_text: Some("depth".to_owned()),
    }];
    let outcome = CompletionOutcome::Completed { start: Utf16Offset::new(8), end: Utf16Offset::new(10), entries, is_suggestion_mode_required: false };
    host.send(&MessageFromHost::CompletionResponse(CompletionResponse { request_id: request.request_id, outcome }))
        .expect("the client reads the host's messages");

    // Act
    let result = fake_host.wait_for(completion);

    // Assert
    let list = result.expect("the list arrives").expect("the host completed").expect("the host offered an entry");
    assert_eq!((list.version, list.span), (TextVersion::new(40), ByteOffset::new(11)..ByteOffset::new(13)));
    let items: Vec<_> = list.items.iter().map(|item| (item.id, item.insertion.clone())).collect();
    assert_eq!(items, [(CompletionItemId::new(7), CompletionInsertion::Text("depth".to_owned()))]);
}

/// Covers IMMEDIATE-030 and IMMEDIATE-033: an answer without a list.
#[test]
fn complete_input_when_host_answers_without_a_list_should_return_what_it_says() {
    // Arrange
    let nothing =
        CompletionOutcome::Completed { start: Utf16Offset::new(0), end: Utf16Offset::new(0), entries: Vec::new(), is_suggestion_mode_required: false };
    let reason = "the caret is behind the end".to_owned();
    let cases = [
        ("no entries", nothing, Ok(None)),
        ("cancelled", CompletionOutcome::Cancelled, Err(LanguageServiceError::Outdated)),
        ("failed", CompletionOutcome::Failed { message: reason.clone() }, Err(LanguageServiceError::Failed { message: reason })),
    ];

    for (case, outcome, expected) in cases {
        let fake_host = FakeLanguageHost::default();
        let service = CSharpLanguageService::new(fake_host.client());
        let snapshot = TextSnapshot::new("Water();", TextVersion::new(1));
        let mut document = service.open_document(&env::temp_dir().join("Shelf.cs"), &snapshot);
        let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
        host.send_ready().expect("the client reads the host's messages");
        let input = TextSnapshot::new("de", TextVersion::new(2));
        let mut completion = document.complete_input(&snapshot, ByteOffset::new(0), &input, input.length(), CompletionTrigger::Invoked);
        assert!(completion.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "case: {case}: the host has not answered yet");
        let Some(MessageToHost::CompletionRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::CompletionRequest(_))) else {
            panic!("case: {case}: the document asks the host for the list");
        };
        host.send(&MessageFromHost::CompletionResponse(CompletionResponse { request_id: request.request_id, outcome }))
            .expect("the client reads the host's messages");

        // Act
        let result = fake_host.wait_for(completion);

        // Assert
        assert_eq!(result, Some(expected), "case: {case}");
    }
}

/// Covers IMMEDIATE-030 and IMMEDIATE-034.
#[test]
fn complete_input_when_answer_is_dropped_before_it_arrives_should_cancel_the_request() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let snapshot = TextSnapshot::new("Water();", TextVersion::new(1));
    let mut document = service.open_document(&env::temp_dir().join("Shelf.cs"), &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let input = TextSnapshot::new("de", TextVersion::new(2));
    let mut completion = document.complete_input(&snapshot, ByteOffset::new(0), &input, input.length(), CompletionTrigger::Invoked);
    assert!(completion.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::CompletionRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::CompletionRequest(_))) else {
        panic!("the document asks the host for the list");
    };

    // Act
    drop(completion);

    // Assert
    let message = host.receive();
    assert_eq!(message, Some(MessageToHost::CancelRequestNotification(CancelRequestNotification { request_id: request.request_id })));
}

#[test]
fn describe_completion_when_called_should_send_the_entry_id_for_the_documents_path() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let mut document = service.open_document(&path, &TextSnapshot::new("shelf.Wa", TextVersion::new(1)));
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");

    // Act
    let mut description = document.describe_completion(CompletionItemId::new(12));

    // Assert
    assert!(description.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::CompletionDescriptionRequest(request)) =
        host.receive_until(|message| matches!(message, MessageToHost::CompletionDescriptionRequest(_)))
    else {
        panic!("the document asks the host for the description");
    };
    assert_eq!(request, CompletionDescriptionRequest { request_id: request.request_id, path: path.to_string_lossy().into_owned(), entry_id: 12 });
}

/// Covers COMPLETION-143.
#[test]
fn describe_completion_when_host_describes_should_return_the_parts_with_their_classifications() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let mut document = service.open_document(&path, &TextSnapshot::new("shelf.Wa", TextVersion::new(1)));
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut description = document.describe_completion(CompletionItemId::new(12));
    assert!(description.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::CompletionDescriptionRequest(request)) =
        host.receive_until(|message| matches!(message, MessageToHost::CompletionDescriptionRequest(_)))
    else {
        panic!("the document asks the host for the description");
    };
    let parts = vec![
        ProtocolDescriptionPart { text: "void".to_owned(), classification: Some("keyword".to_owned()) },
        ProtocolDescriptionPart { text: " ".to_owned(), classification: None },
        ProtocolDescriptionPart { text: "Plot".to_owned(), classification: Some("type.class".to_owned()) },
        ProtocolDescriptionPart { text: ".".to_owned(), classification: Some("punctuation".to_owned()) },
        ProtocolDescriptionPart { text: "Water".to_owned(), classification: Some("method".to_owned()) },
        ProtocolDescriptionPart { text: "()".to_owned(), classification: Some("punctuation".to_owned()) },
        ProtocolDescriptionPart { text: " (+ 2 overloads)\nWaters the plot é𝄞.".to_owned(), classification: None },
    ];
    host.send(&MessageFromHost::CompletionDescriptionResponse(CompletionDescriptionResponse {
        request_id: request.request_id,
        outcome: CompletionDescriptionOutcome::Described { parts },
    }))
    .expect("the client reads the host's messages");

    // Act
    let result = fake_host.wait_for(description);

    // Assert
    assert_eq!(
        result,
        Some(Ok(CompletionDescription {
            parts: vec![
                DescriptionPart { text: "void".to_owned(), classification: Some(Classification::KEYWORD) },
                DescriptionPart { text: " ".to_owned(), classification: None },
                DescriptionPart { text: "Plot".to_owned(), classification: Some(Classification::TYPE_CLASS) },
                DescriptionPart { text: ".".to_owned(), classification: Some(Classification::PUNCTUATION) },
                DescriptionPart { text: "Water".to_owned(), classification: Some(Classification::METHOD) },
                DescriptionPart { text: "()".to_owned(), classification: Some(Classification::PUNCTUATION) },
                DescriptionPart { text: " (+ 2 overloads)\nWaters the plot é𝄞.".to_owned(), classification: None },
            ],
        }))
    );
}

/// Covers COMPLETION-143.
#[test]
fn describe_completion_when_a_classification_name_is_unknown_should_keep_its_text_as_plain_text() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let mut document = service.open_document(&path, &TextSnapshot::new("shelf.Wa", TextVersion::new(1)));
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut description = document.describe_completion(CompletionItemId::new(12));
    assert!(description.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::CompletionDescriptionRequest(request)) =
        host.receive_until(|message| matches!(message, MessageToHost::CompletionDescriptionRequest(_)))
    else {
        panic!("the document asks the host for the description");
    };
    let parts = vec![
        ProtocolDescriptionPart { text: "void".to_owned(), classification: Some("keyword".to_owned()) },
        ProtocolDescriptionPart { text: "Water".to_owned(), classification: Some("no.such.kind".to_owned()) },
    ];
    host.send(&MessageFromHost::CompletionDescriptionResponse(CompletionDescriptionResponse {
        request_id: request.request_id,
        outcome: CompletionDescriptionOutcome::Described { parts },
    }))
    .expect("the client reads the host's messages");

    // Act
    let result = fake_host.wait_for(description);

    // Assert
    assert_eq!(
        result,
        Some(Ok(CompletionDescription {
            parts: vec![
                DescriptionPart { text: "void".to_owned(), classification: Some(Classification::KEYWORD) },
                DescriptionPart { text: "Water".to_owned(), classification: None },
            ],
        }))
    );
}

#[test]
fn describe_completion_when_host_cancels_should_return_outdated() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let mut document = service.open_document(&path, &TextSnapshot::new("shelf.Wa", TextVersion::new(1)));
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut description = document.describe_completion(CompletionItemId::new(12));
    assert!(description.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::CompletionDescriptionRequest(request)) =
        host.receive_until(|message| matches!(message, MessageToHost::CompletionDescriptionRequest(_)))
    else {
        panic!("the document asks the host for the description");
    };
    host.send(&MessageFromHost::CompletionDescriptionResponse(CompletionDescriptionResponse {
        request_id: request.request_id,
        outcome: CompletionDescriptionOutcome::Cancelled,
    }))
    .expect("the client reads the host's messages");

    // Act
    let result = fake_host.wait_for(description);

    // Assert
    assert_eq!(result, Some(Err(LanguageServiceError::Outdated)));
}

#[test]
fn describe_completion_when_host_fails_should_return_failed_with_its_message() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let mut document = service.open_document(&path, &TextSnapshot::new("shelf.Wa", TextVersion::new(1)));
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut description = document.describe_completion(CompletionItemId::new(12));
    assert!(description.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::CompletionDescriptionRequest(request)) =
        host.receive_until(|message| matches!(message, MessageToHost::CompletionDescriptionRequest(_)))
    else {
        panic!("the document asks the host for the description");
    };
    host.send(&MessageFromHost::CompletionDescriptionResponse(CompletionDescriptionResponse {
        request_id: request.request_id,
        outcome: CompletionDescriptionOutcome::Failed { message: "no symbol for é".to_owned() },
    }))
    .expect("the client reads the host's messages");

    // Act
    let result = fake_host.wait_for(description);

    // Assert
    assert_eq!(result, Some(Err(LanguageServiceError::Failed { message: "no symbol for é".to_owned() })));
}

#[test]
fn describe_completion_when_host_stops_before_answering_should_return_unavailable() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let mut document = service.open_document(&path, &TextSnapshot::new("shelf.Wa", TextVersion::new(1)));
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut description = document.describe_completion(CompletionItemId::new(12));
    assert!(description.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    host.receive_until(|message| matches!(message, MessageToHost::CompletionDescriptionRequest(_))).expect("the document asks the host for the description");
    host.exit();

    // Act
    let result = fake_host.wait_for(description);

    // Assert
    assert!(matches!(result, Some(Err(LanguageServiceError::Unavailable { .. }))), "unexpected result: {result:?}");
}

#[test]
fn describe_completion_when_answer_is_dropped_before_it_arrives_should_cancel_the_request() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let mut document = service.open_document(&path, &TextSnapshot::new("shelf.Wa", TextVersion::new(1)));
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut description = document.describe_completion(CompletionItemId::new(12));
    assert!(description.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::CompletionDescriptionRequest(request)) =
        host.receive_until(|message| matches!(message, MessageToHost::CompletionDescriptionRequest(_)))
    else {
        panic!("the document asks the host for the description");
    };

    // Act
    drop(description);

    // Assert
    let message = host.receive();
    assert_eq!(message, Some(MessageToHost::CancelRequestNotification(CancelRequestNotification { request_id: request.request_id })));
}

#[test]
fn commit_completion_when_called_should_send_the_version_entry_id_and_commit_character() {
    // Arrange
    let path = env::temp_dir().join("Shelf.cs");
    let cases =
        [("a typed commit character", Some('.')), ("a commit character outside the basic multilingual plane", Some('𝄞')), ("no commit character", None)];

    for (case, commit_character) in cases {
        let fake_host = FakeLanguageHost::default();
        let service = CSharpLanguageService::new(fake_host.client());
        let snapshot = TextSnapshot::new("var b = new SB", TextVersion::new(9));
        let mut document = service.open_document(&path, &snapshot);
        let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
        host.send_ready().expect("the client reads the host's messages");

        // Act
        let mut commit = document.commit_completion(&snapshot, CompletionItemId::new(12), commit_character);

        // Assert
        assert!(commit.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "case: {case}: the host has not answered yet");
        let Some(MessageToHost::CompletionCommitRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::CompletionCommitRequest(_)))
        else {
            panic!("case: {case}: the document asks the host for the edits");
        };
        assert_eq!(
            request,
            CompletionCommitRequest { request_id: request.request_id, path: path.to_string_lossy().into_owned(), version: 9, entry_id: 12, commit_character },
            "case: {case}"
        );
    }
}

/// Covers COMPLETION-023.
#[test]
fn commit_completion_when_host_commits_should_return_the_edits_in_bytes_of_that_version() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("é SB", TextVersion::new(5));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut commit = document.commit_completion(&snapshot, CompletionItemId::new(12), None);
    assert!(commit.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::CompletionCommitRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::CompletionCommitRequest(_)))
    else {
        panic!("the document asks the host for the edits");
    };
    let edits = vec![
        DocumentChange { start: Utf16Offset::new(0), end: Utf16Offset::new(0), text: "using 𝄞;\n".to_owned() },
        DocumentChange { start: Utf16Offset::new(2), end: Utf16Offset::new(4), text: "StringBuilder".to_owned() },
    ];
    host.send(&MessageFromHost::CompletionCommitResponse(CompletionCommitResponse {
        request_id: request.request_id,
        outcome: CompletionCommitOutcome::Committed { edits, caret: None },
    }))
    .expect("the client reads the host's messages");

    // Act
    let result = fake_host.wait_for(commit);

    // Assert
    assert_eq!(
        result,
        Some(Ok(CompletionCommit {
            version: TextVersion::new(5),
            edits: vec![TextEdit::insert(ByteOffset::new(0), "using 𝄞;\n"), TextEdit::new(ByteOffset::new(3)..ByteOffset::new(5), "StringBuilder"),],
            caret: None,
        }))
    );
}

/// Covers COMPLETION-023 and COMPLETION-068.
#[test]
fn commit_completion_when_host_gives_a_caret_should_return_it_in_bytes_of_the_edited_text() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("é SB", TextVersion::new(5));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut commit = document.commit_completion(&snapshot, CompletionItemId::new(12), None);
    assert!(commit.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::CompletionCommitRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::CompletionCommitRequest(_)))
    else {
        panic!("the document asks the host for the edits");
    };
    let edits = vec![
        DocumentChange { start: Utf16Offset::new(0), end: Utf16Offset::new(0), text: "using 𝄞;\n".to_owned() },
        DocumentChange { start: Utf16Offset::new(2), end: Utf16Offset::new(4), text: "StringBuilder".to_owned() },
    ];
    // The edited text is "using 𝄞;\né StringBuilder"; 12 UTF-16 code units in, just before "StringBuilder", is byte 15.
    host.send(&MessageFromHost::CompletionCommitResponse(CompletionCommitResponse {
        request_id: request.request_id,
        outcome: CompletionCommitOutcome::Committed { edits, caret: Some(Utf16Offset::new(12)) },
    }))
    .expect("the client reads the host's messages");

    // Act
    let result = fake_host.wait_for(commit);

    // Assert
    let committed = result.expect("the edits arrive").expect("the host committed");
    assert_eq!(committed.caret, Some(ByteOffset::new(15)));
}

#[test]
fn commit_completion_when_host_cancels_should_return_outdated() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("é SB", TextVersion::new(5));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut commit = document.commit_completion(&snapshot, CompletionItemId::new(12), Some(';'));
    assert!(commit.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::CompletionCommitRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::CompletionCommitRequest(_)))
    else {
        panic!("the document asks the host for the edits");
    };
    host.send(&MessageFromHost::CompletionCommitResponse(CompletionCommitResponse {
        request_id: request.request_id,
        outcome: CompletionCommitOutcome::Cancelled,
    }))
    .expect("the client reads the host's messages");

    // Act
    let result = fake_host.wait_for(commit);

    // Assert
    assert_eq!(result, Some(Err(LanguageServiceError::Outdated)));
}

#[test]
fn commit_completion_when_host_fails_should_return_failed_with_its_message() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("é SB", TextVersion::new(5));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut commit = document.commit_completion(&snapshot, CompletionItemId::new(12), None);
    assert!(commit.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::CompletionCommitRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::CompletionCommitRequest(_)))
    else {
        panic!("the document asks the host for the edits");
    };
    host.send(&MessageFromHost::CompletionCommitResponse(CompletionCommitResponse {
        request_id: request.request_id,
        outcome: CompletionCommitOutcome::Failed { message: "no change for é".to_owned() },
    }))
    .expect("the client reads the host's messages");

    // Act
    let result = fake_host.wait_for(commit);

    // Assert
    assert_eq!(result, Some(Err(LanguageServiceError::Failed { message: "no change for é".to_owned() })));
}

#[test]
fn commit_completion_when_host_stops_before_answering_should_return_unavailable() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("é SB", TextVersion::new(5));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut commit = document.commit_completion(&snapshot, CompletionItemId::new(12), None);
    assert!(commit.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    host.receive_until(|message| matches!(message, MessageToHost::CompletionCommitRequest(_))).expect("the document asks the host for the edits");
    host.exit();

    // Act
    let result = fake_host.wait_for(commit);

    // Assert
    assert!(matches!(result, Some(Err(LanguageServiceError::Unavailable { .. }))), "unexpected result: {result:?}");
}

#[test]
fn commit_completion_when_answer_is_dropped_before_it_arrives_should_cancel_the_request() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("é SB", TextVersion::new(5));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut commit = document.commit_completion(&snapshot, CompletionItemId::new(12), None);
    assert!(commit.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::CompletionCommitRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::CompletionCommitRequest(_)))
    else {
        panic!("the document asks the host for the edits");
    };

    // Act
    drop(commit);

    // Assert
    let message = host.receive();
    assert_eq!(message, Some(MessageToHost::CancelRequestNotification(CancelRequestNotification { request_id: request.request_id })));
}

/// Covers INHERIT-030 and INHERIT-031.
#[test]
#[expect(clippy::too_many_lines, reason = "the test checks the request the host receives and every mapped item and target of its answer in order")]
fn inheritance_margin_when_called_should_ask_the_host_for_the_utf16_range_and_map_its_answer() {
    // Arrange
    use rustide_host_protocol::{
        InheritanceMarginItem as ProtocolItem, InheritanceMarginOutcome, InheritanceMarginRequest, InheritanceMarginResponse,
        InheritanceRelationship as ProtocolRelationship, InheritanceTarget as ProtocolTarget,
    };
    use rustide_language::{GlobalImports, InheritanceMarginItem, InheritancePlace, InheritanceRelationship, InheritanceTarget, Utf16Column};
    use rustide_text::LineIndex;

    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let text = "// é𝄞\nclass Shelf : Base { }\n";
    let snapshot = TextSnapshot::new(text, TextVersion::new(4));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let range = ByteOffset::new(16)..ByteOffset::new(snapshot.length().get());

    // Act
    let mut pending = document.inheritance_margin(&snapshot, range, GlobalImports::Included);

    // Assert
    assert!(pending.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::InheritanceMarginRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::InheritanceMarginRequest(_)))
    else {
        panic!("the service asks the host for the inheritance margin");
    };
    assert_eq!(
        request,
        InheritanceMarginRequest {
            request_id: request.request_id,
            path: path.to_string_lossy().into_owned(),
            version: 4,
            start: Utf16Offset::new(13),
            end: Utf16Offset::new(30),
            include_global_imports: true,
        }
    );
    host.send(&MessageFromHost::InheritanceMarginResponse(InheritanceMarginResponse {
        request_id: request.request_id,
        outcome: InheritanceMarginOutcome::Completed {
            items: vec![ProtocolItem {
                line: 2,
                name: "Shelf".to_owned(),
                kind: CompletionEntryKind::Class,
                title: None,
                targets: vec![
                    ProtocolTarget {
                        relationship: ProtocolRelationship::BaseType,
                        name: "Base".to_owned(),
                        kind: CompletionEntryKind::Class,
                        path: Some("C:/Sample/Models.cs".to_owned()),
                        line: Some(1),
                        column: Some(14),
                    },
                    ProtocolTarget {
                        relationship: ProtocolRelationship::InheritedImport,
                        name: "System".to_owned(),
                        kind: CompletionEntryKind::Namespace,
                        path: None,
                        line: None,
                        column: None,
                    },
                ],
            }],
        },
    }))
    .expect("the client reads the host's messages");
    let answer = fake_host.wait_for(pending);

    // Assert
    assert_eq!(
        answer,
        Some(Ok(vec![InheritanceMarginItem {
            line: LineIndex::new(1),
            name: "Shelf".to_owned(),
            kind: CompletionItemKind::Class,
            title: None,
            targets: vec![
                InheritanceTarget {
                    relationship: InheritanceRelationship::BaseType,
                    name: "Base".to_owned(),
                    kind: CompletionItemKind::Class,
                    place: Some(InheritancePlace { path: "C:/Sample/Models.cs".into(), line: LineIndex::new(0), column: Utf16Column::new(13) }),
                },
                InheritanceTarget {
                    relationship: InheritanceRelationship::InheritedImport,
                    name: "System".to_owned(),
                    kind: CompletionItemKind::Namespace,
                    place: None,
                },
            ],
        }]))
    );
}

/// Covers INHERIT-030 and INHERIT-031.
#[test]
fn inheritance_margin_when_global_imports_are_left_out_should_ask_the_host_not_to_list_them() {
    // Arrange
    use rustide_host_protocol::{InheritanceMarginOutcome, InheritanceMarginResponse};
    use rustide_language::GlobalImports;

    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("class Shelf { }", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let cases = [
        ("cancelled", InheritanceMarginOutcome::Cancelled, Err(LanguageServiceError::Outdated)),
        (
            "failed",
            InheritanceMarginOutcome::Failed { message: "no compilation".to_owned() },
            Err(LanguageServiceError::Failed { message: "no compilation".to_owned() }),
        ),
    ];

    for (case, outcome, expected) in cases {
        // Act
        let mut pending = document.inheritance_margin(&snapshot, ByteOffset::new(0)..snapshot.length(), GlobalImports::LeftOut);

        // Assert
        assert!(pending.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
        let Some(MessageToHost::InheritanceMarginRequest(request)) =
            host.receive_until(|message| matches!(message, MessageToHost::InheritanceMarginRequest(_)))
        else {
            panic!("the service asks the host for the inheritance margin");
        };
        assert!(!request.include_global_imports, "case: {case}");
        host.send(&MessageFromHost::InheritanceMarginResponse(InheritanceMarginResponse { request_id: request.request_id, outcome }))
            .expect("the client reads the host's messages");
        assert_eq!(fake_host.wait_for(pending), Some(expected), "case: {case}");
    }
}

/// Covers INHERIT-031: an answer with lines that cannot exist is refused, and one whose place does not fit leaves the target unplaceable.
#[test]
#[expect(clippy::too_many_lines, reason = "the test sends one hostile answer with every impossible line and place and checks each mapped target")]
fn inheritance_margin_when_lines_or_columns_are_impossible_should_leave_them_out() {
    // Arrange
    use rustide_host_protocol::{
        InheritanceMarginItem as ProtocolItem, InheritanceMarginOutcome, InheritanceMarginResponse, InheritanceRelationship as ProtocolRelationship,
        InheritanceTarget as ProtocolTarget,
    };
    use rustide_language::{GlobalImports, InheritanceMarginItem, InheritancePlace, InheritanceRelationship, InheritanceTarget, Utf16Column};
    use rustide_text::LineIndex;

    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("class Shelf { }", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let pending = document.inheritance_margin(&snapshot, ByteOffset::new(0)..snapshot.length(), GlobalImports::Included);
    let Some(MessageToHost::InheritanceMarginRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::InheritanceMarginRequest(_)))
    else {
        panic!("the service asks the host for the inheritance margin");
    };
    host.send(&MessageFromHost::InheritanceMarginResponse(InheritanceMarginResponse {
        request_id: request.request_id,
        outcome: InheritanceMarginOutcome::Completed {
            items: vec![
                ProtocolItem { line: 0, name: "Zero".to_owned(), kind: CompletionEntryKind::Class, title: None, targets: Vec::new() },
                ProtocolItem {
                    line: 1,
                    name: "Shelf".to_owned(),
                    kind: CompletionEntryKind::Class,
                    title: None,
                    targets: vec![
                        ProtocolTarget {
                            relationship: ProtocolRelationship::BaseType,
                            name: "NoLine".to_owned(),
                            kind: CompletionEntryKind::Class,
                            path: Some("C:/Sample/Models.cs".to_owned()),
                            line: Some(0),
                            column: Some(1),
                        },
                        ProtocolTarget {
                            relationship: ProtocolRelationship::BaseType,
                            name: "NoColumn".to_owned(),
                            kind: CompletionEntryKind::Class,
                            path: Some("C:/Sample/Models.cs".to_owned()),
                            line: Some(1),
                            column: Some(0),
                        },
                        ProtocolTarget {
                            relationship: ProtocolRelationship::BaseType,
                            name: "First".to_owned(),
                            kind: CompletionEntryKind::Class,
                            path: Some("C:/Sample/Models.cs".to_owned()),
                            line: Some(1),
                            column: Some(1),
                        },
                    ],
                },
            ],
        },
    }))
    .expect("the client reads the host's messages");

    // Act
    let answer = fake_host.wait_for(pending);

    // Assert
    assert_eq!(
        answer,
        Some(Ok(vec![InheritanceMarginItem {
            line: LineIndex::new(0),
            name: "Shelf".to_owned(),
            kind: CompletionItemKind::Class,
            title: None,
            targets: vec![
                InheritanceTarget { relationship: InheritanceRelationship::BaseType, name: "NoLine".to_owned(), kind: CompletionItemKind::Class, place: None },
                InheritanceTarget {
                    relationship: InheritanceRelationship::BaseType,
                    name: "NoColumn".to_owned(),
                    kind: CompletionItemKind::Class,
                    place: None
                },
                InheritanceTarget {
                    relationship: InheritanceRelationship::BaseType,
                    name: "First".to_owned(),
                    kind: CompletionItemKind::Class,
                    place: Some(InheritancePlace { path: "C:/Sample/Models.cs".into(), line: LineIndex::new(0), column: Utf16Column::new(0) }),
                },
            ],
        }]))
    );
}

/// Covers GODEF-010 and GODEF-013: the place goes out in UTF-16 with the version and the relation, and the places come back unchanged.
#[test]
fn find_symbol_locations_when_host_answers_should_ask_with_the_relation_and_return_the_places() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let opened = TextSnapshot::new("class Shelf; Shelf s;", TextVersion::new(3));
    let snapshot = TextSnapshot::new("/* é𝄞 */\nclass Shelf; Shelf s;", TextVersion::new(4));
    let mut document = service.open_document(&path, &opened);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    document.update(&snapshot, Some(TextChange { start: ByteOffset::new(0), old_end: ByteOffset::new(0), new_end: ByteOffset::new(13) }.into()));
    let sent = SymbolLocation {
        path: "C:/Sample/Models/Shelf.cs".to_owned(),
        start_line: 3,
        start_column: 14,
        end_line: 3,
        end_column: 19,
        code: vec![
            ProtocolDescriptionPart { text: "class".to_owned(), classification: Some("keyword".to_owned()) },
            ProtocolDescriptionPart { text: " ".to_owned(), classification: None },
            ProtocolDescriptionPart { text: "Shelf".to_owned(), classification: Some("type.class".to_owned()) },
        ],
    };
    let expected = LanguageSymbolLocation {
        path: "C:/Sample/Models/Shelf.cs".into(),
        start_line: 3,
        start_column: 14,
        end_line: 3,
        end_column: 19,
        code: vec![
            DescriptionPart { text: "class".to_owned(), classification: Some(Classification::KEYWORD) },
            DescriptionPart { text: " ".to_owned(), classification: None },
            DescriptionPart { text: "Shelf".to_owned(), classification: Some(Classification::TYPE_CLASS) },
        ],
    };
    let expected_answer = SymbolLocations { symbol: "Shelf".to_owned(), locations: vec![expected] };
    let cases = [
        (SymbolRelation::Definition, ProtocolSymbolRelation::Definition),
        (SymbolRelation::Base, ProtocolSymbolRelation::Base),
        (SymbolRelation::Implementation, ProtocolSymbolRelation::Implementation),
    ];

    for (relation, sent_relation) in cases {
        let mut locating = document.find_symbol_locations(&snapshot, ByteOffset::new(21), relation);
        assert!(locating.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
        let Some(MessageToHost::SymbolLocationRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::SymbolLocationRequest(_)))
        else {
            panic!("the service asks the host for the places");
        };
        host.send(&MessageFromHost::SymbolLocationResponse(SymbolLocationResponse {
            request_id: request.request_id,
            outcome: SymbolLocationOutcome::Completed { symbol: "Shelf".to_owned(), locations: vec![sent.clone()] },
        }))
        .expect("the client reads the host's messages");

        // Act
        let result = fake_host.wait_for(locating);

        // Assert
        assert_eq!(request.path, path.to_string_lossy(), "relation: {relation:?}");
        assert_eq!((request.version, request.position, request.relation), (4, Utf16Offset::new(18), sent_relation), "relation: {relation:?}");
        assert_eq!(result, Some(Ok(expected_answer.clone())), "relation: {relation:?}");
    }
}

/// Covers GODEF-015.
#[test]
fn find_symbol_locations_when_a_classification_name_is_unknown_should_keep_its_text_as_plain_text() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("class Shelf { }", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut locating = document.find_symbol_locations(&snapshot, ByteOffset::new(8), SymbolRelation::Implementation);
    assert!(locating.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::SymbolLocationRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::SymbolLocationRequest(_))) else {
        panic!("the service asks the host for the places");
    };
    let code = vec![
        ProtocolDescriptionPart { text: "class".to_owned(), classification: Some("keyword".to_owned()) },
        ProtocolDescriptionPart { text: " Shelf".to_owned(), classification: Some("no.such.kind".to_owned()) },
    ];
    let sent = SymbolLocation { path: "C:/Sample/Shelf.cs".to_owned(), start_line: 1, start_column: 7, end_line: 1, end_column: 12, code };
    host.send(&MessageFromHost::SymbolLocationResponse(SymbolLocationResponse {
        request_id: request.request_id,
        outcome: SymbolLocationOutcome::Completed { symbol: "Shelf".to_owned(), locations: vec![sent] },
    }))
    .expect("the client reads the host's messages");

    // Act
    let result = fake_host.wait_for(locating);

    // Assert
    let codes = result.map(|answer| answer.map(|found| found.locations.into_iter().map(|location| location.code).collect::<Vec<Vec<DescriptionPart>>>()));
    assert_eq!(
        codes,
        Some(Ok(vec![vec![
            DescriptionPart { text: "class".to_owned(), classification: Some(Classification::KEYWORD) },
            DescriptionPart { text: " Shelf".to_owned(), classification: None },
        ]]))
    );
}

/// Covers GODEF-010.
#[test]
fn find_symbol_locations_when_host_does_not_complete_should_return_the_matching_error() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("class Shelf { }", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let cases = [
        ("cancelled", SymbolLocationOutcome::Cancelled, LanguageServiceError::Outdated),
        (
            "failed",
            SymbolLocationOutcome::Failed { message: "no compilation for é".to_owned() },
            LanguageServiceError::Failed { message: "no compilation for é".to_owned() },
        ),
    ];

    for (case, outcome, expected) in cases {
        let mut locating = document.find_symbol_locations(&snapshot, ByteOffset::new(6), SymbolRelation::Definition);
        assert!(locating.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
        let Some(MessageToHost::SymbolLocationRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::SymbolLocationRequest(_)))
        else {
            panic!("the service asks the host for the places");
        };
        host.send(&MessageFromHost::SymbolLocationResponse(SymbolLocationResponse { request_id: request.request_id, outcome }))
            .expect("the client reads the host's messages");

        // Act
        let result = fake_host.wait_for(locating);

        // Assert
        assert_eq!(result, Some(Err(expected)), "case: {case}");
    }
}

/// Covers GODEF-010 and GODEF-012: a host that stops or answers with another message cannot be used, and a dropped request is cancelled.
#[test]
fn find_symbol_locations_when_host_stops_or_answers_another_message_should_not_return_locations() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("class Shelf { }", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut wrong = document.find_symbol_locations(&snapshot, ByteOffset::new(6), SymbolRelation::Definition);
    assert!(wrong.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::SymbolLocationRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::SymbolLocationRequest(_))) else {
        panic!("the service asks the host for the places");
    };
    host.send(&MessageFromHost::DescribeSymbolResponse(DescribeSymbolResponse {
        request_id: request.request_id,
        outcome: DescribeSymbolOutcome::Described { description: None },
    }))
    .expect("the client reads the host's messages");
    let unnoticed = fake_host.wait_for(wrong);
    let mut dropped = document.find_symbol_locations(&snapshot, ByteOffset::new(6), SymbolRelation::Definition);
    assert!(dropped.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::SymbolLocationRequest(cancelled)) = host.receive_until(|message| matches!(message, MessageToHost::SymbolLocationRequest(_))) else {
        panic!("the service asks the host for the places");
    };

    // Act
    drop(dropped);
    let cancellation = host.receive();
    let mut stopped = document.find_symbol_locations(&snapshot, ByteOffset::new(6), SymbolRelation::Definition);
    assert!(stopped.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    host.receive_until(|message| matches!(message, MessageToHost::SymbolLocationRequest(_))).expect("the service asks the host for the places");
    host.exit();
    let unavailable = fake_host.wait_for(stopped);

    // Assert
    assert!(matches!(unnoticed, Some(Err(LanguageServiceError::Unavailable { .. }))), "unexpected result: {unnoticed:?}");
    assert_eq!(cancellation, Some(MessageToHost::CancelRequestNotification(CancelRequestNotification { request_id: cancelled.request_id })));
    assert!(matches!(unavailable, Some(Err(LanguageServiceError::Unavailable { .. }))), "unexpected result: {unavailable:?}");
}

/// Covers SYNTAX-087 and SYNTAX-092: the request names the document and the version, and the UTF-16 places of the answer become byte ranges.
#[test]
fn find_unnecessary_code_when_the_host_answers_should_return_the_byte_range_and_kind_of_every_piece() {
    // Arrange
    use rustide_host_protocol::{
        UnnecessaryCodeKind as ProtocolKind, UnnecessaryCodeOutcome, UnnecessaryCodeRequest, UnnecessaryCodeResponse, UnnecessaryRange,
    };
    use rustide_language::{UnnecessaryCode, UnnecessaryCodeKind};

    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("// é𝄞\nusing System;\nabcdefghij", TextVersion::new(4));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");

    // Act
    let mut pending = document.find_unnecessary_code(&snapshot);

    // Assert
    assert!(pending.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::UnnecessaryCodeRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::UnnecessaryCodeRequest(_))) else {
        panic!("the service asks the host for the unnecessary code");
    };
    assert_eq!(request, UnnecessaryCodeRequest { request_id: request.request_id, path: path.to_string_lossy().into_owned(), version: 4 });
    let piece = |start, length, kind| UnnecessaryRange { start: Utf16Offset::new(start), length, kind };
    let ranges = vec![
        piece(3, 3, ProtocolKind::UnneededThis),
        piece(7, 13, ProtocolKind::UnusedUsing),
        piece(21, 10, ProtocolKind::UnreachableStatement),
        piece(21, 2, ProtocolKind::RedundantCast),
    ];
    host.send(&MessageFromHost::UnnecessaryCodeResponse(UnnecessaryCodeResponse {
        request_id: request.request_id,
        outcome: UnnecessaryCodeOutcome::Completed { ranges },
    }))
    .expect("the client reads the host's messages");
    let found = |start, end, kind| UnnecessaryCode { range: ByteOffset::new(start)..ByteOffset::new(end), kind };
    assert_eq!(
        fake_host.wait_for(pending),
        Some(Ok(vec![
            found(3, 9, UnnecessaryCodeKind::UnneededThis),
            found(10, 23, UnnecessaryCodeKind::UnusedUsing),
            found(24, 34, UnnecessaryCodeKind::UnreachableStatement),
            found(24, 26, UnnecessaryCodeKind::RedundantCast),
        ]))
    );
}

/// Covers SYNTAX-092: a piece that does not fit the text is left out, and the others are kept.
#[test]
fn find_unnecessary_code_when_a_piece_does_not_fit_the_text_should_leave_it_out() {
    // Arrange
    use rustide_host_protocol::{UnnecessaryCodeKind as ProtocolKind, UnnecessaryCodeOutcome, UnnecessaryCodeResponse, UnnecessaryRange};
    use rustide_language::{UnnecessaryCode, UnnecessaryCodeKind};

    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("ab𝄞cd", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let cases = [
        ("it ends past the text", 5, 2),
        ("it begins past the text", 7, 1),
        ("its end is past 32 bits", 1, u32::MAX),
        ("it begins inside a character", 3, 2),
        ("it ends inside a character", 1, 2),
        ("it is empty", 1, 0),
    ];

    for (case, start, length) in cases {
        let mut pending = document.find_unnecessary_code(&snapshot);
        assert!(pending.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
        let Some(MessageToHost::UnnecessaryCodeRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::UnnecessaryCodeRequest(_)))
        else {
            panic!("the service asks the host for the unnecessary code");
        };
        let ranges = vec![
            UnnecessaryRange { start: Utf16Offset::new(0), length: 1, kind: ProtocolKind::RedundantCast },
            UnnecessaryRange { start: Utf16Offset::new(start), length, kind: ProtocolKind::UnreachableStatement },
            UnnecessaryRange { start: Utf16Offset::new(4), length: 2, kind: ProtocolKind::UnneededThis },
        ];
        host.send(&MessageFromHost::UnnecessaryCodeResponse(UnnecessaryCodeResponse {
            request_id: request.request_id,
            outcome: UnnecessaryCodeOutcome::Completed { ranges },
        }))
        .expect("the client reads the host's messages");

        // Act
        let answer = fake_host.wait_for(pending);

        // Assert
        let expected = vec![
            UnnecessaryCode { range: ByteOffset::new(0)..ByteOffset::new(1), kind: UnnecessaryCodeKind::RedundantCast },
            UnnecessaryCode { range: ByteOffset::new(6)..ByteOffset::new(8), kind: UnnecessaryCodeKind::UnneededThis },
        ];
        assert_eq!(answer, Some(Ok(expected)), "case: {case}");
    }
}

/// Covers SYNTAX-087 and SYNTAX-092.
#[test]
fn find_unnecessary_code_when_the_host_does_not_find_it_should_say_why() {
    // Arrange
    use rustide_host_protocol::{UnnecessaryCodeOutcome, UnnecessaryCodeResponse};

    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("class Shelf { }", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let cases = [
        ("nothing found", UnnecessaryCodeOutcome::Completed { ranges: Vec::new() }, Ok(Vec::new())),
        ("cancelled", UnnecessaryCodeOutcome::Cancelled, Err(LanguageServiceError::Outdated)),
        (
            "failed",
            UnnecessaryCodeOutcome::Failed { message: "no analysis".to_owned() },
            Err(LanguageServiceError::Failed { message: "no analysis".to_owned() }),
        ),
    ];

    for (case, outcome, expected) in cases {
        let mut pending = document.find_unnecessary_code(&snapshot);
        assert!(pending.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
        let Some(MessageToHost::UnnecessaryCodeRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::UnnecessaryCodeRequest(_)))
        else {
            panic!("the service asks the host for the unnecessary code");
        };
        host.send(&MessageFromHost::UnnecessaryCodeResponse(UnnecessaryCodeResponse { request_id: request.request_id, outcome }))
            .expect("the client reads the host's messages");

        // Act
        let answer = fake_host.wait_for(pending);

        // Assert
        assert_eq!(answer, Some(expected), "case: {case}");
    }
}

/// Covers SYNTAX-087: an answer that nobody waits for any more is cancelled.
#[test]
fn find_unnecessary_code_when_answer_is_dropped_before_it_arrives_should_cancel_the_request() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("class Shelf { }", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut pending = document.find_unnecessary_code(&snapshot);
    assert!(pending.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::UnnecessaryCodeRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::UnnecessaryCodeRequest(_))) else {
        panic!("the service asks the host for the unnecessary code");
    };

    // Act
    drop(pending);

    // Assert
    let message = host.receive();
    assert_eq!(message, Some(MessageToHost::CancelRequestNotification(CancelRequestNotification { request_id: request.request_id })));
}

/// Covers SYNTAX-087: a language host that ends does not leave the request waiting.
#[test]
fn find_unnecessary_code_when_the_host_exits_should_fail_as_unavailable() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("class Shelf { }", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut pending = document.find_unnecessary_code(&snapshot);
    assert!(pending.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    host.receive_until(|message| matches!(message, MessageToHost::UnnecessaryCodeRequest(_))).expect("the service asks the host for the unnecessary code");

    // Act
    host.exit();

    // Assert
    let answer = fake_host.wait_for(pending);
    assert!(matches!(answer, Some(Err(LanguageServiceError::Unavailable { .. }))), "unexpected answer: {answer:?}");
}

/// Covers AGENTS.md rule 24: an answer of the wrong kind is named, and not written out with everything in it.
#[test]
fn find_diagnostics_when_the_host_answers_with_another_message_should_name_only_its_kind() {
    // Arrange
    use rustide_host_protocol::{UnnecessaryCodeOutcome, UnnecessaryCodeResponse};

    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("class Shelf { }", TextVersion::new(1));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut pending = document.find_diagnostics(&snapshot);
    assert!(pending.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::DiagnosticsRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::DiagnosticsRequest(_))) else {
        panic!("the service asks the host for the diagnostics");
    };
    let outcome = UnnecessaryCodeOutcome::Failed { message: "long".repeat(10_000) };

    // Act
    host.send(&MessageFromHost::UnnecessaryCodeResponse(UnnecessaryCodeResponse { request_id: request.request_id, outcome }))
        .expect("the client reads the host's messages");

    // Assert
    let answer = fake_host.wait_for(pending);
    let expected = LanguageServiceError::Unavailable { reason: "the host answered with UnnecessaryCodeResponse".to_owned() };
    assert_eq!(answer, Some(Err(expected)));
}

/// Covers DIAG-040 and DIAG-041: the request names the document and the version, and each outcome of the answer becomes a result.
#[test]
fn find_diagnostics_when_the_host_answers_should_say_what_came_of_it() {
    // Arrange
    use rustide_host_protocol::{DiagnosticsOutcome, DiagnosticsRequest, DiagnosticsResponse};
    use rustide_language::DocumentDiagnostics;

    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("class Shelf { }", TextVersion::new(4));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let cases = [
        (
            "nothing found",
            DiagnosticsOutcome::Completed { diagnostics: Vec::new(), omitted_count: 0, is_syntax_only: true },
            Ok(DocumentDiagnostics { is_syntax_only: true, ..DocumentDiagnostics::default() }),
        ),
        ("cancelled", DiagnosticsOutcome::Cancelled, Err(LanguageServiceError::Outdated)),
        ("failed", DiagnosticsOutcome::Failed { message: "no analysis".to_owned() }, Err(LanguageServiceError::Failed { message: "no analysis".to_owned() })),
    ];

    for (case, outcome, expected) in cases {
        // Act
        let mut pending = document.find_diagnostics(&snapshot);

        // Assert
        assert!(pending.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
        let Some(MessageToHost::DiagnosticsRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::DiagnosticsRequest(_))) else {
            panic!("the service asks the host for the diagnostics");
        };
        assert_eq!(request, DiagnosticsRequest { request_id: request.request_id, path: path.to_string_lossy().into_owned(), version: 4 });
        host.send(&MessageFromHost::DiagnosticsResponse(DiagnosticsResponse { request_id: request.request_id, outcome }))
            .expect("the client reads the host's messages");
        assert_eq!(fake_host.wait_for(pending), Some(expected), "case: {case}");
    }
}

/// Covers QUICKACT-022: the request names the document, the version and the selection in code units, and the answer becomes a list for that version.
#[test]
fn find_quick_actions_when_the_host_answers_should_return_the_list_for_the_text() {
    // Arrange
    use rustide_host_protocol::{QuickActionListId as ProtocolListId, QuickActionsOutcome, QuickActionsRequest, QuickActionsResponse};
    use rustide_language::{QuickActionList, QuickActionListId};

    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("// é𝄞\nclass A { }", TextVersion::new(4));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");

    // Act
    let mut pending = document.find_quick_actions(&snapshot, ByteOffset::new(9)..ByteOffset::new(10));

    // Assert
    assert!(document.has_quick_actions());
    assert!(pending.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::QuickActionsRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::QuickActionsRequest(_))) else {
        panic!("the service asks the host for the quick actions");
    };
    let expected = QuickActionsRequest {
        request_id: request.request_id,
        path: path.to_string_lossy().into_owned(),
        version: 4,
        start: Utf16Offset::new(6),
        end: Utf16Offset::new(7),
    };
    assert_eq!(request, expected);
    let outcome = QuickActionsOutcome::Listed { list: ProtocolListId::new(3), actions: Vec::new() };
    host.send(&MessageFromHost::QuickActionsResponse(QuickActionsResponse { request_id: request.request_id, outcome }))
        .expect("the client reads the host's messages");
    let list = QuickActionList { id: QuickActionListId::new(3), version: TextVersion::new(4), actions: Vec::new() };
    assert_eq!(fake_host.wait_for(pending), Some(Ok(list)));
}

/// Covers QUICKACT-026: there is one request at a time in the window, whichever document asks, so the one before it is cancelled and fails as outdated.
#[test]
fn find_quick_actions_when_another_document_asked_before_should_cancel_that_request() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let snapshot = TextSnapshot::new("class Shelf { }", TextVersion::new(1));
    let mut first = service.open_document(&env::temp_dir().join("Shelf.cs"), &snapshot);
    let mut second = service.open_document(&env::temp_dir().join("Garden.cs"), &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let caret = ByteOffset::new(0)..ByteOffset::new(0);
    let outdated = first.find_quick_actions(&snapshot, caret.clone());
    let Some(MessageToHost::QuickActionsRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::QuickActionsRequest(_))) else {
        panic!("the service asks the host for the quick actions");
    };

    // Act
    let _current = second.find_quick_actions(&snapshot, caret);

    // Assert
    let message = host.receive();
    assert_eq!(message, Some(MessageToHost::CancelRequestNotification(CancelRequestNotification { request_id: request.request_id })));
    assert_eq!(fake_host.wait_for(outdated), Some(Err(LanguageServiceError::Outdated)));
}

/// Covers QUICKACT-017 and QUICKACT-026: a language host that ends does not leave the requests waiting.
#[test]
fn find_quick_actions_when_the_host_exits_should_fail_as_unavailable() {
    // Arrange
    use rustide_language::{QuickActionId, QuickActionListId};

    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let snapshot = TextSnapshot::new("class Shelf { }", TextVersion::new(1));
    let mut document = service.open_document(&env::temp_dir().join("Shelf.cs"), &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let list = document.find_quick_actions(&snapshot, ByteOffset::new(0)..ByteOffset::new(0));
    let changes = document.quick_action_changes(&snapshot, QuickActionListId::new(1), QuickActionId::new(1));
    host.receive_until(|message| matches!(message, MessageToHost::QuickActionChangesRequest(_))).expect("the service asks the host for the changes");

    // Act
    host.exit();

    // Assert
    let answer = fake_host.wait_for(list);
    assert!(matches!(answer, Some(Err(LanguageServiceError::Unavailable { .. }))), "unexpected answer: {answer:?}");
    let second_answer = fake_host.wait_for(changes);
    assert!(matches!(second_answer, Some(Err(LanguageServiceError::Unavailable { .. }))), "unexpected answer: {second_answer:?}");
}

/// Covers QUICKACT-024: the request names the document, the version, the list and the action, and asks for no fix of everything.
#[test]
fn quick_action_changes_when_the_host_answers_should_return_what_would_change() {
    // Arrange
    use rustide_host_protocol::{
        QuickActionChangesOutcome, QuickActionChangesRequest, QuickActionChangesResponse, QuickActionListId as ProtocolListId, QuickActionNumber,
    };
    use rustide_language::{QuickActionChanges, QuickActionId, QuickActionListId};

    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("class Shelf { }", TextVersion::new(4));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");

    // Act
    let mut pending = document.quick_action_changes(&snapshot, QuickActionListId::new(3), QuickActionId::new(5));

    // Assert
    assert!(pending.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::QuickActionChangesRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::QuickActionChangesRequest(_)))
    else {
        panic!("the service asks the host for the changes");
    };
    let expected = QuickActionChangesRequest {
        request_id: request.request_id,
        path: path.to_string_lossy().into_owned(),
        version: 4,
        list: ProtocolListId::new(3),
        action: QuickActionNumber::new(5),
        fix_all: None,
    };
    assert_eq!(request, expected);
    host.send(&MessageFromHost::QuickActionChangesResponse(QuickActionChangesResponse {
        request_id: request.request_id,
        outcome: QuickActionChangesOutcome::Expired {},
    }))
    .expect("the client reads the host's messages");
    assert_eq!(fake_host.wait_for(pending), Some(Ok(QuickActionChanges::Expired)));
}

/// A service and what plays its host, with a text for the documents of the tests.
struct RenameHost {
    /// The host that the service starts.
    fake_host: FakeLanguageHost,
    /// The service, for further documents.
    service: CSharpLanguageService,
    /// The text.
    snapshot: TextSnapshot,
}

impl RenameHost {
    /// Creates the service. Nothing is open yet.
    fn new() -> Self {
        let fake_host = FakeLanguageHost::default();
        let service = CSharpLanguageService::new(fake_host.client());
        Self { fake_host, service, snapshot: TextSnapshot::new("// é𝄞\nclass Shelf { }", TextVersion::new(4)) }
    }
}

/// Returns the target of a rename at the byte 15, in other methods of the name and in strings too.
fn rename_target() -> RenameTarget {
    RenameTarget { position: ByteOffset::new(15), has_overloads: true, has_comments: false, has_strings: true }
}

/// Covers RENAME-026 and RENAME-028: the requests name the document, the version, the position in code units, what is renamed too and the new name, and their
/// answers come back.
#[test]
fn rename_when_the_host_answers_should_return_its_answers() {
    // Arrange
    let RenameHost { fake_host, service, snapshot } = RenameHost::new();
    let path = env::temp_dir().join("Shelf.cs");
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");

    // Act
    let places = document.find_rename_places(&snapshot, rename_target());
    let changes = document.rename(&snapshot, rename_target(), "Rack");

    // Assert
    assert!(document.can_rename());
    let Some(MessageToHost::RenamePlacesRequest(asked)) = host.receive_until(|message| matches!(message, MessageToHost::RenamePlacesRequest(_))) else {
        panic!("the service asks the host for the places");
    };
    let Some(MessageToHost::RenameRequest(wanted)) = host.receive() else { panic!("the service asks the host for the edits, and cancels nothing") };
    let (path, position) = (path.to_string_lossy().into_owned(), Utf16Offset::new(12));
    let expected = RenamePlacesRequest {
        request_id: asked.request_id,
        path: path.clone(),
        version: 4,
        position,
        include_overloads: true,
        include_comments: false,
        include_strings: true,
    };
    let expected_edits = RenameRequest {
        request_id: wanted.request_id,
        path,
        version: 4,
        position,
        include_overloads: true,
        include_comments: false,
        include_strings: true,
        new_name: "Rack".to_owned(),
    };
    assert_eq!((&asked, &wanted), (&expected, &expected_edits));
    host.send(&MessageFromHost::RenamePlacesResponse(RenamePlacesResponse { request_id: asked.request_id, outcome: RenamePlacesOutcome::TooMany {} }))
        .expect("the client reads the host's messages");
    host.send(&MessageFromHost::RenameResponse(RenameResponse { request_id: wanted.request_id, outcome: RenameOutcome::InvalidName {} }))
        .expect("the client reads the host's messages");
    assert_eq!(fake_host.wait_for(places), Some(Ok(RenamePlaces::TooMany)));
    assert_eq!(fake_host.wait_for(changes), Some(Ok(RenameChanges::InvalidName)));
}

/// Covers RENAME-033: there is one request of each kind at a time in the window, whichever document asks, so the one before it is cancelled.
#[test]
fn rename_when_another_document_asked_before_should_cancel_that_request() {
    // Arrange
    let RenameHost { fake_host, service, snapshot } = RenameHost::new();
    let mut first = service.open_document(&env::temp_dir().join("Shelf.cs"), &snapshot);
    let mut second = service.open_document(&env::temp_dir().join("Garden.cs"), &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let outdated_places = first.find_rename_places(&snapshot, rename_target());
    let outdated_changes = first.rename(&snapshot, rename_target(), "Rack");
    let Some(MessageToHost::RenamePlacesRequest(places)) = host.receive_until(|message| matches!(message, MessageToHost::RenamePlacesRequest(_))) else {
        panic!("the service asks the host for the places");
    };
    let Some(MessageToHost::RenameRequest(changes)) = host.receive() else { panic!("the service asks the host for the edits") };

    // Act
    let _places = second.find_rename_places(&snapshot, rename_target());
    let after_places = host.receive();
    host.receive().expect("the second request for places follows");
    let _changes = second.rename(&snapshot, rename_target(), "Rack");
    let after_changes = host.receive();

    // Assert
    let cancelled = |request_id| Some(MessageToHost::CancelRequestNotification(CancelRequestNotification { request_id }));
    assert_eq!((after_places, after_changes), (cancelled(places.request_id), cancelled(changes.request_id)));
    assert_eq!(fake_host.wait_for(outdated_places), Some(Err(LanguageServiceError::Outdated)));
    assert_eq!(fake_host.wait_for(outdated_changes), Some(Err(LanguageServiceError::Outdated)));
}

/// Covers RENAME-033: who gives a rename up cancels its request, and a language host that ends does not leave one waiting.
#[test]
fn rename_when_given_up_or_the_host_exits_should_end_the_requests() {
    // Arrange
    let RenameHost { fake_host, service, snapshot } = RenameHost::new();
    let mut document = service.open_document(&env::temp_dir().join("Shelf.cs"), &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let given_up = document.rename(&snapshot, rename_target(), "Rack");
    let Some(MessageToHost::RenameRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::RenameRequest(_))) else {
        panic!("the service asks the host for the edits");
    };

    // Act
    drop(given_up);
    let cancelled = host.receive();
    let places = document.find_rename_places(&snapshot, rename_target());
    let changes = document.rename(&snapshot, rename_target(), "Rack");
    host.receive_until(|message| matches!(message, MessageToHost::RenameRequest(_))).expect("the service asks the host for the edits again");
    host.exit();

    // Assert
    assert_eq!(cancelled, Some(MessageToHost::CancelRequestNotification(CancelRequestNotification { request_id: request.request_id })));
    let (places, changes) = (fake_host.wait_for(places), fake_host.wait_for(changes));
    assert!(matches!(places, Some(Err(LanguageServiceError::Unavailable { .. }))), "unexpected answer: {places:?}");
    assert!(matches!(changes, Some(Err(LanguageServiceError::Unavailable { .. }))), "unexpected answer: {changes:?}");
}
