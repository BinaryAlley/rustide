//! The [`RememberedDocuments`] type.

use std::{iter, path::Path};

use rustide_platform::PathSet;
use serde_json::Value;

use crate::{RememberedDocument, SolutionStateError, SolutionStateFolder, StateFileName};

/// The name of the file in the solution's state folder.
const FILE_NAME: &str = "documents.json";

/// What the content of the file begins with: its kind and the number of its format (ADR 0007).
const BEGINNING: &str = r#"{"kind":"open-documents","format":1,"documents":"#;

/// The kind that the file has to be of.
const KIND: &str = "open-documents";

/// The format that this Rustide reads and writes.
const FORMAT: u64 = 1;

/// How many documents are remembered (SOLSTATE-032).
const DOCUMENT_LIMIT: usize = 2_000;

/// How long the content of the file can be, in bytes (SOLSTATE-032).
const LENGTH_LIMIT: u64 = 16 * 1_048_576;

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
        let content = serde_json::from_slice::<Value>(&folder.read_at_most(&file_name(), LENGTH_LIMIT)?).ok()?;
        if content.get("kind")?.as_str()? != KIND || content.get("format")?.as_u64()? != FORMAT {
            return None;
        }
        let listed = content.get("documents")?.as_array()?.iter();
        let mut known = PathSet::default();
        let mut documents = Vec::new();
        for document in listed.filter_map(|value| RememberedDocument::from_json(value, folder.solution_folder())) {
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
        let listed: Vec<Value> = self.documents.iter().filter_map(|document| document.to_json(folder.solution_folder())).take(DOCUMENT_LIMIT).collect();
        if listed.is_empty() {
            return folder.remove(&file_name());
        }
        folder.write(&file_name(), format!("{BEGINNING}{}}}\n", Value::Array(listed)).as_bytes())
    }
}

/// Returns the name of the file.
#[expect(clippy::expect_used, reason = "the constant is one ordinary name, which every test that remembers documents goes through")]
fn file_name() -> StateFileName {
    StateFileName::try_new(FILE_NAME).expect("the constant is an ordinary name")
}
