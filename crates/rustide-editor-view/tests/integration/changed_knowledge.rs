//! Integration tests for the colors by meaning of open documents when the language services know more than before ([`LanguageKnowledge`], SYNTAX-083 in
//! specs/editor/syntax-coloring.md).

use std::{path::PathBuf, sync::Arc};

use rustide_language::{
    CompletionItem,
    fixtures::{CompletionItemFixture, FakeLanguageService},
};
use rustide_syntax::{Classification, ClassificationUpdate};
use rustide_text::ByteOffset;
use rustide_user_interface::LanguageKnowledge;
use serde_json::{Value, json};

use crate::editor_fixture::EditorFixture;

/// A C# file of our own whose names `Shelf`, on line 1, and `total`, on line 3, get their colors from the language service.
pub(crate) const SAMPLE: &str = "class Shelf\n{\n    int count = total;\n}\n";

/// The most answers a test gives until the editor has asked for everything: more than any test's text needs.
const MAXIMUM_ANSWER_COUNT: usize = 64;

/// Returns the editor with a language service for C# files that does not know any name yet.
///
/// # Errors
///
/// Returns why the shell could not be set up.
pub(crate) fn editor_that_knows_nothing() -> Result<(EditorFixture, Arc<FakeLanguageService>), String> {
    let fixture = EditorFixture::new()?;
    let service = Arc::new(FakeLanguageService::default());
    fixture.classify_csharp_semantically_with(&service);
    Ok((fixture, service))
}

/// Lets `service` know what both names of [`SAMPLE`] mean, without telling anyone.
pub(crate) fn learn_names(service: &FakeLanguageService) {
    service.classify_word("Shelf", Classification::new("type.class"));
    service.classify_word("total", Classification::new("field"));
}

/// Tells that the language services know something else now, as the shell does.
pub(crate) fn mark_changed(fixture: &EditorFixture) {
    fixture.context.update(LanguageKnowledge::mark_changed);
    fixture.settle();
}

/// Returns the classifications on the 1-based `line` of the active document, in order.
pub(crate) fn classifications_on(fixture: &EditorFixture, line: u64) -> Vec<String> {
    let state = fixture.state();
    let lines = state.get("classifiedLines").and_then(Value::as_array).cloned().unwrap_or_default();
    let spans = lines.iter().find(|found| found.get("line") == Some(&json!(line))).and_then(|found| found.get("spans")).and_then(Value::as_array).cloned();
    spans.unwrap_or_default().iter().filter_map(|span| span.get("classification")?.as_str().map(str::to_owned)).collect()
}

/// Returns the state of the active document without its colors and what else is not up to the user.
fn state_without_colors(fixture: &EditorFixture) -> Value {
    let mut state = fixture.state();
    if let Some(fields) = state.as_object_mut() {
        fields.remove("classifiedLines");
    }
    // What is wrong stays too, but is not known for the new knowledge before the next answer (DIAG-036).
    if let Some(diagnostics) = state.get_mut("diagnostics").and_then(Value::as_object_mut) {
        diagnostics.remove("isCurrent");
    }
    state
}

/// Returns the number of the last classify call that `service` received.
pub(crate) fn last_call(service: &FakeLanguageService) -> usize {
    service.classify_calls().len().saturating_sub(1)
}

/// Returns the numbers of the documents that the classify calls from the call `first` on were made for.
fn documents_asked_since(service: &FakeLanguageService, first: usize) -> Vec<usize> {
    service.classify_calls().into_iter().skip(first).map(|(document, _, _)| document).collect()
}

/// Answers every call that `service` holds, and those that the editor makes then, until it asks for nothing more. Returns whether that happened.
pub(crate) fn answer_everything(fixture: &EditorFixture, service: &FakeLanguageService) -> bool {
    for _ in 0..MAXIMUM_ANSWER_COUNT {
        fixture.wait_for_semantic_classifications();
        if service.pending_call_count() == 0 {
            return true;
        }
        service.answer(last_call(service));
        fixture.settle();
    }
    false
}

/// Returns a file of 302 lines, with the names `First` on line 1 and `Last` and `Base` on line 302.
pub(crate) fn long_text() -> String {
    format!("class First\n{}class Last : Base\n", "x;\n".repeat(300))
}

