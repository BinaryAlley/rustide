//! [`SampleDocument`]: a document editor's view that only has a caret, and a text when a test gives it one.

use std::{
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, Render, SharedString, Styled as _, Task, Window, div};
use rustide_editor::{StructureProvider, TextMarks};
use rustide_text::{Bias, ByteOffset, LineIndex, TextPosition, TextSnapshot, TextVersion};
use rustide_user_interface::{CornerBox, DocumentView, HintedDeclaration, ScrollPlace, TextMarkKind, TextSurface, TextSurfaceFocus, TextSurfaceHandle};
use serde_json::Value;

/// A document view for any file, which shows nothing and remembers where its caret was put.
pub(crate) struct SampleDocument {
    /// The document's file.
    pub(crate) path: PathBuf,
    /// Its focus handle.
    pub(crate) focus_handle: FocusHandle,
    /// Where its caret is.
    pub(crate) caret: TextPosition,
    /// The member that its caret is in and whose line has a reference hint, when a test has given it one.
    pub(crate) hinted: Option<HintedDeclaration>,
    /// Its text, once a test has given it one. Until then it is like a document whose file is still being read.
    text: Option<TextSnapshot>,
    /// What knows the declarations of its text, when a test has given it that.
    structure: Option<Arc<dyn StructureProvider>>,
}

impl SampleDocument {
    /// Creates the view of the file at `path`, with the caret at its start and no text.
    pub(crate) fn new(path: PathBuf, context: &Context<'_, Self>) -> Self {
        let caret = TextPosition::new(LineIndex::new(0), ByteOffset::new(0));
        Self { path, focus_handle: context.focus_handle(), caret, hinted: None, text: None, structure: None }
    }

    /// Gives the document `text`, whose declarations `structure` knows.
    pub(crate) fn set_text(&mut self, text: &str, structure: Option<Arc<dyn StructureProvider>>, context: &mut Context<'_, Self>) {
        self.text = Some(TextSnapshot::new(text, TextVersion::new(1)));
        self.structure = structure;
        context.notify();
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

    fn text_snapshot(&self) -> Option<TextSnapshot> {
        self.text.clone()
    }

    fn text_surface(view: &Entity<Self>) -> Option<TextSurfaceHandle> {
        Some(TextSurfaceHandle::new(view))
    }
}

/// Only what a feature reads of a text is here: the text, the caret and what knows the declarations. Nothing is drawn, so nothing is in view, marked or
/// scrolled.
impl TextSurface for SampleDocument {
    fn text_snapshot(&self) -> Option<TextSnapshot> {
        self.text.clone()
    }

    fn map_offset(&self, offset: ByteOffset, _version: TextVersion, _bias: Bias) -> Option<ByteOffset> {
        Some(offset)
    }

    fn selected_range(&self) -> Option<Range<ByteOffset>> {
        let caret = self.text.as_ref()?.offset_of(self.caret);
        Some(caret..caret)
    }

    fn structure_provider(&self) -> Option<Arc<dyn StructureProvider>> {
        self.structure.clone()
    }

    fn visible_range(&self) -> Option<Range<ByteOffset>> {
        None
    }

    fn select_range(&mut self, _range: Range<ByteOffset>, _context: &mut Context<'_, Self>) {}

    fn show_range(&mut self, _range: Range<ByteOffset>, _context: &mut Context<'_, Self>) {}

    fn scroll_place(&self) -> ScrollPlace {
        ScrollPlace::new(0.0, 0.0)
    }

    fn scroll_to_place(&mut self, _place: ScrollPlace, _context: &mut Context<'_, Self>) {}

    fn set_marks(&mut self, _kind: &'static TextMarkKind, _marks: Option<TextMarks>, _context: &mut Context<'_, Self>) {}

    fn set_corner_box(&mut self, _corner_box: Option<CornerBox>, _context: &mut Context<'_, Self>) {}

    fn hinted_declaration(&self, _line: Option<LineIndex>) -> Result<HintedDeclaration, String> {
        self.hinted.clone().ok_or_else(|| "no hint".to_owned())
    }

    fn open_hint_box(&mut self, _line: LineIndex, _part: &'static str, _context: &mut Context<'_, Self>) -> Result<(), String> {
        Ok(())
    }

    fn focus(&mut self, _target: TextSurfaceFocus, _context: &mut Context<'_, Self>) {}
}
