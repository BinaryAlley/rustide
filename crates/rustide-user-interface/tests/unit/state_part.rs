//! Unit tests for [`StatePart`] (specs/shell/reading-long-state.md).

use std::cell::Cell;

use serde_json::{Value, json};

use crate::StatePart;

/// The most bytes that the list of an answer takes as text (LONGSTATE-012).
const LARGEST_LIST: usize = 4 * 1024 * 1024;

/// Covers LONGSTATE-011.
#[test]
fn new_when_start_or_count_is_left_out_should_begin_at_0_and_hold_up_to_200_items() {
    // Arrange
    let cases = [(None, None, (0, 200)), (Some(7), None, (7, 200)), (None, Some(5), (0, 5)), (Some(7), Some(5), (7, 5))];

    for (start, count, expected) in cases {
        // Act
        let part = StatePart::new(start, count);

        // Assert
        assert_eq!((part.start(), part.count()), expected, "start: {start:?}, count: {count:?}");
    }
    assert_eq!(StatePart::default(), StatePart::new(None, None));
}

/// Covers LONGSTATE-012.
#[test]
fn new_when_count_is_over_1000_should_hold_1000_items() {
    // Arrange
    let cases = [(0, 0), (1, 1), (999, 999), (1_000, 1_000), (1_001, 1_000), (usize::MAX, 1_000)];

    for (count, expected) in cases {
        // Act
        let part = StatePart::new(Some(3), Some(count));

        // Assert
        assert_eq!((part.start(), part.count()), (3, expected), "count: {count}");
    }
    assert_eq!((StatePart::DEFAULT_COUNT, StatePart::MAXIMUM_COUNT), (200, 1_000));
}

/// Covers LONGSTATE-013 and LONGSTATE-020: the position asked for is kept, however far past any list it is.
#[test]
fn new_when_start_is_large_should_keep_it() {
    for start in [0, 1, 1_000, 1_001, usize::MAX] {
        // Act
        let part = StatePart::new(Some(start), None);

        // Assert
        assert_eq!(part.start(), start);
    }
}

/// Covers LONGSTATE-012 and LONGSTATE-030: no more items are made than the part holds.
#[test]
fn read_items_when_items_are_small_should_make_as_many_as_were_asked_for() {
    for (count, expected) in [(0, 0), (3, 3), (2_000, 1_000)] {
        // Arrange
        let made = Cell::new(0);
        let items = (0..5_000).map(|index| {
            made.set(made.get() + 1);
            json!(index)
        });

        // Act
        let list = StatePart::new(None, Some(count)).read_items(items);

        // Assert
        assert_eq!((list.len(), made.get()), (expected, expected), "count: {count}");
        assert_eq!(list, (0..expected).map(|index| json!(index)).collect::<Vec<Value>>());
    }
}

/// Covers LONGSTATE-012: when long items would be too much together, the list holds those that fit, and at most one is made that it does not hold.
#[test]
fn read_items_when_items_are_long_should_stop_at_four_mebibytes() {
    // Arrange
    let made = Cell::new(0);
    let items = (0..1_000).map(|index| {
        made.set(made.get() + 1);
        json!({"id": index, "value": "\u{1}".repeat(50_000)})
    });

    // Act
    let list = StatePart::default().read_items(items);

    // Assert
    let size = json!(list).to_string().len();
    assert!(size <= LARGEST_LIST && size + 300_100 > LARGEST_LIST, "{size} bytes");
    assert_eq!(made.get(), list.len() + 1);
}

/// Covers LONGSTATE-012 at its boundary: a list of exactly 4 MiB is not too large, and one byte more is.
#[test]
fn read_items_when_the_list_takes_exactly_four_mebibytes_should_hold_all_of_it() {
    // The brackets take two bytes, the comma one, and each text its two quotation marks.
    for (extra, expected) in [(0, 2), (1, 1)] {
        // Arrange
        let items = [json!("a".repeat(1_000)), json!("b".repeat(LARGEST_LIST - 1_000 - 7 + extra))];

        // Act
        let list = StatePart::default().read_items(items);

        // Assert
        assert_eq!(list.len(), expected, "{extra} bytes more");
        assert!(json!(list).to_string().len() <= LARGEST_LIST);
    }
}

/// Covers LONGSTATE-012: an item that is too large by itself is given alone, cut off, and says so, so that reading on gives every item.
#[test]
fn read_items_when_one_item_is_too_large_should_hold_it_cut_off() {
    // Arrange
    let huge = |id: u32| json!({"id": id, "value": "a".repeat(LARGEST_LIST)});
    let items = [json!({"id": 0}), huge(1), json!({"id": 2})];

    // Act
    let lists = [0, 1, 2].map(|start| StatePart::new(Some(start), None).read_items(items.iter().skip(start).cloned()));

    // Assert
    let ids = |list: &[Value]| list.iter().filter_map(|item| item.get("id")?.as_u64()).collect::<Vec<u64>>();
    let [first, second, third] = &lists;
    assert_eq!((ids(first), ids(second), ids(third)), (vec![0], vec![1], vec![2]));
    let is_cut = |list: &[Value]| list.iter().any(|item| item.get("isCutOff") == Some(&json!(true)));
    assert_eq!((is_cut(first), is_cut(second), is_cut(third)), (false, true, false));
    assert!(json!(second).to_string().len() < LARGEST_LIST / 2);
}
