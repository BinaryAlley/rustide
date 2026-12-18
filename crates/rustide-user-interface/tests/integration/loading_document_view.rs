//! [`LoadingDocumentView`]: the view of a document that a test loads, fails to load and loads again.

use std::path::{Path, PathBuf};

use gpui::{App, Context, FocusHandle, Focusable, IntoElement, Render, SharedString, Task, Window, div};
use rustide_text::TextPosition;
use rustide_user_interface::DocumentView;
use serde_json::Value;

/// How far the document is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LoadStage {
    /// It is still being read.
    Loading,
    /// It could not be read.
    Failed,
    /// It was read.
    Ready,
}

/// A document view without text whose load stage a test sets.
pub(crate) struct LoadingDocumentView {
    /// The document's file.
    path: PathBuf,
    /// Its focus handle.
    focus_handle: FocusHandle,
    /// How far it is.
    stage: LoadStage,
    /// Where its caret is, shown only once it is ready.
    caret: TextPosition,
}

impl LoadingDocumentView {
    /// Creates the view of `path`, which is loading.
    pub(crate) fn new(path: PathBuf, context: &Context<'_, Self>) -> Self {
        Self { path, focus_handle: context.focus_handle(), stage: LoadStage::Loading, caret: TextPosition::default() }
    }

    /// Makes `stage` how far the document is, and notifies its observers.
    pub(crate) fn set_stage(&mut self, stage: LoadStage, context: &mut Context<'_, Self>) {
        self.stage = stage;
        context.notify();
    }
}

impl Focusable for LoadingDocumentView {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for LoadingDocumentView {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div()
    }
}

impl DocumentView for LoadingDocumentView {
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
        self.stage == LoadStage::Loading
    }

    fn caret_position(&self) -> Option<TextPosition> {
        (self.stage == LoadStage::Ready).then_some(self.caret)
    }

    fn go_to_position(&mut self, position: TextPosition, context: &mut Context<'_, Self>) {
        self.caret = position;
        context.notify();
    }
}
