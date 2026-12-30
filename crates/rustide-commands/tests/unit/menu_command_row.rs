//! Unit tests for [`MenuCommandRow`].

use crate::{CommandArguments, CommandId, MenuCommandRow, MenuItem};

#[test]
fn new_when_called_should_be_like_the_row_of_the_command() {
    // Act
    let row = MenuCommandRow::new(CommandId::new("view.lock"));

    // Assert
    assert_eq!((row.label, row.is_checked, row.is_available, row.arguments), (None, None, true, CommandArguments::default()));
}

/// Covers SENEST-006: a row that only informs runs nothing, so it neither names a command nor makes its menu one with something that works, and nothing about
/// it remains to be done.
#[test]
fn informing_when_the_row_is_in_a_menu_should_not_count_as_a_command() {
    // Arrange
    let row = MenuItem::CommandRow(MenuCommandRow::new(CommandId::new("view.lock")).with_label("Locked").informing());

    // Act
    let is_implemented = [true, false].map(|is_command_implemented| row.is_implemented(|_| is_command_implemented));

    // Assert
    assert_eq!(is_implemented, [true; 2]);
    let items = [row];
    assert_eq!(MenuItem::command_ids(&items), []);
    assert!(!MenuItem::contains_implemented_command(&items, &|_| true));
}

#[test]
fn command_ids_when_rows_have_arguments_should_list_their_commands() {
    // Arrange
    let row = MenuCommandRow::new(CommandId::new("view.group-by")).with_argument("grouping", "none").with_label("None").with_check_mark(true);
    let disabled = row.clone().available_when(false);
    let items = [MenuItem::Submenu { label: "Grouping", items: vec![MenuItem::CommandRow(row.clone()), MenuItem::CommandRow(disabled)] }];

    // Act
    let ids = MenuItem::command_ids(&items);

    // Assert
    assert_eq!(ids, [CommandId::new("view.group-by"); 2]);
    assert_eq!((row.arguments.get("grouping"), row.label, row.is_checked), (Some("none"), Some("None"), Some(true)));
    let is_implemented = |expected: bool| items[0].is_implemented(|_| expected);
    assert_eq!((is_implemented(true), is_implemented(false)), (true, false));
}

/// Covers SPLIT-034: a row has the icon of its command unless it was given its own, which changes nothing else.
#[test]
fn with_icon_when_called_should_give_the_row_an_icon_of_its_own() {
    // Arrange
    let row = MenuCommandRow::new(CommandId::new("window.split-editor"));

    // Act
    let changed = row.clone().with_icon("split-editor-side-by-side");

    // Assert
    assert_eq!((row.icon, changed.icon), (None, Some("split-editor-side-by-side")));
    assert_eq!(MenuCommandRow { icon: None, ..changed }, row);
}

/// Covers VARIABLES-082: a row shows the shortcut of its command unless it was made without.
#[test]
fn without_shortcut_when_called_should_hide_the_shortcut() {
    // Act
    let row = MenuCommandRow::new(CommandId::new("variables.edit-value"));

    // Assert
    assert_eq!((row.shows_shortcut, row.without_shortcut().shows_shortcut), (true, false));
}

/// Covers DOCWELL-057: a row shows the icon of its command unless it was made without.
#[test]
fn without_icon_when_called_should_hide_the_icon() {
    // Act
    let row = MenuCommandRow::new(CommandId::new("window.close-document"));

    // Assert
    assert_eq!((row.shows_icon, row.without_icon().shows_icon), (true, false));
}

#[test]
fn shown_label_when_the_row_has_labels_should_prefer_the_one_made_while_running() {
    // Arrange
    let row = MenuCommandRow::new(CommandId::new("window.activate"));
    let cases = [
        ("the label of the command", row.clone(), None),
        ("a fixed label", row.clone().with_label("Activate"), Some("Activate")),
        ("a label made while running", row.clone().with_own_label("Program.cs".to_owned()), Some("Program.cs")),
        ("both", row.with_label("Activate").with_own_label("Program.cs".to_owned()), Some("Program.cs")),
    ];

    for (case, labeled, expected) in cases {
        // Act
        let label = labeled.shown_label();

        // Assert
        assert_eq!(label, expected, "case: {case}");
    }
}

#[test]
fn with_tooltip_when_the_row_has_an_access_key_should_keep_both_and_change_nothing_else() {
    // Arrange
    let row = MenuCommandRow::new(CommandId::new("window.activate"));

    // Act
    let changed = row.clone().with_access_key('1').with_tooltip("Shows the document".to_owned());

    // Assert
    assert_eq!((changed.access_key, changed.tooltip.as_deref()), (Some('1'), Some("Shows the document")));
    assert_eq!(MenuCommandRow { access_key: None, tooltip: None, ..changed }, row);
}
