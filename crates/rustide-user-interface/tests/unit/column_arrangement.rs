//! Unit tests for [`ColumnArrangement`].

use serde_json::json;

use crate::ColumnArrangement;

#[test]
fn with_toggled_when_called_twice_should_show_the_column_again() {
    // Act
    let hidden = ColumnArrangement::DEFAULT.with_toggled("file");
    let shown = hidden.clone().with_toggled("file");

    // Assert
    assert_eq!(["file", "line"].map(|id| hidden.is_hidden(id)), [true, false]);
    assert_eq!(shown, ColumnArrangement::default());
}

/// Covers FINDFILES-074: a column that the list hides at first is hidden until it is chosen, also in settings that do not name it.
#[test]
fn with_toggled_of_hidden_when_called_twice_should_hide_the_column_again() {
    // Act
    let shown = ColumnArrangement::DEFAULT.with_toggled_of_hidden("path");
    let hidden = shown.clone().with_toggled_of_hidden("path");

    // Assert
    assert_eq!((shown.is_still_hidden("path"), shown.is_still_hidden("extension"), shown.is_hidden("path")), (false, true, false));
    assert_eq!(hidden, ColumnArrangement::DEFAULT);
}

#[test]
fn with_toggled_lock_when_called_twice_should_free_the_widths_again() {
    // Act
    let locked = ColumnArrangement::DEFAULT.with_toggled_lock();

    // Assert
    assert_eq!((locked.are_widths_locked(), locked.with_toggled_lock().are_widths_locked()), (true, false));
}

/// Covers LISTCOL-010: a kept order is followed as far as it makes sense, and a column that it does not name stands behind the one before it in the list.
#[test]
fn order_of_when_the_kept_order_is_not_that_of_the_list_should_lose_no_column() {
    let cases = [
        (json!({}), [0, 1, 2, 3]),
        (json!({ "order": [] }), [0, 1, 2, 3]),
        (json!({ "order": ["line", "file", "code", "project"] }), [2, 1, 0, 3]),
        (json!({ "order": ["line", "code"] }), [2, 3, 0, 1]),
        (json!({ "order": ["project", "line"] }), [0, 1, 3, 2]),
        (json!({ "order": ["line", "other", "line", "code", "", "file", "project"] }), [2, 0, 1, 3]),
        (json!({ "order": ["other"] }), [0, 1, 2, 3]),
    ];
    for (kept, expected) in cases {
        // Arrange
        let arrangement: ColumnArrangement = serde_json::from_value(kept.clone()).expect("it can be read");

        // Act
        let order = arrangement.order_of(&["code", "file", "line", "project"]);

        // Assert
        assert_eq!(order, expected, "{kept}");
    }
}

/// Covers LISTCOL-010: ids that the list does not have are kept, because another table of the same list can have them.
#[test]
fn with_moved_when_called_should_change_the_order_of_the_given_columns_only() {
    // Arrange
    let ids = ["code", "file", "line"];

    // Act
    let other = ColumnArrangement::DEFAULT.with_moved("host", Some("port"), &["port", "host"]);
    let moved = other.with_moved("line", Some("code"), &ids);
    let last = moved.clone().with_moved("line", None, &ids);
    let unknown = moved.clone().with_moved("weight", None, &ids);
    let beside_unknown = moved.clone().with_moved("file", Some("weight"), &ids);

    // Assert
    assert_eq!((moved.order_of(&ids), moved.order_of(&["port", "host"])), (vec![2, 0, 1], vec![1, 0]));
    assert_eq!((last.order_of(&ids), unknown, beside_unknown), (vec![0, 1, 2], moved.clone(), moved));
}

/// Covers ADR 0004: what is kept is read again, and a width that makes no sense counts for nothing.
#[test]
fn width_of_when_a_settings_file_has_nonsense_should_ignore_it() {
    // Arrange
    let mut arrangement = ColumnArrangement::default().with_toggled("line");
    arrangement.set_width("file", 80.0);
    let kept = serde_json::to_value(&arrangement).expect("it can be written");

    // Act
    let read_again: ColumnArrangement = serde_json::from_value(kept).expect("it can be read");
    let nonsense: ColumnArrangement =
        serde_json::from_value(json!({ "widths": { "file": -5.0, "line": 1.0e30, "column": 40.0 } })).expect("the numbers are numbers");

    // Assert
    assert_eq!((&read_again, read_again.width_of("file"), read_again.width_of("line")), (&arrangement, Some(80.0), None));
    assert_eq!(["file", "line", "column", "other"].map(|id| nonsense.width_of(id)), [None, None, Some(40.0), None]);
}
