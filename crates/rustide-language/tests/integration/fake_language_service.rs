//! Integration tests for the completion calls of [`FakeLanguageService`], which other crates' tests rely on.

use std::{
    path::Path,
    task::{Context, Poll, Waker},
};

use rustide_language::{
    CompletionCommit, CompletionDescription, CompletionInsertion, CompletionItemId, CompletionList, CompletionTrigger, DescriptionPart, FormattedCode,
    FormattingScope, FormattingStyle, FormattingTrigger, FoundReferences, ImportsAction, ImportsReport, LanguageService, LanguageServiceError,
    OrganizedImports, ReferenceSearchStep, SymbolLocation, SymbolLocations, SymbolRelation,
    fixtures::{CompletionItemFixture, CompletionItemOverrides, FakeLanguageService},
};
use rustide_syntax::Classification;
use rustide_testkit::Override;
use rustide_text::{ByteOffset, LineEnding, TextEdit, TextSnapshot, TextVersion};

/// A C# text of our own with the word `pla` being typed in a method body, the caret after it at offset 48.
const TYPED: &str = "class Garden\n{\n    void Grow()\n    {\n        pla\n    }\n}\n";

#[test]
fn complete_when_no_items_are_offered_should_answer_no_list_and_record_the_call() {
    // Arrange
    let service = FakeLanguageService::default();
    let snapshot = TextSnapshot::new(TYPED, TextVersion::new(4));
    let mut document = service.open_document(Path::new("Garden.cs"), &snapshot);

    // Act
    let mut pending = document.complete(&snapshot, ByteOffset::new(48), CompletionTrigger::Typed('a'));

    // Assert
    assert_eq!(pending.as_mut().poll(&mut Context::from_waker(Waker::noop())), Poll::Ready(Ok(None)));
    let calls: Vec<(usize, u64, ByteOffset, CompletionTrigger)> =
        service.complete_calls().into_iter().map(|(called, asked, caret, trigger)| (called, asked.version().get(), caret, trigger)).collect();
    assert_eq!(calls, [(0, 4, ByteOffset::new(48), CompletionTrigger::Typed('a'))]);
}

#[test]
fn complete_when_items_are_offered_should_answer_them_for_the_word_around_the_caret() {
    // Arrange
    let service = FakeLanguageService::default();
    let mut item_fixture = CompletionItemFixture::default();
    let items = item_fixture.create_many(3);
    service.offer_completions(items.clone());
    let snapshot = TextSnapshot::new(TYPED, TextVersion::new(4));
    let mut document = service.open_document(Path::new("Garden.cs"), &snapshot);

    // Act
    let mut pending = document.complete(&snapshot, ByteOffset::new(47), CompletionTrigger::Invoked);

    // Assert
    let expected = CompletionList { version: TextVersion::new(4), span: ByteOffset::new(45)..ByteOffset::new(48), items, is_suggestion_mode_required: false };
    assert_eq!(pending.as_mut().poll(&mut Context::from_waker(Waker::noop())), Poll::Ready(Ok(Some(expected))));
}

#[test]
fn complete_input_when_items_are_offered_should_answer_them_for_the_word_in_the_input_and_leave_the_latest_list() {
    // Arrange
    let service = FakeLanguageService::default();
    let mut item_fixture = CompletionItemFixture::default();
    let of_document = item_fixture.create();
    let snapshot = TextSnapshot::new(TYPED, TextVersion::new(4));
    let mut document = service.open_document(Path::new("Garden.cs"), &snapshot);
    service.offer_completions(vec![of_document.clone()]);
    drop(document.complete(&snapshot, ByteOffset::new(48), CompletionTrigger::Invoked));
    let of_input = item_fixture.create();
    service.offer_completions(vec![of_input.clone()]);
    let input = TextSnapshot::new("bed.Wa", TextVersion::new(9));

    // Act
    let mut pending = document.complete_input(&snapshot, ByteOffset::new(45), &input, ByteOffset::new(5), CompletionTrigger::Typed('W'));

    // Assert
    let span = ByteOffset::new(4)..ByteOffset::new(6);
    let expected = CompletionList { version: TextVersion::new(9), span, items: vec![of_input.clone()], is_suggestion_mode_required: false };
    assert_eq!(pending.as_mut().poll(&mut Context::from_waker(Waker::noop())), Poll::Ready(Ok(Some(expected))));
    let calls = service.input_completions();
    let asked: Vec<(String, usize, usize)> = calls.iter().map(|call| (call.input.to_text(), call.place.get(), call.caret.get())).collect();
    assert_eq!(asked, [("bed.Wa".to_owned(), 45, 5)]);
    for item in [of_document, of_input] {
        let answer = document.describe_completion(item.id).as_mut().poll(&mut Context::from_waker(Waker::noop()));
        assert!(matches!(answer, Poll::Ready(Ok(_))), "item: {item:?}, unexpected answer: {answer:?}");
    }
}

