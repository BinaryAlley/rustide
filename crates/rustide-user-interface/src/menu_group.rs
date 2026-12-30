//! The [`MenuGroup`] type.

use std::{mem, rc::Rc};

use gpui::{App, Global};
use rustide_commands::MenuItem;

use crate::{
    CommandDispatcher, CommandVisibility, GroupPlace, RegistrationError, TopLevelMenu,
    contributed_groups::{ContributedGroup, ContributedGroups, merge_groups},
    main_menus,
};

/// Returns the rows of a submenu as they are now, such as those of the recent solutions or of the local repositories (RECENTSLN-001, GITBAR-013).
pub type SubmenuRowsReader = Rc<dyn Fn(&App) -> Vec<MenuItem>>;

/// What says which rows the submenus and groups that change while Rustide runs have, which submenus are there, and which of their rows have an icon.
#[derive(Default)]
struct SubmenuRows {
    /// Each submenu's label and the reader of its rows.
    rows: Vec<(&'static str, SubmenuRowsReader)>,
    /// The identifier of each group of a menu, and the reader of its rows.
    groups: Vec<(&'static str, SubmenuRowsReader)>,
    /// The label of each submenu that comes and goes, and what says whether it is there.
    visibilities: Vec<(&'static str, CommandVisibility)>,
    /// The label of each submenu whose row has an icon, and the name of the icon.
    icons: Vec<(&'static str, &'static str)>,
}

impl Global for SubmenuRows {}

/// Makes the submenu labelled `label` take its rows from `rows` each time a menu that holds it opens or automation reads the menus.
///
/// This is the submenu rows extension point. Its contract:
///
/// - **What a feature gives:** the label of a submenu of a menu strip's menu or of one of its submenus, and the function that returns its rows at the moment it
///   is asked, with the rules of [`MenuGroup::items`]. The rows take the place of the ones that the submenu row holds itself.
/// - **What it gets in return:** the row that opens the submenu is drawn as implemented when one of the rows is a command that works. While there are no rows,
///   or only hidden ones, it is dimmed and cannot be opened (NOTDONE-007). The state `shell.menus` lists the rows that are read at the moment.
/// - **What it may rely on:** `rows` is asked on the user interface thread when a menu opens or automation reads the menus, so it answers from memory only. A
///   submenu is found by its label alone, so the label has to be unique among the submenus that take their rows this way.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateSubmenu`] when a feature already gives the submenu `label` its rows; nothing changes then.
pub fn register_submenu_rows(app: &mut App, label: &'static str, rows: SubmenuRowsReader) -> Result<(), RegistrationError> {
    let registered = &mut app.default_global::<SubmenuRows>().rows;
    if registered.iter().any(|(known, _)| *known == label) {
        return Err(RegistrationError::DuplicateSubmenu { label });
    }
    registered.push((label, rows));
    Ok(())
}

/// Returns the rows that the feature registered for the submenu `label` gives now, or `None` when no feature gives its rows.
fn submenu_rows(label: &str, app: &App) -> Option<Vec<MenuItem>> {
    let registered = app.try_global::<SubmenuRows>()?;
    let (_, rows) = registered.rows.iter().find(|(known, _)| *known == label)?;
    Some(rows(app))
}

/// Makes menus list the submenus labelled `label` only while `visibility` says so (MENUBAR-052); it replaces an earlier visibility of the same label. The row
/// that opens the submenu goes with it, and so does a separator that is left with no rows on one of its sides.
///
/// This is for submenus what [`CommandDispatcher::set_visibility`] is for the rows of a command, with the same rules: it is asked when a menu opens or
/// automation reads the menus, and answers from memory only. As with [`register_submenu_rows`], the label alone says which submenu is meant, in whichever menu
/// it stands.
pub fn set_submenu_visibility(app: &mut App, label: &'static str, visibility: CommandVisibility) {
    let visibilities = &mut app.default_global::<SubmenuRows>().visibilities;
    visibilities.retain(|(known, _)| *known != label);
    visibilities.push((label, visibility));
}

/// Returns whether menus list the submenu `label` right now: it has no visibility, or its visibility says so.
fn is_submenu_visible(label: &str, app: &App) -> bool {
    let visibility = app.try_global::<SubmenuRows>().and_then(|registered| registered.visibilities.iter().find(|(known, _)| *known == label));
    visibility.is_none_or(|(_, visibility)| visibility(app))
}

/// Makes every menu draw the icon named `icon` in the row that opens a submenu labelled `label` (MENUBAR-056); it replaces an earlier icon of the same label.
/// It is drawn as the icon of a command's row is, and marked with its row while nothing in the submenu is implemented.
///
/// As with [`set_submenu_visibility`], the label alone says which submenu is meant, in whichever menu it stands.
pub fn set_submenu_icon(app: &mut App, label: &'static str, icon: &'static str) {
    let icons = &mut app.default_global::<SubmenuRows>().icons;
    icons.retain(|(known, _)| *known != label);
    icons.push((label, icon));
}

/// Returns the name of the icon in the row that opens the submenu `label`, or `None` when it has none.
pub fn submenu_icon(label: &str, app: &App) -> Option<&'static str> {
    let registered = app.try_global::<SubmenuRows>()?;
    registered.icons.iter().find(|(known, _)| *known == label).map(|(_, icon)| *icon)
}

/// Returns whether a feature gives the submenu `label` rows right now.
pub(crate) fn has_submenu_rows(label: &str, app: &App) -> bool {
    submenu_rows(label, app).is_some_and(|rows| !rows.is_empty())
}

/// Makes the menu group `id` take its rows from `rows` each time its menu opens or automation reads the menus, in place of [`MenuGroup::items`]. A group whose
/// rows depend on where the user works, such as those of the Window menu (DOCK-037), is registered with [`register_menu_group`] and with this.
///
/// The contract is that of [`register_submenu_rows`], with the group's identifier for the label: `rows` answers from memory only, with the rules of
/// [`MenuGroup::items`]. While it gives no rows, the group is not shown. It makes no difference which of the two registrations comes first.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateGroup`] when the group already takes its rows this way; nothing changes then.
pub fn register_menu_group_rows(app: &mut App, id: &'static str, rows: SubmenuRowsReader) -> Result<(), RegistrationError> {
    let registered = &mut app.default_global::<SubmenuRows>().groups;
    if registered.iter().any(|(known, _)| *known == id) {
        return Err(RegistrationError::DuplicateGroup { id });
    }
    registered.push((id, rows));
    Ok(())
}

/// Returns the rows that a feature gives the group `id` right now ([`register_menu_group_rows`]), or `None` when no feature does. A context menu that holds a
/// place for the rows of another feature, such as those about watches in the editor (VARIABLES-134), asks for them with this each time it opens. For a whole
/// submenu it uses [`menu_group_submenu`].
pub fn menu_group_rows(id: &str, app: &App) -> Option<Vec<MenuItem>> {
    let registered = app.try_global::<SubmenuRows>()?;
    let (_, rows) = registered.groups.iter().find(|(known, _)| *known == id)?;
    Some(rows(app))
}

/// Returns the row of a context menu that opens the submenu `label` with the rows that a feature gives the group `id` right now
/// ([`register_menu_group_rows`]), such as the Git submenu of the editor (GITLINK-025). It is marked as not implemented when no feature gives the group its
/// rows, and dimmed when one does and has none now, or only hidden ones (NOTDONE-007).
pub fn menu_group_submenu(label: &'static str, id: &str, app: &App) -> MenuItem {
    menu_group_rows(id, app).map_or_else(|| MenuItem::Submenu { label, items: Vec::new() }, |rows| MenuItem::submenu_of_feature(label, visible_rows(rows, app)))
}

/// Returns the rows that `group` has now.
fn group_rows(group: &MenuGroup, app: &App) -> Vec<MenuItem> {
    menu_group_rows(group.id, app).unwrap_or_else(|| group.items.clone())
}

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

/// Adds `group` to the menus. See [`RegistrationError`] for when a feature does this. The menu strip reads the groups each time a menu opens.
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

/// Returns the menu strip's menus with the shell's own rows and those that features added, as they are now.
pub(crate) fn menus_with_groups(app: &App) -> Vec<TopLevelMenu> {
    let groups: Vec<MenuGroup> =
        ContributedGroups::<MenuGroup>::all(app).iter().map(|group| MenuGroup { items: group_rows(group, app), ..group.clone() }).collect();
    main_menus().into_iter().map(|menu| TopLevelMenu { label: menu.label, items: rows_with_groups(menu.items, &[menu.label], &groups) }).collect()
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

/// Returns the rows of `items` that a menu lists right now, at any depth: those whose commands and submenus are visible
/// ([`CommandDispatcher::set_visibility`], [`set_submenu_visibility`]), without the separators that the others leave behind. A submenu that a feature gives
/// rows gets them here, each time, because they can change while Rustide runs, and is dimmed while there are none (NOTDONE-007).
pub(crate) fn visible_rows(items: Vec<MenuItem>, app: &App) -> Vec<MenuItem> {
    let all_count = items.len();
    let rows: Vec<MenuItem> = items
        .into_iter()
        .filter_map(|item| match item {
            MenuItem::Command(id) | MenuItem::DisabledCommand(id) => CommandDispatcher::is_visible(app, id).then_some(item),
            MenuItem::CommandRow(mut row) => CommandDispatcher::is_visible(app, row.command).then(|| {
                row.children = visible_rows(mem::take(&mut row.children), app);
                MenuItem::CommandRow(row)
            }),
            MenuItem::Submenu { label, items: submenu_items } => is_submenu_visible(label, app).then(|| {
                submenu_rows(label, app).map_or_else(
                    || MenuItem::Submenu { label, items: visible_rows(submenu_items, app) },
                    |rows_inside| MenuItem::submenu_of_feature(label, visible_rows(rows_inside, app)),
                )
            }),
            MenuItem::EmptySubmenu { label } => is_submenu_visible(label, app).then_some(item),
            MenuItem::Separator => Some(item),
        })
        .collect();
    if rows.len() == all_count { rows } else { MenuItem::without_stray_separators(rows) }
}

#[cfg(test)]
#[path = "../tests/unit/menu_group.rs"]
mod tests;
