//! Integration tests for when the editor asks again for colors by meaning that it did not get (SYNTAX-083 in specs/editor/syntax-coloring.md). Time is the test
//! executor's clock throughout; no test waits for real time.

use std::{sync::Arc, time::Duration};

use rustide_language::{LanguageServiceError, fixtures::FakeLanguageService};
use rustide_syntax::Classification;

use crate::{
    changed_knowledge::{SAMPLE, answer_everything, classifications_on, editor_that_knows_nothing, last_call, learn_names, long_text, mark_changed},
    editor_fixture::EditorFixture,
};

/// How much time passes at once: much less than the second after which a failed request may be repeated.
const STEP: Duration = Duration::from_millis(100);

/// How many steps stay within the second in which a failed request is not repeated.
const STEPS_WITHIN_A_SECOND: usize = 9;

/// How many steps the text stays still between two looks while a test waits for a request.
const STEPS_BETWEEN_LOOKS: usize = 5;

/// How many steps the tests wait for a request that should come: some seconds.
const STEPS_UNTIL_ASKED: usize = 50;

/// How many steps the tests wait for a request that should not come: a minute.
const STEPS_WITHOUT_A_REQUEST: usize = 600;

/// Returns the ways in which a request fails, with the name of each.
fn failures() -> [(&'static str, LanguageServiceError); 2] {
    [
        ("the host stopped", LanguageServiceError::Unavailable { reason: "the host stopped".to_owned() }),
        ("failed", LanguageServiceError::Failed { message: "no compilation".to_owned() }),
    ]
}

/// Scrolls a line down and up again, which makes the editor look at what its view lacks.
fn look(fixture: &EditorFixture) {
    fixture.run("editor.scroll-line-down", &[]);
    fixture.run("editor.scroll-line-up", &[]);
}

/// Lets one step of time pass.
fn pass_step(fixture: &EditorFixture) {
    fixture.context.executor().advance_clock(STEP);
    fixture.settle();
}

/// Looks at the text again and again until `service` holds a request, and returns whether one came. The text stays still for some steps after each look,
/// because the editor waits for that before it asks for lines that were scrolled into view.
fn wait_for_request(fixture: &EditorFixture, service: &FakeLanguageService) -> bool {
    for step in 0..STEPS_UNTIL_ASKED {
        if service.pending_call_count() > 0 {
            return true;
        }
        if step % STEPS_BETWEEN_LOOKS == 0 {
            look(fixture);
        }
        pass_step(fixture);
    }
    service.pending_call_count() > 0
}

/// Lets the next `count` requests end with `error`.
///
/// # Errors
///
/// Returns which request was not made.
fn end_requests(fixture: &EditorFixture, service: &FakeLanguageService, count: usize, error: &LanguageServiceError) -> Result<(), String> {
    for number in 1..=count {
        if !wait_for_request(fixture, service) {
            return Err(format!("request {number} of {count} that should end with \"{error}\" was not made"));
        }
        service.answer_with(last_call(service), Err(error.clone()));
        fixture.settle();
    }
    Ok(())
}

/// Returns the editor with [`SAMPLE`] open, whose request failed three times in a row, and a language service that could answer by now.
///
/// # Errors
///
/// Returns why that did not happen.
fn editor_after_three_failures() -> Result<(EditorFixture, Arc<FakeLanguageService>), String> {
    let (fixture, service) = editor_that_knows_nothing()?;
    service.hold_answers();
    fixture.open("Shelf.cs", SAMPLE)?;
    let [(_, error), _] = failures();
    end_requests(&fixture, &service, 3, &error)?;
    learn_names(&service);
    Ok((fixture, service))
}

/// Covers SYNTAX-083: a failed request is repeated, but not before a second has passed, however often the editor is drawn or scrolled.
#[test]
fn answer_with_when_a_request_failed_should_ask_again_at_the_earliest_a_second_later() {
    for (case, error) in failures() {
        // Arrange
        let (fixture, service) = editor_that_knows_nothing().expect("the shell can be set up");
        learn_names(&service);
        service.hold_answers();
        fixture.open("Shelf.cs", SAMPLE).expect("the file opens");

        // Act
        end_requests(&fixture, &service, 1, &error).expect("the opened file is asked for");

        // Assert
        for _ in 0..STEPS_WITHIN_A_SECOND {
            look(&fixture);
            pass_step(&fixture);
        }
        assert_eq!(service.classify_calls().len(), 1, "case: {case}: the second was not over");
        assert!(wait_for_request(&fixture, &service), "case: {case}: the lines were not asked for again");
        assert_eq!(service.classify_calls().len(), 2, "case: {case}");
        assert!(answer_everything(&fixture, &service), "case: {case}: the editor goes on asking");
        assert_eq!([1, 3].map(|line| classifications_on(&fixture, line)), [vec!["type.class"], vec!["field"]], "case: {case}");
    }
}

/// Covers SYNTAX-083: the document on screen is asked for again by itself, with nothing that looks at it or draws it: without a window, and in a window without
/// the focus, where not even the caret blinks. It ends after three failures here too.
#[test]
fn answer_with_when_nothing_else_happens_should_ask_again_by_itself() {
    for has_window in [false, true] {
        // Arrange
        let (mut fixture, service) = editor_that_knows_nothing().expect("the shell can be set up");
        let mut window = has_window.then(|| fixture.open_window());
        service.hold_answers();
        fixture.open("Shelf.cs", SAMPLE).expect("the file opens");
        if let Some(shown) = window.as_mut() {
            shown.deactivate_window();
        }
        assert!(wait_for_request(&fixture, &service), "has a window: {has_window}: the opened file was not asked for");
        let [(_, error), _] = failures();

        // Act
        service.answer_with(0, Err(error.clone()));
        fixture.settle();

        // Assert
        for _ in 0..STEPS_WITHIN_A_SECOND {
            pass_step(&fixture);
        }
        assert_eq!(service.classify_calls().len(), 1, "has a window: {has_window}: the second was not over");
        for count in 2..=3 {
            for _ in 0..STEPS_UNTIL_ASKED {
                pass_step(&fixture);
            }
            assert_eq!(service.classify_calls().len(), count, "has a window: {has_window}: the document was not asked for by itself");
            service.answer_with(last_call(&service), Err(error.clone()));
            fixture.settle();
        }
        for _ in 0..STEPS_WITHOUT_A_REQUEST {
            pass_step(&fixture);
        }
        assert_eq!(service.classify_calls().len(), 3, "has a window: {has_window}");
    }
}

/// Covers SYNTAX-083: a document that is hidden after its request failed is asked for when it is shown, not before.
#[test]
fn activate_document_when_its_request_failed_before_it_was_hidden_should_ask_again() {
    for has_window in [false, true] {
        // Arrange
        let (mut fixture, service) = editor_that_knows_nothing().expect("the shell can be set up");
        let _window = has_window.then(|| fixture.open_window());
        learn_names(&service);
        service.hold_answers();
        let hidden = fixture.open("Hidden.cs", SAMPLE).expect("the file opens");
        let [(_, error), _] = failures();
        end_requests(&fixture, &service, 1, &error).expect("the opened file is asked for");
        fixture.open("Shown.cs", SAMPLE).expect("the file opens");
        assert!(answer_everything(&fixture, &service), "has a window: {has_window}: the editor goes on asking");
        for _ in 0..STEPS_UNTIL_ASKED {
            pass_step(&fixture);
        }
        let asked_while_hidden: Vec<usize> = service.classify_calls().into_iter().map(|(document, _, _)| document).collect();

        // Act
        fixture.run("window.activate-document", &[("path", &hidden.to_string_lossy())]);

        // Assert
        for _ in 0..STEPS_UNTIL_ASKED {
            pass_step(&fixture);
        }
        assert_eq!(asked_while_hidden, [0, 1], "has a window: {has_window}: a hidden document is not asked for");
        assert_eq!(service.pending_call_count(), 1, "has a window: {has_window}: the document was not asked for when it was shown");
        assert!(answer_everything(&fixture, &service), "has a window: {has_window}: the editor goes on asking");
        assert_eq!(classifications_on(&fixture, 1), ["type.class"], "has a window: {has_window}");
    }
}

/// Covers SYNTAX-083: a host that always fails is not asked with every frame, with and without a window that draws them.
#[test]
fn answer_with_when_three_requests_failed_in_a_row_should_ask_no_more() {
    for has_window in [false, true] {
        for (case, error) in failures() {
            // Arrange
            let (mut fixture, service) = editor_that_knows_nothing().expect("the shell can be set up");
            let _window = has_window.then(|| fixture.open_window());
            service.hold_answers();
            fixture.open("Shelf.cs", SAMPLE).expect("the file opens");

            // Act
            let ended = end_requests(&fixture, &service, 3, &error);

            // Assert
            assert_eq!(ended, Ok(()), "case: {case}, has a window: {has_window}");
            for _ in 0..STEPS_WITHOUT_A_REQUEST {
                look(&fixture);
                pass_step(&fixture);
            }
            assert_eq!(service.classify_calls().len(), 3, "case: {case}, has a window: {has_window}");
        }
    }
}

/// Covers SYNTAX-083: the text is the first of the three things whose change makes the editor ask again after three failures.
#[test]
fn insert_text_when_three_requests_failed_should_ask_for_the_new_text() {
    // Arrange
    let (fixture, service) = editor_after_three_failures().expect("three requests fail");

    // Act
    fixture.run("editor.insert-text", &[("text", "x")]);

    // Assert
    assert!(wait_for_request(&fixture, &service), "the new text was not asked for");
    assert_eq!(service.classify_calls().last().map(|(_, snapshot, _)| snapshot.to_text()), Some(format!("x{SAMPLE}")));
    assert!(answer_everything(&fixture, &service), "the editor goes on asking");
    assert_eq!(classifications_on(&fixture, 1), ["type.class"]);
}

/// Covers SYNTAX-083: what the language services know is the second.
#[test]
fn mark_changed_when_three_requests_failed_should_ask_again() {
    // Arrange
    let (fixture, service) = editor_after_three_failures().expect("three requests fail");

    // Act
    mark_changed(&fixture);

    // Assert
    fixture.wait_for_semantic_classifications();
    assert_eq!(service.pending_call_count(), 1, "the document was not asked for again by itself");
    assert!(answer_everything(&fixture, &service), "the editor goes on asking");
    assert_eq!(classifications_on(&fixture, 1), ["type.class"]);
}

/// Covers SYNTAX-083: the host itself is the third. A host that was started anew may answer what the one before could not.
#[test]
fn restart_when_three_requests_failed_should_ask_again() {
    // Arrange
    let (fixture, service) = editor_after_three_failures().expect("three requests fail");

    // Act
    service.restart();

    // Assert
    assert!(wait_for_request(&fixture, &service), "the new host was not asked");
    assert!(answer_everything(&fixture, &service), "the editor goes on asking");
    assert_eq!(classifications_on(&fixture, 1), ["type.class"]);
}

/// Covers SYNTAX-083: only failures in a row count. Here two fail, one is answered, and two fail again.
#[test]
fn answer_when_requests_failed_before_should_count_failures_anew() {
    // Arrange
    let (fixture, service) = editor_that_knows_nothing().expect("the shell can be set up");
    service.classify_word("First", Classification::new("type.class"));
    service.hold_answers();
    fixture.open("Long.cs", &long_text()).expect("the file opens");
    let [(_, error), _] = failures();
    end_requests(&fixture, &service, 2, &error).expect("the lines in view are asked for twice");
    assert!(wait_for_request(&fixture, &service), "the lines in view were not asked for a third time");

    // Act
    service.answer(last_call(&service));

    // Assert
    fixture.settle();
    assert_eq!(classifications_on(&fixture, 1), ["type.class"], "the answer was not for the lines in view");
    end_requests(&fixture, &service, 2, &error).expect("the rest of the text is asked for twice");
    assert!(wait_for_request(&fixture, &service), "the failures before the answer were counted too");
    assert!(answer_everything(&fixture, &service), "the editor goes on asking");
}

/// Covers SYNTAX-083 and SYNTAX-093: a cancelled request is no failure. It is asked again without waiting for the second, also after more than three of them.
/// That holds once the two requests without a pause are used up that a file gets when it is opened.
#[test]
fn answer_with_when_requests_were_cancelled_should_ask_again_as_soon_as_needed() {
    // Arrange
    let (fixture, service) = editor_that_knows_nothing().expect("the shell can be set up");
    learn_names(&service);
    service.hold_answers();
    fixture.open("Shelf.cs", SAMPLE).expect("the file opens");
    assert!(wait_for_request(&fixture, &service), "the opened file was not asked for");
    // A file that was just opened may be asked for twice without a pause, whatever is in view then. That is over after the first cancelled request.
    service.answer_with(last_call(&service), Err(LanguageServiceError::Outdated));
    fixture.settle();
    assert!(wait_for_request(&fixture, &service), "the cancelled request was not made again");
    for _ in 0..STEPS_WITHIN_A_SECOND {
        pass_step(&fixture);
    }
    let of_the_opening = service.classify_calls().len();
    assert!(of_the_opening <= 3, "the opening asked {of_the_opening} times");

    for number in 1..=4 {
        // Act
        service.answer_with(last_call(&service), Err(LanguageServiceError::Outdated));
        fixture.settle();

        // Assert
        look(&fixture);
        for _ in 0..STEPS_WITHIN_A_SECOND {
            pass_step(&fixture);
        }
        assert_eq!(service.classify_calls().len(), of_the_opening + number, "cancelled {number} times");
        assert_eq!(service.pending_call_count(), 1, "cancelled {number} times");
    }
    assert!(answer_everything(&fixture, &service), "the editor goes on asking");
    assert_eq!(classifications_on(&fixture, 3), ["field"]);
}
