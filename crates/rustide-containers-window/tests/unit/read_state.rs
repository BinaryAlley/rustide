//! Unit tests for [`ReadState`] (CONTAINERS-014, CONTAINERS-016).

use crate::{error::EngineError, read_state::ReadState, read_status::ReadStatus};

/// Covers CONTAINERS-014.
#[test]
fn finish_when_the_answer_is_that_of_the_last_read_should_take_it() {
    // Arrange
    let mut state = ReadState::default();
    let request = state.begin();

    // Act
    let was_taken = state.finish(request, Ok("first"));

    // Assert
    assert!(was_taken);
    assert_eq!((state.status, state.value, state.error), (ReadStatus::Read, Some("first"), None));
}

/// Covers CONTAINERS-014: the answer of a read that another one followed is dropped, whichever arrives first.
#[test]
fn finish_when_another_read_was_begun_since_should_drop_the_answer() {
    // Arrange
    let mut state = ReadState::default();
    let earlier = state.begin();
    let later = state.begin();

    // Act
    let earlier_was_taken = state.finish(earlier, Ok("earlier"));
    let later_was_taken = state.finish(later, Ok("later"));
    let second_answer_was_taken = state.finish(later, Ok("again"));

    // Assert
    assert_eq!((earlier_was_taken, later_was_taken, second_answer_was_taken), (false, true, false));
    assert_eq!(state.value, Some("later"));
}

/// Covers CONTAINERS-016: what was read before does not stay beside a failure, and it stays while it is read again.
#[test]
fn finish_when_the_read_failed_should_keep_the_error_and_not_the_value_of_before() {
    // Arrange
    let mut state = ReadState::default();
    let first = state.begin();
    state.finish(first, Ok("first"));
    let second = state.begin();
    let while_reading = (state.status, state.value);

    // Act
    state.finish(second, Err(EngineError::Failed { client_error: "the engine does not answer".to_owned() }));

    // Assert
    assert_eq!(while_reading, (ReadStatus::Reading, Some("first")));
    assert_eq!((state.status, state.value, state.client_error()), (ReadStatus::Failed, None, Some("the engine does not answer")));
}

/// Covers CONTAINERS-014: an answer that arrives after its read was given up changes nothing.
#[test]
fn forget_when_a_read_runs_should_drop_its_answer_and_what_was_read() {
    // Arrange
    let mut state = ReadState::default();
    let first = state.begin();
    state.finish(first, Ok("first"));
    let second = state.begin();

    // Act
    state.forget();
    let was_taken = state.finish(second, Ok("second"));

    // Assert
    assert!(!was_taken);
    assert_eq!((state.status, state.value, state.error), (ReadStatus::NotRead, None, None));
}

/// Covers CONTAINERS-082: what is shown in place of a read counts as read, and a read that runs is given up.
#[test]
fn show_when_a_read_runs_should_show_the_value_and_drop_the_answer() {
    // Arrange
    let mut state = ReadState::default();
    let request = state.begin();

    // Act
    state.show("shown");
    let was_taken = state.finish(request, Ok("read"));

    // Assert
    assert!(!was_taken);
    assert_eq!((state.status, state.value), (ReadStatus::Read, Some("shown")));
}

/// Covers CONTAINERS-016: an error that is not what the client wrote has no client text.
#[test]
fn client_error_when_the_client_wrote_nothing_should_be_none() {
    // Arrange
    let mut state = ReadState::<&str>::default();
    let request = state.begin();

    // Act
    state.finish(request, Err(EngineError::NoClient));

    // Assert
    assert_eq!((state.status, state.client_error()), (ReadStatus::Failed, None));
}
