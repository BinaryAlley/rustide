//! The [`RememberedDocuments`] type.

use std::{iter, path::Path};

use rustide_platform::PathSet;

use crate::{
    RememberedDocument, SolutionStateError, SolutionStateFolder,
    remembered_list::{read_list, write_list},
};

/// The name of the file in the solution's state folder.
const FILE_NAME: &str = "documents.json";

/// The kind that the file has to be of, and the field with the list.
const KIND: (&str, &str) = ("open-documents", "documents");

/// How many documents are remembered (SOLSTATE-032).
const DOCUMENT_LIMIT: usize = 2_000;

/// The documents that were open with a solution, in tab order, as `documents.json` in its state folder keeps them (SOLSTATE-020).
///
/// Reading and writing block, so they run on a background thread (AGENTS.md rule 24).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RememberedDocuments {
    /// The documents.
    pub documents: Vec<RememberedDocument>,
}

impl RememberedDocuments {
    /// Reads what is remembered in `folder`, or returns `None` when nothing is, or nothing that makes sense. Documents that make no sense are left out, and so
    /// is one that is listed already.
    pub fn read(folder: &SolutionStateFolder) -> Option<Self> {
        Self::read_where(folder, |_| true)
    }

    /// Reads what [`Self::read`] does, without the documents whose path `may_come_back` refuses. Those do not count for the limit of documents (SOLSTATE-032),
    /// so somebody who gets only a part gets as many of them as anybody else.
    pub fn read_where(folder: &SolutionStateFolder, may_come_back: impl Fn(&Path) -> bool) -> Option<Self> {
        let listed = read_list(folder, FILE_NAME, KIND)?;
        let mut known = PathSet::default();
        let mut documents = Vec::new();
        for document in listed.iter().filter_map(|value| RememberedDocument::from_json(value, folder.solution_folder())) {
            if documents.len() == DOCUMENT_LIMIT {
                break;
            }
            if !known.contains(&document.path) && may_come_back(&document.path) {
                known.extend(iter::once(document.path.clone()));
                documents.push(document);
            }
        }
        Some(Self { documents })
    }

    /// Remembers the documents in `folder`, in place of what was remembered. Without documents the file goes, and nothing is created (SOLSTATE-004).
    ///
    /// # Errors
    ///
    /// Returns [`SolutionStateError::Unwritable`] when the folder says so.
    pub fn write(&self, folder: &SolutionStateFolder) -> Result<(), SolutionStateError> {
        let listed = self.documents.iter().filter_map(|document| document.to_json(folder.solution_folder())).take(DOCUMENT_LIMIT).collect();
        write_list(folder, FILE_NAME, KIND, listed)
    }
}
