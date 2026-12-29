//! The [`AcceptedMerge`] type.

use std::{
    path::PathBuf,
    sync::{Arc, OnceLock},
};

use async_channel::Sender;
use rustide_text::{TextEncoding, TextSnapshot};
use rustide_workspace::FileFingerprint;

use crate::RepositoryPath;

/// The result of a merge editor as it was when somebody accepted it (MERGEEDITOR-060). Whoever holds none of it any more has not carried it out: the editor
/// that waits for the end learns that too.
#[derive(Debug)]
pub struct AcceptedMerge {
    /// The file in the repository.
    pub(crate) path: RepositoryPath,
    /// The repository's top folder.
    pub(crate) top_folder: PathBuf,
    /// The merged text.
    pub(crate) text: TextSnapshot,
    /// The encoding that it is written in (MERGEEDITOR-072).
    pub(crate) encoding: TextEncoding,
    /// What the file on disk held when the versions were read, or `None` when there was none (MERGEEDITOR-066).
    pub(crate) expected: Option<FileFingerprint>,
    /// How many conflicts are open.
    pub(crate) open_conflicts: usize,
    /// Whether open conflicts are asked about first (MERGEEDITOR-061).
    pub(crate) asks: bool,
    /// What the file holds once it was written, also when it could not be staged then.
    pub(crate) written: Arc<OnceLock<FileFingerprint>>,
    /// Where the editor waits for the end.
    pub(crate) ended: Option<Sender<Result<(), String>>>,
}

impl AcceptedMerge {
    /// Creates the merge of the file at `path` in the repository at `top_folder` with the merged `text`, which is written in `encoding` when the file still
    /// holds what `expected` says.
    pub fn new(top_folder: PathBuf, path: RepositoryPath, (text, encoding): (TextSnapshot, TextEncoding), expected: Option<FileFingerprint>) -> Self {
        Self { path, top_folder, text, encoding, expected, open_conflicts: 0, asks: false, written: Arc::default(), ended: None }
    }

    /// Returns what the file holds since it was written, or `None` when it was not.
    pub fn written(&self) -> Option<FileFingerprint> {
        self.written.get().copied()
    }

    /// Tells the editor that waits how it ended.
    pub(crate) fn tell_end(&self, end: Result<(), String>) {
        if let Some(ended) = &self.ended
            && ended.try_send(end).is_err()
        {
            tracing::debug!("a merge editor closed while its merge was accepted");
        }
    }
}

impl PartialEq for AcceptedMerge {
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path
            && self.top_folder == other.top_folder
            && self.encoding == other.encoding
            && self.expected == other.expected
            && self.open_conflicts == other.open_conflicts
            && self.text.is_same_text(&other.text)
    }
}

impl Eq for AcceptedMerge {}
