//! The rows of View > Toolbars, which the toolbar row shows on a right click too (MENUBAR-054).

use std::rc::Rc;

use gpui::App;
use rustide_commands::{Command, CommandError, CommandId, MenuCommandRow, MenuItem};

use crate::{
    CommandDispatcher, GroupPlace, MenuGroup, NamedToolbar, RegistrationError,
    menu_group::menus_with_groups,
    named_toolbar::{STANDARD_TOOLBAR, register_named_toolbar},
    register_menu_group, register_menu_group_rows,
};

/// The title of the menu with the submenu.
const VIEW: &str = "View";

/// The label of the submenu.
const TOOLBARS: &str = "Toolbars";

/// The group with a row for each toolbar.
const TOOLBAR_ROWS: &str = "view.toolbars";

/// Shows and hides the buttons for the text editor, which are not there yet (MAINWIN-013).
const TEXT_EDITOR_TOOLBAR: CommandId = CommandId::new("view.toolbar-text-editor");

/// Registers the toolbar Standard, the command of the toolbar Text Editor, which does nothing yet, and the rows of View > Toolbars.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of the commands or groups is already registered.
pub(crate) fn register_toolbars_menu(app: &mut App) -> Result<(), CommandError> {
    CommandDispatcher::register_placeholder(app, Command::new(TEXT_EDITOR_TOOLBAR, "Text Editor"))?;
    let customize = vec![MenuItem::Command(CommandId::new("tools.customize"))];
    let registered = register_named_toolbar(app, NamedToolbar { command: Command::new(STANDARD_TOOLBAR, "Standard"), groups: &[], presence: None })
        .and_then(|()| register_group(app, TOOLBAR_ROWS, 100, Vec::new()))
        .and_then(|()| register_menu_group_rows(app, TOOLBAR_ROWS, Rc::new(toolbar_rows)))
        .and_then(|()| register_group(app, "view.toolbars-customize", 200, customize));
    registered.map_err(|_| CommandError::DuplicateId { id: STANDARD_TOOLBAR })
}

/// Registers the group `id` of the menu at `place` with the rows `items`.
fn register_group(app: &mut App, id: &'static str, place: u32, items: Vec<MenuItem>) -> Result<(), RegistrationError> {
    register_menu_group(app, MenuGroup { id, menu: &[VIEW, TOOLBARS], place: GroupPlace::new(place), items })
}

/// Returns a row for each toolbar, in the alphabetical order of their names, with a check mark for those that are shown.
fn toolbar_rows(app: &App) -> Vec<MenuItem> {
    let shown = |toolbar: &NamedToolbar| (toolbar.command.id, toolbar.is_shown(app));
    let mut toolbars: Vec<(CommandId, bool)> = NamedToolbar::all(app).iter().map(shown).collect();
    if !toolbars.iter().any(|(id, _)| *id == TEXT_EDITOR_TOOLBAR) {
        toolbars.push((TEXT_EDITOR_TOOLBAR, false));
    }
    toolbars.sort_by_cached_key(|(id, _)| CommandDispatcher::label(app, *id).to_lowercase());
    toolbars.into_iter().map(|(id, is_shown)| MenuItem::CommandRow(MenuCommandRow::new(id).with_check_mark(is_shown))).collect()
}

/// Returns the rows of View > Toolbars as they are now, for the menu of the toolbar row.
pub(crate) fn toolbars_menu_rows(app: &App) -> Vec<MenuItem> {
    let view_rows = menus_with_groups(app).into_iter().filter(|menu| menu.label == VIEW).flat_map(|menu| menu.items);
    let mut submenus = view_rows.filter_map(|row| match row {
        MenuItem::Submenu { label: TOOLBARS, items } => Some(items),
        MenuItem::Submenu { .. }
        | MenuItem::EmptySubmenu { .. }
        | MenuItem::Command(_)
        | MenuItem::DisabledCommand(_)
        | MenuItem::CommandRow(_)
        | MenuItem::Separator => None,
    });
    submenus.next().unwrap_or_default()
}

#[cfg(test)]
#[path = "../tests/unit/toolbars_menu.rs"]
mod tests;
