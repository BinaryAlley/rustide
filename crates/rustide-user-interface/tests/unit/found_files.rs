//! Unit tests for what is waited for while the files of documents are looked for.

use std::time::Duration;

use gpui::TestAppContext;

use super::answers_in_time;

/// Covers SOLSTATE-033: a drive that never answers ends the wait after a second, and what others have answered counts.
#[test]
fn answers_in_time_when_one_does_not_answer_should_return_the_others_after_a_second() {
    // Arrange
    let context = TestAppContext::single();
    let (answers, answered) = async_channel::unbounded();
    let found = context.read(|app| answers_in_time(answered, app));
    answers.try_send(1).expect("somebody waits");
    context.run_until_parked();
    let is_known_at_once = found.is_ready();

    // Act
    context.executor().advance_clock(Duration::from_secs(1));
    context.run_until_parked();

    // Assert
    assert!(!is_known_at_once, "more can come");
    assert!(found.is_ready());
    assert_eq!(context.foreground_executor().block_test(found), [1]);
    assert!(answers.try_send(2).is_err(), "whoever answers later finds that nobody waits");
}

/// Covers SOLSTATE-033: nothing is waited for once all have answered.
#[test]
fn answers_in_time_when_all_have_answered_should_return_at_once() {
    // Arrange
    let context = TestAppContext::single();
    let (answers, answered) = async_channel::unbounded();
    answers.try_send(1).expect("somebody waits");
    drop(answers);

    // Act
    let found = context.read(|app| answers_in_time(answered, app));
    context.run_until_parked();

    // Assert
    assert!(found.is_ready());
}
