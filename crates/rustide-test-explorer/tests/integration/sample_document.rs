//! [`SampleDocument`]: a document editor's view that only has a caret.

use std::path::{Path, PathBuf};

use gpui::{App, Context, FocusHandle, Focusable, InteractiveElement as _, IntoElement, Render, SharedString, Styled as _, Task, Window, div};
use rustide_text::{ByteOffset, LineIndex, TextPosition};
use rustide_user_interface::DocumentView;
use serde_json::Value;

/// A document view for any file, which shows nothing and remembers where its caret was put.
pub(crate) struct SampleDocument {
    /// The document's file.
    pub(crate) path: PathBuf,
    /// Its focus handle.
    pub(crate) focus_handle: FocusHandle,
    /// Where its caret is.
    pub(crate) caret: TextPosition,
}

impl SampleDocument {
    /// Creates the view of the file at `path`, with the caret at its start.
    pub(crate) fn new(path: PathBuf, context: &Context<'_, Self>) -> Self {
        Self { path, focus_handle: context.focus_handle(), caret: TextPosition::new(LineIndex::new(0), ByteOffset::new(0)) }
    }
}

impl Focusable for SampleDocument {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for SampleDocument {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().size_full().track_focus(&self.focus_handle).debug_selector(|| "sample-document".to_owned())
    }
}

impl DocumentView for SampleDocument {
    fn title(&self) -> SharedString {
        self.path.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned()).into()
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

    fn caret_position(&self) -> Option<TextPosition> {
        Some(self.caret)
    }

    fn go_to_position(&mut self, position: TextPosition, context: &mut Context<'_, Self>) {
        self.caret = position;
        context.notify();
    }

    /// Every line is long enough for the columns that the tests use.
    fn line_text(&self, _line: LineIndex) -> Option<String> {
        Some(" ".repeat(80))
    }
}
