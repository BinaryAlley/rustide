//! The [`StatusBarGroup`] type.

use std::{fmt, rc::Rc};

use gpui::App;
use serde_json::{Value, json};

use crate::{
    GroupPlace, RegistrationError, StatusBarItem, StatusMessage,
    contributed_groups::{ContributedGroup, ContributedGroups},
};

/// Returns the items of a group as they are now, left to right.
pub type StatusBarItemsReader = Rc<dyn Fn(&App) -> Vec<StatusBarItem>>;

/// Items that a feature adds to the status bar.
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
    const fn as_str(self) -> &'static str {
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

/// Returns the items at `side` of the status bar as they are now, left to right.
pub(crate) fn status_bar_items(app: &App, side: StatusBarSide) -> Vec<StatusBarItem> {
    ContributedGroups::<StatusBarGroup>::all(app).iter().filter(|group| group.side == side).flat_map(|group| (group.items)(app)).collect()
}

/// Returns the status bar as state: its message, and, while there are any, the items that features added, left to right (NOTDONE-006).
pub(crate) fn status_bar_state(app: &App) -> Value {
    let items: Vec<Value> = [StatusBarSide::Left, StatusBarSide::Right]
        .into_iter()
        .flat_map(|side| status_bar_items(app, side).into_iter().map(move |item| item.state(side.as_str(), app)))
        .collect();
    let text = StatusMessage::text(app);
    if items.is_empty() { json!({ "text": text.as_ref() }) } else { json!({ "text": text.as_ref(), "items": items }) }
}
