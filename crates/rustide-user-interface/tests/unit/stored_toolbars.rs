//! Unit tests for [`StoredToolbars`].

use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::stored_toolbars::StoredToolbars;

/// Covers MENUBAR-054 and ADR 0008: the section has the names of the hidden toolbars, and what a newer Rustide adds to it does no harm.
#[test]
fn read_when_the_section_names_toolbars_should_have_their_names() {
    let cases = [
        (json!({ "hidden": [] }), Vec::new()),
        (json!({ "hidden": ["view.toolbar-standard", "test.gone"] }), vec!["test.gone", "view.toolbar-standard"]),
        (json!({ "hidden": ["test.gone"], "added": 1 }), vec!["test.gone"]),
    ];

    for (section, names) in cases {
        // Act
        let stored = StoredToolbars::read(&section);

        // Assert
        let hidden: BTreeSet<String> = names.into_iter().map(str::to_owned).collect();
        assert_eq!(stored, Ok(StoredToolbars { hidden }), "case: {section}");
    }
}

/// Covers DOCK-052: a section that cannot be is refused with the reason.
#[test]
fn read_when_the_section_makes_no_sense_should_fail() {
    for section in [Value::Null, json!([]), json!({}), json!({ "hidden": "view.toolbar-standard" }), json!({ "hidden": [1] })] {
        // Act
        let stored = StoredToolbars::read(&section);

        // Assert
        assert!(stored.is_err_and(|reason| !reason.is_empty()), "case: {section}");
    }
}
