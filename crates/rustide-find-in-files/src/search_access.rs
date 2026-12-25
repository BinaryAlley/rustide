//! The [`SearchAccess`] type.

use std::{path::Path, sync::OnceLock};

use rustide_platform::PathDestination;
use rustide_text::EncodingDetection;
use rustide_user_interface::FileAccess;

/// What an agent is told that wants to search a folder outside those it may use (FINDFILES-064).
pub(crate) const FOLDER_REFUSAL: &str = "This did not run. AI agents cannot search that folder.";

/// Which files a search may read for whoever started it (FINDFILES-064), and how it reads them (ENCODING-020).
///
/// [`FileAccess`] decides that, as for everything else in Rustide: an agent may read what is in its folders, and people everything. A search asks for many
/// files, so this looks up once what is the same for all of them.
#[derive(Debug)]
pub(crate) struct SearchAccess {
    /// What whoever started the search may use.
    files: FileAccess,
    /// The same, with its folders where their names led when the search went to the background. Following them again for every file would take most of
    /// the search's time.
    followed_files: OnceLock<FileAccess>,
    /// How the encodings of the files are found.
    detection: EncodingDetection,
}

impl SearchAccess {
    /// Creates the access of somebody who may use `files`, which are read as UTF-8.
    pub(crate) fn new(files: FileAccess) -> Self {
        Self { files, followed_files: OnceLock::new(), detection: EncodingDetection::default() }
    }

    /// Returns the access to files whose encodings are found by `detection`.
    pub(crate) const fn with_detection(mut self, detection: EncodingDetection) -> Self {
        self.detection = detection;
        self
    }

    /// Returns how the encodings of the files are found.
    pub(crate) const fn detection(&self) -> EncodingDetection {
        self.detection
    }

    /// Finds out where the folders lead, before the first file is asked for. Call it off the user interface thread.
    pub(crate) fn prepare(&self) {
        self.followed_files();
    }

    /// Checks whether the files in `folder` may be listed as far as its name tells, without asking the disk. [`Self::follow`] tells the rest.
    ///
    /// # Errors
    ///
    /// Returns why not, in a sentence.
    pub(crate) fn check_folder(&self, folder: &Path) -> Result<(), String> {
        self.files.check(folder, None)
    }

    /// Returns where `path` leads when the file or folder there may be read, or `None` for people, who may read it wherever that is. Call it off the user
    /// interface thread, before anything else is done with the file.
    ///
    /// For an agent the order is what makes it safe: the name alone has to allow it first, since asking for a path on another computer would tell that computer
    /// about it (FINDFILES-018). Then links are followed, and only where they lead counts. What is read has to be that place, so that a link changed
    /// meanwhile leads nowhere else.
    ///
    /// # Errors
    ///
    /// Returns why the file may not be read, in a sentence.
    pub(crate) fn follow(&self, path: &Path) -> Result<Option<PathDestination>, String> {
        if self.files.is_unrestricted() {
            return Ok(None);
        }
        self.files.check(path, None)?;
        let destination = PathDestination::of(path);
        self.followed_files().check(path, Some(&destination))?;
        Ok(Some(destination))
    }

    /// Checks whether somebody who may use `files` may open the file at `path`, in which a search of anybody found something and which leads to `destination`.
    /// Its name has to allow it too, because the file is opened by that. Nothing is asked of the disk, so a file is closed to an agent while nobody has looked
    /// where the agent's folder leads, unless the folder's name tells.
    ///
    /// # Errors
    ///
    /// Returns why not, as the sentence that the agent gets.
    pub(crate) fn check_for(files: &FileAccess, path: &Path, destination: &PathDestination) -> Result<(), String> {
        files.check(path, None)?;
        files.check(path, Some(destination))
    }

    /// Returns what whoever started the search may use, with its folders followed.
    fn followed_files(&self) -> &FileAccess {
        self.followed_files.get_or_init(|| self.files.with_followed_folders())
    }
}

#[cfg(test)]
#[path = "../tests/unit/search_access.rs"]
mod tests;
