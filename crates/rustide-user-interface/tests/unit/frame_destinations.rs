//! Unit tests for [`FrameDestinations`].

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use gpui::Task;
use rustide_platform::PathDestination;

use crate::frame_destinations::FrameDestinations;

/// The path of the tests.
const PATH: &str = "/shop/Cart.cs";

/// Returns that [`PATH`] leads to itself.
fn found() -> HashMap<PathBuf, PathDestination> {
    HashMap::from([(PathBuf::from(PATH), PathDestination::by_name(Path::new(PATH)))])
}

/// Covers DEBUGRUN-117: where a path leads is known only of the pause for which it was found out, and what was found out for an earlier one is dropped.
#[test]
fn of_when_the_pause_is_another_should_know_nothing() {
    // Arrange
    let mut destinations = FrameDestinations::following(2, Task::ready(()));

    // Act
    destinations.take(1, found());
    let after_a_late_answer = destinations.of(2, Path::new(PATH)).is_some();
    destinations.take(2, found());
    let known = [1, 2, 3].map(|pause| destinations.of(pause, Path::new(PATH)).is_some());

    // Assert
    assert!(!after_a_late_answer, "the answer belongs to an earlier pause");
    assert_eq!(known, [false, true, false]);
    assert!(destinations.of(2, Path::new("/shop/Till.cs")).is_none(), "nobody asked for this path");
}

#[test]
fn is_of_when_no_frames_were_listed_should_be_false() {
    // Arrange
    let destinations = FrameDestinations::default();

    // Act
    let is_of_a_pause = [0, 1].map(|pause| destinations.is_of(pause));

    // Assert
    assert_eq!(is_of_a_pause, [false, false]);
}
