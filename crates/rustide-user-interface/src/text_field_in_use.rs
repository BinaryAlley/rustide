//! The [`TextFieldInUse`] type.

use gpui::{App, Entity, Focusable as _, Global, WeakEntity, Window};

use crate::{TextField, popup_layer::PopupFocus};

/// The text field the user works in, or none while they work in the active document or elsewhere in a tool window.
///
/// It is the one answer to whether the editing commands act on a text field (UNDOREDO-010, MENUBAR-030), as
/// [`crate::tool_window_in_use::ToolWindowInUse`] is for tool windows. It follows the keyboard focus: a field is in use from
/// when it gets the focus until the focus goes to anything else that is not a popup. While the focus is nowhere, in a menu or
/// in a list, the field stays in use, because the user has not gone to work elsewhere. The commands that move the focus, such
/// as showing a tool window and activating a document, end it as well, so that it is right before the window has drawn.
#[derive(Debug, Clone, Default)]
pub(crate) struct TextFieldInUse {
    /// The field.
    field: Option<WeakEntity<TextField>>,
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
            app.set_global(Self { field: Some(field) });
        }
    }

    /// Records that the user works in no text field.
    pub(crate) fn leave(app: &mut App) {
        if app.try_global::<Self>().is_some_and(|in_use| in_use.field.is_some()) {
            app.set_global(Self::default());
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
