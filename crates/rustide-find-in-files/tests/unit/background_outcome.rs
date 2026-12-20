//! Unit tests for [`BackgroundOutcome`].

use std::sync::Arc;

use crate::background_outcome::BackgroundOutcome;

/// Covers AGENTS.md rule 24: an outcome is there once, and one that comes after nobody waited for it any more is dropped by the work itself.
#[test]
fn take_when_the_outcome_is_there_or_not_should_return_it_once_and_refuse_a_later_one() {
    // Arrange
    let value = Arc::new(());
    let (in_time, late) = (BackgroundOutcome::new(), BackgroundOutcome::new());

    // Act
    in_time.set(Arc::clone(&value));
    let taken = [in_time.take().is_some(), in_time.take().is_some(), late.take().is_some()];
    late.set(Arc::clone(&value));

    // Assert
    assert_eq!((taken, late.take(), Arc::strong_count(&value)), ([true, false, false], None, 1));
}
