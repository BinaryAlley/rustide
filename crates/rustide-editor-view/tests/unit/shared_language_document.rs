//! Unit tests for [`SharedLanguageDocument`].

use std::{
    future::Future,
    path::Path,
    pin::Pin,
    task::{Context, Poll, Waker},
};

use rustide_language::{
    CompletionItemId, CompletionTrigger, FormattedCode, FormattingScope, FormattingStyle, FormattingTrigger, GlobalImports, ImportsAction, ImportsReport,
    LanguageDocument, LanguageService as _, LanguageServiceError, OrganizedImports, QuickActionId, ReferenceSearchStep, RenameTarget, SymbolRelation,
    fixtures::FakeLanguageService,
};
use rustide_text::{ByteOffset, LineEnding, TextSnapshot, TextVersion};

use crate::shared_language_document::SharedLanguageDocument;

/// The text the documents of the tests are opened with.
const TEXT: &str = "class Target;\n";

/// Returns `text` as the version numbered `version`.
fn snapshot(text: &str, version: u64) -> TextSnapshot {
    TextSnapshot::new(text, TextVersion::new(version))
}

/// Returns the owner of a document that `service` opened with [`TEXT`] as the version 1.
fn owner(service: &FakeLanguageService) -> SharedLanguageDocument {
    let opened = snapshot(TEXT, 1);
    SharedLanguageDocument::owning(service.open_document(Path::new("Target.cs"), &opened), opened)
}

/// Returns the answer of `pending` when it is there already.
fn answer_now<F: Future + Unpin>(mut pending: F) -> Option<F::Output> {
    match Pin::new(&mut pending).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(answer) => Some(answer),
        Poll::Pending => None,
    }
}

#[test]
fn update_when_the_owner_is_told_about_a_text_should_tell_the_document() {
    // Arrange
    let service = FakeLanguageService::default();
    let mut document = owner(&service);

    // Act
    document.update(&snapshot("class Other;\n", 2), None);

    // Assert
    let updates = service.updates(0);
    assert_eq!(updates.len(), 1);
    assert!(updates.first().is_some_and(|(given, _)| given.version() == TextVersion::new(2)));
    assert!(!document.is_follower());
}

#[test]
fn update_when_a_follower_is_told_about_a_text_should_tell_the_document_nothing() {
    // Arrange
    let service = FakeLanguageService::default();
    let document = owner(&service);
    let mut follower = document.follower();

    // Act
    follower.update(&snapshot("class Other;\n", 7), None);

    // Assert
    assert_eq!(service.updates(0).len(), 0, "PEEK-006: only the owner tells the document about the text");
    assert!(follower.is_follower());
    assert!(follower.follower().is_follower(), "a follower of a follower follows the same owner");
}

/// Covers DIAG-012: the owner knows of a follower that waits until that one says otherwise or is gone.
#[test]
fn set_waiting_when_followers_wait_should_tell_the_owner_until_none_does() {
    // Arrange
    let service = FakeLanguageService::default();
    let mut document = owner(&service);
    let mut first = document.follower();
    let mut second = first.follower();
    let mut found = vec![document.has_waiting_followers()];

    // Act
    first.set_waiting(true);
    second.set_waiting(true);
    second.set_waiting(true);
    found.push(document.has_waiting_followers());
    first.set_waiting(false);
    found.push(document.has_waiting_followers());
    drop(second);
    found.push(document.has_waiting_followers());
    document.set_waiting(true);
    found.push(document.has_waiting_followers());

    // Assert
    assert_eq!(found, [false, true, true, false, false]);
    assert!(!first.has_waiting_followers(), "a follower asks for nobody");
}

