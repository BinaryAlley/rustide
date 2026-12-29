//! An editor that shows a place in a file beside other work, without a document: [`EditorView::open_preview`] (GOTOALL-013).

use std::path::PathBuf;

use gpui::{App, Context, Entity};
use rustide_text::LineIndex;
use rustide_user_interface::{DocumentView as _, DocumentVisibility, FileAccess};
use rustide_workspace::SourcePosition;

use crate::{
    EditorView,
    editor_view::TextSource,
    embedded_editor::{Embedding, ShownPlace},
};

/// The most characters of a line that [`EditorView::lines_around_caret`] returns.
const LONGEST_LINE: usize = 500;

impl EditorView {
    /// Opens the file at `path` in an editor that a feature draws in a view of its own, such as the preview of a list of results.
    ///
    /// It is the editor that [`Self::open_embedded`] makes, with the same promises, but in no other editor: it shows the text of the document that has the file
    /// open, or else the file's from the disk, read with `access` in the background; its text cannot be changed; and no tab opens and no document changes. The
    /// `length` UTF-16 code units at `place` are selected and in the middle of the view, as soon as the text is there. The feature does not give it the focus,
    /// and drops it when it is not shown any more.
    pub fn open_preview(path: PathBuf, place: SourcePosition, length: u32, access: FileAccess, app: &mut App) -> Entity<Self> {
        let editor = Self::open_as(path, Embedding::preview(access, ShownPlace::Middle(place, length)), TextSource::File, app);
        Self::register_embedded(&editor, app);
        editor.update(app, |view, context| {
            // Without waiting for the disk when a document has the text.
            view.follow_open_text(context);
            view.set_visibility(DocumentVisibility::Shown, context);
        });
        editor
    }

    /// Shows another place in the file of a preview, as [`Self::open_preview`] does.
    pub fn show_in_open_preview(&mut self, place: SourcePosition, length: u32, context: &mut Context<'_, Self>) {
        self.embedding.set_place(ShownPlace::Middle(place, length));
        self.show_embedded_place();
        context.notify();
    }

    /// Returns the lines from `count` before that of the caret to as many behind it, long ones cut, with the number of the first, counted from 1; `None` while
    /// the text is being read.
    ///
    /// # Errors
    ///
    /// Returns what the editor shows in place of a text that it could not read.
    pub fn lines_around_caret(&self, count: usize) -> Result<Option<(usize, Vec<String>)>, String> {
        if let Some(message) = self.load_error() {
            return Err(message.to_owned());
        }
        let Some(model) = self.model() else { return Ok(None) };
        let (snapshot, caret) = (model.snapshot(), model.caret_line().get());
        let first = caret.saturating_sub(count);
        let last = caret.saturating_add(count).min(snapshot.last_line().get());
        let shown = |line: usize| snapshot.line_text(LineIndex::new(line)).unwrap_or_default().chars().take(LONGEST_LINE).collect();
        Ok(Some((first.saturating_add(1), (first..=last).map(shown).collect())))
    }
}
