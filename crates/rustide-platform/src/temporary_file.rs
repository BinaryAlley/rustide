//! The [`TemporaryFile`] type.

use std::{
    fs,
    hash::{BuildHasher as _, RandomState},
    io,
    path::{Path, PathBuf},
};

/// What the name of every temporary file begins with. The dot hides the file on Linux and macOS.
const NAME_START: &str = ".rustide-save-";

/// What the name of every temporary file ends with, so that no tool takes it for a source file.
const NAME_END: &str = ".tmp";

/// How many digits there are between the two.
const DIGIT_COUNT: usize = 16;

/// How many names are tried. Two names are as good as never the same, so more than a few tries mean that something else is wrong.
const MOST_TRIES: usize = 8;

/// A file that holds the new content of another one in the same folder until it takes its place. When it never does, dropping this deletes it.
#[derive(Debug)]
#[must_use]
pub(crate) struct TemporaryFile {
    /// Where the file is.
    path: PathBuf,
    /// Whether it has taken the place of the other one.
    is_in_place: bool,
}

impl TemporaryFile {
    /// Creates an empty file in the folder of `target`, under a name that nothing there has.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when no file can be created there.
    pub(crate) fn create_beside(target: &Path) -> io::Result<Self> {
        let random = RandomState::new();
        let mut tries = (0..MOST_TRIES).map(|attempt| {
            let digits = random.hash_one(attempt);
            let path = target.with_file_name(format!("{NAME_START}{digits:0DIGIT_COUNT$x}{NAME_END}"));
            // This never opens a file that is there already.
            fs::File::create_new(&path).map(|_file| Self { path, is_in_place: false })
        });
        tries.find(|created| !is_name_taken(created)).unwrap_or_else(|| Err(io::ErrorKind::AlreadyExists.into()))
    }

    /// Returns where the file is.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Gives the file the name `target` in one step, whether there is a file with that name or not.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when that is not possible. Then `target` is as it was, and the temporary file is gone.
    pub(crate) fn put_in_place(mut self, target: &Path) -> io::Result<()> {
        fs::rename(&self.path, target)?;
        self.is_in_place = true;
        Ok(())
    }
}

impl Drop for TemporaryFile {
    fn drop(&mut self) {
        if !self.is_in_place
            && let Err(error) = fs::remove_file(&self.path)
        {
            tracing::warn!(%error, path = %self.path.display(), "a temporary file could not be deleted");
        }
    }
}

/// Returns whether the file was not created because its name is taken.
fn is_name_taken(created: &io::Result<TemporaryFile>) -> bool {
    created.as_ref().is_err_and(|error| error.kind() == io::ErrorKind::AlreadyExists)
}

/// Returns whether `path` has the name of a [`TemporaryFile`], which is nothing that a user wants to hear of.
pub(crate) fn is_temporary_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str()?.strip_prefix(NAME_START)?.strip_suffix(NAME_END))
        .is_some_and(|digits| digits.len() == DIGIT_COUNT && digits.bytes().all(|digit| matches!(digit, b'0'..=b'9' | b'a'..=b'f')))
}

#[cfg(test)]
#[path = "../tests/unit/temporary_file.rs"]
mod tests;