#[test]
fn find_symbol_locations_when_a_follower_asks_should_ask_about_the_text_the_owner_gave_last() {
    // Arrange
    let service = FakeLanguageService::default();
    let mut document = owner(&service);
    let mut follower = document.follower();
    let given = snapshot("class Longer;\n", 2);
    document.update(&given, None);

    // Act
    let answer = answer_now(follower.find_symbol_locations(&snapshot("class Longer;\n", 40), ByteOffset::new(6), SymbolRelation::Definition));

    // Assert
    let calls = service.symbol_location_calls();
    let asked = calls.first().expect("the document was asked");
    assert_eq!(asked.1.version(), given.version(), "the document knows the owner's versions only");
    assert_eq!((asked.2, asked.3), (ByteOffset::new(6), SymbolRelation::Definition));
    assert!(matches!(answer, Some(Ok(_))));
}

#[test]
fn find_symbol_locations_when_the_text_of_the_follower_has_another_length_should_fail_as_outdated() {
    // Arrange
    let service = FakeLanguageService::default();
    let document = owner(&service);
    let mut follower = document.follower();

    // Act
    let answer = answer_now(follower.find_symbol_locations(&snapshot("class Target;\n\n", 1), ByteOffset::new(6), SymbolRelation::Definition));

    // Assert
    assert!(matches!(answer, Some(Err(LanguageServiceError::Outdated))), "the follower's text is not the owner's yet");
    assert_eq!(service.symbol_location_calls().len(), 0, "the document is not asked about a text it does not have");
}

/// Covers FINDREF-001: an editor inside of another view searches from the text that the owner gave last.
#[test]
fn find_references_when_a_follower_asks_should_ask_about_the_text_the_owner_gave_last() {
    // Arrange
    let service = FakeLanguageService::default();
    let mut document = owner(&service);
    let mut follower = document.follower();
    let given = snapshot("class Longer;\n", 2);
    document.update(&given, None);

    // Act
    let searches = [
        follower.find_references(&snapshot("class Longer;\n", 40), ByteOffset::new(6)),
        follower.find_references(&snapshot("class Target;\n\n", 40), ByteOffset::new(6)),
    ];

    // Assert
    let calls = service.reference_searches();
    assert!(matches!(calls.as_slice(), [(_, asked, position)] if asked.version() == given.version() && *position == ByteOffset::new(6)), "{calls:?}");
    let [passed_on, outdated] = searches.map(|mut search| answer_now(search.next()));
    assert!(matches!(passed_on, Some(Ok(ReferenceSearchStep::Finished { .. }))), "{passed_on:?}");
    assert!(matches!(outdated, Some(Err(LanguageServiceError::Outdated))), "{outdated:?}");
}

#[test]
fn ask_when_the_owner_is_gone_should_fail_every_request_of_a_follower_as_outdated() {
    // Arrange
    let service = FakeLanguageService::default();
    let document = owner(&service);
    let mut follower = document.follower();
    let text = snapshot(TEXT, 1);
    let whole = ByteOffset::new(0)..text.length();

    // Act
    drop(document);
    let classified = answer_now(follower.classify(&text, whole.clone()));
    let counted = answer_now(follower.count_references(&text, ByteOffset::new(6), 99));
    let highlighted = answer_now(follower.highlight_symbol(&text, ByteOffset::new(6)));
    let described = answer_now(follower.describe_symbol(&text, ByteOffset::new(6)));
    let inherited = answer_now(follower.inheritance_margin(&text, whole, GlobalImports::LeftOut));
    let found = answer_now(follower.find_symbol_locations(&text, ByteOffset::new(6), SymbolRelation::Definition));

    // Assert
    assert!(service.is_closed(0), "the document closes with its owner, whatever follows it");
    assert!(matches!(classified, Some(Err(LanguageServiceError::Outdated))));
    assert!(matches!(counted, Some(Err(LanguageServiceError::Outdated))));
    assert!(matches!(highlighted, Some(Err(LanguageServiceError::Outdated))));
    assert!(matches!(described, Some(Err(LanguageServiceError::Outdated))));
    assert!(matches!(inherited, Some(Err(LanguageServiceError::Outdated))));
    assert!(matches!(found, Some(Err(LanguageServiceError::Outdated))));
    assert_eq!(follower.service_run(), 0);
}

