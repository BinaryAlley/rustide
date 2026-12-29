//! Unit tests for [`OptionsList`].

use rustide_commands::CommandId;

use crate::{OptionsList, OptionsListRow};

/// Returns a list with the rows `ids`, of which `selected` is selected.
fn list(ids: &[&str], selected: Option<&str>) -> OptionsList {
    let row = |id: &&str| OptionsListRow { id: (*id).to_owned(), text: (*id).to_owned().into(), detail: None, told: "".into(), is_checked: false };
    OptionsList {
        name: "test",
        label: "Rows:",
        rows: ids.iter().map(row).collect(),
        selected: selected.map(str::to_owned),
        visible_rows: 3,
        select: CommandId::new("test.select"),
        switch: None,
        reorder: None,
        tools: Vec::new(),
    }
}

/// Covers OPTIONS-046: the keys that select a row stop at the ends of the list.
#[test]
fn row_for_key_when_a_key_is_pressed_should_return_the_neighbor() {
    let cases = [
        (Some("b"), "up", Some("a")),
        (Some("b"), "down", Some("c")),
        (Some("b"), "home", Some("a")),
        (Some("b"), "end", Some("c")),
        (Some("a"), "up", None),
        (Some("a"), "home", None),
        (Some("c"), "down", None),
        (Some("c"), "end", None),
        (Some("gone"), "down", Some("a")),
        (None, "down", Some("a")),
        (None, "up", Some("c")),
        (Some("b"), "left", None),
    ];
    for (selected, key, expected) in cases {
        // Act
        let shown = list(&["a", "b", "c"], selected);
        let row = shown.row_for_key(key).map(|row| row.id.as_str());

        // Assert
        assert_eq!(row, expected, "selected: {selected:?}, key: {key}");
    }
}

/// Covers OPTIONS-046.
#[test]
fn row_for_key_when_the_list_is_empty_should_return_none() {
    for key in ["up", "down", "home", "end"] {
        // Act
        let empty = list(&[], None);

        // Assert
        assert_eq!(empty.row_for_key(key), None, "key: {key}");
    }
}