/// Covers SYNTAX-083: the operator's defect. The file was opened before the solution was loaded.
#[test]
fn mark_changed_when_a_document_was_classified_before_should_show_its_new_colors() {
    // Arrange
    let (fixture, service) = editor_that_knows_nothing().expect("the shell can be set up");
    fixture.open("Shelf.cs", SAMPLE).expect("the file opens");
    fixture.wait_for_whole_semantic_classification(&service);
    let before = [1, 3].map(|line| classifications_on(&fixture, line));
    learn_names(&service);

    // Act
    mark_changed(&fixture);

    // Assert
    fixture.wait_for_whole_semantic_classification(&service);
    assert_eq!(before, [Vec::<String>::new(), Vec::new()], "no name was known before");
    assert_eq!([1, 3].map(|line| classifications_on(&fixture, line)), [vec!["type.class"], vec!["field"]]);
}

/// Covers SYNTAX-083: nothing flickers.
#[test]
fn mark_changed_when_the_new_colors_have_not_come_should_keep_the_old_ones() {
    // Arrange
    let (fixture, service) = editor_that_knows_nothing().expect("the shell can be set up");
    service.classify_word("Shelf", Classification::new("type.class"));
    fixture.open("Shelf.cs", SAMPLE).expect("the file opens");
    fixture.wait_for_whole_semantic_classification(&service);
    service.hold_answers();
    service.classify_word("total", Classification::new("field"));

    // Act
    mark_changed(&fixture);

    // Assert
    let at_once = classifications_on(&fixture, 1);
    fixture.wait_for_semantic_classifications();
    assert_eq!(service.pending_call_count(), 1, "the document was not asked for again");
    assert_eq!([at_once, classifications_on(&fixture, 1)], [["type.class"], ["type.class"]], "the old colors went before the new ones came");
    assert!(answer_everything(&fixture, &service), "the editor goes on asking");
    assert_eq!([1, 3].map(|line| classifications_on(&fixture, line)), [vec!["type.class"], vec!["field"]]);
}

/// Covers SYNTAX-083: what is known can also be something else than before.
#[test]
fn mark_changed_when_a_name_means_nothing_any_more_should_take_its_color_away() {
    // Arrange
    let (fixture, service) = editor_that_knows_nothing().expect("the shell can be set up");
    learn_names(&service);
    fixture.open("Shelf.cs", SAMPLE).expect("the file opens");
    fixture.wait_for_whole_semantic_classification(&service);
    service.hold_answers();

    // Act
    mark_changed(&fixture);

    // Assert
    fixture.wait_for_semantic_classifications();
    assert_eq!(service.pending_call_count(), 1, "the document was not asked for again");
    let (_, _, range) = service.classify_calls().last().cloned().expect("the document was asked for");
    service.answer_with(last_call(&service), Ok(ClassificationUpdate { range, spans: Vec::new() }));
    fixture.settle();
    assert_eq!([1, 3].map(|line| classifications_on(&fixture, line)), [Vec::<String>::new(), Vec::new()]);
}

/// Covers SYNTAX-083: text, caret, selection, scroll position and the steps of Undo do not change, neither while the answer is awaited nor with it.
#[test]
fn mark_changed_when_the_user_is_in_the_middle_of_a_file_should_change_nothing_but_the_colors() {
    // Arrange
    let (fixture, service) = editor_that_knows_nothing().expect("the shell can be set up");
    let text = long_text();
    fixture.open("Long.cs", &text).expect("the file opens");
    for typed in ["a", "b"] {
        fixture.run("editor.set-selection", &[("anchor", "0")]);
        fixture.run("editor.insert-text", &[("text", typed)]);
    }
    fixture.run("editor.set-selection", &[("anchor", "20"), ("head", "40")]);
    for _ in 0..50 {
        fixture.run("editor.scroll-line-down", &[]);
    }
    fixture.wait_for_structure();
    fixture.wait_for_whole_semantic_classification(&service);
    let before = state_without_colors(&fixture);
    assert!(before.get("firstVisibleLine").and_then(Value::as_u64).is_some_and(|line| line > 1), "the view has scrolled");
    service.hold_answers();
    service.classify_word("x", Classification::new("field"));

    // Act
    mark_changed(&fixture);

    // Assert
    fixture.wait_for_semantic_classifications();
    let during = state_without_colors(&fixture);
    let was_asked = service.pending_call_count() > 0;
    assert!(answer_everything(&fixture, &service), "the editor goes on asking");
    assert!(was_asked, "the document was not asked for again");
    assert_eq!([&during, &state_without_colors(&fixture)], [&before, &before]);
    let undone: Vec<String> = (0..2)
        .map(|_| {
            fixture.run("edit.undo", &[]);
            fixture.text()
        })
        .collect();
    assert_eq!(undone, [format!("a{text}"), text], "each step of Undo is still there");
}