#[test]
fn ask_when_a_follower_has_the_text_of_the_owner_should_pass_every_question_about_the_text_on() {
    // Arrange
    let service = FakeLanguageService::default();
    let document = owner(&service);
    let mut follower = document.follower();
    let text = snapshot(TEXT, 30);
    let whole = ByteOffset::new(0)..text.length();

    // Act
    let classified = answer_now(follower.classify(&text, whole.clone()));
    let counted = answer_now(follower.count_references(&text, ByteOffset::new(6), 99));
    let highlighted = answer_now(follower.highlight_symbol(&text, ByteOffset::new(6)));
    let described = answer_now(follower.describe_symbol(&text, ByteOffset::new(6)));
    let inherited = answer_now(follower.inheritance_margin(&text, whole, GlobalImports::LeftOut));

    // Assert
    let owned = TextVersion::new(1);
    assert!(service.classify_calls().first().is_some_and(|call| call.1.version() == owned));
    assert_eq!(service.count_calls().len(), 1);
    assert!(service.highlight_calls().first().is_some_and(|call| call.1.version() == owned));
    assert!(service.information_calls().first().is_some_and(|call| call.1.version() == owned));
    assert!(service.inheritance_calls().first().is_some_and(|call| call.1.version() == owned));
    assert!(matches!(classified, Some(Ok(_))));
    assert!(matches!(counted, Some(Ok(_))));
    assert!(matches!(highlighted, Some(Ok(_))));
    assert!(matches!(described, Some(Ok(_))));
    assert!(matches!(inherited, Some(Ok(_))));
}

#[test]
fn complete_when_a_follower_asks_should_answer_no_list_and_ask_the_document_nothing() {
    // Arrange
    let service = FakeLanguageService::default();
    let document = owner(&service);
    let mut follower = document.follower();
    let text = snapshot(TEXT, 1);

    // Act
    let list = answer_now(follower.complete(&text, ByteOffset::new(6), CompletionTrigger::Invoked));
    let description = answer_now(follower.describe_completion(CompletionItemId::new(0)));
    let commit = answer_now(follower.commit_completion(&text, CompletionItemId::new(0), None));

    // Assert
    assert!(matches!(list, Some(Ok(None))), "PEEK-007: a follower changes no text, so it lists nothing to insert");
    assert!(matches!(description, Some(Err(LanguageServiceError::Outdated))));
    assert!(matches!(commit, Some(Err(LanguageServiceError::Outdated))));
    assert!(service.complete_calls().is_empty() && service.describe_calls().is_empty() && service.commit_calls().is_empty());
}

#[test]
fn complete_when_the_owner_asks_should_ask_the_document() {
    // Arrange
    let service = FakeLanguageService::default();
    let mut document = owner(&service);
    let text = snapshot(TEXT, 1);

    // Act
    let list = answer_now(document.complete(&text, ByteOffset::new(6), CompletionTrigger::Invoked));
    let description = answer_now(document.describe_completion(CompletionItemId::new(0)));
    let commit = answer_now(document.commit_completion(&text, CompletionItemId::new(0), None));

    // Assert
    assert!(list.is_some() && description.is_some() && commit.is_some());
    assert_eq!((service.complete_calls().len(), service.describe_calls().len(), service.commit_calls().len()), (1, 1, 1));
}

