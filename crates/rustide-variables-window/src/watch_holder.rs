//! The [`WatchHolder`] type.

use crate::{variables_window_kind::VariablesWindowKind, watch_number::WatchNumber};

/// What has watches of its own: one of the windows Watch 1 to Watch 4, or the dialog Quick Watch, which has one at most (VARIABLES-136).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WatchHolder {
    /// A window.
    Window(WatchNumber),
    /// The dialog.
    QuickWatch,
}

impl WatchHolder {
    /// Every holder. The dialog comes first, since it is in front of the windows.
    pub(crate) const ALL: [Self; 5] =
        [Self::QuickWatch, Self::Window(WatchNumber::One), Self::Window(WatchNumber::Two), Self::Window(WatchNumber::Three), Self::Window(WatchNumber::Four)];
}

impl From<WatchNumber> for WatchHolder {
    fn from(number: WatchNumber) -> Self {
        Self::Window(number)
    }
}

impl From<WatchHolder> for VariablesWindowKind {
    fn from(holder: WatchHolder) -> Self {
        match holder {
            WatchHolder::Window(number) => Self::Watch(number),
            WatchHolder::QuickWatch => Self::QuickWatch,
        }
    }
}
