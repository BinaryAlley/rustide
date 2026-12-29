//! The [`OpenFiles`] type.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use gpui::{App, EntityId};
use rustide_platform::PathDestination;

use crate::{
    DocumentEntry,
    document_editors::open_documents,
    files_in_change::{FileKey, file_key},
};

/// The open documents at one moment, found by the files that they show, whichever path they were opened by.
#[derive(Debug, Default)]
pub struct OpenFiles {
    /// The documents, in tab order.
    documents: Vec<DocumentEntry>,
    /// Where the path of each document leads, without links.
    real_paths: Vec<PathBuf>,
    /// The places of the documents among them, by where their paths lead.
    by_file: HashMap<FileKey, usize>,
    /// The places of the documents among them, by their views.
    by_view: HashMap<EntityId, usize>,
    /// Whether there is a document of which nobody can say yet which file it shows.
    has_unknown: bool,
}

impl OpenFiles {
    /// Returns the documents that are open now in the main window.
    pub fn now(app: &App) -> Self {
        Self::of(open_documents(app), app)
    }

    /// Returns the documents that tabs show beside something else, as a comparison does (COMPARE-049). One can have a tab of its own too.
    pub(crate) fn shown_beside(app: &App) -> Self {
        Self::of(open_documents(app).iter().filter_map(|entry| entry.document_shown(app)).collect(), app)
    }

    /// Returns `documents`, to be found by their files.
    fn of(documents: Vec<DocumentEntry>, app: &App) -> Self {
        let mut files = Self { documents, ..Self::default() };
        for (place, entry) in files.documents.iter().enumerate() {
            let known = entry.destination(app);
            files.has_unknown |= known.is_none() && entry.is_loading(app);
            let destination = known.unwrap_or_else(|| PathDestination::by_name(entry.path()));
            let real_path = destination.path().unwrap_or_else(|| entry.path());
            files.by_file.insert(file_key(real_path), place);
            files.real_paths.push(real_path.to_path_buf());
            files.by_view.insert(entry.view().entity_id(), place);
        }
        files
    }

    /// Returns the document of the file at `path`, which leads there without links, if it is open. While [`Self::has_unknown`] holds it can be open without
    /// being found.
    pub fn of_file(&self, path: &Path) -> Option<&DocumentEntry> {
        // Most files are asked about while few documents are open, or none.
        if self.documents.is_empty() { None } else { self.of_key(&file_key(path)) }
    }

    /// Returns the document of the file with the key `key`, as [`Self::of_file`] does.
    pub(crate) fn of_key(&self, key: &FileKey) -> Option<&DocumentEntry> {
        self.by_file.get(key).and_then(|place| self.documents.get(*place))
    }

    /// Returns the documents of the files below the folder with the key `folder`, in tab order.
    pub(crate) fn below<'own>(&'own self, folder: &FileKey) -> impl Iterator<Item = &'own DocumentEntry> {
        let mut places: Vec<usize> = self.by_file.iter().filter(|(key, _)| key.starts_with(folder.as_ref())).map(|(_, place)| *place).collect();
        places.sort_unstable();
        places.into_iter().filter_map(|place| self.documents.get(place))
    }

    /// Returns where the paths of the documents lead, without links.
    pub fn real_paths(&self) -> &[PathBuf] {
        &self.real_paths
    }

    /// Returns whether a document is still loading of which nobody can say yet which file it shows. Whoever wants to change a file on disk waits for that.
    pub const fn has_unknown(&self) -> bool {
        self.has_unknown
    }

    /// Returns the document with the view `view`, if it is still open.
    pub(crate) fn with_view(&self, view: EntityId) -> Option<&DocumentEntry> {
        self.by_view.get(&view).and_then(|place| self.documents.get(*place))
    }
}
