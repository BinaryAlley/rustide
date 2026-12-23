//! [`SelectingDocumentView`]: the view of a document that selects text, and that is read when a test says so.

use std::{
    ops::Range,
    path::{Path, PathBuf},
};

use gpui::{App, Context, FocusHandle, Focusable, IntoElement, Render, SharedString, Task, Window, div};
use rustide_text::{LineIndex, TextPosition};
use rustide_user_interface::DocumentView;
use serde_json::Value;

/// A document view with lines of text that keeps both ends of what was selected in it: the anchor, and the head, where the caret is (docs/glossary.md).
pub(crate) struct SelectingDocumentView {
    /// The document's file.
    path: PathBuf,
    /// Its focus handle.
    focus_handle: FocusHandle,
    /// The text of its lines, from the first.
    lines: Vec<String>,
    /// Whether it is still being read; until it is, it has no caret.
    is_loading: bool,
    /// Where the selection starts from.
    anchor: TextPosition,
    /// Where the selection leads to, which is where the caret is.
    head: TextPosition,
}

impl SelectingDocumentView {
    /// Creates the view of `path` with the text `lines`, which is still being read if `is_loading` says so.
    pub(crate) fn new(path: PathBuf, lines: &[&str], is_loading: bool, context: &Context<'_, Self>) -> Self {
        let lines = lines.iter().map(|line| (*line).to_owned()).collect();
        Self { path, focus_handle: context.focus_handle(), lines, is_loading, anchor: TextPosition::default(), head: TextPosition::default() }
    }

    /// Ends the reading of the document, and notifies its observers.
    pub(crate) fn finish_loading(&mut self, context: &mut Context<'_, Self>) {
        self.is_loading = false;
        context.notify();
    }
}

impl Focusable for SelectingDocumentView {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for SelectingDocumentView {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div()
    }
}

impl DocumentView for SelectingDocumentView {
    fn title(&self) -> SharedString {
        self.path.display().to_string().into()
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn is_dirty(&self) -> bool {
        false
    }

    fn save(&mut self, _context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        Task::ready(Ok(()))
    }

    fn state(&self, _app: &App) -> Value {
        Value::Null
    }

    fn is_loading(&self) -> bool {
        self.is_loading
    }

    fn caret_position(&self) -> Option<TextPosition> {
        (!self.is_loading).then_some(self.head)
    }

    fn go_to_position(&mut self, position: TextPosition, context: &mut Context<'_, Self>) {
        (self.anchor, self.head) = (position, position);
        context.notify();
    }

    fn line_text(&self, line: LineIndex) -> Option<String> {
        self.lines.get(line.get()).cloned()
    }

    fn selected_range(&self) -> Option<Range<TextPosition>> {
        (!self.is_loading).then_some(self.anchor.min(self.head)..self.anchor.max(self.head))
    }

    fn select_range(&mut self, range: Range<TextPosition>, context: &mut Context<'_, Self>) {
        (self.anchor, self.head) = (range.start, range.end);
        context.notify();
    }

    fn select_range_from_end(&mut self, range: Range<TextPosition>, context: &mut Context<'_, Self>) {
        (self.anchor, self.head) = (range.end, range.start);
        context.notify();
    }
}
