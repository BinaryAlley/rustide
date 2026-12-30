//! Unit tests for [`ClosedTabs`].

use std::{iter, path::PathBuf};

use crate::closed_tabs::{ClosedTab, ClosedTabs, MOST_REMEMBERED};

/// Returns the closed tab of a file called `name`.
fn closed(name: &str) -> ClosedTab {
    ClosedTab { path: PathBuf::from(name), place: None }
}

/// Returns `names`, closed in this order.
fn closed_in_order(names: &[&str]) -> ClosedTabs {
    let mut tabs = ClosedTabs::default();
    for name in names {
        tabs.remember(closed(name));
    }
    tabs
}

/// Covers DOCWELL-060: from the tab closed last back to the first, each file once.
#[test]
fn take_last_when_called_again_should_go_back_through_the_closed_files() {
    // Arrange
    let mut tabs = closed_in_order(&["first", "second", "first", "third"]);

    // Act
    let taken: Vec<_> = (0..4).map(|_| tabs.take_last(|_| false)).collect();

    // Assert
    assert_eq!(taken, [Some(closed("third")), Some(closed("first")), Some(closed("second")), None]);
}

/// Covers DOCWELL-060: a file that is open again is passed over.
#[test]
fn last_when_the_file_closed_last_is_open_again_should_name_the_one_before_it() {
    // Arrange
    let mut tabs = closed_in_order(&["first", "second"]);
    let is_open = |tab: &ClosedTab| *tab == closed("second");

    // Act
    let last = tabs.last(is_open).cloned();
    let taken = tabs.take_last(is_open);

    // Assert
    assert_eq!((last, taken), (Some(closed("first")), Some(closed("first"))));
    assert_eq!(tabs.last(|_| false), None, "the one that is open is not remembered any longer");
}

/// Covers DOCWELL-060: only so many are remembered, and the oldest go first.
#[test]
fn remember_when_there_are_too_many_should_forget_the_oldest() {
    // Arrange
    let mut tabs = ClosedTabs::default();

    // Act
    for number in 0..=MOST_REMEMBERED {
        tabs.remember(closed(&number.to_string()));
    }

    // Assert
    let taken: Vec<ClosedTab> = iter::from_fn(|| tabs.take_last(|_| false)).collect();
    assert_eq!(taken.len(), MOST_REMEMBERED);
    assert_eq!(taken.last(), Some(&closed("1")));
}
