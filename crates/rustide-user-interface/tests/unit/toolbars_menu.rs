//! Unit tests for the rows of View > Toolbars.

use gpui::TestAppContext;
use rustide_commands::{Command, CommandError, CommandId, MenuCommandRow, MenuItem};

use crate::{
    NamedToolbar,
    named_toolbar::{STANDARD_TOOLBAR, register_named_toolbar},
    shown_toolbars::ShownToolbars,
    toolbars_menu::{TEXT_EDITOR_TOOLBAR, register_toolbars_menu, toolbars_menu_rows},
};

/// Returns the row of the toolbar `id`, with a check mark while it `is_shown`.
fn row(id: CommandId, is_shown: bool) -> MenuItem {
    MenuItem::CommandRow(MenuCommandRow::new(id).with_check_mark(is_shown))
}

/// Covers MENUBAR-054: the toolbars stand in the alphabetical order of their names, whichever is registered first, each with a check mark while it is shown.
#[test]
fn toolbars_menu_rows_when_features_add_toolbars_should_list_them_by_name_before_customize() {
    // Arrange
    let context = TestAppContext::single();
    let [last, first] = [("test.toolbar-last", "Zoom"), ("test.toolbar-first", "build")].map(|(id, label)| Command::new(CommandId::new(id), label));
    let [last_id, first_id] = [last.id, first.id];
    context
        .update(|app| {
            register_named_toolbar(app, NamedToolbar { command: last, groups: &[], presence: None })?;
            register_toolbars_menu(app)?;
            register_named_toolbar(app, NamedToolbar { command: first, groups: &[], presence: None })
        })
        .expect("the commands are new");

    // Act
    context.update(|app| ShownToolbars::toggle(app, last_id));
    let rows = context.read(toolbars_menu_rows);

    // Assert
    let customize = MenuItem::Command(CommandId::new("tools.customize"));
    let toolbars = [row(first_id, true), row(STANDARD_TOOLBAR, true), row(TEXT_EDITOR_TOOLBAR, false), row(last_id, false)];
    assert_eq!(rows, [toolbars.as_slice(), &[MenuItem::Separator, customize]].concat());
}

#[test]
fn register_toolbars_menu_when_called_twice_should_fail() {
    // Arrange
    let context = TestAppContext::single();
    context.update(register_toolbars_menu).expect("the commands are new");

    // Act
    let again = context.update(register_toolbars_menu);

    // Assert
    assert_eq!(again, Err(CommandError::DuplicateId { id: TEXT_EDITOR_TOOLBAR }));
}

/// Without the shell's commands there is nothing to show, so the toolbar row opens no menu.
#[test]
fn toolbars_menu_rows_when_nothing_is_registered_should_be_empty() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let rows = context.read(toolbars_menu_rows);

    // Assert
    assert_eq!(rows, []);
}
