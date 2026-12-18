//! The [`DocumentView`] trait.

use std::path::Path;

use gpui::{App, Context, Focusable, Render, SharedString, Task};
use serde_json::Value;

/// The view of an open document, implemented by every document editor. The document well shows it under a tab.
pub trait DocumentView: Render + Focusable {
    /// Returns the name shown on the document's tab.
    fn title(&self) -> SharedString;

    /// Returns the path of the document's file.
    fn path(&self) -> &Path;

    /// Returns whether the document has changes that are not saved; the tab then shows the modified marker, and
    /// closing the document or quitting asks first, with the save prompt, whether to save it (EDITOR-121).
    fn is_dirty(&self) -> bool;

    /// Starts saving the document, and returns the task that ends with the outcome, or why it failed.
    fn save(&mut self, context: &mut Context<'_, Self>) -> Task<Result<(), String>>;

    /// Returns what automation shows about the document.
    fn state(&self, app: &App) -> Value;
}
