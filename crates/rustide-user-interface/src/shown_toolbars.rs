//! The [`ShownToolbars`] type.

use std::collections::BTreeSet;

use gpui::{App, Global};
use rustide_commands::CommandId;

/// Which toolbars of the toolbar row the user has hidden (MENUBAR-054). All others are shown.
///
/// A toolbar is named by the command that shows and hides it. A name that no toolbar has, such as that of a feature that is not there any more, stays among the
/// hidden ones. The main window draws its toolbar row again when this global changes, and the window layout keeps it.
#[derive(Debug, Default)]
pub(crate) struct ShownToolbars {
    /// The commands of the hidden toolbars.
    hidden: BTreeSet<String>,
    /// How often somebody has shown or hidden toolbars. Taking over what the window layout has kept does not count.
    change_count: usize,
}

impl Global for ShownToolbars {}

impl ShownToolbars {
    /// Returns whether the toolbar of the command `id` is not hidden.
    pub(crate) fn is_shown(app: &App, id: CommandId) -> bool {
        app.try_global::<Self>().is_none_or(|toolbars| !toolbars.hidden.contains(id.as_str()))
    }

    /// Hides the toolbar of the command `id`, or shows it again.
    pub(crate) fn toggle(app: &mut App, id: CommandId) {
        let toolbars = app.default_global::<Self>();
        if !toolbars.hidden.remove(id.as_str()) {
            toolbars.hidden.insert(id.as_str().to_owned());
        }
        toolbars.change_count += 1;
    }

    /// Shows every toolbar, as Reset Window Layout does (DOCK-036).
    pub(crate) fn show_all(app: &mut App) {
        let toolbars = app.default_global::<Self>();
        toolbars.hidden.clear();
        toolbars.change_count += 1;
    }

    /// Hides the toolbars of the commands `hidden`, which the window layout has kept, and shows all others.
    pub(crate) fn restore(app: &mut App, hidden: BTreeSet<String>) {
        app.default_global::<Self>().hidden = hidden;
    }

    /// Returns the commands of the hidden toolbars.
    pub(crate) fn hidden(app: &App) -> BTreeSet<String> {
        app.try_global::<Self>().map(|toolbars| toolbars.hidden.clone()).unwrap_or_default()
    }

    /// Returns how often somebody has shown or hidden toolbars.
    pub(crate) fn change_count(app: &App) -> usize {
        app.try_global::<Self>().map_or(0, |toolbars| toolbars.change_count)
    }
}

#[cfg(test)]
#[path = "../tests/unit/shown_toolbars.rs"]
mod tests;
