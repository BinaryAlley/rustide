//! Integration tests for [`LanguageDocument`]: the defaults of the completion calls, which a language that offers no
//! completion leaves.

use std::task::{Context, Poll, Waker};

use rustide_language::{
    CompletionItemId, CompletionTrigger, DocumentDiagnostics, FormattingScope, FormattingStyle, FormattingTrigger, GlobalImports, ImportsAction,
    LanguageDocument, LanguageServiceError, QuickActionId, QuickActionListId, ReferenceSearchStep, SymbolLocations, SymbolRelation,
    fixtures::FakeLanguageDocumentWithoutCompletion,
};
use rustide_text::{ByteOffset, LineEnding, TextSnapshot, TextVersion};

#[test]
fn complete_when_the_language_offers_no_completion_should_answer_at_once_that_no_list_opens() {
    // Arrange
    let mut document = FakeLanguageDocumentWithoutCompletion;
    let snapshot = TextSnapshot::new("class Garden\n{\n    p\n}\n", TextVersion::new(3));
    let cases = [
        ("invoked", ByteOffset::new(0), CompletionTrigger::Invoked),
        ("a typed letter", ByteOffset::new(20), CompletionTrigger::Typed('p')),
        ("a typed dot at the end", snapshot.length(), CompletionTrigger::Typed('.')),
    ];

    for (case, caret, trigger) in cases {
        // Act
        let mut pending = document.complete(&snapshot, caret, trigger);

        // Assert
        assert_eq!(pending.as_mut().poll(&mut Context::from_waker(Waker::noop())), Poll::Ready(Ok(None)), "case: {case}");
    }
}

/// Covers IMMEDIATE-030: a language that completes no inputs says at once that no list opens.
#[test]
fn complete_input_when_the_language_offers_no_completion_should_answer_at_once_that_no_list_opens() {
    // Arrange
    let mut document = FakeLanguageDocumentWithoutCompletion;
    let snapshot = TextSnapshot::new("class Garden\n{\n    p\n}\n", TextVersion::new(3));
    let input = TextSnapshot::new("bed.", TextVersion::new(1));

    // Act
    let mut pending = document.complete_input(&snapshot, ByteOffset::new(19), &input, input.length(), CompletionTrigger::Typed('.'));

    // Assert
    assert_eq!(pending.as_mut().poll(&mut Context::from_waker(Waker::noop())), Poll::Ready(Ok(None)));
}

#[test]
fn describe_completion_when_the_language_offers_no_completion_should_fail_at_once_as_unavailable() {
    // Arrange
    let mut document = FakeLanguageDocumentWithoutCompletion;

    // Act
    let mut pending = document.describe_completion(CompletionItemId::new(1));

    // Assert
    let answer = pending.as_mut().poll(&mut Context::from_waker(Waker::noop()));
    assert!(matches!(answer, Poll::Ready(Err(LanguageServiceError::Unavailable { .. }))), "unexpected answer: {answer:?}");
}

#[test]
fn commit_completion_when_the_language_offers_no_completion_should_fail_at_once_as_unavailable() {
    // Arrange
    let mut document = FakeLanguageDocumentWithoutCompletion;
    let snapshot = TextSnapshot::new("class Garden\n", TextVersion::new(1));
    let cases = [("by a key", None), ("by a typed character", Some('.'))];

    for (case, commit_character) in cases {
        // Act
        let mut pending = document.commit_completion(&snapshot, CompletionItemId::new(1), commit_character);

        // Assert
        let answer = pending.as_mut().poll(&mut Context::from_waker(Waker::noop()));
        assert!(matches!(answer, Poll::Ready(Err(LanguageServiceError::Unavailable { .. }))), "case: {case}: unexpected answer: {answer:?}");
    }
}

/// Covers REFHINT-001: a language that counts nothing says so at once, and no number is shown.
#[test]
fn count_references_when_the_language_counts_nothing_should_answer_none_at_once() {
    // Arrange
    let mut document = FakeLanguageDocumentWithoutCompletion;
    let snapshot = TextSnapshot::new("class Garden\n", TextVersion::new(1));

    // Act
    let mut pending = document.count_references(&snapshot, ByteOffset::new(6), 99);

    // Assert
    let answer = pending.as_mut().poll(&mut Context::from_waker(Waker::noop()));
    assert!(matches!(answer, Poll::Ready(Ok(None))), "unexpected answer: {answer:?}");
}