#[test]
fn answer_input_completion_when_input_completions_are_held_should_answer_only_a_call_that_is_kept() {
    // Arrange
    let service = FakeLanguageService::default();
    service.offer_completions(vec![CompletionItemFixture::default().create()]);
    service.hold_input_completions();
    let snapshot = TextSnapshot::new(TYPED, TextVersion::new(4));
    let mut document = service.open_document(Path::new("Garden.cs"), &snapshot);
    let input = TextSnapshot::new("b", TextVersion::new(1));
    drop(document.complete_input(&snapshot, ByteOffset::new(45), &input, ByteOffset::new(1), CompletionTrigger::Typed('b')));
    let mut kept = document.complete_input(&snapshot, ByteOffset::new(45), &input, ByteOffset::new(1), CompletionTrigger::Typed('b'));
    assert!(kept.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "a held call waits");

    // Act
    service.answer_input_completion(0);
    service.answer_input_completion(1);

    // Assert
    assert!(matches!(kept.as_mut().poll(&mut Context::from_waker(Waker::noop())), Poll::Ready(Ok(Some(_)))), "the kept call gives its answer");
    assert_eq!([service.is_input_completion_cancelled(0), service.is_input_completion_cancelled(1)], [true, false]);
}

#[test]
fn answer_completion_when_completions_are_held_should_wait_until_the_test_answers() {
    // Arrange
    let service = FakeLanguageService::default();
    let mut item_fixture = CompletionItemFixture::default();
    service.offer_completions(item_fixture.create_many(2));
    service.hold_completions();
    let snapshot = TextSnapshot::new(TYPED, TextVersion::new(4));
    let mut document = service.open_document(Path::new("Garden.cs"), &snapshot);
    let mut pending = document.complete(&snapshot, ByteOffset::new(48), CompletionTrigger::Typed('a'));
    let before = pending.as_mut().poll(&mut Context::from_waker(Waker::noop()));

    // Act
    service.answer_completion(0);

    // Assert
    assert!(before.is_pending(), "the held call has no answer yet");
    let answer = pending.as_mut().poll(&mut Context::from_waker(Waker::noop()));
    assert!(matches!(&answer, Poll::Ready(Ok(Some(list))) if list.items.len() == 2), "unexpected answer: {answer:?}");
    assert_eq!(service.pending_completion_count(), 0);
    assert!(!service.is_completion_cancelled(0), "the answer was given");
}

#[test]
fn is_completion_cancelled_when_a_held_call_is_dropped_should_say_so() {
    // Arrange
    let service = FakeLanguageService::default();
    service.hold_completions();
    let snapshot = TextSnapshot::new(TYPED, TextVersion::new(4));
    let mut document = service.open_document(Path::new("Garden.cs"), &snapshot);
    let pending = document.complete(&snapshot, ByteOffset::new(48), CompletionTrigger::Typed('a'));

    // Act
    drop(pending);

    // Assert
    assert!(service.is_completion_cancelled(0));
    assert_eq!(service.pending_completion_count(), 0);
}

#[test]
fn describe_completion_when_no_description_is_chosen_should_give_the_display_text_of_the_latest_list() {
    // Arrange
    let service = FakeLanguageService::default();
    let mut item_fixture = CompletionItemFixture::default();
    let item = item_fixture.create_with(CompletionItemOverrides { display_text: Override::Fixed("Plant".to_owned()), ..CompletionItemOverrides::default() });
    service.offer_completions(vec![item.clone()]);
    let snapshot = TextSnapshot::new(TYPED, TextVersion::new(4));
    let mut document = service.open_document(Path::new("Garden.cs"), &snapshot);
    drop(document.complete(&snapshot, ByteOffset::new(48), CompletionTrigger::Typed('a')));

    // Act
    let mut pending = document.describe_completion(item.id);

    // Assert
    let expected = CompletionDescription { parts: vec![DescriptionPart { text: "Plant".to_owned(), classification: None }] };
    assert_eq!(pending.as_mut().poll(&mut Context::from_waker(Waker::noop())), Poll::Ready(Ok(expected)));
    assert_eq!(service.describe_calls(), [(0, item.id)]);
}

