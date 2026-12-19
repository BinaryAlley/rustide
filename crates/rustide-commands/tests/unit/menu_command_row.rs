//! Unit tests for [`MenuCommandRow`].

use crate::{CommandArguments, CommandId, MenuCommandRow, MenuItem};

#[test]
fn new_when_called_should_be_like_the_row_of_the_command() {
    // Act
    let row = MenuCommandRow::new(CommandId::new("view.lock"));

    // Assert
    assert_eq!((row.label, row.is_checked, row.is_available, row.arguments), (None, None, true, CommandArguments::default()));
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
