//! Unit tests for [`WaitingChanges`].

use std::path::PathBuf;

use crate::{FolderWatchEvent, waiting_changes::WaitingChanges};

/// Returns the event that reports `names`.
fn changed(names: &[&str]) -> FolderWatchEvent {
    FolderWatchEvent::Changed { paths: names.iter().map(PathBuf::from).collect() }
}

#[test]
fn take_when_nothing_changed_should_return_none() {
    // Arrange
    let mut waiting = WaitingChanges::new(3);

    // Act
    let event = waiting.take();

    // Assert
    assert_eq!(event, None);
}

#[test]
fn take_when_paths_wait_should_return_each_once_in_the_order_they_came() {
    // Arrange
    let mut waiting = WaitingChanges::new(3);
    for name in ["b", "a", "b", "b", "c", "a"] {
        waiting.add(PathBuf::from(name));
    }

    // Act
    let events = [waiting.take(), waiting.take()];

    // Assert
    assert_eq!(events, [Some(changed(&["b", "a", "c"])), None]);
}

#[test]
fn add_when_a_path_was_taken_before_should_report_it_again() {
    // Arrange
    let mut waiting = WaitingChanges::new(3);
    waiting.add(PathBuf::from("a"));
    let first = waiting.take();

    // Act
    waiting.add(PathBuf::from("a"));

    // Assert
    assert_eq!((first, waiting.take()), (Some(changed(&["a"])), Some(changed(&["a"]))));
}

#[test]
fn add_when_more_paths_wait_than_allowed_should_replace_them_all_by_one_loss() {
    // Arrange
    let mut waiting = WaitingChanges::new(3);
    for name in ["a", "b", "c", "d", "e"] {
        waiting.add(PathBuf::from(name));
    }

    // Act
    let events = [waiting.take(), waiting.take()];

    // Assert
    assert_eq!(events, [Some(FolderWatchEvent::ChangesLost), None]);
}

#[test]
fn add_when_the_loss_was_taken_should_report_paths_again() {
    // Arrange
    let mut waiting = WaitingChanges::new(1);
    waiting.add(PathBuf::from("a"));
    waiting.add(PathBuf::from("b"));
    let lost = waiting.take();

    // Act
    waiting.add(PathBuf::from("c"));

    // Assert
    assert_eq!((lost, waiting.take()), (Some(FolderWatchEvent::ChangesLost), Some(changed(&["c"]))));
}

#[test]
fn add_loss_when_paths_wait_before_and_after_should_return_only_the_loss() {
    // Arrange
    let mut waiting = WaitingChanges::new(3);
    waiting.add(PathBuf::from("a"));
    waiting.add_loss();
    waiting.add_loss();
    waiting.add(PathBuf::from("b"));

    // Act
    let events = [waiting.take(), waiting.take()];

    // Assert
    assert_eq!(events, [Some(FolderWatchEvent::ChangesLost), None], "everything is looked at again, so the paths add nothing");
}