/// Covers IMMEDIATE-030: the list belongs to the input, so owner and follower ask for it, about the text that the document has.
#[test]
fn complete_input_when_owner_and_follower_ask_should_ask_the_document_about_the_text_the_owner_gave() {
    // Arrange
    let service = FakeLanguageService::default();
    let mut document = owner(&service);
    let mut follower = document.follower();
    let input = snapshot("Tar", 7);
    let (place, caret) = (ByteOffset::new(6), ByteOffset::new(3));

    // Act
    let owned = answer_now(document.complete_input(&snapshot(TEXT, 1), place, &input, caret, CompletionTrigger::Invoked));
    let passed_on = answer_now(follower.complete_input(&snapshot(TEXT, 30), place, &input, caret, CompletionTrigger::Typed('r')));
    let outdated = answer_now(follower.complete_input(&snapshot("class Longer;\n\n", 31), place, &input, caret, CompletionTrigger::Invoked));

    // Assert
    assert!(matches!((owned, passed_on), (Some(Ok(_)), Some(Ok(_)))));
    assert!(matches!(outdated, Some(Err(LanguageServiceError::Outdated))));
    let asked: Vec<_> =
        service.input_completions().into_iter().map(|call| (call.snapshot.version(), call.place, call.input.to_text(), call.caret, call.trigger)).collect();
    let expected = |trigger| (TextVersion::new(1), place, "Tar".to_owned(), caret, trigger);
    assert_eq!(asked, [expected(CompletionTrigger::Invoked), expected(CompletionTrigger::Typed('r'))]);
}

/// Covers PEEK-007 for FORMAT-001: only the editor that owns the document formats it, since a follower changes no text.
#[test]
fn format_when_owner_and_follower_ask_should_ask_the_document_for_the_owner_only() {
    // Arrange
    let service = FakeLanguageService::default();
    service.format_after(vec![FormattingTrigger::Pasted]);
    let mut document = owner(&service);
    let mut follower = document.follower();
    let text = snapshot(TEXT, 1);
    let style = FormattingStyle { indent_size: 4, tab_size: 4, uses_tabs: false, line_ending: LineEnding::LineFeed };

    // Act
    let owned = answer_now(document.format(&text, FormattingScope::Document, style));
    let refused = answer_now(follower.format(&text, FormattingScope::Document, style));

    // Assert
    assert!(matches!(owned, Some(Ok(_))));
    assert!(matches!(refused, Some(Err(LanguageServiceError::Outdated))));
    assert_eq!(service.format_calls().len(), 1);
    assert_eq!((document.has_formatter(), follower.has_formatter()), (true, false));
    assert_eq!((document.formats_after(FormattingTrigger::Pasted), follower.formats_after(FormattingTrigger::Pasted)), (true, false));
}

/// Covers USINGS-003: a follower that only shows the text changes no using directives. One that edits it asks through the owner, and its answer is about its
/// own version of the text.
#[test]
fn organize_imports_when_owner_and_followers_ask_should_ask_the_document_for_those_that_edit() {
    // Arrange
    let service = FakeLanguageService::default();
    service.offer_organizing_imports();
    let mut document = owner(&service);
    let (mut showing, mut editing) = (document.follower(), document.follower().for_editing());
    let report = ImportsReport { removed_count: 1, left_undone: Vec::new() };
    let organized = |version: u64| OrganizedImports { code: FormattedCode { version: TextVersion::new(version), edits: Vec::new() }, report: report.clone() };

    // Act
    let offered = [&document, &showing, &editing].map(LanguageDocument::organizes_imports);
    let refused = answer_now(showing.organize_imports(&snapshot(TEXT, 9), ImportsAction::Sort));
    let owned = document.organize_imports(&snapshot(TEXT, 1), ImportsAction::Sort);
    let followed = editing.organize_imports(&snapshot(TEXT, 9), ImportsAction::RemoveAndSort);
    let outdated = editing.organize_imports(&snapshot(TEXT, 9), ImportsAction::Sort);
    for (call, version) in [1, 1, 7].into_iter().enumerate() {
        service.answer_organize_with(call, Ok(organized(version)));
    }

    // Assert
    assert_eq!(offered, [true, false, true]);
    assert_eq!(refused, Some(Err(LanguageServiceError::Outdated)));
    assert_eq!((answer_now(owned), answer_now(followed)), (Some(Ok(organized(1))), Some(Ok(organized(9)))));
    assert_eq!(answer_now(outdated), Some(Err(LanguageServiceError::Outdated)), "an answer for another text");
    let calls: Vec<_> = service.organize_calls().into_iter().map(|(text, action)| (text.version().get(), action)).collect();
    assert_eq!(calls, [(1, ImportsAction::Sort), (1, ImportsAction::RemoveAndSort), (1, ImportsAction::Sort)]);
}

