//! The [`DocumentView`] trait.

use std::path::Path;

use gpui::{App, Context, Focusable, Render, SharedString, Task};
use rustide_text::{LineIndex, TextPosition};
use serde_json::Value;

/// The view of an open document, implemented by every document editor. The document well shows it under a tab.
///
/// The navigation history (specs/shell/navigation-history.md) reads a document's caret and lines through
/// [`DocumentView::caret_position`] and [`DocumentView::line_text`], and goes back to a place with
/// [`DocumentView::go_to_position`]. An editor that shows no text keeps their defaults: its places are at its start
/// and their rows show the line number. An editor that shows text also reports its caret movements and edits to
/// [`crate::NavigationService`].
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

    /// Returns where the main caret is, or `None` while the document has no caret, such as while it loads.
    fn caret_position(&self) -> Option<TextPosition> {
        None
    }

    /// Puts a single caret at `position`, with no selection, and shows it (NAVHIST-030). It is not an edit, and the
    /// editor does not report it as a caret movement (NAVHIST-022, NAVHIST-032).
    fn go_to_position(&mut self, _position: TextPosition, _context: &mut Context<'_, Self>) {}

    /// Returns the text of `line` without its line break, or `None` when the document has no such line or no text.
    fn line_text(&self, _line: LineIndex) -> Option<String> {
        None
    }
}
