//! An editor that shows a place in a file beside other work, without a document: [`EditorView::open_preview`] (GOTOALL-013).

use std::path::PathBuf;

use gpui::{App, Context, Entity};
use rustide_user_interface::{DocumentView as _, DocumentVisibility, FileAccess};
use rustide_workspace::SourcePosition;

use crate::{
    EditorView,
    editor_view::TextSource,
    embedded_editor::{Embedding, ShownPlace},
};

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
}
