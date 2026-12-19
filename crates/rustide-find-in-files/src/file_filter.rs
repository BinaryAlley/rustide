//! The [`FileFilter`] type.

use std::collections::HashSet;

use gpui::App;
use rustide_user_interface::{DocumentEntry, DocumentWell};

use crate::{path_key::PathKey, places_to_look_in::key_of};

/// The files whose results are shown (FINDFILES-032, FINDFILES-072).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum FileFilter {
    /// All that have results.
    #[default]
    AllFiles,
    /// The active document.
    CurrentDocument,
    /// The open documents with unsaved changes.
    ChangedDocuments,
    /// The open documents.
    OpenDocuments,
}

impl FileFilter {
    /// Every filter, in the order in which the list shows them.
    pub(crate) const ALL: [Self; 4] = [Self::AllFiles, Self::CurrentDocument, Self::ChangedDocuments, Self::OpenDocuments];

    /// Returns the filter that the argument `name` of a command names.
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    pub(crate) fn from_argument(name: &str) -> Result<Self, String> {
        Self::ALL.into_iter().find(|filter| filter.name() == name).ok_or_else(|| format!("There is no filter called \"{name}\"."))
    }

    /// Returns what commands and states call the filter.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::AllFiles => "all-files",
            Self::CurrentDocument => "current-document",
            Self::ChangedDocuments => "changed-documents",
            Self::OpenDocuments => "open-documents",
        }
    }

    /// Returns what the list calls the filter.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::AllFiles => "All Files",
            Self::CurrentDocument => "Current Document",
            Self::ChangedDocuments => "Changed Documents",
            Self::OpenDocuments => "Open Documents",
        }
    }

    /// Returns the keys of the files whose results are shown while `documents` are open, or `None` when those of all files are.
    pub(crate) fn files(self, documents: &DocumentWell, app: &App) -> Option<HashSet<PathKey>> {
        let key = |entry: &DocumentEntry| key_of(entry.path());
        match self {
            Self::AllFiles => None,
            Self::CurrentDocument => Some(documents.active().map(key).into_iter().collect()),
            Self::ChangedDocuments => Some(documents.documents().into_iter().filter(|entry| entry.is_dirty(app)).map(key).collect()),
            Self::OpenDocuments => Some(documents.documents().into_iter().map(key).collect()),
        }
    }
}
