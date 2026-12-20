//! The [`MenuGroup`] type.

use std::mem;

use gpui::App;
use rustide_commands::MenuItem;

use crate::{
    CommandDispatcher, GroupPlace, RecentSolutions, RegistrationError, TopLevelMenu,
    contributed_groups::{ContributedGroup, ContributedGroups, merge_groups},
    main_menus,
};

/// Rows that a feature adds to a menu of the menu strip or to one of its submenus, with a separator before and after them where other groups stand.
///
/// A row asks the command registry for its command's label, shortcut and state each time it is drawn or read, so a row may name a command that is registered
/// later, or never: it is then drawn as not implemented. A row that is there only in some states names a command with a visibility
/// ([`CommandDispatcher::set_visibility`]), which is asked each time the menu opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuGroup {
    /// The group's identifier, unique among menu groups, such as `git.commit`.
    pub id: &'static str,
    /// The title of the menu and the labels of the submenus that lead to where the rows go, such as `["View", "Other Windows"]`.
    ///
    /// The submenu may be one of the shell's or one that another feature brings with its own rows, before or after this group is registered. While no row
    /// opens it, the group is not shown. The rows that a submenu row brings itself are grouped like the shell's: separators split them into groups at 100,
    /// 200, 300 and so on.
    pub menu: &'static [&'static str],
    /// Where the group stands among the groups of that menu.
    pub place: GroupPlace,
    /// The rows, top to bottom, without a [`MenuItem::Separator`]: the shell draws the separators between groups, and drops one that stands among these rows.
    /// Rows that need a separator between them are two groups. The rows inside a submenu row may have separators.
    pub items: Vec<MenuItem>,
}

impl ContributedGroup for MenuGroup {
    fn id(&self) -> &'static str {
        self.id
    }

    fn place(&self) -> GroupPlace {
        self.place
    }
}

/// Adds `group` to the menus. See [`RegistrationError`] for when a feature does this. The menu strip reads the groups once, when the main window opens.
///
/// # Errors
///
/// Returns [`RegistrationError::UnknownMenu`] when the menu strip has no menu with the title that the path starts with, or the path is empty, and
/// [`RegistrationError::DuplicateGroup`] when a menu group with the same identifier is already registered. The menus stay as they were then.
pub fn register_menu_group(app: &mut App, group: MenuGroup) -> Result<(), RegistrationError> {
    let title = group.menu.first().copied().unwrap_or_default();
    if !main_menus().iter().any(|menu| menu.label == title) {
        return Err(RegistrationError::UnknownMenu { menu: title });
    }
    ContributedGroups::register(app, group)
}

/// Returns the menu strip's menus with the shell's own rows and those that features added.
pub(crate) fn menus_with_groups(app: &App) -> Vec<TopLevelMenu> {
    let groups = ContributedGroups::<MenuGroup>::all(app);
    main_menus().into_iter().map(|menu| TopLevelMenu { label: menu.label, items: rows_with_groups(menu.items, &[menu.label], groups) }).collect()
}

/// Returns the rows of the menu or submenu at `path`: its `own` rows and those of the `groups` added to it, and the same for each submenu in it.
fn rows_with_groups(own: Vec<MenuItem>, path: &[&'static str], groups: &[MenuGroup]) -> Vec<MenuItem> {
    let contributed = groups.iter().filter(|group| group.menu == path).map(|group| (group.place, group.items.clone()));
    let merged = merge_groups(own, contributed, |item| *item == MenuItem::Separator);
    let mut rows = merged.join(&MenuItem::Separator);
    for row in &mut rows {
        if let MenuItem::Submenu { label, items } = row {
            *items = rows_with_groups(mem::take(items), &[path, &[*label]].concat(), groups);
        }
    }
    rows
}

/// Returns the rows of `items` that a menu lists right now, at any depth: those whose commands are visible ([`CommandDispatcher::set_visibility`]), without
/// the separators that the others leave behind. The submenu of the recent solutions gets its rows here, because they change while Rustide runs.
pub(crate) fn visible_rows(items: Vec<MenuItem>, app: &App) -> Vec<MenuItem> {
    let all_count = items.len();
    let rows: Vec<MenuItem> = items
        .into_iter()
        .filter_map(|item| match item {
            MenuItem::Command(id) | MenuItem::DisabledCommand(id) => CommandDispatcher::is_visible(app, id).then_some(item),
            MenuItem::CommandRow(row) => CommandDispatcher::is_visible(app, row.command).then_some(MenuItem::CommandRow(row)),
            MenuItem::Submenu { label, items: submenu_items } => {
                let rows_inside = RecentSolutions::rows(label, app).unwrap_or(submenu_items);
                Some(MenuItem::Submenu { label, items: visible_rows(rows_inside, app) })
            }
            MenuItem::Separator => Some(item),
        })
        .collect();
    if rows.len() == all_count { rows } else { merge_groups(rows, [], |item| *item == MenuItem::Separator).join(&MenuItem::Separator) }
}

#[cfg(test)]
#[path = "../tests/unit/menu_group.rs"]
mod tests;