#[test]
fn describe_completion_when_a_description_is_chosen_or_the_item_is_unknown_should_answer_accordingly() {
    // Arrange
    let service = FakeLanguageService::default();
    let chosen = CompletionDescription { parts: vec![DescriptionPart { text: "void".to_owned(), classification: Some(Classification::new("keyword")) }] };
    service.describe_item(CompletionItemId::new(5), chosen.clone());
    let snapshot = TextSnapshot::new(TYPED, TextVersion::new(4));
    let mut document = service.open_document(Path::new("Garden.cs"), &snapshot);

    // Act
    let mut described = document.describe_completion(CompletionItemId::new(5));
    let mut unknown = document.describe_completion(CompletionItemId::new(6));

    // Assert
    assert_eq!(described.as_mut().poll(&mut Context::from_waker(Waker::noop())), Poll::Ready(Ok(chosen)));
    let answer = unknown.as_mut().poll(&mut Context::from_waker(Waker::noop()));
    assert!(matches!(answer, Poll::Ready(Err(LanguageServiceError::Failed { .. }))), "unexpected answer: {answer:?}");
}

#[test]
fn commit_completion_when_no_edits_are_chosen_should_replace_the_word_of_the_latest_list() {
    // Arrange
    let service = FakeLanguageService::default();
    let mut item_fixture = CompletionItemFixture::default();
    let item = item_fixture.create_with(CompletionItemOverrides {
        display_text: Override::Fixed("Plane".to_owned()),
        insertion: Override::Fixed(CompletionInsertion::Complex),
        ..CompletionItemOverrides::default()
    });
    service.offer_completions(vec![item.clone()]);
    let snapshot = TextSnapshot::new(TYPED, TextVersion::new(4));
    let mut document = service.open_document(Path::new("Garden.cs"), &snapshot);
    drop(document.complete(&snapshot, ByteOffset::new(48), CompletionTrigger::Typed('a')));

    // Act
    let mut pending = document.commit_completion(&snapshot, item.id, Some('.'));

    // Assert
    let expected =
        CompletionCommit { version: TextVersion::new(4), edits: vec![TextEdit::new(ByteOffset::new(45)..ByteOffset::new(48), "Plane")], caret: None };
    assert_eq!(pending.as_mut().poll(&mut Context::from_waker(Waker::noop())), Poll::Ready(Ok(expected)));
    let calls: Vec<(usize, u64, CompletionItemId, Option<char>)> =
        service.commit_calls().into_iter().map(|(called, asked, committed, character)| (called, asked.version().get(), committed, character)).collect();
    assert_eq!(calls, [(0, 4, item.id, Some('.'))]);
}

#[test]
fn commit_completion_when_edits_are_chosen_should_give_them_for_the_version_asked_for() {
    // Arrange
    let service = FakeLanguageService::default();
    let edits = vec![TextEdit::insert(ByteOffset::new(0), "using System.Numerics;\n"), TextEdit::new(ByteOffset::new(45)..ByteOffset::new(48), "Plane")];
    service.commit_item(CompletionItemId::new(9), edits.clone(), Some(ByteOffset::new(71)));
    let snapshot = TextSnapshot::new(TYPED, TextVersion::new(8));
    let mut document = service.open_document(Path::new("Garden.cs"), &snapshot);

    // Act
    let mut pending = document.commit_completion(&snapshot, CompletionItemId::new(9), None);

    // Assert
    let expected = CompletionCommit { version: TextVersion::new(8), edits, caret: Some(ByteOffset::new(71)) };
    assert_eq!(pending.as_mut().poll(&mut Context::from_waker(Waker::noop())), Poll::Ready(Ok(expected)));
}

