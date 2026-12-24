//! Unit tests for [`FindInFiles`]: what no text that passes the check can cause.

use std::time::Duration;

use gpui::{AppContext as _, Entity, TestAppContext};
use rustide_commands::Guarded;
use rustide_text_search::{TextPattern, TextQuery};
use rustide_user_interface::{DocumentFocus, DocumentWell, SolutionService, StatePart, StatusMessage};
use rustide_workspace::HostLaunchOptions;

use crate::{
    chosen_part::ChosenPart,
    file_types::FileTypes,
    find_in_files::FindInFiles,
    find_step::{StepCourse, StepDirection},
    look_in::LookIn,
    result_set::PlannedSearch,
    search_choices::SearchChoices,
    search_place::SearchPlace,
};

/// Returns Find in Files with nothing open, what it searches for, and a pattern that the check would not let through, because it is too large.
fn find_with_a_pattern_that_is_too_large(context: &TestAppContext) -> (Entity<FindInFiles>, SearchChoices, TextPattern) {
    let options = HostLaunchOptions::new("this-program-does-not-exist-anywhere".into(), "Rustide.Host.dll".into());
    let find = context.update(|app| {
        let solution = app.new(|_| SolutionService::new(options));
        let documents = app.new(|_| DocumentWell::new());
        FindInFiles::create(&solution, &documents, app).expect("nothing is registered twice")
    });
    let expression = r"(\w{1000}){1000}".to_owned();
    let query = TextQuery { text: expression.clone(), should_match_case: true, should_match_whole_word: false, should_use_expressions: true };
    let choices = SearchChoices {
        query: Guarded::open(query),
        look_in: LookIn::AllOpenDocuments,
        file_types: FileTypes::DEFAULT,
        should_include_miscellaneous_files: true,
        should_include_subfolders: true,
        document_part: ChosenPart::EntireDocument,
    };
    (find, choices, TextPattern { expression, should_match_case: true })
}

/// Lets everything that waits happen.
fn settle(context: &TestAppContext) {
    context.run_until_parked();
    context.executor().advance_clock(Duration::from_secs(1));
    context.run_until_parked();
}

/// Covers FINDFILES-017: a search that cannot begin after all ends and says why, instead of showing that nothing was found.
#[test]
fn start_search_when_the_pattern_cannot_be_used_should_stop_and_say_why() {
    // Arrange
    let context = TestAppContext::single();
    let (find, choices, pattern) = find_with_a_pattern_that_is_too_large(&context);

    // Act
    let started = context.update(|app| {
        find.update(app, |this, find_context| this.start_search((PlannedSearch { choices, place: SearchPlace::OpenDocuments }, pattern), None, find_context))
    });
    settle(&context);

    // Assert
    assert!(started.is_ok(), "{started:?}");
    let (state, status, is_running) =
        context.read(|app| (find.read(app).results_state(StatePart::new(None, None), app), StatusMessage::text(app), find.read(app).is_running(app)));
    assert_eq!(state["search"]["status"], "stopped");
    assert!(status.contains("too large"), "{status}");
    assert!(!is_running);
}

/// Covers FINDFILES-017 and FINDFILES-023, the same for a find step.
#[test]
fn begin_step_when_the_pattern_cannot_be_used_should_end_and_say_why() {
    // Arrange
    let context = TestAppContext::single();
    let (find, choices, pattern) = find_with_a_pattern_that_is_too_large(&context);

    // Act
    let started = context.update(|app| {
        let course = StepCourse { direction: StepDirection::Next, start: None, other_start: None, round: None };
        find.update(app, |this, find_context| this.begin_step(1, (choices, pattern), &SearchPlace::OpenDocuments, (course, DocumentFocus::Moves), find_context))
    });
    settle(&context);

    // Assert
    assert!(started.is_ok(), "{started:?}");
    let (state, status) = context.read(|app| (find.read(app).search_state(app), StatusMessage::text(app)));
    assert_eq!(state["step"]["status"], "stopped");
    assert!(status.contains("too large"), "{status}");
}
