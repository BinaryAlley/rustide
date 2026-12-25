//! Unit tests for [`ListSelection`] (ERRORLIST-025).

use std::sync::Arc;

use super::{ListSelection, SelectionChange};
use crate::ListRows;

/// Rows that are numbers, each its own key. Those from 100 on cannot be selected.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Numbers(Arc<[u32]>);

impl ListRows for Numbers {
    type Key = u32;

    fn row_count(&self) -> usize {
        self.0.len()
    }

    fn key_at(&self, position: usize) -> Option<u32> {
        self.0.get(position).copied()
    }

    fn position(&self, key: u32) -> Option<usize> {
        self.0.iter().position(|number| *number == key)
    }

    fn can_be_selected(&self, key: u32) -> bool {
        key < 100
    }
}

/// Returns rows with the keys `keys`.
fn rows(keys: impl IntoIterator<Item = u32>) -> Numbers {
    Numbers(keys.into_iter().collect())
}

/// Returns which of `rows` `selection` holds.
fn selected(selection: &ListSelection<Numbers>, rows: &Numbers) -> Vec<u32> {
    rows.0.iter().copied().filter(|key| selection.contains(*key)).collect()
}

#[test]
fn select_when_changes_follow_each_other_should_select_as_the_mouse_does() {
    // Arrange
    let shown = rows(1..=9);
    let mut selection = ListSelection::default();
    let steps = [
        (3, SelectionChange::Only, vec![3]),
        (6, SelectionChange::Range, vec![3, 4, 5, 6]),
        (2, SelectionChange::Range, vec![2, 3]),
        (8, SelectionChange::Toggle, vec![2, 3, 8]),
        (2, SelectionChange::Toggle, vec![3, 8]),
        (2, SelectionChange::Toggle, vec![2, 3, 8]),
        (4, SelectionChange::Range, vec![2, 3, 4]),
        (9, SelectionChange::Only, vec![9]),
        (9, SelectionChange::Toggle, vec![]),
        (7, SelectionChange::Range, vec![7, 8, 9]),
    ];

    for (index, (key, change, expected)) in steps.into_iter().enumerate() {
        // Act
        drop(selection.select(&shown, key, change));

        // Assert
        assert_eq!(selected(&selection, &shown), expected, "step: {index}");
        assert_eq!(selection.current(&shown), (!expected.is_empty()).then_some(key), "step: {index}");
        assert_eq!(selection.current_selected(&shown), expected.contains(&key).then_some(key), "step: {index}");
    }
}

#[test]
fn select_when_the_start_of_a_range_is_gone_should_select_the_row_only() {
    // Arrange
    let mut selection = ListSelection::default();
    let mut without_start = ListSelection::default();
    drop(selection.select(&rows(1..=5), 2, SelectionChange::Only));

    // Act
    drop(selection.select(&rows(3..=5), 5, SelectionChange::Range));
    drop(without_start.select(&rows(3..=5), 5, SelectionChange::Range));

    // Assert
    assert_eq!(selected(&selection, &rows(1..=5)), [5]);
    assert_eq!(selected(&without_start, &rows(1..=5)), [5]);
}

#[test]
fn contains_when_rows_come_go_and_move_should_stay_with_the_selected_rows() {
    // Arrange
    let mut selection = ListSelection::default();
    drop(selection.select_all(&rows([1, 2, 3, 4])));
    drop(selection.select(&rows([1, 2, 3, 4]), 4, SelectionChange::Toggle));
    let changed = rows([9, 3, 4, 1, 8]);

    // Act
    drop(selection.select(&changed, 8, SelectionChange::Toggle));

    // Assert
    assert_eq!(selected(&selection, &changed), [3, 1, 8]);
    assert_eq!(selection.current(&rows([1, 3])), None, "the row selected last is gone");
}