/// Covers COMPLETION-183: the stand-in compares versions as strictly as the language host, and goes by the list that was the latest when it was asked.
#[test]
fn commit_completion_when_the_list_is_for_another_version_or_was_replaced_should_be_outdated() {
    // Arrange
    let service = FakeLanguageService::default();
    let mut item_fixture = CompletionItemFixture::default();
    let (item, other) = (item_fixture.create(), item_fixture.create());
    service.commit_item(item.id, vec![TextEdit::insert(ByteOffset::new(0), "x")], None);
    let (asked, typed) = (TextSnapshot::new(TYPED, TextVersion::new(4)), TextSnapshot::new(TYPED, TextVersion::new(5)));
    let mut document = service.open_document(Path::new("Garden.cs"), &asked);
    service.offer_completions(vec![item.clone()]);
    drop(document.complete(&asked, ByteOffset::new(48), CompletionTrigger::Typed('a')));

    // Act
    let of_its_list = document.commit_completion(&asked, item.id, None).as_mut().poll(&mut Context::from_waker(Waker::noop()));
    let of_the_text_now = document.commit_completion(&typed, item.id, None).as_mut().poll(&mut Context::from_waker(Waker::noop()));
    service.offer_completions(vec![other]);
    drop(document.complete(&asked, ByteOffset::new(48), CompletionTrigger::Invoked));
    let of_a_replaced_list = document.commit_completion(&asked, item.id, None).as_mut().poll(&mut Context::from_waker(Waker::noop()));

    // Assert
    assert!(matches!(of_its_list, Poll::Ready(Ok(_))), "{of_its_list:?}");
    assert_eq!(of_the_text_now, Poll::Ready(Err(LanguageServiceError::Outdated)));
    assert_eq!(of_a_replaced_list, Poll::Ready(Err(LanguageServiceError::Outdated)));
}

#[test]
fn answer_description_with_and_answer_commit_with_when_held_should_give_the_test_answers() {
    // Arrange
    let service = FakeLanguageService::default();
    service.hold_descriptions();
    service.hold_commits();
    let snapshot = TextSnapshot::new(TYPED, TextVersion::new(4));
    let mut document = service.open_document(Path::new("Garden.cs"), &snapshot);
    let mut description = document.describe_completion(CompletionItemId::new(1));
    let mut commit = document.commit_completion(&snapshot, CompletionItemId::new(1), None);
    let waiting = (
        description.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(),
        commit.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(),
    );

    // Act
    service.answer_description_with(0, Err(LanguageServiceError::Unavailable { reason: "the host stopped".to_owned() }));
    service.answer_commit_with(0, Err(LanguageServiceError::Outdated));

    // Assert
    assert_eq!(waiting, (true, true), "held calls have no answer until the test gives one");
    let described = description.as_mut().poll(&mut Context::from_waker(Waker::noop()));
    assert!(matches!(described, Poll::Ready(Err(LanguageServiceError::Unavailable { .. }))), "unexpected answer: {described:?}");
    assert_eq!(commit.as_mut().poll(&mut Context::from_waker(Waker::noop())), Poll::Ready(Err(LanguageServiceError::Outdated)));
    assert!(!service.is_description_cancelled(0) && !service.is_commit_cancelled(0), "both answers were given");
}

#[test]
fn find_symbol_locations_when_configured_should_answer_per_relation_and_record_the_call() {
    // Arrange
    let service = FakeLanguageService::default();
    let base = SymbolLocation {
        path: "C:/Sample/Base.cs".to_owned().into(),
        start_line: 1,
        start_column: 7,
        end_line: 1,
        end_column: 11,
        code: vec![
            DescriptionPart { text: "class".to_owned(), classification: Some(Classification::KEYWORD) },
            DescriptionPart { text: " Base".to_owned(), classification: None },
        ],
    };
    service.set_symbol_locations(SymbolRelation::Base, vec![base.clone()]);
    service.set_symbol_name("Base");
    let snapshot = TextSnapshot::new(TYPED, TextVersion::new(4));
    let mut document = service.open_document(Path::new("Garden.cs"), &snapshot);

    // Act
    let mut base_answer = document.find_symbol_locations(&snapshot, ByteOffset::new(12), SymbolRelation::Base);
    let mut definition_answer = document.find_symbol_locations(&snapshot, ByteOffset::new(13), SymbolRelation::Definition);

    // Assert
    assert_eq!(
        base_answer.as_mut().poll(&mut Context::from_waker(Waker::noop())),
        Poll::Ready(Ok(SymbolLocations { symbol: "Base".to_owned(), locations: vec![base] }))
    );
    assert_eq!(
        definition_answer.as_mut().poll(&mut Context::from_waker(Waker::noop())),
        Poll::Ready(Ok(SymbolLocations { symbol: "Base".to_owned(), locations: Vec::new() }))
    );
    let calls: Vec<(usize, u64, ByteOffset, SymbolRelation)> =
        service.symbol_location_calls().into_iter().map(|(called, asked, position, relation)| (called, asked.version().get(), position, relation)).collect();
    assert_eq!(calls, [(0, 4, ByteOffset::new(12), SymbolRelation::Base), (0, 4, ByteOffset::new(13), SymbolRelation::Definition)]);
}

