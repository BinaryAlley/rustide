//! Unit tests for [`InputHistory`].

use super::*;

/// Covers IMMEDIATE-006: a new input goes behind the newest one, also while an older one is in the last line, and the oldest ones go when there are too many.
#[test]
fn record_when_there_are_too_many_inputs_should_forget_the_oldest() {
    // Arrange
    let mut history = InputHistory::default();
    history.record("oldest");
    history.record("second");
    let shown = [history.previous("typed"), history.previous("second")];

    // Act
    for number in 2..=MAXIMUM_INPUTS {
        history.record(&number.to_string());
    }
    let newest = history.previous("");
    let all: Vec<String> = (0..=MAXIMUM_INPUTS).map_while(|_| history.previous("")).collect();

    // Assert
    assert_eq!(shown, [Some("second".to_owned()), Some("oldest".to_owned())]);
    assert_eq!(newest, Some(MAXIMUM_INPUTS.to_string()));
    assert_eq!((all.len(), all.last().map(String::as_str)), (MAXIMUM_INPUTS - 1, Some("second")));
}

/// Covers IMMEDIATE-006: without an input, and with the typed text in the last line, there is nothing to go to.
#[test]
fn next_when_the_typed_text_is_shown_should_return_none() {
    // Arrange
    let mut history = InputHistory::default();
    let of_empty = (history.previous("typed"), history.next());
    history.record("depth");

    // Act
    let shown = (history.next(), history.previous("typed"), history.next(), history.next());

    // Assert
    assert_eq!(of_empty, (None, None));
    assert_eq!(shown, (None, Some("depth".to_owned()), Some("typed".to_owned()), None));
}