/// Covers SYNTAX-083: a completion list that is open stays.
#[test]
fn mark_changed_when_a_completion_list_is_open_should_leave_it_open_and_unchanged() {
    // Arrange
    let (fixture, service) = editor_that_knows_nothing().expect("the shell can be set up");
    let items: Vec<CompletionItem> = CompletionItemFixture::default().create_many(3);
    service.offer_completions(items);
    fixture.open("Shelf.cs", SAMPLE).expect("the file opens");
    let offset = SAMPLE.find("total").expect("the sample has the word");
    fixture.run("editor.set-selection", &[("anchor", &offset.to_string())]);
    fixture.run("edit.list-members", &[]);
    fixture.wait_for_description();
    fixture.wait_for_whole_semantic_classification(&service);
    let before = fixture.completion_list();
    assert!(before.is_object(), "a list is open: {before}");
    learn_names(&service);

    // Act
    mark_changed(&fixture);

    // Assert
    let at_once = fixture.completion_list();
    fixture.wait_for_whole_semantic_classification(&service);
    assert_eq!([&at_once, &fixture.completion_list()], [&before, &before]);
    assert_eq!(classifications_on(&fixture, 3), ["field"], "the new colors come while the list is open");
}

/// Covers SYNTAX-083: the user types while the new colors are awaited. The answer for the text before that comes too late and does no harm.
#[test]
fn insert_text_when_the_new_colors_are_awaited_should_ask_for_the_new_text_and_ignore_the_late_answer() {
    // Arrange
    let (fixture, service) = editor_that_knows_nothing().expect("the shell can be set up");
    fixture.open("Shelf.cs", SAMPLE).expect("the file opens");
    fixture.wait_for_whole_semantic_classification(&service);
    service.hold_answers();
    learn_names(&service);
    mark_changed(&fixture);
    fixture.wait_for_semantic_classifications();
    let late_call = last_call(&service);

    // Act
    fixture.run("editor.set-selection", &[("anchor", "0")]);
    fixture.run("editor.insert-text", &[("text", "// note\n")]);

    // Assert
    assert!(service.is_cancelled(late_call), "the request for the old text was not made, or not given up");
    service.answer(late_call);
    fixture.settle();
    fixture.wait_for_semantic_classifications();
    assert_eq!(service.pending_call_count(), 1, "one request at a time");
    let (_, asked, _) = service.classify_calls().last().cloned().expect("the new text was asked for");
    assert_eq!(asked.version().get(), fixture.version(), "the new text was asked for");
    assert!(answer_everything(&fixture, &service), "the editor goes on asking");
    assert_eq!([1, 2, 4].map(|line| classifications_on(&fixture, line)), [vec![], vec!["type.class"], vec!["field"]]);
}

/// Covers SYNTAX-083 and SYNTAX-008: text that has not been still yet is asked for once, not once more for what is known now.
#[test]
fn mark_changed_when_the_user_is_typing_should_ask_for_the_new_text_once() {
    // Arrange
    let (fixture, service) = editor_that_knows_nothing().expect("the shell can be set up");
    fixture.open("Shelf.cs", SAMPLE).expect("the file opens");
    fixture.wait_for_whole_semantic_classification(&service);
    learn_names(&service);
    fixture.run("editor.insert-text", &[("text", "\n")]);

    // Act
    mark_changed(&fixture);

    // Assert
    fixture.wait_for_whole_semantic_classification(&service);
    let version = fixture.version();
    let kept_calls = service
        .classify_calls()
        .iter()
        .enumerate()
        .filter(|(call, (_, snapshot, _))| snapshot.version().get() == version && !service.is_cancelled(*call))
        .count();
    assert_eq!(kept_calls, 1, "the new text was classified as a whole more than once");
    assert_eq!(classifications_on(&fixture, 2), ["type.class"]);
}

