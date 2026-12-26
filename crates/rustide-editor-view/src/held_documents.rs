//! Documents that a comparison has open, which need no tab of their own (COMPARE-049).

use std::path::Path;

use gpui::{App, Entity, Global, WeakEntity};
use rustide_platform::is_same_path;
use rustide_user_interface::{DocumentEntry, main_document_well, open_document};

use crate::{EditorView, editor_of};

/// The documents that comparisons have open, so that opening one of them by itself shows the same document, and not its file a second time.
#[derive(Default)]
struct HeldDocuments {
    /// The documents, with those that are gone until the next one comes.
    documents: Vec<WeakEntity<EditorView>>,
}

impl Global for HeldDocuments {}

/// Returns the document of the file at `path` that a comparison has open, if one has.
pub(crate) fn held_document(path: &Path, app: &App) -> Option<Entity<EditorView>> {
    let documents = &app.try_global::<HeldDocuments>()?.documents;
    documents.iter().filter_map(WeakEntity::upgrade).find(|document| is_same_path(document.read(app).file_path(), path))
}

/// Notes that a comparison has `document` open, for as long as that keeps it.
pub(crate) fn hold_document(document: &Entity<EditorView>, app: &mut App) {
    let held = &mut app.default_global::<HeldDocuments>().documents;
    held.retain(|known| known.upgrade().is_some());
    if !held.iter().any(|known| known.entity_id() == document.entity_id()) {
        held.push(document.downgrade());
    }
}

/// Returns the document of the file at `path`: the open one, or one that is opened now without a tab.
///
/// # Errors
///
/// Returns that another editor than the text editor has the file open.
pub(crate) fn document_to_compare(path: &Path, app: &mut App) -> Result<Entity<EditorView>, String> {
    if let Some(entry) = open_document(app, path) {
        return editor_of(&entry);
    }
    Ok(held_document(path, app).unwrap_or_else(|| EditorView::open(path.to_path_buf(), app)))
}

/// Gives `document` a tab of its own, if it has none, and leaves the tab kept as `active` the active one.
pub(crate) fn give_tab(document: &Entity<EditorView>, active: &Path, app: &mut App) {
    if open_document(app, document.read(app).file_path()).is_some() {
        return;
    }
    let Some(well) = main_document_well(app) else { return };
    let entry = DocumentEntry::new(document, app);
    let was_active = well.read(app).active().is_some_and(|shown| shown.path() == active);
    well.update(app, |open, context| {
        open.open(entry, context);
        if was_active && let Err(error) = open.activate(active, context) {
            tracing::debug!(%error, "a comparison closed before its document got a tab");
        }
    });
}