/// Covers SYMHIGH-001: a language that marks no symbols says so at once.
#[test]
fn highlight_symbol_when_the_language_marks_nothing_should_answer_an_empty_list_at_once() {
    // Arrange
    let mut document = FakeLanguageDocumentWithoutCompletion;
    let snapshot = TextSnapshot::new("class Garden\n", TextVersion::new(1));

    // Act
    let mut pending = document.highlight_symbol(&snapshot, ByteOffset::new(6));

    // Assert
    let answer = pending.as_mut().poll(&mut Context::from_waker(Waker::noop()));
    assert_eq!(answer, Poll::Ready(Ok(Vec::new())));
}

/// Covers SYMINFO-004: a language that describes no symbols says so at once.
#[test]
fn describe_symbol_when_the_language_describes_nothing_should_answer_none_at_once() {
    // Arrange
    let mut document = FakeLanguageDocumentWithoutCompletion;
    let snapshot = TextSnapshot::new("class Garden\n", TextVersion::new(1));

    // Act
    let mut pending = document.describe_symbol(&snapshot, ByteOffset::new(6));

    // Assert
    let answer = pending.as_mut().poll(&mut Context::from_waker(Waker::noop()));
    assert_eq!(answer, Poll::Ready(Ok(None)));
}

/// Covers INHERIT-030: a language that finds no inheritance relationships says so at once.
#[test]
fn inheritance_margin_when_the_language_finds_nothing_should_answer_an_empty_list_at_once() {
    // Arrange
    let mut document = FakeLanguageDocumentWithoutCompletion;
    let snapshot = TextSnapshot::new("class Garden\n", TextVersion::new(1));

    // Act
    let mut pending = document.inheritance_margin(&snapshot, ByteOffset::new(0)..snapshot.length(), GlobalImports::Included);

    // Assert
    let answer = pending.as_mut().poll(&mut Context::from_waker(Waker::noop()));
    assert!(matches!(&answer, Poll::Ready(Ok(items)) if items.is_empty()), "unexpected answer: {answer:?}");
}

/// Covers GODEF-002 to GODEF-004 and GODEF-006: a language that finds no places answers at once with no symbol and no places.
#[test]
fn find_symbol_locations_when_the_language_finds_no_places_should_answer_no_symbol_and_no_places_at_once() {
    // Arrange
    let mut document = FakeLanguageDocumentWithoutCompletion;
    let snapshot = TextSnapshot::new("class Garden\n", TextVersion::new(1));

    for relation in [SymbolRelation::Definition, SymbolRelation::Base, SymbolRelation::Implementation] {
        // Act
        let mut pending = document.find_symbol_locations(&snapshot, ByteOffset::new(6), relation);

        // Assert
        let answer = pending.as_mut().poll(&mut Context::from_waker(Waker::noop()));
        assert_eq!(answer, Poll::Ready(Ok(SymbolLocations::default())), "relation: {relation:?}");
    }
}

/// Covers FINDREF-012: the search of a language that finds no references is over at once without a symbol.
#[test]
fn find_references_when_the_language_finds_none_should_be_over_at_once_without_a_symbol() {
    // Arrange
    let mut document = FakeLanguageDocumentWithoutCompletion;
    let snapshot = TextSnapshot::new("class Garden\n", TextVersion::new(1));

    // Act
    let mut search = document.find_references(&snapshot, ByteOffset::new(6));

    // Assert
    let step = search.next().as_mut().poll(&mut Context::from_waker(Waker::noop()));
    assert_eq!(step, Poll::Ready(Ok(ReferenceSearchStep::Finished { symbol: String::new(), has_more: false })));
}

/// Covers SYNTAX-087: a language that finds no unnecessary code says so at once.
#[test]
fn find_unnecessary_code_when_the_language_finds_nothing_should_answer_an_empty_list_at_once() {
    // Arrange
    let mut document = FakeLanguageDocumentWithoutCompletion;
    let snapshot = TextSnapshot::new("class Garden\n", TextVersion::new(1));

    // Act
    let mut pending = document.find_unnecessary_code(&snapshot);

    // Assert
    let answer = pending.as_mut().poll(&mut Context::from_waker(Waker::noop()));
    assert_eq!(answer, Poll::Ready(Ok(Vec::new())));
}

