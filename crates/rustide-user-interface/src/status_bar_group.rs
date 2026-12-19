//! The [`StatusBarGroup`] type.

use std::{fmt, rc::Rc};

use gpui::App;

use crate::{
    GroupPlace, RegistrationError, StatusBarItem,
    contributed_groups::{ContributedGroup, ContributedGroups},
    running_place::RunningPlace,
};

/// Returns the items of a group as they are now, left to right.
pub type StatusBarItemsReader = Rc<dyn Fn(&App) -> Vec<StatusBarItem>>;

/// Items that a feature adds to the status bar.
///
/// What a feature gives: an id, the part of the bar it stands in, a place among the groups there, and the function [`items`](Self::items), which says what to
/// show right now. What an item can show and do is described at [`StatusBarItem`]. No feature needs to know which others show something.
///
/// What it gets in return:
///
/// - Its items are drawn in the order it returns them, with the spacing, the fill under the pointer, the tooltip and the marks of what is not implemented that
///   all items share.
/// - A click on an item runs the item's command and leaves the focus where the user works.
/// - Agents read the items in the state `shell.status-bar`, tooltips included.
///
/// What it may rely on:
///
/// - The message never moves an item, whatever it says.
/// - A group of [`StatusBarSide::Running`] is held where it appeared until it goes, also while the items at the right change (MAINWIN-047). Within the group
///   the items stay too as long as they keep their widths, so what changes meanwhile, such as a name or a time, belongs in the message.
/// - Where room is short, the message gives way first, down to a width that shows its beginning. Then whole items are left out, whichever group they are of,
///   the one with the lowest priority first ([`StatusBarItem::with_priority`]). They come back with the room, and the state marks them with `isLeftOut` until
///   then. An item is never shown in part.
#[derive(Clone)]
pub struct StatusBarGroup {
    /// The group's identifier, unique among status bar groups, such as `git.branch`.
    pub id: &'static str,
    /// The part of the status bar the items stand in.
    pub side: StatusBarSide,
    /// Where the group stands among the groups of its side; places run from left to right. What already runs stays, so a group that appears there later stands
    /// at its left, whatever the places say.
    pub place: GroupPlace,
    /// Returns the items as they are now, left to right; none while the group has nothing to show.
    ///
    /// It is asked each time the status bar is drawn or read, so it answers from what is in memory. The status bar is drawn again when an entity it read
    /// notifies its observers; changing a global or a cell does not do that.
    pub items: StatusBarItemsReader,
}

impl fmt::Debug for StatusBarGroup {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("StatusBarGroup").field("id", &self.id).field("side", &self.side).field("place", &self.place).finish_non_exhaustive()
    }
}

impl ContributedGroup for StatusBarGroup {
    fn id(&self) -> &'static str {
        self.id
    }

    fn place(&self) -> GroupPlace {
        self.place
    }
}

/// A part of the status bar that items stand in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusBarSide {
    /// The place for what runs right now, such as a build or a search, between the message and the items at the right end. A group here has items only while
    /// its thing runs: the progress, and what stops it.
    Running,
    /// The right end, for what informs all the time.
    Right,
}

impl StatusBarSide {
    /// Returns how the state of the status bar names the side.
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Right => "right",
        }
    }
}

/// Adds `group` to the status bar. See [`RegistrationError`] for when a feature does this.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateGroup`] when a status bar group with the same identifier is already registered; the status bar stays as it was then.
pub fn register_status_bar_group(app: &mut App, group: StatusBarGroup) -> Result<(), RegistrationError> {
    ContributedGroups::register(app, group)
}

/// An item of the status bar and where it stands.
pub(crate) struct PlacedItem {
    /// The part of the bar.
    pub side: StatusBarSide,
    /// The identifier of its group.
    pub group: &'static str,
    /// The item.
    pub item: StatusBarItem,
}

/// Returns the items of the status bar as they are now, left to right. What runs stands in the order that `running` says.
pub(crate) fn status_bar_items(app: &App, running: &RunningPlace) -> Vec<PlacedItem> {
    let groups = ContributedGroups::<StatusBarGroup>::all(app);
    let of_side = |side| groups.iter().filter(move |group| group.side == side);
    let mut ongoing: Vec<&StatusBarGroup> = of_side(StatusBarSide::Running).collect();
    ongoing.sort_by_key(|group| running.position(group.id));
    let ordered = ongoing.into_iter().chain(of_side(StatusBarSide::Right));
    ordered.flat_map(|group| (group.items)(app).into_iter().map(|item| PlacedItem { side: group.side, group: group.id, item })).collect()
}
