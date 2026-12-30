//! Unit tests for [`WritingStart`].

use crate::writing_start::{AGENT_IS_GONE, WritingStart};

#[test]
fn try_begin_when_nobody_forbids_it_should_begin_and_go_on() {
    // Arrange
    let start = WritingStart::default();

    // Act
    let begun = [start.try_begin(), start.try_begin()];

    // Assert
    assert_eq!((begun, start.refusal()), ([true, true], None));
}

#[test]
fn try_begin_when_forbidden_before_should_never_begin() {
    // Arrange
    let start = WritingStart::default();
    let of_a_thread = start.clone();
    start.forbid("the first reason".to_owned());
    start.forbid("the second reason".to_owned());

    // Act
    let begun = [of_a_thread.try_begin(), start.try_begin()];

    // Assert
    assert_eq!((begun, start.refusal()), ([false, false], Some("the first reason".to_owned())));
}

#[test]
fn forbid_when_the_writing_has_begun_should_let_it_go_on() {
    // Arrange
    let start = WritingStart::default();
    let has_begun = start.try_begin();

    // Act
    start.forbid("too late".to_owned());

    // Assert
    assert_eq!((has_begun, start.try_begin(), start.refusal()), (true, true, None));
}

/// Covers FILEOP-218: whoever begins hears why it may not, also when nobody is there any more who wants it.
#[test]
fn begin_when_it_was_forbidden_or_given_up_should_say_why() {
    // Arrange
    let (free, forbidden, given_up) = (WritingStart::default(), WritingStart::default(), WritingStart::default());
    forbidden.forbid("the reason".to_owned());
    given_up.give_up();

    // Act
    let begun = [free, forbidden, given_up].map(|start| start.begin());

    // Assert
    assert_eq!(begun, [Ok(()), Err("the reason".to_owned()), Err(AGENT_IS_GONE.to_owned())]);
}
