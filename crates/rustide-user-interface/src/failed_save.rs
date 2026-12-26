//! The [`FailedSave`] type.

use std::path::PathBuf;

use gpui::AsyncApp;
use rustide_platform::PathDestination;

use crate::file_sentences::FileSentences;

/// Why something was not saved, with the files that this names, so that each reader can be told what they may know (FILECMD-053).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FailedSave {
    /// The message, which names the files and says why.
    pub(crate) message: String,
    /// The files that it can name.
    pub(crate) files: Vec<PathBuf>,
}

impl FailedSave {
    /// Returns the messages of `failures` as one, as a person reads it.
    pub(crate) fn join(failures: &[Self]) -> String {
        failures.iter().map(|failure| failure.message.as_str()).collect::<Vec<_>>().join("; ")
    }

    /// Returns `failures` as a message that each reader is told as far as they may know the files. Where the paths lead is looked up in the background.
    pub(crate) async fn into_sentences(failures: Vec<Self>, app: &AsyncApp) -> FileSentences {
        let look = app.background_executor().spawn(async move {
            let mut sentences = FileSentences::about_saving();
            for Self { message, files } in failures {
                let followed = files.into_iter().map(|file| {
                    let destination = PathDestination::of(&file);
                    (file, Some(destination))
                });
                sentences.add_naming(message, followed.collect());
            }
            sentences
        });
        look.await
    }
}
