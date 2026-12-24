//! The [`TextFieldInUse`] type.

use gpui::{AnyWindowHandle, App, Entity, Focusable as _, Global, WeakEntity, Window};

use crate::{TextField, popup_layer::PopupFocus};

/// The text field the user works in, or none while they work in the active document or elsewhere in a tool window.
///
/// It is the one answer to whether the editing commands act on a text field (UNDOREDO-010, MENUBAR-030), as
/// [`crate::tool_window_in_use::ToolWindowInUse`] is for tool windows. It follows the keyboard focus: a field is in use from
/// when it gets the focus until the focus goes to anything else that is not a popup. While the focus is nowhere, in a menu or
/// in a list, the field stays in use, because the user has not gone to work elsewhere. The commands that move the focus, such
/// as showing a tool window and activating a document, end it as well, so that it is right before the window has drawn. A
/// field that such a command leaves the focus in, or that is drawn again with the focus that it had before, is in use again
/// once it is drawn ([`Self::is_awaited_in`]).
#[derive(Debug, Clone, Default)]
pub(crate) struct TextFieldInUse {
    /// The field.
    field: Option<WeakEntity<TextField>>,
    /// While there is no field, the window in which a command that ended the last one has put the focus.
    focus_window: Option<AnyWindowHandle>,
}

impl Global for TextFieldInUse {}

impl TextFieldInUse {
    /// Returns the text field the user works in.
    pub(crate) fn current(app: &App) -> Option<Entity<TextField>> {
        app.try_global::<Self>().and_then(|in_use| in_use.field.as_ref()).and_then(WeakEntity::upgrade)
    }

    /// Records that the user works in `field`.
    pub(crate) fn enter(app: &mut App, field: WeakEntity<TextField>) {
        if app.try_global::<Self>().and_then(|in_use| in_use.field.as_ref()) != Some(&field) {
            app.set_global(Self { field: Some(field), focus_window: None });
        }
    }

    /// Records that the user works in no text field.
    pub(crate) fn leave(app: &mut App) {
        if app.try_global::<Self>().is_some_and(|in_use| in_use.field.is_some() || in_use.focus_window.is_some()) {
            app.set_global(Self::default());
        }
    }

    /// Records that a command, which has ended the field in use, has put the focus into `window`.
    pub(crate) fn go_on_in(window: &Window, app: &mut App) {
        if Self::current(app).is_none() {
            app.set_global(Self { field: None, focus_window: Some(window.window_handle()) });
        }
    }

    /// Returns whether a field that is drawn in `window` with the focus is the one the user works in, although it had the focus before: no field is in use, and
    /// the user works in this window, or, while no window of Rustide is active, a command has put the focus there. The focus of any other window says nothing.
    pub(crate) fn is_awaited_in(window: &Window, app: &App) -> bool {
        Self::current(app).is_none() && {
            let focus_window = app.active_window().or_else(|| app.try_global::<Self>().and_then(|in_use| in_use.focus_window));
            focus_window == Some(window.window_handle())
        }
    }

    /// Records where the focus of `window` went: the field in use stays it while the focus is in it, in a popup or nowhere.
    pub(crate) fn follow_focus(window: &Window, app: &mut App) {
        let (Some(field), Some(focused)) = (Self::current(app), window.focused(app)) else { return };
        if focused != field.focus_handle(app) && !PopupFocus::is_popup(&focused, app) {
            Self::leave(app);
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/text_field_in_use.rs"]
mod tests;
