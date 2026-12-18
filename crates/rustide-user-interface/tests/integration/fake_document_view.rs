//! [`FakeDocumentView`]: a document editor's view that tests control.

use std::path::{Path, PathBuf};

use gpui::{App, Context, FocusHandle, Focusable, InteractiveElement as _, IntoElement, Render, SharedString, Styled as _, Task, Window, div};
use rustide_text::{ByteOffset, LineIndex, TextPosition};
use rustide_user_interface::DocumentView;
use serde_json::{Value, json};

/// A document view whose dirty flag, save outcome, caret and lines a test sets, and which counts its saves.
pub(crate) struct FakeDocumentView {
    /// The document's file.
    pub(crate) path: PathBuf,
    /// Whether it has unsaved changes.
    pub(crate) is_dirty: bool,
    /// What saving returns.
    pub(crate) save_outcome: Result<(), String>,
    /// How many times it was saved.
    pub(crate) saves: usize,
    /// Its focus handle.
    pub(crate) focus_handle: FocusHandle,
    /// Where its caret is; going to a place in the document moves it there.
    pub(crate) caret: TextPosition,
    /// The text of its lines, from the first.
    pub(crate) lines: Vec<String>,
}

impl FakeDocumentView {
    /// Creates a clean document view of `path` that saves successfully.
    pub(crate) fn new(path: &Path, context: &mut Context<'_, Self>) -> Self {
        Self {
            path: path.to_path_buf(),
            is_dirty: false,
            save_outcome: Ok(()),
            saves: 0,
            focus_handle: context.focus_handle(),
            caret: TextPosition::new(LineIndex::new(0), ByteOffset::new(0)),
            lines: Vec::new(),
        }
    }
}

impl Focusable for FakeDocumentView {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for FakeDocumentView {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().size_full().track_focus(&self.focus_handle).debug_selector(|| "fake-document".to_owned())
    }
}

impl DocumentView for FakeDocumentView {
    fn title(&self) -> SharedString {
        self.path.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned()).into()
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn is_dirty(&self) -> bool {
        self.is_dirty
    }

    fn save(&mut self, context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        self.saves += 1;
        if self.save_outcome.is_ok() {
            self.is_dirty = false;
            context.notify();
        }
        Task::ready(self.save_outcome.clone())
    }

    fn state(&self, _app: &App) -> Value {
        json!({ "saves": self.saves })
    }

    fn caret_position(&self) -> Option<TextPosition> {
        Some(self.caret)
    }

    fn go_to_position(&mut self, position: TextPosition, context: &mut Context<'_, Self>) {
        self.caret = position;
        context.notify();
    }

    fn line_text(&self, line: LineIndex) -> Option<String> {
        self.lines.get(line.get()).cloned()
    }
}
