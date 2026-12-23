//! Unit tests for [`EndedRun`] and [`RunEnding`].

use std::time::Duration;

use serde_json::json;

use super::{EndedRun, RunEnding};
use crate::{left_out_tests::LeftOutTests, run_tally::RunTally};

/// Returns a run that ended as `ending` after 4.3 s, of whose eight tests five passed, two failed and one was skipped.
fn run_that_ended(ending: RunEnding) -> EndedRun {
    let tally = RunTally { number: 7, is_ended: true, test_count: 8, passed_count: 5, failed_count: 2, skipped_count: 1 };
    EndedRun { number: 7, ending, tally, test_count: Some(8), duration: Duration::from_millis(4_300) }
}

/// Covers TESTEXP-004: the status line says how a run ended, with its numbers where it has any.
#[test]
fn text_when_a_run_ended_in_each_way_should_say_how() {
    // Arrange
    let reason = "The test process stopped before it had said how its work ended.";
    let cases = [
        (RunEnding::Finished, "Finished: 8 tests in 4.3 s (5 passed, 2 failed, 1 skipped)"),
        (RunEnding::Cancelled, "Cancelled: 8 of 8 tests finished"),
        (RunEnding::BrokenOff(reason.to_owned()), reason),
    ];

    for (ending, expected) in cases {
        // Act
        let text = run_that_ended(ending.clone()).text();

        // Assert
        assert_eq!(text, expected, "case: {ending:?}");
    }
    for ending in [RunEnding::BuildFailed, RunEnding::Failed, RunEnding::NoTests] {
        let text = run_that_ended(ending.clone()).text();
        assert!(!text.is_empty() && !text.contains("Finished"), "case: {ending:?}: {text}");
    }
}

/// Covers TESTEXP-004: one test is not "1 tests", and without the host's number the run counts the tests that it covered.
#[test]
fn text_when_one_test_ran_or_the_host_gave_no_number_should_count_what_is_known() {
    // Arrange
    let one = RunTally { number: 1, is_ended: true, test_count: 1, passed_count: 1, failed_count: 0, skipped_count: 0 };
    let finished = EndedRun { number: 1, ending: RunEnding::Finished, tally: one, test_count: Some(1), duration: Duration::from_millis(40) };
    let covered = RunTally { number: 2, is_ended: true, test_count: 6, passed_count: 2, failed_count: 0, skipped_count: 0 };
    let cancelled = EndedRun { number: 2, ending: RunEnding::Cancelled, tally: covered, test_count: None, duration: Duration::ZERO };

    // Act
    let (finished_text, cancelled_text) = (finished.text(), cancelled.text());

    // Assert
    assert!(finished_text.starts_with("Finished: 1 test in "), "{finished_text}");
    assert_eq!(cancelled_text, "Cancelled: 2 of 6 tests finished");
}

/// Covers TESTEXP-112: the state tells how the last run ended, with its numbers and its time.
#[test]
fn state_when_a_run_was_broken_off_should_name_the_ending_and_give_the_numbers() {
    // Arrange
    let run = run_that_ended(RunEnding::BrokenOff("The test process stopped.".to_owned()));

    // Act
    let state = run.state();

    // Assert
    let expected = json!({
        "number": 7,
        "ending": "brokenOff",
        "message": "The test process stopped.",
        "testCount": 8,
        "finishedCount": 8,
        "passedCount": 5,
        "failedCount": 2,
        "skippedCount": 1,
        "durationMilliseconds": 4_300,
    });
    assert_eq!(state, expected);
}

/// Covers TESTEXP-004, TESTEXP-036 and TESTEXP-128: a run that left nothing out has finished. One that did says how many tests have no result and how many
/// were not run, and never that it has finished when results are missing.
#[test]
fn of_completed_when_tests_were_left_out_should_say_which_and_never_that_the_run_finished() {
    // Arrange
    let tally = RunTally { number: 7, is_ended: true, test_count: 8, passed_count: 5, failed_count: 2, skipped_count: 1 };
    let left_out = LeftOutTests { no_result_count: 1, missing_count: 2, ..LeftOutTests::default() };

    // Act
    let (complete, incomplete) = (RunEnding::of_completed(LeftOutTests::default(), &tally, Some(8)), RunEnding::of_completed(left_out, &tally, Some(8)));

    // Assert
    assert_eq!((complete, incomplete.name()), (RunEnding::Finished, "incomplete"));
    let run = run_that_ended(incomplete);
    let expected =
        "Incomplete: no result came for 1 of 8 tests (5 passed, 2 failed, 1 skipped). 2 tests were not run, because they could not be found any more.";
    assert_eq!(run.text(), expected);
    let state = run.state();
    let counts = ["noResultCount", "missingCount", "notBuiltCount", "notBuiltProjectCount"].map(|field| state.get(field).cloned());
    assert_eq!(counts, [1, 2, 0, 0].map(|count| Some(json!(count))));
}

/// Covers TESTEXP-112: each ending has a name of its own in the state.
#[test]
fn name_when_asked_for_each_ending_should_give_each_its_own() {
    // Arrange
    let endings =
        [RunEnding::Finished, RunEnding::Cancelled, RunEnding::BuildFailed, RunEnding::Failed, RunEnding::BrokenOff(String::new()), RunEnding::NoTests];

    // Act
    let names = endings.map(|ending| ending.name());

    // Assert
    assert_eq!(names, ["finished", "cancelled", "buildFailed", "failed", "brokenOff", "noTests"]);
}