/// Covers SYNTAX-083: an answer that was on its way when more became known may be one from before, so it is not the last word.
#[test]
fn mark_changed_when_an_answer_is_on_its_way_should_ask_again_for_the_same_text() {
    // Arrange
    let (fixture, service) = editor_that_knows_nothing().expect("the shell can be set up");
    service.hold_answers();
    fixture.open("Shelf.cs", SAMPLE).expect("the file opens");
    fixture.wait_for_semantic_classifications();
    let (_, _, range) = service.classify_calls().last().cloned().expect("the document was asked for");
    let early_call = last_call(&service);
    learn_names(&service);

    // Act
    mark_changed(&fixture);

    // Assert
    service.answer_with(early_call, Ok(ClassificationUpdate { range, spans: Vec::new() }));
    fixture.settle();
    fixture.wait_for_semantic_classifications();
    assert!(last_call(&service) > early_call, "the answer from before was taken for the last one");
    assert!(answer_everything(&fixture, &service), "the editor goes on asking");
    assert_eq!([1, 3].map(|line| classifications_on(&fixture, line)), [vec!["type.class"], vec!["field"]]);
}

/// Covers SYNTAX-083: many projects that are loaded one after the other do not pile up requests.
#[test]
fn mark_changed_when_called_several_times_in_a_row_should_ask_one_request_at_a_time() {
    // Arrange
    let (fixture, service) = editor_that_knows_nothing().expect("the shell can be set up");
    fixture.open("Shelf.cs", SAMPLE).expect("the file opens");
    fixture.wait_for_whole_semantic_classification(&service);
    service.hold_answers();
    learn_names(&service);

    // Act
    let pending_counts = [(); 4].map(|()| {
        mark_changed(&fixture);
        fixture.wait_for_semantic_classifications();
        service.pending_call_count()
    });

    // Assert
    assert_eq!(pending_counts, [1; 4]);
    assert!(answer_everything(&fixture, &service), "the editor goes on asking");
    assert_eq!([1, 3].map(|line| classifications_on(&fixture, line)), [vec!["type.class"], vec!["field"]]);
}

/// Covers SYNTAX-083 and SYNTAX-008: the lines in view come first, and then the rest of the text, up to its end.
#[test]
fn mark_changed_when_the_file_is_longer_than_the_view_should_ask_for_the_whole_text_with_the_view_first() {
    // Arrange
    let (fixture, service) = editor_that_knows_nothing().expect("the shell can be set up");
    let text = long_text();
    let last_line_start = ByteOffset::new(text.find("class Last").expect("the sample has the line"));
    let last_line_end = ByteOffset::new(text.trim_end().len());
    fixture.open("Long.cs", &text).expect("the file opens");
    fixture.wait_for_whole_semantic_classification(&service);
    let first_new_call = service.classify_calls().len();

    // Act
    mark_changed(&fixture);

    // Assert
    fixture.wait_for_whole_semantic_classification(&service);
    let mut ranges: Vec<_> = service.classify_calls().into_iter().skip(first_new_call).map(|(_, _, range)| range).collect();
    let first = ranges.first().cloned().expect("the document was not asked for again");
    assert!(first.start == ByteOffset::new(0) && first.end <= last_line_start, "the lines in view come first: {first:?}");
    ranges.sort_by_key(|range| range.start);
    let covered_until = ranges.iter().fold(ByteOffset::new(0), |end, range| if range.start <= end { end.max(range.end) } else { end });
    assert!(covered_until >= last_line_end, "the text is asked for up to its end: {ranges:?}");
}

/// Covers SYNTAX-083: text that is out of view keeps its old colors too, until its part of the answer comes.
#[test]
fn scroll_line_down_when_the_new_colors_are_awaited_should_show_the_old_ones() {
    // Arrange
    let (fixture, service) = editor_that_knows_nothing().expect("the shell can be set up");
    service.classify_word("Last", Classification::new("type.class"));
    fixture.open("Long.cs", &long_text()).expect("the file opens");
    fixture.wait_for_whole_semantic_classification(&service);
    service.hold_answers();
    service.classify_word("Base", Classification::new("type.interface"));
    mark_changed(&fixture);
    fixture.wait_for_semantic_classifications();

    // Act
    for _ in 0..295 {
        fixture.run("editor.scroll-line-down", &[]);
    }

    // Assert
    let at_once = classifications_on(&fixture, 302);
    fixture.wait_for_semantic_classifications();
    assert_eq!([at_once, classifications_on(&fixture, 302)], [["type.class"], ["type.class"]], "the old colors went before the new ones came");
    assert!(answer_everything(&fixture, &service), "the editor goes on asking");
    assert_eq!(classifications_on(&fixture, 302), ["type.class", "type.interface"]);
}

