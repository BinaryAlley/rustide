//! Integration tests for the reference hints: their state, when they are counted, and their setting (specs/editor/reference-hints.md).

use std::{sync::Arc, time::Duration};

use gpui::TestAppContext;
use rustide_commands::CommandOutcome;
use rustide_editor::{StructureProvider, fixtures::FakeStructureProvider};
use rustide_editor_view::{LanguageSupport, register_language};
use rustide_language::{LanguageService, LanguageServiceError, ReferenceCount, fixtures::FakeLanguageService};
use rustide_user_interface::LanguageKnowledge;
use serde_json::{Value, json};

use crate::editor_fixture::EditorFixture;

/// The setting of the hints.
const SHOW_HINTS: &str = "editor.show-reference-hints";

/// A file of our own with three declarations, on the lines 1, 3 and 4.
const SAMPLE: &str = "class Shelf\n{\n    void Fill();\n    void Clear();\n}\n";

/// Returns the editor with a language for C# files that knows declarations and how often `Shelf` and `Fill` are used.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn editor_that_counts() -> Result<(EditorFixture, Arc<FakeLanguageService>), String> {
    let fixture = EditorFixture::new()?;
    let service = count_in(&fixture);
    Ok((fixture, service))
}

/// Gives `fixture` a language for C# files that knows declarations and how often `Shelf` and `Fill` are used.
pub(crate) fn count_in(fixture: &EditorFixture) -> Arc<FakeLanguageService> {
    count_with(fixture, Arc::new(FakeStructureProvider))
}

/// Gives `fixture` the language of [`count_in`] with `provider`, which knows the declarations.
pub(crate) fn count_with(fixture: &EditorFixture, provider: Arc<dyn StructureProvider>) -> Arc<FakeLanguageService> {
    let service = Arc::new(FakeLanguageService::default());
    service.count_name("Shelf", ReferenceCount { count: 1, has_more: false });
    service.count_name("Fill", ReferenceCount { count: 65, has_more: false });
    let registered: Arc<dyn LanguageService> = Arc::<FakeLanguageService>::clone(&service);
    fixture.context.update(|app| {
        register_language(
            app,
            LanguageSupport {
                can_handle: |path| path.extension().is_some_and(|extension| extension == "cs"),
                structure_provider: Some(provider),
                line_comment: None,
                classifier: None,
                language_service: Some(registered),
                indentation_provider: None,
                bracket_pairs: None,
                opening_brace_style: None,
                new_file_contents: None,
            },
        );
    });
    service
}

/// Returns the line and the text of each hint in view, as automation reads them.
fn hints(fixture: &EditorFixture) -> Vec<(u64, String)> {
    let hints = fixture.state().get("referenceHints").and_then(Value::as_array).cloned().unwrap_or_default();
    let text_of = |hint: &Value| Some((hint.get("line")?.as_u64()?, hint.get("text")?.as_str()?.to_owned()));
    hints.iter().filter_map(text_of).collect()
}

/// Returns the hints expected on `lines` with `texts`.
fn expected<const COUNT: usize>(lines: [u64; COUNT], texts: [&str; COUNT]) -> Vec<(u64, String)> {
    lines.into_iter().zip(texts.map(str::to_owned)).collect()
}

/// Returns the names that were asked for from the call `first` on.
fn asked_since(service: &FakeLanguageService, first: usize) -> Vec<String> {
    service.count_calls().into_iter().skip(first).map(|(_, name, _)| name).collect()
}

/// Returns a class of `count` methods, each in a line of its own.
fn class_with_methods(count: usize) -> String {
    let methods = (0..count).map(|number| format!("    void Method{number}();")).collect::<Vec<_>>().join("\n");
    format!("class Shelf\n{{\n{methods}\n}}\n")
}

/// Lets `context`'s clock go on by `milliseconds`.
fn wait(context: &TestAppContext, milliseconds: u64) {
    context.executor().advance_clock(Duration::from_millis(milliseconds));
    context.run_until_parked();
}

