//! The [`FileSentences`] type.

use std::path::PathBuf;

use rustide_platform::PathDestination;

use crate::FileAccess;

/// What an agent reads when none of the files that could not be saved is in its folders (FILECMD-053).
const NONE_NAMED: &str = "A file could not be saved.";

/// What follows for an agent behind what it reads of the files in its folders, when one more could not be saved.
const ANOTHER: &str = "Another file could not be saved.";

/// The same when there were several more.
const OTHERS: &str = "Other files could not be saved.";

/// Sentences of a message that name files, so that an agent is told only those about files that it may use (RECOVER-061, FILECMD-053, MCPOPTIONS-059).
///
/// The files are looked at when somebody reads, because the folders of an agent change. A person reads all of it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FileSentences {
    /// The sentences.
    sentences: Vec<FileSentence>,
    /// Whether they say why files could not be saved. Whoever is not told all of them learns then that there are others.
    is_about_saving: bool,
    /// The words around them, when they are a part of a longer sentence.
    frame: Option<Frame>,
}

/// The words around sentences that are a part of a longer one.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Frame {
    /// What stands in front of them.
    before: String,
    /// What stands behind them, in place of their last period.
    after: String,
}

/// A sentence with the files that it names.
#[derive(Debug, Clone, PartialEq, Eq)]
struct FileSentence {
    /// The sentence.
    text: String,
    /// What it names.
    subject: Subject,
}

/// What a sentence names.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Subject {
    /// No file, so that everybody is told.
    Nothing,
    /// A document that was never saved, of which no agent is told.
    UnsavedDocument,
    /// Files, each with where its path was found to lead, or `None` when nobody looked. Then no agent is told of the file.
    Files(Vec<(PathBuf, Option<PathDestination>)>),
}

impl FileSentences {
    /// Creates a message without a sentence yet that says why files could not be saved. An agent that may not use all of them is told that there are others.
    pub fn about_saving() -> Self {
        Self { is_about_saving: true, ..Self::default() }
    }

    /// Adds the sentence `text` about the file at `path`, which was found to lead to `destination`.
    pub(crate) fn add(&mut self, text: String, path: Option<PathBuf>, destination: Option<PathDestination>) {
        let subject = path.map_or(Subject::UnsavedDocument, |file| Subject::Files(vec![(file, destination)]));
        self.sentences.push(FileSentence { text, subject });
    }

    /// Adds the sentence `text`, which can name each of `files`, given with where their paths were found to lead. An agent that may not use all of them is not
    /// told the sentence, and neither is one when there are no files, since nobody knows then what it names.
    pub fn add_naming(&mut self, text: String, files: Vec<(PathBuf, Option<PathDestination>)>) {
        self.sentences.push(FileSentence { text, subject: Subject::Files(files) });
    }

    /// Returns the message as a part of a longer sentence: behind `before`, and with `after` in place of its last period.
    #[must_use]
    pub fn within(self, before: &str, after: &str) -> Self {
        let inner = self.frame.unwrap_or_else(|| Frame { before: String::new(), after: String::new() });
        let frame = Frame { before: format!("{before}{}", inner.before), after: format!("{}{after}", inner.after.trim_end_matches('.')) };
        Self { frame: Some(frame), ..self }
    }

    /// Returns whether everybody is told all of it.
    pub(crate) fn is_for_everybody(&self) -> bool {
        self.sentences.iter().all(|sentence| sentence.subject == Subject::Nothing)
    }

    /// Returns what a person is told, or `None` when there is no sentence.
    pub fn message(&self) -> Option<String> {
        self.message_of(|_| true)
    }

    /// Returns what somebody with `access` is told, or `None` when that is nothing. Unless the message is about saving, it is as if there were only the
    /// sentences about files that they may use.
    pub fn message_for(&self, access: &FileAccess) -> Option<String> {
        let may_use = |(path, destination): &(PathBuf, Option<PathDestination>)| access.check_told_file(path, destination.as_ref()).is_ok();
        self.message_of(|sentence| match &sentence.subject {
            Subject::Nothing => true,
            Subject::UnsavedDocument => access.is_unrestricted(),
            Subject::Files(files) => access.is_unrestricted() || (!files.is_empty() && files.iter().all(may_use)),
        })
    }

    /// Returns the sentences that `is_told` says, with the words around them.
    fn message_of(&self, is_told: impl Fn(&FileSentence) -> bool) -> Option<String> {
        let (told, untold): (Vec<&FileSentence>, Vec<&FileSentence>) = self.sentences.iter().partition(|sentence| is_told(sentence));
        let texts: Vec<&str> = told.iter().map(|sentence| sentence.text.as_str()).collect();
        let text = if self.is_about_saving {
            let others = match untold.iter().map(|sentence| sentence.file_count()).sum::<usize>() {
                0 => None,
                1 => Some(ANOTHER),
                _ => Some(OTHERS),
            };
            match others {
                Some(_) if texts.is_empty() => NONE_NAMED.to_owned(),
                Some(more) => format!("{}. {more}", texts.join("; ").trim_end_matches('.')),
                None => texts.join("; "),
            }
        } else {
            texts.join(" ")
        };
        if text.is_empty() {
            return None;
        }
        Some(self.frame.as_ref().map_or_else(|| text.clone(), |frame| format!("{}{}{}", frame.before, text.trim_end_matches('.'), frame.after)))
    }
}

/// A sentence that names no file, which everybody is told.
impl From<String> for FileSentences {
    fn from(text: String) -> Self {
        Self { sentences: vec![FileSentence { text, subject: Subject::Nothing }], ..Self::default() }
    }
}

impl FileSentence {
    /// Returns how many files it names, which is one at the least.
    fn file_count(&self) -> usize {
        match &self.subject {
            Subject::Nothing | Subject::UnsavedDocument => 1,
            Subject::Files(files) => files.len().max(1),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/file_sentences.rs"]
mod tests;