/// Covers DIAG-010: a language that finds nothing wrong says so at once.
#[test]
fn find_diagnostics_when_the_language_finds_nothing_should_answer_none_at_once() {
    // Arrange
    let mut document = FakeLanguageDocumentWithoutCompletion;
    let snapshot = TextSnapshot::new("class Garden\n", TextVersion::new(1));

    // Act
    let mut pending = document.find_diagnostics(&snapshot);

    // Assert
    let answer = pending.as_mut().poll(&mut Context::from_waker(Waker::noop()));
    assert_eq!(answer, Poll::Ready(Ok(DocumentDiagnostics::default())));
}

/// Covers FORMAT-012: a language without a formatter says so, formats nothing by itself, and fails at once when it is asked all the same.
#[test]
fn format_when_the_language_has_no_formatter_should_fail_at_once_as_unavailable() {
    // Arrange
    let mut document = FakeLanguageDocumentWithoutCompletion;
    let snapshot = TextSnapshot::new("class Garden\n", TextVersion::new(1));
    let style = FormattingStyle { indent_size: 4, tab_size: 4, uses_tabs: false, line_ending: LineEnding::LineFeed };

    // Act
    let mut pending = document.format(&snapshot, FormattingScope::Document, style);

    // Assert
    let answer = pending.as_mut().poll(&mut Context::from_waker(Waker::noop()));
    assert!(matches!(answer, Poll::Ready(Err(LanguageServiceError::Unavailable { .. }))), "unexpected answer: {answer:?}");
    assert!(!document.has_formatter());
    for trigger in [FormattingTrigger::Typed(';'), FormattingTrigger::NewLineBetweenBraces, FormattingTrigger::Pasted] {
        assert!(!document.formats_after(trigger), "{trigger:?}");
    }
}

/// Covers USINGS-002: a language that cannot sort imports says so, and fails at once when it is asked all the same.
#[test]
fn organize_imports_when_the_language_cannot_should_fail_at_once_as_unavailable() {
    // Arrange
    let mut document = FakeLanguageDocumentWithoutCompletion;
    let snapshot = TextSnapshot::new("class Garden\n", TextVersion::new(1));

    for action in [ImportsAction::Sort, ImportsAction::RemoveAndSort] {
        // Act
        let mut pending = document.organize_imports(&snapshot, action);

        // Assert
        let answer = pending.as_mut().poll(&mut Context::from_waker(Waker::noop()));
        assert!(matches!(answer, Poll::Ready(Err(LanguageServiceError::Unavailable { .. }))), "unexpected answer: {answer:?}");
        assert!(!document.organizes_imports());
    }
}

/// Covers SYNTAX-083: a language whose service never stops is always in the same run, also after a change, so nothing that failed is asked for again.
#[test]
fn service_run_when_the_language_does_not_tell_its_runs_should_stay_the_same() {
    // Arrange
    let mut document = FakeLanguageDocumentWithoutCompletion;
    let at_first = document.service_run();

    // Act
    document.update(&TextSnapshot::new("class Garden\n", TextVersion::new(1)), None);

    // Assert
    assert_eq!(document.service_run(), at_first);
}

/// Covers QUICKACT-020: a language without quick actions says so, and fails at once when it is asked all the same.
#[test]
fn find_quick_actions_when_the_language_has_none_should_fail_at_once_as_unavailable() {
    // Arrange
    let mut document = FakeLanguageDocumentWithoutCompletion;
    let snapshot = TextSnapshot::new("class Garden\n", TextVersion::new(1));
    let mut context = Context::from_waker(Waker::noop());

    // Act
    let mut list = document.find_quick_actions(&snapshot, ByteOffset::new(0)..ByteOffset::new(0));
    let mut changes = document.quick_action_changes(&snapshot, QuickActionListId::new(1), QuickActionId::new(1));

    // Assert
    assert!(!document.has_quick_actions());
    assert!(matches!(list.as_mut().poll(&mut context), Poll::Ready(Err(LanguageServiceError::Unavailable { .. }))));
    assert!(matches!(changes.as_mut().poll(&mut context), Poll::Ready(Err(LanguageServiceError::Unavailable { .. }))));
}
