//! [`FakeDocumentView`]: a document editor's view that tests control.

use std::path::{Path, PathBuf};

use gpui::{App, Context, FocusHandle, Focusable, InteractiveElement as _, IntoElement, Render, SharedString, Task, Window, div};
use rustide_user_interface::DocumentView;
use serde_json::{Value, json};

/// A document view whose dirty flag and save outcome a test sets, and which counts its saves.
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
}

impl FakeDocumentView {
    /// Creates a clean document view of `path` that saves successfully.
    pub(crate) fn new(path: &Path, context: &mut Context<'_, Self>) -> Self {
        Self { path: path.to_path_buf(), is_dirty: false, save_outcome: Ok(()), saves: 0, focus_handle: context.focus_handle() }
    }
}

impl Focusable for FakeDocumentView {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for FakeDocumentView {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().track_focus(&self.focus_handle)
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
}
