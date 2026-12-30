//! The [`ReturningDocument`] type.

use std::path::PathBuf;

use gpui::{App, Entity};
use rustide_workspace::RememberedDocument;

use crate::{DocumentEntry, DocumentWell, document_editors::editor_for, floating_document::FloatingDocumentPlace};

/// A document that comes back with its solution, as the document well takes it.
#[derive(Debug)]
pub(crate) struct ReturningDocument {
    /// Its path, as it is open.
    pub(crate) path: PathBuf,
    /// Whether its tab was pinned.
    pub(crate) is_pinned: bool,
    /// How many of the others were used after it.
    pub(crate) recency: usize,
    /// The place of its group among the groups that come back (SOLSTATE-037). It counts for a document that has its tab in the well.
    pub(crate) group: usize,
    /// Where it floats, or `None` for a tab in the well (SOLSTATE-036). It counts for a document that was not open already.
    pub(crate) floating: Option<FloatingDocumentPlace>,
    /// The document, or `None` when it was open already.
    pub(crate) entry: Option<DocumentEntry>,
}

impl ReturningDocument {
    /// Opens the documents in `remembered` that are not open in `well`, each at its place. Returns all of them in the same order, and the paths of those that
    /// no editor opens. The one that was used last is opened first, so that it is the first to be read.
    pub(crate) fn open_all(remembered: Vec<RememberedDocument>, well: &Entity<DocumentWell>, app: &mut App) -> (Vec<Self>, Vec<PathBuf>) {
        let used_last = remembered.iter().map(|document| document.recency).min();
        let mut in_opening_order: Vec<(usize, RememberedDocument)> = remembered.into_iter().enumerate().collect();
        in_opening_order.sort_by_key(|(_, document)| Some(document.recency) != used_last);
        let (mut opened, mut without_editor) = (Vec::new(), Vec::new());
        for (index, document) in in_opening_order {
            match Self::open(document, well, app) {
                Ok(returning) => opened.push((index, returning)),
                Err(path) => without_editor.push(path),
            }
        }
        opened.sort_by_key(|(index, _)| *index);
        (opened.into_iter().map(|(_, returning)| returning).collect(), without_editor)
    }

    /// Opens `remembered` at its place unless it is open in `well`, or returns its path when no editor does.
    fn open(remembered: RememberedDocument, well: &Entity<DocumentWell>, app: &mut App) -> Result<Self, PathBuf> {
        let RememberedDocument { path, is_pinned, recency, place, floating } = remembered;
        let floating = floating.as_ref().map(FloatingDocumentPlace::from_remembered);
        if let Some(open) = well.read(app).find(&path) {
            return Ok(Self { path: open.path().to_path_buf(), is_pinned, recency, group: 0, floating, entry: None });
        }
        let Some(editor) = editor_for(app, &path) else { return Err(path) };
        let entry = (editor.open)(path.clone(), app);
        if let Some(place) = place {
            entry.put_place(place, app);
        }
        Ok(Self { path, is_pinned, recency, group: 0, floating, entry: Some(entry) })
    }
}