/// Opens two files that `service` classifies, of which the second is on the screen, and returns the path of the first.
///
/// # Errors
///
/// Returns why a file could not be opened.
fn open_two(fixture: &EditorFixture, service: &FakeLanguageService) -> Result<PathBuf, String> {
    let hidden = fixture.open("Hidden.cs", SAMPLE)?;
    fixture.wait_for_whole_semantic_classification(service);
    fixture.open("Shown.cs", SAMPLE)?;
    fixture.wait_for_whole_semantic_classification(service);
    Ok(hidden)
}

/// Covers SYNTAX-083: the documents on screen get their new colors at once, the others when they are shown. Without a window, the active document counts as
/// the one on screen.
#[test]
fn activate_document_when_more_became_known_while_it_was_hidden_should_show_its_new_colors() {
    for has_window in [false, true] {
        // Arrange
        let (mut fixture, service) = editor_that_knows_nothing().expect("the shell can be set up");
        let _window = has_window.then(|| fixture.open_window());
        let hidden = open_two(&fixture, &service).expect("the files open");
        let first_new_call = service.classify_calls().len();
        learn_names(&service);
        mark_changed(&fixture);
        fixture.wait_for_whole_semantic_classification(&service);
        let asked_while_hidden = documents_asked_since(&service, first_new_call);
        let shown_colors = classifications_on(&fixture, 1);

        // Act
        fixture.run("window.activate-document", &[("path", &hidden.to_string_lossy())]);

        // Assert
        fixture.wait_for_whole_semantic_classification(&service);
        assert_eq!(asked_while_hidden, [1], "has a window: {has_window}: only the document on screen is asked for at once");
        assert_eq!(shown_colors, ["type.class"], "has a window: {has_window}");
        assert_eq!(documents_asked_since(&service, first_new_call), [1, 0], "has a window: {has_window}: the other one is asked for when it is shown");
        assert_eq!([1, 3].map(|line| classifications_on(&fixture, line)), [vec!["type.class"], vec!["field"]], "has a window: {has_window}");
    }
}

/// Covers SYNTAX-083: however often something changed while a document was hidden, it is asked for once, and never again for changes it has seen.
#[test]
fn activate_document_when_much_changed_while_it_was_hidden_should_ask_for_it_once() {
    // Arrange
    let (mut fixture, service) = editor_that_knows_nothing().expect("the shell can be set up");
    let _window = fixture.open_window();
    let hidden = open_two(&fixture, &service).expect("the files open");
    let shown = fixture.active_path().expect("a document is active");
    learn_names(&service);
    for _ in 0..3 {
        mark_changed(&fixture);
        fixture.wait_for_whole_semantic_classification(&service);
    }
    let first_new_call = service.classify_calls().len();

    // Act
    for _ in 0..3 {
        for path in [hidden.to_string_lossy().into_owned(), shown.clone()] {
            fixture.run("window.activate-document", &[("path", &path)]);
            fixture.wait_for_whole_semantic_classification(&service);
        }
    }

    // Assert
    assert_eq!(documents_asked_since(&service, first_new_call), [0]);
}

/// Covers SYNTAX-083: a document that is opened when everything is known already is asked for as often as ever.
#[test]
fn open_file_when_more_became_known_before_should_ask_for_it_once() {
    // Arrange
    let (fixture, service) = editor_that_knows_nothing().expect("the shell can be set up");
    learn_names(&service);
    mark_changed(&fixture);

    // Act
    fixture.open("Shelf.cs", SAMPLE).expect("the file opens");

    // Assert
    fixture.wait_for_whole_semantic_classification(&service);
    assert_eq!(documents_asked_since(&service, 0), [0]);
    assert_eq!(classifications_on(&fixture, 1), ["type.class"]);
}
