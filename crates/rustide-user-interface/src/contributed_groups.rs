//! The [`ContributedGroups`] type: the one mechanism that keeps and orders what features add to the menus, the main toolbar and the status bar.

use gpui::{App, Global};

use crate::{GroupPlace, RegistrationError};

/// The distance between the places of two neighboring groups of the shell, and the place of the first one.
const SHELL_GROUP_STEP: u32 = 100;

/// A group of entries that a feature adds to the shell.
pub(crate) trait ContributedGroup: 'static {
    /// Returns the group's identifier, unique among the groups of its kind.
    fn id(&self) -> &'static str;

    /// Returns where the group stands.
    fn place(&self) -> GroupPlace;
}

/// The groups of one kind that features registered, ordered by place and then by identifier.
#[derive(Debug)]
pub(crate) struct ContributedGroups<Group> {
    /// The groups, in order.
    groups: Vec<Group>,
}

impl<Group: ContributedGroup> ContributedGroups<Group> {
    /// Adds `group` to the groups of its kind.
    ///
    /// # Errors
    ///
    /// Returns [`RegistrationError::DuplicateGroup`] when a group of this kind with the same identifier is already registered; nothing is changed then.
    pub(crate) fn register(app: &mut App, group: Group) -> Result<(), RegistrationError> {
        let groups = &mut app.default_global::<Self>().groups;
        if groups.iter().any(|registered| registered.id() == group.id()) {
            return Err(RegistrationError::DuplicateGroup { id: group.id() });
        }
        let index = groups.partition_point(|registered| (registered.place(), registered.id()) < (group.place(), group.id()));
        groups.insert(index, group);
        Ok(())
    }

    /// Returns the registered groups of this kind, in order.
    pub(crate) fn all(app: &App) -> &[Group] {
        app.try_global::<Self>().map_or(&[], |contributed| contributed.groups.as_slice())
    }
}

impl<Group> Default for ContributedGroups<Group> {
    fn default() -> Self {
        Self { groups: Vec::new() }
    }
}

impl<Group: 'static> Global for ContributedGroups<Group> {}

/// Returns the groups that the shell's `own` entries and the `contributed` groups make together, in order and without separators; groups without entries are
/// left out.
///
/// Separators split `own` into the shell's groups, which stand at 100, 200, 300 and so on. The `contributed` groups come in the order
/// [`ContributedGroups::all`] gives them. A separator in one of them is dropped, so that a group always stays together.
pub(crate) fn merge_groups<Entry>(
    own: Vec<Entry>,
    contributed: impl IntoIterator<Item = (GroupPlace, Vec<Entry>)>,
    is_separator: impl Fn(&Entry) -> bool,
) -> Vec<Vec<Entry>> {
    let mut place = SHELL_GROUP_STEP;
    let mut own_group = Vec::new();
    let mut groups = Vec::new();
    for entry in own {
        if is_separator(&entry) {
            groups.push((GroupPlace::new(place), own_group));
            own_group = Vec::new();
            place = place.saturating_add(SHELL_GROUP_STEP);
        } else {
            own_group.push(entry);
        }
    }
    groups.push((GroupPlace::new(place), own_group));
    for (contributed_place, mut entries) in contributed {
        entries.retain(|entry| !is_separator(entry));
        groups.push((contributed_place, entries));
    }
    // The sort is stable, so at an equal place the shell's group stays first and the others keep their order.
    groups.sort_by_key(|(group_place, _)| *group_place);
    groups.into_iter().map(|(_, entries)| entries).filter(|entries| !entries.is_empty()).collect()
}

#[cfg(test)]
#[path = "../tests/unit/contributed_groups.rs"]
mod tests;