/// Covers REFHINT-002, REFHINT-010 and REFHINT-041: the lines are there at once, the numbers come after the colors, and agents read both.
#[test]
fn open_file_when_declarations_are_known_should_show_the_numbers_after_the_colors() {
    // Arrange
    let (fixture, service) = editor_that_counts().expect("the shell can be set up");
    service.hold_answers();

    // Act
    fixture.open("Shelf.cs", SAMPLE).expect("the file opens");

    // Assert
    fixture.wait_for_semantic_classifications();
    assert_eq!(hints(&fixture), expected([1, 3, 4], ["- references"; 3]));
    assert_eq!(service.count_calls(), [], "the colors are not there yet");
    service.answer(0);
    fixture.settle();
    assert_eq!(service.count_calls(), [(0, "Shelf".to_owned(), 99), (0, "Fill".to_owned(), 99), (0, "Clear".to_owned(), 99)]);
    let read = fixture.state().get("referenceHints").cloned().unwrap_or_default();
    let all = json!([
        { "line": 1, "text": "1 reference", "count": 1, "parts": [] },
        { "line": 3, "text": "65 references", "count": 65, "parts": [] },
        { "line": 4, "text": "- references", "count": null, "parts": [] },
    ]);
    assert_eq!(read, all);
    fixture.wait_for_semantic_classifications();
    assert_eq!(service.count_calls().len(), 3, "what is known is not asked for again");
}

/// Covers REFHINT-012: one after the other for all documents, those in view first, then a screenful below, and nothing further down.
#[test]
fn open_file_when_there_are_many_declarations_should_ask_one_after_the_other_from_the_view_down() {
    // Arrange
    let (fixture, service) = editor_that_counts().expect("the shell can be set up");
    service.hold_counts();
    fixture.open("Shelf.cs", &class_with_methods(300)).expect("the file opens");
    fixture.wait_for_whole_semantic_classification(&service);
    let mut waiting = Vec::new();

    // Act
    while service.waiting_count_calls() > 0 && waiting.len() < 300 {
        waiting.push(service.waiting_count_calls());
        service.answer_count_with(service.count_calls().len() - 1, Ok(Some(ReferenceCount { count: 99, has_more: true })));
        fixture.settle();
    }

    // Assert
    assert!(waiting.iter().all(|count| *count == 1), "{waiting:?}");
    let methods = (0..waiting.len() - 1).map(|number| format!("Method{number}"));
    assert_eq!(asked_since(&service, 0), ["Shelf".to_owned()].into_iter().chain(methods).collect::<Vec<_>>());
    let in_view = hints(&fixture);
    assert!(in_view.len() < waiting.len() && waiting.len() < 100, "{} of {}", in_view.len(), waiting.len());
    assert!(in_view.iter().all(|(_, text)| text == "99+ references"), "{in_view:?}");
}

