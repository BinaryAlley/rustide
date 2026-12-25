//! Unit tests for the rows of the window.

use rustide_user_interface::ListRows as _;

use crate::{
    call::{Call, CallSource},
    call_rows::{CallRows, RowPlace},
    call_stack::CallStack,
};

/// Returns a call stack with a frame for each letter of `kinds`, of which `e` is external code, and `not_listed_count` more frames.
fn stack(kinds: &str, not_listed_count: u64) -> CallStack {
    let source = |kind| (kind != 'e').then(|| CallSource { path: "Cart.cs".to_owned(), line: 5 });
    let calls = kinds.chars().map(|kind| Call { name: kind.to_string(), language: "", source: source(kind), breakpoint: None, is_current: false });
    CallStack { pause: Some(1), calls: calls.collect(), not_listed_count, refusal: None }
}

/// Covers DEBUGRUN-053: each run of external code is one row, and each frame is found in the row that shows it.
#[test]
fn key_of_frame_when_external_code_is_one_row_should_return_the_row_of_the_run() {
    // Arrange
    let rows = CallRows::of(&stack("eeueeu", 2), false);

    // Act
    let places: Vec<_> = (0..7).map(|index| rows.key_of_frame(index).map(|key| key.place)).collect();

    // Assert
    let (first, second) = (Some(RowPlace::External(0)), Some(RowPlace::External(3)));
    let (upper, lower) = (Some(RowPlace::Frame(2)), Some(RowPlace::Frame(5)));
    assert_eq!(places, [first, first, upper, second, second, lower, lower]);
    assert_eq!(rows.row_count(), 5);
}

/// Covers DEBUGRUN-053: with external code shown every frame has a row, and that of external code is gray.
#[test]
fn of_when_external_code_is_shown_should_have_a_gray_row_for_each_frame_of_it() {
    // Act
    let rows = CallRows::of(&stack("ueeu", 0), true);

    // Assert
    let faded: Vec<_> = (0..rows.row_count()).filter_map(|position| rows.row(position)).map(|row| (row.name.as_str(), row.is_faded)).collect();
    assert_eq!(faded, [("u", false), ("e", true), ("e", true), ("u", false)]);
}

/// Covers DEBUGRUN-056 and DEBUGRUN-114: the last row counts the frames that are not listed and cannot be selected; without any there is none.
#[test]
fn of_when_frames_are_not_listed_should_end_with_a_row_that_counts_them() {
    for (count, expected) in [(0, "u"), (1, "1 more frame is not listed."), (2, "2 more frames are not listed.")] {
        // Act
        let rows = CallRows::of(&stack("u", count), false);

        // Assert
        let last = rows.row_count().checked_sub(1).and_then(|position| rows.row(position)).expect("there is a row");
        assert_eq!((last.name.as_str(), rows.can_be_selected(last.key)), (expected, count == 0));
    }
}

/// Covers DEBUGRUN-055: without a pause there is no row.
#[test]
fn of_when_the_program_is_not_paused_should_have_no_rows() {
    // Act
    let rows = CallRows::of(&CallStack::default(), true);

    // Assert
    assert_eq!((rows.row_count(), rows.key_of_frame(0)), (0, None));
}