#[test]
fn answer_symbol_locations_when_held_should_wait_and_see_a_cancelled_call() {
    // Arrange
    let service = FakeLanguageService::default();
    service.hold_symbol_locations();
    let snapshot = TextSnapshot::new(TYPED, TextVersion::new(4));
    let mut document = service.open_document(Path::new("Garden.cs"), &snapshot);
    let mut first = document.find_symbol_locations(&snapshot, ByteOffset::new(6), SymbolRelation::Definition);
    let mut second = document.find_symbol_locations(&snapshot, ByteOffset::new(6), SymbolRelation::Implementation);
    let waiting =
        (first.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), second.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending());

    // Act
    drop(second);
    service.answer_symbol_locations_with(0, Err(LanguageServiceError::Outdated));

    // Assert
    assert_eq!(waiting, (true, true), "held calls have no answer until the test gives one");
    assert!(service.is_symbol_locations_cancelled(1));
    assert_eq!(first.as_mut().poll(&mut Context::from_waker(Waker::noop())), Poll::Ready(Err(LanguageServiceError::Outdated)));
    assert_eq!(service.pending_symbol_location_count(), 0);
}

#[test]
fn find_references_when_steps_are_told_should_tell_them_in_order_and_record_the_search() {
    // Arrange
    let service = FakeLanguageService::default();
    let found = || Ok(ReferenceSearchStep::Found(FoundReferences::default()));
    let finished = || Ok(ReferenceSearchStep::Finished { symbol: "Garden".to_owned(), has_more: false });
    service.find_references_in(vec![found()]);
    let snapshot = TextSnapshot::new(TYPED, TextVersion::new(4));
    let mut document = service.open_document(Path::new("Garden.cs"), &snapshot);
    let mut search = document.find_references(&snapshot, ByteOffset::new(6));
    let mut poll = || search.next().as_mut().poll(&mut Context::from_waker(Waker::noop()));

    // Act
    let before = [poll(), poll()];
    service.tell_references(0, finished());
    let after = [poll(), poll()];

    // Assert
    assert_eq!(before, [Poll::Ready(found()), Poll::Pending]);
    assert_eq!(after, [Poll::Ready(finished()), Poll::Ready(Err(LanguageServiceError::Outdated))]);
    drop(search);
    let calls: Vec<(usize, u64, ByteOffset)> =
        service.reference_searches().into_iter().map(|(called, asked, position)| (called, asked.version().get(), position)).collect();
    assert_eq!(calls, [(0, 4, ByteOffset::new(6))]);
    assert_eq!((service.asked_reference_steps(0), service.is_reference_search_cancelled(0)), (4, false));
}

#[test]
fn is_reference_search_cancelled_when_a_search_is_dropped_before_its_end_should_return_true() {
    // Arrange
    let service = FakeLanguageService::default();
    service.find_references_in(Vec::new());
    let snapshot = TextSnapshot::new(TYPED, TextVersion::new(4));
    let mut document = service.open_document(Path::new("Garden.cs"), &snapshot);
    let search = document.find_references(&snapshot, ByteOffset::new(6));
    let is_cancelled_before = service.is_reference_search_cancelled(0);
    drop(search);

    // Act
    let is_cancelled = service.is_reference_search_cancelled(0);

    // Assert
    assert_eq!((is_cancelled_before, is_cancelled), (false, true));
}

/// The white space that the format calls of these tests ask for.
const STYLE: FormattingStyle = FormattingStyle { indent_size: 4, tab_size: 4, uses_tabs: false, line_ending: LineEnding::LineFeed };

