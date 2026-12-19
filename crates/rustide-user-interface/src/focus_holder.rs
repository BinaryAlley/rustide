//! The [`FocusHolder`] type.

use gpui::{App, WeakFocusHandle, Window};

/// What held the keyboard focus of a window last, to tell a focus whose place is gone, which has to go elsewhere (DOCK-044), from one that was taken away while
/// its place stayed, which nothing replaces.
#[derive(Debug, Default)]
pub(crate) struct FocusHolder {
    /// What held the focus when the window was drawn last with a focus.
    last: Option<WeakFocusHandle>,
}

impl FocusHolder {
    /// Records what holds the focus of `window`, each time the window is drawn.
    pub(crate) fn record(&mut self, window: &Window, app: &App) {
        if let Some(focused) = window.focused(app) {
            self.last = Some(focused.downgrade());
        }
    }

    /// Returns whether what held the focus is gone, once `window` was drawn without it: it still holds the focus without being there, such as the content of a
    /// tool window that closed, or it no longer exists, such as the editor of a document that closed.
    pub(crate) fn is_gone(&self, window: &Window, app: &App) -> bool {
        window.focused(app).is_some() || self.last.as_ref().is_some_and(|last| last.upgrade().is_none())
    }
}
