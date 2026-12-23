//! The [`NamedPlaces`] type.

use rustide_user_interface::FileAccess;

use crate::{ChangeKind, GitOperation, RepositoryPath, RepositorySnapshot, changes_questions::absolute_path};

/// The places of a repository that somebody may name to a Git command: the one place that decides it (GITBASE-085). People and Rustide itself may name every
/// place. An agent may name a file or a folder in the folders it may use ([`FileAccess`]), unless a changed file at that place or below it lies outside of
/// them or in a folder that is closed to agents. So it may not name the repository's top folder while that lies above the solution's folder. A command on the
/// whole repository, such as Stage All, names no place and does not ask here.
///
/// A command takes the value while it runs, with the [`FileAccess`] of whoever runs it, and gets the places of the paths it was given from
/// [`NamedPlaces::named`], before it starts or asks anything. A place that it has from somewhere else, such as the selected row, it checks with
/// [`NamedPlaces::check`]. An operation that then waits behind another one (GITBASE-030) was checked when its command ran, and is not checked again when its
/// turn comes: it names the same files then.
///
/// The names decide, not the disk, because this runs on the user interface thread, which never waits for a disk. A link in a folder that the agent may use
/// can therefore lead out of it without being noticed here.
#[derive(Debug, Clone, Copy)]
pub(crate) struct NamedPlaces<'command> {
    /// The repository as it is now.
    snapshot: &'command RepositorySnapshot,
    /// Which files the one may use on whose behalf the command runs.
    access: &'command FileAccess,
}

impl<'command> NamedPlaces<'command> {
    /// Creates the value for a command that runs in the repository `snapshot` on behalf of the one that `access` belongs to.
    pub(crate) const fn new(snapshot: &'command RepositorySnapshot, access: &'command FileAccess) -> Self {
        Self { snapshot, access }
    }

    /// Returns the repository that the places are in.
    pub(crate) const fn snapshot(&self) -> &'command RepositorySnapshot {
        self.snapshot
    }

    /// Returns the place that `text` names, as [`RepositorySnapshot::named_place`] does, when it may be named.
    ///
    /// # Errors
    ///
    /// Returns the sentence that an agent gets about a place that it may not name, whatever way the path takes there: also through a parent segment, and also
    /// when it leads out of the repository. Otherwise it returns why `text` names no place.
    pub(crate) fn named(&self, text: &str) -> Result<Option<RepositoryPath>, String> {
        if !self.access.is_unrestricted()
            && let Some(written) = RepositoryPath::from_text(text).as_ref().and_then(RepositoryPath::to_path).filter(|path| path.is_absolute())
        {
            // The path is asked about as it is written first, so that one the repository does not know gets the same answer as every other path outside.
            self.access.check(&written, None)?;
        }
        let place = self.snapshot.named_place(text)?;
        self.check(place.as_ref())?;
        Ok(place)
    }

    /// Checks whether `place` may be named, or the top folder for `None`: the place itself and every changed file at it or below it, each with the name it
    /// had before a rename, since a command on the file names that too.
    ///
    /// # Errors
    ///
    /// Returns the sentence that the agent gets.
    pub(crate) fn check(&self, place: Option<&RepositoryPath>) -> Result<(), String> {
        if self.access.is_unrestricted() {
            return Ok(());
        }
        let top_folder = &self.snapshot.top_folder;
        match place {
            Some(place) => self.access.check(&absolute_path(top_folder, place), None)?,
            None => self.access.check(top_folder, None)?,
        }
        for file in self.snapshot.files.iter().filter(|file| place.is_none_or(|place| file.path == *place || file.path.is_inside(place))) {
            self.access.check(&absolute_path(top_folder, &file.path), None)?;
            if let Some(old_path) = file.old_path.as_ref().filter(|_| file.kind == ChangeKind::Renamed) {
                self.access.check(&absolute_path(top_folder, old_path), None)?;
            }
        }
        Ok(())
    }

    /// Checks the files that `operation` changes on disk. A command does not name all of them: one that ignores a file writes the `.gitignore` in the top
    /// folder (GITCHANGES-065).
    ///
    /// # Errors
    ///
    /// Returns the sentence that the agent gets, and after it the file that it may not use.
    pub(crate) fn check_changed_by(&self, operation: &GitOperation) -> Result<(), String> {
        if self.access.is_unrestricted() {
            return Ok(());
        }
        for path in operation.changed_paths(&self.snapshot.top_folder) {
            self.access.check(&path, None).map_err(|refusal| format!("{refusal} It is {}, which this command would change.", path.display()))?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "../tests/unit/named_places.rs"]
mod tests;
