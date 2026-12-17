//! The [`ToolWindowEntry`] type.

use gpui::{AnyView, App, Entity, FocusHandle, Focusable, Render, SharedString};

/// A tool window a feature contributes: its title and its content view. The shell draws the frame around it.
#[derive(Debug, Clone)]
pub struct ToolWindowEntry {
    /// The title shown in the frame's title bar.
    title: SharedString,
    /// The content.
    view: AnyView,
    /// The content's focus handle; the window is active while it holds the focus.
    focus_handle: FocusHandle,
}

impl ToolWindowEntry {
    /// Creates an entry titled `title` showing `view`.
    pub fn new<V: Render + Focusable>(title: impl Into<SharedString>, view: &Entity<V>, app: &App) -> Self {
        Self { title: title.into(), view: view.clone().into(), focus_handle: view.read(app).focus_handle(app) }
    }

    /// Returns the title.
    pub const fn title(&self) -> &SharedString {
        &self.title
    }

    /// Returns the content view.
    pub const fn view(&self) -> &AnyView {
        &self.view
    }

    /// Returns the content's focus handle.
    pub const fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
    }
}
