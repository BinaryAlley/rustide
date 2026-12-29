//! The document editor extension point: [`DocumentEditorFactory`], [`register_document_editor`] and the registry
//! that picks the editor for a file.

use std::{
    fmt,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{App, Entity, Global, Pixels, Point, SharedString};

use crate::{DocumentEntry, DocumentError, DocumentWell};

/// The main window's document well, which [`active_document`] and [`open_document`] read.
struct MainDocumentWell(Entity<DocumentWell>);

impl Global for MainDocumentWell {}

/// Makes `documents` the document well that [`active_document`] and [`open_document`] read.
pub(crate) fn set_main_document_well(app: &mut App, documents: &Entity<DocumentWell>) {
    app.set_global(MainDocumentWell(documents.clone()));
}

/// Returns the main window's document well, or `None` before the shell's commands are registered.
pub fn main_document_well(app: &App) -> Option<Entity<DocumentWell>> {
    app.try_global::<MainDocumentWell>().map(|main| main.0.clone())
}

/// Returns the active document of the main window's document well, or `None` when no document is open or no
/// document well has been set up.
pub fn active_document(app: &App) -> Option<DocumentEntry> {
    app.try_global::<MainDocumentWell>()?.0.read(app).active().cloned()
}

/// Returns the open document whose file is `path` in the main window's document well, or `None` when that file is not
/// open or no document well has been set up.
pub fn open_document(app: &App, path: &Path) -> Option<DocumentEntry> {
    app.try_global::<MainDocumentWell>()?.0.read(app).find(path).cloned()
}

/// Returns the path of the open document whose tab is at `position` in the main window, as the tab strip drew it last. A drag asks this to bring the document
/// to the front that something is dragged into (TEXTDRAG-034).
pub fn document_tab_at(position: Point<Pixels>, app: &App) -> Option<PathBuf> {
    app.try_global::<MainDocumentWell>()?.0.read(app).tab_at(position)
}

/// Gives the focus to the active document of the main window's document well, as if it had just become the active one.
///
/// # Errors
///
/// Returns that no document is open.
pub(crate) fn activate_again(app: &mut App) -> Result<(), String> {
    let documents = app.try_global::<MainDocumentWell>().map(|main| main.0.clone());
    let active = documents.and_then(|well| well.read(app).active().map(|entry| entry.path().to_path_buf()).map(|path| (well, path)));
    let (well, path) = active.ok_or_else(|| DocumentError::NoDocument.to_string())?;
    well.update(app, |opened, context| opened.activate(&path, context)).map_err(|error| error.to_string())
}

/// Returns every open document of the main window's document well, in tab order.
pub(crate) fn open_documents(app: &App) -> Vec<DocumentEntry> {
    app.try_global::<MainDocumentWell>().map_or_default(|main| main.0.read(app).documents().into_iter().cloned().collect())
}

/// A kind of document editor a feature contributes: which files it opens and how it opens one.
///
/// This is the whole document editor extension point. A feature registers a factory with
/// [`register_document_editor`]; when a file is opened, the last registered factory whose `can_open` accepts the
/// path creates the document's view, and the document well shows it under a tab. `open` must not block: the view
/// loads the file in the background and shows that it is loading. It runs on behalf of whoever opens the file, who may be
/// an agent that may not see it; [`crate::DocumentView`] says what the view does about that.
///
/// In return, the editor's commands find their target with [`active_document`] and [`open_document`], and turn the
/// entry back into the editor's own view with `entry.view().clone().downcast::<TheEditorView>()`; a downcast that
/// fails means the document belongs to another editor, and the command fails saying so.
#[derive(Clone)]
pub struct DocumentEditorFactory {
    /// The editor's stable identifier, such as `text`.
    pub id: &'static str,
    /// Returns whether this editor can open the file at a path.
    pub can_open: fn(&Path) -> bool,
    /// Creates the view of the file at a path.
    pub open: DocumentOpener,
}

/// Creates the view of the file at a path, without waiting for the file to load.
pub type DocumentOpener = Rc<dyn Fn(PathBuf, &mut App) -> DocumentEntry>;

impl fmt::Debug for DocumentEditorFactory {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("DocumentEditorFactory").field("id", &self.id).finish_non_exhaustive()
    }
}

/// The registered document editors, in the order they were registered.
#[derive(Debug, Default)]
struct DocumentEditors(Vec<DocumentEditorFactory>);

impl Global for DocumentEditors {}

/// Registers `factory`; it wins over editors registered earlier for the files both can open.
pub fn register_document_editor(app: &mut App, factory: DocumentEditorFactory) {
    app.default_global::<DocumentEditors>().0.push(factory);
}

/// Creates the view of a new, empty document that has no file. The path is only the identifier under which the document well keeps it; its file name is the
/// name of the document, so far as a file can have it, and tells the language. The text is the name that the tab shows. [`crate::DocumentView::path`] and
/// [`crate::DocumentView::is_file_document`] say more about such documents.
pub type NewDocumentOpener = Rc<dyn Fn(PathBuf, SharedString, &mut App) -> DocumentEntry>;

/// What opens documents without a file.
struct NewDocuments(NewDocumentOpener);

impl Global for NewDocuments {}

/// Makes `opener` what opens documents without a file, in place of an earlier one.
pub fn register_new_document_opener(app: &mut App, opener: NewDocumentOpener) {
    app.set_global(NewDocuments(opener));
}

/// Returns what opens documents without a file, if an editor does.
pub(crate) fn new_document_opener(app: &App) -> Option<NewDocumentOpener> {
    app.try_global::<NewDocuments>().map(|documents| Rc::clone(&documents.0))
}

/// Returns the editor that opens the file at `path`: the last registered one that can.
pub(crate) fn editor_for(app: &App, path: &Path) -> Option<DocumentEditorFactory> {
    app.try_global::<DocumentEditors>().and_then(|editors| editors.0.iter().rev().find(|factory| (factory.can_open)(path)).cloned())
}

#[cfg(test)]
#[path = "../tests/unit/document_editors.rs"]
mod tests;
