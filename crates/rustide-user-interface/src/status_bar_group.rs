//! The [`StatusBarGroup`] type.

use std::{fmt, rc::Rc};

use gpui::App;

use crate::{
    GroupPlace, RegistrationError, StatusBarItem,
    contributed_groups::{ContributedGroup, ContributedGroups},
};

/// Returns the items of a group as they are now, left to right.
pub type StatusBarItemsReader = Rc<dyn Fn(&App) -> Vec<StatusBarItem>>;

/// Items that a feature adds to the status bar.
///
/// What a feature gives: an id, an end of the bar, a place among the groups there, and the function [`items`](Self::items), which says what to show right now.
/// What an item can show and do is described at [`StatusBarItem`]. No feature needs to know which others show something.
///
/// What it gets in return:
///
/// - Its items are drawn in the order it returns them, with the spacing, the fill under the pointer, the tooltip and the marks of what is not implemented that
///   all items share.
/// - A click on an item runs the item's command and leaves the focus where the user works.
/// - Agents read the items in the state `shell.status-bar`, tooltips included.
///
/// What it may rely on: where room is short, the message of the status bar gives way first, down to nothing. Then whole items are left out, whichever group
/// they are of, the one with the lowest priority first ([`StatusBarItem::with_priority`]). They come back with the room, and the state marks them with
/// `isLeftOut` until then. An item is never shown in part.
#[derive(Clone)]
pub struct StatusBarGroup {
    /// The group's identifier, unique among status bar groups, such as `git.branch`.
    pub id: &'static str,
    /// The end of the status bar the items stand at.
    pub side: StatusBarSide,
    /// Where the group stands among the groups of its side; places run from left to right at both.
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

/// An end of the status bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusBarSide {
    /// The left end, after the message.
    Left,
    /// The right end.
    Right,
}

impl StatusBarSide {
    /// Returns how the state of the status bar names the side.
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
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

/// Returns the items of the status bar as they are now, left to right, each with the side it stands at.
pub(crate) fn status_bar_items(app: &App) -> Vec<(StatusBarSide, StatusBarItem)> {
    let groups = ContributedGroups::<StatusBarGroup>::all(app);
    let at_side =
        |side| groups.iter().filter(move |group| group.side == side).flat_map(move |group| (group.items)(app).into_iter().map(move |item| (side, item)));
    at_side(StatusBarSide::Left).chain(at_side(StatusBarSide::Right)).collect()
}
