//! The [`LostDocuments`] type.

use std::path::PathBuf;

use rustide_platform::PathDestination;

use crate::FileAccess;

/// The documents that were open with a solution and did not come back with it, as the status bar tells of them (SOLSTATE-023).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct LostDocuments {
    /// Those whose file is gone.
    gone: Vec<LostDocument>,
    /// Those whose file no editor shows any more.
    not_showable: Vec<LostDocument>,
}

/// A document that did not come back.
#[derive(Debug, Clone, PartialEq, Eq)]
struct LostDocument {
    /// The path of its file.
    path: PathBuf,
    /// Where the path was found to lead, or `None` when nobody looked. Then no agent is told of the document.
    destination: Option<PathDestination>,
}

impl LostDocuments {
    /// Adds the document at `path`, whose file is gone, and which was found to lead to `destination`.
    pub(crate) fn add_gone(&mut self, path: PathBuf, destination: Option<PathDestination>) {
        self.gone.push(LostDocument { path, destination });
    }

    /// Adds the document at `path`, whose file no editor shows any more, and which was found to lead to `destination`.
    pub(crate) fn add_not_showable(&mut self, path: PathBuf, destination: Option<PathDestination>) {
        self.not_showable.push(LostDocument { path, destination });
    }

    /// Returns whether there are none.
    pub(crate) const fn is_empty(&self) -> bool {
        self.gone.is_empty() && self.not_showable.is_empty()
    }

    /// Returns what a person is told, or `None` when there are none.
    pub(crate) fn message(&self) -> Option<String> {
        self.message_about(|_| true)
    }

    /// Returns what somebody with `access` is told, as if there were only the documents in the folders that they may use, or `None` when there are none of
    /// those.
    pub(crate) fn message_for(&self, access: &FileAccess) -> Option<String> {
        self.message_about(|document| access.check_told_file(&document.path, document.destination.as_ref()).is_ok())
    }

    /// Returns the message about those that `is_told` says.
    fn message_about(&self, is_told: impl Fn(&LostDocument) -> bool) -> Option<String> {
        let told = |documents: &[LostDocument]| documents.iter().filter(|document| is_told(document)).map(LostDocument::name).collect::<Vec<_>>();
        let gone = sentence(&told(&self.gone), "no longer exists.", "no longer exist.");
        let not_showable = sentence(&told(&self.not_showable), "can no longer be shown.", "can no longer be shown.");
        let sentences: Vec<String> = gone.into_iter().chain(not_showable).collect();
        (!sentences.is_empty()).then(|| sentences.join(" "))
    }
}

impl LostDocument {
    /// Returns the name of its file.
    fn name(&self) -> String {
        self.path.file_name().unwrap_or(self.path.as_os_str()).to_string_lossy().into_owned()
    }
}

/// Returns the sentence about the files with `names`: the name of a single one with `one`, or how many there are with `several`.
fn sentence(names: &[String], one: &str, several: &str) -> Option<String> {
    match names {
        [] => None,
        [name] => Some(format!("{name} {one}")),
        _ => Some(format!("{} files that were open {several}", names.len())),
    }
}

#[cfg(test)]
#[path = "../tests/unit/lost_documents.rs"]
mod tests;
