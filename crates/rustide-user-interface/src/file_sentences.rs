//! The [`FileSentences`] type.

use std::path::PathBuf;

use rustide_platform::PathDestination;

use crate::FileAccess;

/// Sentences of a message that name files which nobody has open, so that an agent is told only those about files that it may use (RECOVER-061, MCPOPTIONS-059).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct FileSentences {
    /// The sentences.
    sentences: Vec<FileSentence>,
}

/// A sentence that names a file.
#[derive(Debug, Clone, PartialEq, Eq)]
struct FileSentence {
    /// The sentence.
    text: String,
    /// The path of the file, or `None` for a document that was never saved, of which no agent is told.
    path: Option<PathBuf>,
    /// Where the path was found to lead, or `None` when nobody looked. Then no agent is told of the file.
    destination: Option<PathDestination>,
}

impl FileSentences {
    /// Adds the sentence `text` about the file at `path`, which was found to lead to `destination`.
    pub(crate) fn add(&mut self, text: String, path: Option<PathBuf>, destination: Option<PathDestination>) {
        self.sentences.push(FileSentence { text, path, destination });
    }

    /// Returns what a person is told, or `None` when there is no sentence.
    pub(crate) fn message(&self) -> Option<String> {
        self.message_of(|_| true)
    }

    /// Returns what somebody with `access` is told, as if there were only the sentences about files that they may use, or `None` when there are none of those.
    pub(crate) fn message_for(&self, access: &FileAccess) -> Option<String> {
        self.message_of(|sentence| match &sentence.path {
            Some(path) => access.check_told_file(path, sentence.destination.as_ref()).is_ok(),
            None => access.is_unrestricted(),
        })
    }

    /// Returns the sentences that `is_told` says.
    fn message_of(&self, is_told: impl Fn(&FileSentence) -> bool) -> Option<String> {
        let told: Vec<&str> = self.sentences.iter().filter(|sentence| is_told(sentence)).map(|sentence| sentence.text.as_str()).collect();
        (!told.is_empty()).then(|| told.join(" "))
    }
}
