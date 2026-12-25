//! The [`NamedPlaces`] type.

use std::{
    cell::RefCell,
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use rustide_platform::PathDestination;
use rustide_user_interface::FileAccess;

use crate::{ChangeKind, GitOperation, RepositoryPath, RepositorySnapshot, changes_questions::absolute_path};

/// The places of a repository that somebody may name to a Git command: the one place that decides it (GITBASE-085). People and Rustide itself may name every
/// place. An agent may name a file or a folder in the folders it may use ([`FileAccess`]), unless a changed file at that place or below it lies outside of
/// them or in a folder that is closed to agents. So it may not name the repository's top folder while that lies above the solution's folder. A command on the
/// whole repository, such as Stage All, names no place and does not ask here.
///
/// A command takes the value while it runs, with the [`FileAccess`] of whoever runs it, and gets the places of the paths it was given from
/// [`NamedPlaces::named`], before it starts or asks anything. A place that it has from somewhere else, such as the selected row, it checks with
/// [`NamedPlaces::check`]. An operation that then waits behind another one (GITBASE-030) keeps the places that were allowed, and when its turn comes they are
/// checked again with what is changed by then ([`refusal_by_name`], GITBASE-102).
///
/// The names decide here, not the disk, because this runs on the user interface thread, which never waits for a disk. A link in a folder that the agent may
/// use can lead out of it. So the value keeps what it has checked for an agent, and a command that changes something hands that to [`refusal_on_disk`] in the
/// background before it starts.
#[derive(Debug)]
pub(crate) struct NamedPlaces<'command> {
    /// The repository as it is now.
    snapshot: &'command RepositorySnapshot,
    /// Which files the one may use on whose behalf the command runs.
    access: &'command FileAccess,
    /// The paths that the names allow an agent. It stays empty for everybody else, for whom nothing has to be looked up.
    allowed: RefCell<BTreeSet<PathBuf>>,
}

impl<'command> NamedPlaces<'command> {
    /// Creates the value for a command that runs in the repository `snapshot` on behalf of the one that `access` belongs to.
    pub(crate) const fn new(snapshot: &'command RepositorySnapshot, access: &'command FileAccess) -> Self {
        Self { snapshot, access, allowed: RefCell::new(BTreeSet::new()) }
    }

    /// Returns the repository that the places are in.
    pub(crate) const fn snapshot(&self) -> &'command RepositorySnapshot {
        self.snapshot
    }

    /// Returns the paths on disk that were checked and that their names allow an agent, for [`refusal_on_disk`]; none for everybody else.
    pub(crate) fn into_allowed(self) -> BTreeSet<PathBuf> {
        self.allowed.into_inner()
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
        self.check_path(place.map_or_else(|| top_folder.clone(), |place| absolute_path(top_folder, place)))?;
        for file in self.snapshot.files.iter().filter(|file| place.is_none_or(|place| file.path == *place || file.path.is_inside(place))) {
            self.check_path(absolute_path(top_folder, &file.path))?;
            if let Some(old_path) = file.old_path.as_ref().filter(|_| file.kind == ChangeKind::Renamed) {
                self.check_path(absolute_path(top_folder, old_path))?;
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
            let shown = path.display().to_string();
            self.check_path(path).map_err(|refusal| format!("{refusal} It is {shown}, which this command would change."))?;
        }
        Ok(())
    }

    /// Checks `path` by its name, and keeps it for the look at the disk when the agent may use it.
    fn check_path(&self, path: PathBuf) -> Result<(), String> {
        self.access.check(&path, None)?;
        self.allowed.borrow_mut().insert(path);
        Ok(())
    }
}

/// Returns why the agent that `access` belongs to may not name `places` in the repository as it is in `snapshot`, or `None` when it may: a place itself, or a
/// changed file at it or below it, with the name it had before a rename too, lies where the agent may not go. The sentence is the one that the agent gets.
pub(crate) fn refusal_by_name(access: &FileAccess, places: &BTreeSet<PathBuf>, snapshot: &RepositorySnapshot) -> Option<String> {
    if places.is_empty() {
        return None;
    }
    let top_folder = &snapshot.top_folder;
    let old_paths = snapshot.files.iter().filter(|file| file.kind == ChangeKind::Renamed).filter_map(|file| Some((&file.path, file.old_path.as_ref()?)));
    let changed = snapshot.files.iter().map(|file| (&file.path, &file.path)).chain(old_paths);
    let below = changed.map(|(path, named)| (absolute_path(top_folder, path), named)).filter(|(path, _)| path.ancestors().any(|above| places.contains(above)));
    let named_below = below.map(|(_, named)| absolute_path(top_folder, named));
    places.iter().cloned().chain(named_below).find_map(|path| access.check(&path, None).err())
}

/// Follows each of `paths` on disk and returns why the agent that `access` belongs to may not use the first one that a link leads where it may not go: the
/// sentence that it gets, and after it the path as it was named. This reads the disk, so it belongs on a background thread.
pub(crate) fn refusal_on_disk(access: &FileAccess, paths: &BTreeSet<PathBuf>) -> Option<String> {
    let access = access.with_followed_folders();
    let refusal_of = |path: &Path| access.check(path, Some(&PathDestination::of(path))).err();
    paths.iter().find_map(|path| refusal_of(path).map(|refusal| format!("{refusal} It is {}.", path.display())))
}

#[cfg(test)]
#[path = "../tests/unit/named_places.rs"]
mod tests;