#[test]
fn format_when_texts_to_replace_are_told_should_answer_their_edits_in_order_and_record_the_call() {
    // Arrange
    let service = FakeLanguageService::default();
    service.format_after(vec![FormattingTrigger::Typed(';')]);
    service.replace_when_formatting("b=1", "b = 1");
    service.replace_when_formatting("a=1", "a = 1");
    let snapshot = TextSnapshot::new("a=1;b=1;", TextVersion::new(3));
    let mut document = service.open_document(Path::new("Garden.cs"), &snapshot);
    let scope = FormattingScope::Typed { character: ';', end: ByteOffset::new(8) };

    // Act
    let mut pending = document.format(&snapshot, scope.clone(), STYLE);

    // Assert
    let edits = vec![TextEdit::new(ByteOffset::new(0)..ByteOffset::new(3), "a = 1"), TextEdit::new(ByteOffset::new(4)..ByteOffset::new(7), "b = 1")];
    let expected = FormattedCode { version: TextVersion::new(3), edits };
    assert_eq!(pending.as_mut().poll(&mut Context::from_waker(Waker::noop())), Poll::Ready(Ok(expected)));
    let calls: Vec<(u64, FormattingScope, FormattingStyle)> =
        service.format_calls().into_iter().map(|(asked, about, style)| (asked.version().get(), about, style)).collect();
    assert_eq!(calls, [(3, scope, STYLE)]);
    assert!(document.has_formatter());
    assert_eq!((document.formats_after(FormattingTrigger::Typed(';')), document.formats_after(FormattingTrigger::Pasted)), (true, false));
}

#[test]
fn answer_format_when_formatting_is_held_should_wait_and_see_a_cancelled_call() {
    // Arrange
    let service = FakeLanguageService::default();
    service.hold_formatting();
    let snapshot = TextSnapshot::new(TYPED, TextVersion::new(4));
    let mut document = service.open_document(Path::new("Garden.cs"), &snapshot);
    let mut first = document.format(&snapshot, FormattingScope::Document, STYLE);
    let mut second = document.format(&snapshot, FormattingScope::Document, STYLE);
    let third = document.format(&snapshot, FormattingScope::Document, STYLE);
    let is_waiting = first.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending();

    // Act
    drop(third);
    service.answer_format(0);
    service.answer_format_with(1, Err(LanguageServiceError::Outdated));
    service.answer_format(9);

    // Assert
    assert!(is_waiting, "a held call has no answer until the test gives one");
    let unchanged = FormattedCode { version: TextVersion::new(4), edits: Vec::new() };
    assert_eq!(first.as_mut().poll(&mut Context::from_waker(Waker::noop())), Poll::Ready(Ok(unchanged)));
    assert_eq!(second.as_mut().poll(&mut Context::from_waker(Waker::noop())), Poll::Ready(Err(LanguageServiceError::Outdated)));
    assert_eq!([0, 1, 2].map(|call| service.is_format_cancelled(call)), [false, false, true]);
}

/// Covers USINGS-002: a call to organize imports is recorded, waits until the test answers it, and is cancelled when it is dropped.
#[test]
fn answer_organize_with_when_a_call_waits_should_answer_it_and_see_a_cancelled_call() {
    // Arrange
    let service = FakeLanguageService::default();
    let snapshot = TextSnapshot::new("using B;\nusing A;\n", TextVersion::new(3));
    let mut document = service.open_document(Path::new("Garden.cs"), &snapshot);
    let could_before = document.organizes_imports();
    service.offer_organizing_imports();
    let organized = OrganizedImports {
        code: FormattedCode { version: TextVersion::new(3), edits: vec![TextEdit::new(ByteOffset::new(0)..ByteOffset::new(9), "")] },
        report: ImportsReport { removed_count: 1, left_undone: Vec::new() },
    };

    // Act
    let mut kept = document.organize_imports(&snapshot, ImportsAction::RemoveAndSort);
    let dropped = document.organize_imports(&snapshot, ImportsAction::Sort);
    drop(dropped);
    let mut context = Context::from_waker(Waker::noop());
    let before = kept.as_mut().poll(&mut context);
    service.answer_organize_with(0, Ok(organized.clone()));
    let after = kept.as_mut().poll(&mut context);

    // Assert
    assert!(!could_before);
    assert!(document.organizes_imports());
    assert_eq!(service.organize_calls(), [(snapshot.clone(), ImportsAction::RemoveAndSort), (snapshot, ImportsAction::Sort)]);
    assert_eq!(before, Poll::Pending);
    assert_eq!(after, Poll::Ready(Ok(organized)));
    assert_eq!([0, 1].map(|call| service.is_organize_cancelled(call)), [false, true]);
}
