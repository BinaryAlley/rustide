//! The [`ToolbarGroup`] type.

use std::{fmt, rc::Rc};

use gpui::App;

use crate::{
    GroupPlace, NamedToolbar, RegistrationError, ToolbarItem,
    contributed_groups::{ContributedGroup, ContributedGroups, merge_groups},
    main_toolbar,
    named_toolbar::STANDARD_TOOLBAR,
    shown_toolbars::ShownToolbars,
};

/// Returns the buttons of a group as they are now, left to right.
pub type ToolbarItemsReader = Rc<dyn Fn(&App) -> Vec<ToolbarItem>>;

/// Buttons that a feature adds to the main toolbar, followed by a separator. They are part of the toolbar Standard, unless a [`NamedToolbar`] names the group.
#[derive(Clone)]
pub struct ToolbarGroup {
    /// The group's identifier, unique among toolbar groups, such as `build.start`.
    pub id: &'static str,
    /// Where the group stands among the groups of the main toolbar.
    pub place: GroupPlace,
    /// Returns the buttons as they are now, left to right; none while the group has nothing to show.
    ///
    /// It is asked each time the toolbar is drawn or read, so it answers from what is in memory. The toolbar is drawn again when an entity it read notifies
    /// its observers; changing a global or a cell does not do that. The buttons come without a [`ToolbarItem::Separator`]: the shell draws the separators, and
    /// drops one that stands among them. Make them with [`crate::ToolbarButton::with_row_height`], as the shell's buttons are.
    ///
    /// The drop-down part of a split button runs its command, but a list can hang only from the shell's own buttons so far.
    pub items: ToolbarItemsReader,
}

impl fmt::Debug for ToolbarGroup {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("ToolbarGroup").field("id", &self.id).field("place", &self.place).finish_non_exhaustive()
    }
}

impl ContributedGroup for ToolbarGroup {
    fn id(&self) -> &'static str {
        self.id
    }

    fn place(&self) -> GroupPlace {
        self.place
    }
}

/// Adds `group` to the main toolbar. See [`RegistrationError`] for when a feature does this.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateGroup`] when a toolbar group with the same identifier is already registered; the toolbar stays as it was then.
pub fn register_toolbar_group(app: &mut App, group: ToolbarGroup) -> Result<(), RegistrationError> {
    ContributedGroups::register(app, group)
}

/// A group of the second row of the toolbar.
#[derive(Debug, Clone)]
struct SecondRowGroup(ToolbarGroup);

impl ContributedGroup for SecondRowGroup {
    fn id(&self) -> &'static str {
        self.0.id
    }

    fn place(&self) -> GroupPlace {
        self.0.place
    }
}

/// Adds `group` to the second row of the toolbar, which is there only while one of its groups has something to show (MAINWIN-052). Everything else is as for
/// [`register_toolbar_group`]; the row is told in the state `shell.second-toolbar`.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateGroup`] when a group of the second row with the same identifier is already registered.
pub fn register_second_row_group(app: &mut App, group: ToolbarGroup) -> Result<(), RegistrationError> {
    ContributedGroups::register(app, SecondRowGroup(group))
}

/// Returns the second row of the toolbar as it is now, left to right, with a separator between two groups; nothing while there is no such row.
pub(crate) fn second_row_with_groups(app: &App) -> Vec<ToolbarItem> {
    let shown = ContributedGroups::<SecondRowGroup>::all(app).iter().filter(|group| NamedToolbar::is_group_shown(app, group.0.id));
    let contributed = shown.map(|group| (group.0.place, (group.0.items)(app)));
    let groups = merge_groups(Vec::new(), contributed, |item| matches!(item, ToolbarItem::Separator));
    let filled = groups.into_iter().filter(|group| !group.is_empty());
    let mut items: Vec<ToolbarItem> = filled.flat_map(|group| group.into_iter().chain([ToolbarItem::Separator])).collect();
    items.pop();
    items
}

/// Returns the main toolbar as it is now, left to right, with the shell's own groups and those that features added; each group ends with a separator. The
/// groups of a toolbar that the user has hidden are left out (MENUBAR-054).
pub(crate) fn toolbar_with_groups(app: &App) -> Vec<ToolbarItem> {
    let own = if ShownToolbars::is_shown(app, STANDARD_TOOLBAR) { main_toolbar(app) } else { Vec::new() };
    let shown = ContributedGroups::<ToolbarGroup>::all(app).iter().filter(|group| NamedToolbar::is_group_shown(app, group.id));
    let contributed = shown.map(|group| (group.place, (group.items)(app)));
    let groups = merge_groups(own, contributed, |item| matches!(item, ToolbarItem::Separator));
    groups.into_iter().flat_map(|group| group.into_iter().chain([ToolbarItem::Separator])).collect()
}

#[cfg(test)]
#[path = "../tests/unit/toolbar_group.rs"]
mod tests;