#[test]
fn select_all_when_called_should_take_the_rows_of_now_and_keep_the_place_of_the_keys() {
    // Arrange
    let shown = rows(1..=4);
    let mut selection = ListSelection::default();
    drop(selection.select(&shown, 3, SelectionChange::Only));

    // Act
    let replaced = selection.select_all(&shown);
    let after_all = (selected(&selection, &shown), selection.current(&shown));
    let let_go = selection.select_all(&rows([]));

    // Assert
    assert_eq!(replaced, None);
    assert_eq!(after_all, (vec![1, 2, 3, 4], Some(3)));
    assert_eq!(let_go, Some(shown.clone()), "the rows it no longer needs come back");
    assert_eq!((selected(&selection, &shown), selection.current(&shown)), (vec![], None));
}

#[test]
fn clear_when_rows_are_selected_should_select_none() {
    // Arrange
    let shown = rows(1..=4);
    let mut selection = ListSelection::default();
    drop(selection.select_all(&shown));

    // Act
    let let_go = selection.clear();

    // Assert
    assert_eq!(let_go, Some(shown.clone()));
    assert_eq!((selected(&selection, &shown), selection.current(&shown)), (vec![], None));
    assert_eq!(selection.clear(), None);
}

#[test]
fn from_name_when_the_name_is_known_should_return_the_change() {
    for change in [SelectionChange::Only, SelectionChange::Toggle, SelectionChange::Range] {
        assert_eq!(SelectionChange::from_name(change.name()), Some(change));
    }
    for unknown in ["", "Only", "all"] {
        assert_eq!(SelectionChange::from_name(unknown), None, "name: {unknown}");
    }
}

/// Covers FINDFILES-034: the rows that are selected can be asked for, whichever way they were selected.
#[test]
fn keys_when_rows_were_selected_in_several_ways_should_return_each_once() {
    // Arrange
    let shown = rows(1..=9);
    let mut selection = ListSelection::default();
    for (key, change) in [(3, SelectionChange::Only), (6, SelectionChange::Range), (8, SelectionChange::Toggle), (4, SelectionChange::Toggle)] {
        drop(selection.select(&shown, key, change));
    }

    // Act
    let mut keys: Vec<u32> = selection.keys().collect();

    // Assert
    keys.sort_unstable();
    assert_eq!(keys, [3, 5, 6, 8]);
    assert_eq!(ListSelection::<Numbers>::default().keys().count(), 0);
}

/// Covers DEBUGRUN-114: rows at the ends that cannot be selected, such as one that only says how many are missing, are left out when all are selected.
#[test]
fn select_all_when_rows_at_the_ends_cannot_be_selected_should_leave_them_out() {
    // Arrange
    let shown = rows([100, 1, 2, 3, 101, 102]);
    let mut selection = ListSelection::default();
    let mut of_none = ListSelection::default();

    // Act
    drop(selection.select_all(&shown));
    drop(of_none.select_all(&rows([100, 101])));

    // Assert
    assert_eq!((selected(&selection, &shown), selection.count(), selection.current(&shown)), (vec![1, 2, 3], 3, Some(1)));
    assert_eq!((of_none.count(), of_none.current(&rows([100, 101]))), (0, None));
}

/// Covers VARIABLES-067 and DEBUGRUN-118: the places of the selected rows come in the order of the list, without those of rows that are gone.
#[test]
fn positions_when_rows_were_selected_in_another_order_should_be_those_of_the_list() {
    // Arrange
    let shown = rows([7, 5, 3, 1]);
    let mut selection = ListSelection::default();
    for (key, change) in [(1, SelectionChange::Only), (7, SelectionChange::Toggle), (3, SelectionChange::Toggle)] {
        drop(selection.select(&shown, key, change));
    }

    // Act
    let positions = (selection.positions(&shown), selection.positions(&rows([1, 5, 7])));

    // Assert
    assert_eq!(positions, (vec![0, 2, 3], vec![0, 2]));
}
