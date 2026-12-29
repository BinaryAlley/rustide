//! Unit tests for [`LabelRow`].

use std::collections::HashSet;

use crate::label_row::{LabelCheck, LabelRow};

/// Covers BREAKPOINT-069.
#[test]
fn of_when_called_should_tell_all_some_and_none_apart() {
    // Arrange
    let cases = [("none", 0, 2, LabelCheck::Off), ("some", 1, 2, LabelCheck::Some), ("all", 2, 2, LabelCheck::On), ("no breakpoints", 0, 0, LabelCheck::Off)];

    for (case, count, all, expected) in cases {
        // Act
        let check = LabelCheck::of(count, all);

        // Assert
        assert_eq!(check, expected, "case: {case}");
    }
}

/// Covers BREAKPOINT-069: a filled check box is checked by a click, and only what breakpoints had is taken from them.
#[test]
fn toggle_when_called_twice_should_take_away_only_what_was_there() {
    // Arrange
    let cases = [(LabelCheck::On, LabelCheck::Off, true), (LabelCheck::Some, LabelCheck::On, false), (LabelCheck::Off, LabelCheck::On, false)];

    for (before, expected, is_taken_away) in cases {
        let mut row = LabelRow::new("slow".to_owned(), before);

        // Act
        row.toggle();
        let once = (row.check(), row.is_taken_away());
        row.toggle();

        // Assert
        assert_eq!(once, (expected, is_taken_away), "before: {before:?}");
        assert_eq!(row.is_taken_away(), before == LabelCheck::Some, "before: {before:?}");
    }
}

/// Covers BREAKPOINT-076: a label of breakpoints that are not given is nobody's business until it is added in the dialog.
#[test]
fn is_given_when_only_some_labels_are_given_should_know_those_and_the_added_ones() {
    // Arrange
    let given = HashSet::from(["slow".to_owned()]);
    let mut hidden = LabelRow::new("Secret".to_owned(), LabelCheck::Off);

    // Act
    let before = hidden.is_given(Some(&given));
    hidden.add();

    // Assert
    assert_eq!((before, hidden.is_given(Some(&given)), hidden.check()), (false, true, LabelCheck::On));
    assert!(LabelRow::new("Slow".to_owned(), LabelCheck::Off).is_given(Some(&given)));
    assert!(LabelRow::added("new".to_owned()).is_given(Some(&given)));
    assert!(LabelRow::new("Secret".to_owned(), LabelCheck::Off).is_given(None));
}
