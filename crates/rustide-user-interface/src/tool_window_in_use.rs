//! The [`ToolWindowInUse`] type.

use std::{collections::BTreeMap, fmt};

use gpui::{App, Entity, Global, Subscription, Window};

use crate::{DockingService, ToolWindowId, text_field_in_use::TextFieldInUse};

/// The tool window the user works in, or none while they work in the active document.
///
/// It is the one answer to where the user is working, for everything that depends on it: the navigation history
/// (NAVHIST-024) and what Save Selected Items applies to (FILECMD-020). It follows the keyboard focus: a tool window is
/// in use from when it gets the focus until the focus goes to a document, or to anything else in the main window that is
/// not a tool window. A menu or a list that is open holds the keyboard without changing it, because it gives the focus
/// back. The commands that move the focus, such as showing a tool window and activating a document, set it as well, so
/// that it is right without a window too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ToolWindowInUse {
    /// The tool window.
    id: Option<ToolWindowId>,
}

impl Global for ToolWindowInUse {}

impl ToolWindowInUse {
    /// Returns the tool window the user works in, or `None` while they work in the active document or nowhere in particular.
    pub fn current(app: &App) -> Option<ToolWindowId> {
        app.try_global::<Self>().and_then(|in_use| in_use.id)
    }

    /// Records that the user works in the tool window `id`.
    pub(crate) fn enter(app: &mut App, id: ToolWindowId) {
        Self::set(app, Some(id));
    }

    /// Records that the user works in the active document, or in no particular place.
    pub(crate) fn leave(app: &mut App) {
        Self::set(app, None);
    }

    /// Records that the user no longer works in the tool window `id`, or in a text field in it: it was closed or hidden. Nothing changes when
    /// they work elsewhere.
    pub(crate) fn leave_tool_window(app: &mut App, id: ToolWindowId) {
        if Self::current(app) == Some(id) {
            Self::leave(app);
            TextFieldInUse::leave(app);
        }
    }

    /// Records `id`, telling the observers only when it changes something.
    fn set(app: &mut App, id: Option<ToolWindowId>) {
        if Self::current(app) != id {
            app.set_global(Self { id });
        }
    }
}

/// Keeps [`ToolWindowInUse`] up to date with the focus of one window: a tool window that gets the focus there, however it
/// got it, is the one in use.
#[derive(Default)]
pub(crate) struct ToolWindowFocusWatch {
    /// The focus subscription of each tool window watched.
    subscriptions: BTreeMap<ToolWindowId, Subscription>,
}

impl fmt::Debug for ToolWindowFocusWatch {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("ToolWindowFocusWatch").field("watched", &self.subscriptions.keys()).finish()
    }
}

impl ToolWindowFocusWatch {
    /// Watches every tool window registered with `docking` that is not watched yet for the focus it gets in `window`.
    pub(crate) fn watch(&mut self, docking: &Entity<DockingService>, window: &mut Window, app: &mut App) {
        for id in docking.read(app).tool_window_ids() {
            if self.subscriptions.contains_key(&id) {
                continue;
            }
            let Some(handle) = docking.read(app).tool_window(id).map(|registered| registered.entry.focus_handle().clone()) else { continue };
            self.subscriptions.insert(
                id,
                window.on_focus_in(&handle, app, move |focus_window, focus_app| {
                    ToolWindowInUse::enter(focus_app, id);
                    TextFieldInUse::follow_focus(focus_window, focus_app);
                }),
            );
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/tool_window_in_use.rs"]
mod tests;