/// Covers RENAME-001: a follower that only shows the text renames nothing. One that edits it asks through the owner, for the text that the owner gave.
#[test]
fn rename_when_owner_and_followers_ask_should_ask_the_document_for_those_that_edit() {
    // Arrange
    let service = FakeLanguageService::default();
    service.offer_rename();
    let mut document = owner(&service);
    let (mut showing, mut editing) = (document.follower(), document.follower().for_editing());
    let target = RenameTarget { position: ByteOffset::new(2), ..RenameTarget::default() };

    // Act
    let offered = [&document, &showing, &editing].map(LanguageDocument::can_rename);
    let refused = answer_now(showing.find_rename_places(&snapshot(TEXT, 9), target));
    let refused_edits = answer_now(showing.rename(&snapshot(TEXT, 9), target, "Rack"));
    let _places = (document.find_rename_places(&snapshot(TEXT, 1), target), editing.find_rename_places(&snapshot(TEXT, 9), target));
    let _changes = (document.rename(&snapshot(TEXT, 1), target, "Rack"), editing.rename(&snapshot(TEXT, 9), target, "Shelf"));

    // Assert
    assert_eq!(offered, [true, false, true]);
    assert_eq!((refused, refused_edits), (Some(Err(LanguageServiceError::Outdated)), Some(Err(LanguageServiceError::Outdated))));
    let places: Vec<_> = service.rename_places_calls().into_iter().map(|(text, asked)| (text.version().get(), asked)).collect();
    let changes: Vec<_> = service.rename_calls().into_iter().map(|(text, asked, name)| (text.version().get(), asked, name)).collect();
    assert_eq!(places, [(1, target), (1, target)]);
    assert_eq!(changes, [(1, target, "Rack".to_owned()), (1, target, "Shelf".to_owned())]);
}

/// Covers QUICKACT-020: only the editor that owns the document has quick actions, since a follower changes no text, and its list is for its own version.
#[test]
fn find_quick_actions_when_owner_and_follower_ask_should_ask_the_document_for_the_owner_only() {
    // Arrange
    let service = FakeLanguageService::default();
    service.offer_quick_actions(Vec::new());
    let mut document = owner(&service);
    let mut follower = document.follower();
    let text = snapshot(TEXT, 1);
    let caret = ByteOffset::new(2)..ByteOffset::new(2);

    // Act
    let owned = answer_now(document.find_quick_actions(&text, caret.clone()));
    let refused = answer_now(follower.find_quick_actions(&text, caret.clone()));

    // Assert
    let Some(Ok(list)) = owned else { panic!("the document answers at once") };
    assert_eq!(list.version, text.version());
    assert!(matches!(refused, Some(Err(LanguageServiceError::Outdated))));
    assert_eq!(service.quick_action_calls(), vec![(text.clone(), caret)]);
    assert_eq!((document.has_quick_actions(), follower.has_quick_actions()), (true, false));
    assert!(matches!(answer_now(follower.quick_action_changes(&text, list.id, QuickActionId::new(1))), Some(Err(LanguageServiceError::Outdated))));
    assert!(answer_now(document.quick_action_changes(&text, list.id, QuickActionId::new(1))).is_none(), "the document was asked and has not answered");
    assert_eq!(service.quick_action_changes_calls(), vec![(text, list.id, QuickActionId::new(1))]);
}

#[test]
fn service_run_when_the_language_service_was_started_anew_should_be_the_same_for_owner_and_follower() {
    // Arrange
    let service = FakeLanguageService::default();
    let document = owner(&service);
    let follower = document.follower();
    let before = document.service_run();

    // Act
    service.restart();

    // Assert
    assert!(document.service_run() > before);
    assert_eq!(follower.service_run(), document.service_run());
}