/// Covers REFHINT-012 and REFHINT-014: scrolling away gives up what is not needed any more.
#[test]
fn go_to_the_end_when_a_number_is_being_counted_should_cancel_it_and_ask_for_those_in_view() {
    // Arrange
    let (mut fixture, service) = editor_that_counts().expect("the shell can be set up");
    service.hold_counts();
    fixture.open("Shelf.cs", &class_with_methods(300)).expect("the file opens");
    fixture.wait_for_whole_semantic_classification(&service);
    let _window = fixture.open_window();

    // Act
    let outcome = fixture.run("editor.caret-document-end", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(service.is_count_cancelled(0), "nobody sees this hint any more");
    assert_eq!(service.waiting_count_calls(), 1);
    let last = asked_since(&service, 1).last().cloned().unwrap_or_default();
    let number: usize = last.trim_start_matches("Method").parse().unwrap_or_default();
    assert!(number > 200, "{last} was asked for");
}

/// Covers REFHINT-013 and REFHINT-014: after an edit the numbers move along, and are asked for again when it was quiet for 2 seconds.
#[test]
fn insert_text_when_numbers_are_known_should_keep_them_and_ask_again_after_two_quiet_seconds() {
    // Arrange
    let (fixture, service) = editor_that_counts().expect("the shell can be set up");
    fixture.open("Shelf.cs", SAMPLE).expect("the file opens");
    fixture.wait_for_whole_semantic_classification(&service);
    let known = service.count_calls().len();
    service.hold_counts();
    service.count_name("Fill", ReferenceCount { count: 66, has_more: false });

    // Act
    fixture.run("editor.insert-text", &[("text", "\n")]);

    // Assert
    let old = expected([2, 4, 5], ["1 reference", "65 references", "- references"]);
    assert_eq!(hints(&fixture), old, "the numbers move at once");
    wait(&fixture.context, 1_500);
    fixture.run("editor.insert-text", &[("text", " ")]);
    wait(&fixture.context, 1_900);
    assert_eq!(service.count_calls().len(), known, "nobody was quiet for 2 seconds yet");
    wait(&fixture.context, 200);
    assert_eq!(asked_since(&service, known), ["Shelf"]);
    assert_eq!(hints(&fixture), old, "the old numbers show until the new ones come");
    service.answer_count(known);
    fixture.settle();
    service.answer_count(known + 1);
    fixture.settle();
    assert_eq!(hints(&fixture), expected([2, 4, 5], ["1 reference", "66 references", "- references"]));
    fixture.run("editor.insert-text", &[("text", " ")]);
    assert!(service.is_count_cancelled(known + 2), "what is counted for the old text is given up");
}

/// Covers REFHINT-015: a failure says nothing, and is tried again when the language services know more or were started anew.
#[test]
fn mark_changed_when_counting_failed_before_should_ask_again() {
    // Arrange
    let (fixture, service) = editor_that_counts().expect("the shell can be set up");
    service.hold_counts();
    fixture.open("Shelf.cs", SAMPLE).expect("the file opens");
    fixture.wait_for_whole_semantic_classification(&service);
    for call in 0..3 {
        service.answer_count_with(call, Err(LanguageServiceError::Failed { message: "no".to_owned() }));
        fixture.settle();
    }
    let after_failure = (hints(&fixture), service.count_calls().len());
    fixture.wait_for_semantic_classifications();

    // Act
    fixture.context.update(LanguageKnowledge::mark_changed);

    // Assert
    fixture.wait_for_semantic_classifications();
    assert_eq!(after_failure, (expected([1, 3, 4], ["- references"; 3]), 3));
    assert_eq!(asked_since(&service, 3), ["Shelf"]);
    for call in 3..6 {
        service.answer_count(call);
        fixture.settle();
    }
    assert_eq!(hints(&fixture), expected([1, 3, 4], ["1 reference", "65 references", "- references"]));
    service.restart();
    fixture.run("editor.caret-line-end", &[]);
    assert_eq!(asked_since(&service, 6), ["Shelf"], "the service was started anew");
}

/// Covers REFHINT-015: an answer that was lost is asked for again after a second, though nothing has changed.
#[test]
fn open_file_when_the_first_answer_is_lost_should_ask_again_after_a_pause() {
    let cases = [
        ("the host gave the request up", LanguageServiceError::Outdated),
        ("the host stopped", LanguageServiceError::Unavailable { reason: "it stopped".to_owned() }),
    ];
    for (case, error) in cases {
        // Arrange
        let (fixture, service) = editor_that_counts().expect("the shell can be set up");
        service.hold_counts();

        // Act
        fixture.open("Shelf.cs", SAMPLE).expect("the file opens");
        fixture.wait_for_whole_semantic_classification(&service);
        service.answer_count_with(0, Err(error));
        fixture.settle();

        // Assert
        assert_eq!(service.count_calls().len(), 1, "{case}: not at once");
        wait(&fixture.context, 1_100);
        assert_eq!(asked_since(&service, 1), ["Shelf"], "{case}");
        for call in 1..4 {
            service.answer_count(call);
            fixture.settle();
        }
        assert_eq!(hints(&fixture), expected([1, 3, 4], ["1 reference", "65 references", "- references"]), "{case}");
    }
}

/// Covers REFHINT-015: when every answer is lost, the asking ends, until the language services know more.
#[test]
fn open_file_when_every_answer_is_lost_should_stop_asking_until_something_changes() {
    // Arrange
    let (fixture, service) = editor_that_counts().expect("the shell can be set up");
    service.hold_counts();

    // Act
    fixture.open("Shelf.cs", SAMPLE).expect("the file opens");
    fixture.wait_for_whole_semantic_classification(&service);
    for call in 0..10 {
        service.answer_count_with(call, Err(LanguageServiceError::Outdated));
        fixture.settle();
        wait(&fixture.context, 1_100);
    }

    // Assert
    assert_eq!(asked_since(&service, 0), ["Shelf", "Shelf", "Shelf", "Fill", "Clear"]);
    assert_eq!(hints(&fixture), expected([1, 3, 4], ["- references"; 3]));
    fixture.context.update(LanguageKnowledge::mark_changed);
    fixture.wait_for_semantic_classifications();
    assert_eq!(asked_since(&service, 5), ["Shelf"]);
}

/// Covers REFHINT-040: while the setting is off there are no hints, and nothing is counted.
#[test]
fn choose_setting_when_changed_should_show_or_hide_the_hints_at_once() {
    // Arrange
    let (fixture, service) = editor_that_counts().expect("the shell can be set up");
    service.hold_counts();
    fixture.open("Shelf.cs", SAMPLE).expect("the file opens");
    fixture.wait_for_whole_semantic_classification(&service);

    // Act
    fixture.choose_setting(SHOW_HINTS, json!(false));

    // Assert
    assert_eq!(hints(&fixture), []);
    assert!(service.is_count_cancelled(0));
    fixture.run("editor.insert-text", &[("text", "\n")]);
    fixture.wait_for_whole_semantic_classification(&service);
    assert_eq!(service.count_calls().len(), 1, "nothing is counted while the hints are off");
    fixture.choose_setting(SHOW_HINTS, json!(true));
    assert_eq!(hints(&fixture), expected([2, 4, 5], ["- references"; 3]));
    assert_eq!(asked_since(&service, 1), ["Shelf"]);
    assert!(fixture.setting_names().contains(&SHOW_HINTS));
}

/// Covers REFHINT-004 and REFHINT-005: a hint is in no text, and a collapsed declaration keeps only that of its header.
#[test]
fn collapse_when_declarations_are_hidden_should_hide_their_hints() {
    // Arrange
    let (fixture, service) = editor_that_counts().expect("the shell can be set up");
    fixture.open("Shelf.cs", SAMPLE).expect("the file opens");
    fixture.wait_for_whole_semantic_classification(&service);

    // Act
    let outcome = fixture.run("edit.toggle-all-outlining", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(hints(&fixture), expected([1], ["1 reference"]));
    assert_eq!(fixture.text(), SAMPLE);
}

/// Covers REFHINT-015: while the solution is being loaded, each document is known only by itself, so no number is asked for that would be wrong.
#[test]
fn open_file_when_the_solution_is_being_loaded_should_count_only_afterwards() {
    // Arrange
    let (fixture, service) = editor_that_counts().expect("the shell can be set up");
    fixture.context.update(|app| LanguageKnowledge::set_loading(app, true));

    // Act
    fixture.open("Shelf.cs", SAMPLE).expect("the file opens");
    fixture.wait_for_whole_semantic_classification(&service);
    fixture.settle();

    // Assert
    assert_eq!((hints(&fixture), service.count_calls().len()), (expected([1, 3, 4], ["- references"; 3]), 0));
    fixture.context.update(|app| LanguageKnowledge::set_loading(app, false));
    fixture.settle();
    assert_eq!(hints(&fixture), expected([1, 3, 4], ["1 reference", "65 references", "- references"]));
}
