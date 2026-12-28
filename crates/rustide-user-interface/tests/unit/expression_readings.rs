//! Unit tests for [`ExpressionReadings`].

use std::sync::Arc;

use rustide_host_protocol::ReadExpressionOutcome;

use super::{ExpressionReadings, KEPT_READINGS};
use crate::ExpressionToRead;

/// Returns the question for `expression` in the text with `version`.
fn asked(expression: &str, version: Option<u64>) -> ExpressionToRead {
    ExpressionToRead { path: "Cart.cs".into(), version, line: 4, column: 0, expression: expression.to_owned(), value: None }
}

/// Returns an answer that `message` tells from others.
fn outcome(message: &str) -> Arc<ReadExpressionOutcome> {
    Arc::new(ReadExpressionOutcome::Failed { message: message.to_owned() })
}

/// Covers EXPREAD-005: an answer holds for the same expression at the same statement of the same text only, and only until all are forgotten.
#[test]
fn find_when_something_of_the_question_differs_should_have_no_answer() {
    // Arrange
    let mut readings = ExpressionReadings::default();
    let kept = asked("depth", Some(1));
    readings.keep(kept.clone(), outcome("depth"));
    let others = [
        asked("depth", Some(2)),
        asked("depth", None),
        asked("height", Some(1)),
        ExpressionToRead { path: "Shop.cs".into(), ..kept.clone() },
        ExpressionToRead { line: 5, ..kept.clone() },
        ExpressionToRead { column: 1, ..kept.clone() },
        ExpressionToRead { value: Some("1".to_owned()), ..kept.clone() },
    ];

    // Act
    let found = readings.find(&kept);
    let of_others = others.map(|other| readings.find(&other));
    readings.clear();
    let after_clearing = readings.find(&kept);

    // Assert
    assert_eq!(found, Some(outcome("depth")));
    assert!(of_others.iter().all(Option::is_none), "{of_others:?}");
    assert_eq!(after_clearing, None);
}

/// Covers EXPREAD-005: beyond the limit the answer goes that was not needed for the longest time, and keeping one again makes no other go.
#[test]
fn keep_when_there_are_too_many_should_forget_the_one_that_was_not_needed_for_longest() {
    // Arrange
    let mut readings = ExpressionReadings::default();
    for index in 0..KEPT_READINGS {
        readings.keep(asked(&index.to_string(), None), outcome("before"));
    }
    let first_is_needed = readings.find(&asked("0", None)).is_some();

    // Act
    readings.keep(asked("2", None), outcome("again"));
    let second_after_keeping_again = readings.kept.contains_key(&asked("1", None));
    readings.keep(asked("one more", None), outcome("more"));

    // Assert
    assert!(first_is_needed && second_after_keeping_again);
    assert_eq!(readings.kept.len(), KEPT_READINGS);
    assert_eq!(readings.find(&asked("1", None)), None);
    assert!(["0", "2", "3", "one more"].into_iter().all(|kept| readings.find(&asked(kept, None)).is_some()));
}
