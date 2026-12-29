//! The [`RenamePlan`] type.

use std::path::{Path, PathBuf};

use rustide_platform::{is_same_path, path_after_rename};

use crate::{RenamePlanError, SolutionSession, file_nesting::file_name_of, loaded_project::FOLDER_ITEM};

/// A path as it is, and as it will be.
type Move = (PathBuf, PathBuf);

/// What gets another name when a file or folder of the solution does: the item itself, the files that nest under it, and everything that the projects have
/// below a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenamePlan {
    /// Whether the item is a folder.
    is_folder: bool,
    /// What is renamed on the disk, the item itself first.
    renames: Vec<Move>,
    /// The files of the projects that have another path afterwards.
    files: Vec<Move>,
    /// The folders without files that the projects have, as far as they have another path afterwards.
    folders: Vec<Move>,
}

impl RenamePlan {
    /// Creates the plan for the file at `old`, or the folder when `is_folder`, which gets the name `new_name`. Files that a project ties to it and whose names
    /// begin with its name without the extension go along (FILEOP-079). This reads the project files, so it belongs on a background thread, with a clone of the
    /// session.
    ///
    /// # Errors
    ///
    /// Returns the file that would have to change with it, as long as Rustide cannot do that (FILEOP-082).
    pub fn new(session: &SolutionSession, old: &Path, new_name: &str, is_folder: bool) -> Result<Self, RenamePlanError> {
        let main = (old.to_path_buf(), old.with_file_name(new_name));
        let renames = if is_folder { vec![main] } else { with_nested(session, main) };
        if let Some(path) = renames.iter().find_map(|(path, _)| session.file_that_names(path, is_folder)) {
            return Err(RenamePlanError::WouldChange { path });
        }
        if !is_folder {
            return Ok(Self { is_folder, files: renames.clone(), renames, folders: Vec::new() });
        }
        let (mut files, mut folders) = (Vec::new(), Vec::new());
        for item in session.evaluated_projects().flat_map(|project| project.items.iter()) {
            let path = Path::new(&item.path);
            if let Some(after) = renames.first().and_then(|(from, to)| path_after_rename(path, from, to)) {
                let list = if item.item_type == FOLDER_ITEM { &mut folders } else { &mut files };
                list.push((path.to_path_buf(), after));
            }
        }
        for list in [&mut files, &mut folders] {
            // Several projects can have the same file.
            list.sort_unstable();
            list.dedup();
        }
        Ok(Self { is_folder, renames, files, folders })
    }

    /// Returns whether the item is a folder.
    pub const fn is_folder(&self) -> bool {
        self.is_folder
    }

    /// Returns what is renamed on the disk, each with the path that it has and the one that it gets: the item itself, then the files that nest under it.
    pub fn renames(&self) -> &[(PathBuf, PathBuf)] {
        &self.renames
    }

    /// Returns the paths of all files of the projects that the rename changes, those that they have and those that they get.
    pub fn file_paths(&self) -> Vec<PathBuf> {
        both_ends(&self.files)
    }

    /// Returns the paths of all folders without files that the projects have and the rename changes, those that they have and those that they get.
    pub fn folder_paths(&self) -> Vec<PathBuf> {
        both_ends(&self.folders)
    }
}

/// Returns the paths before the moves `moves`, followed by those after them.
fn both_ends(moves: &[Move]) -> Vec<PathBuf> {
    let (before, after) = (moves.iter().map(|(old, _)| old), moves.iter().map(|(_, new)| new));
    before.chain(after).cloned().collect()
}

/// Returns `main`, the rename of a file, followed by those of the files that go along with it.
fn with_nested(session: &SolutionSession, main: Move) -> Vec<Move> {
    let stem_of = |path: &Path| path.file_stem().and_then(|stem| stem.to_str()).map(str::to_owned);
    let stems = stem_of(&main.0).zip(stem_of(&main.1));
    let mut renames = vec![main];
    let Some((old_stem, new_stem)) = stems.filter(|(old_stem, new_stem)| old_stem != new_stem) else { return renames };
    let tied: Vec<(&Path, &str)> = session
        .evaluated_projects()
        .flat_map(|project| project.items.iter())
        .filter_map(|item| Some((Path::new(&item.path), file_name_of(item.dependent_upon.as_deref()?))))
        .collect();
    let mut place = 0;
    // A file that goes along can have others under it.
    while let Some((owner, _)) = renames.get(place).cloned() {
        let owner_name = owner.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        for (path, _) in tied.iter().filter(|(path, tie)| tie.to_lowercase() == owner_name && path.parent() == owner.parent()) {
            let new_name = path.file_name().and_then(|name| name.to_str()).and_then(|name| name_with_stem(name, &old_stem, &new_stem));
            if let Some(name) = new_name
                && !renames.iter().any(|(known, _)| is_same_path(known, path))
            {
                renames.push((path.to_path_buf(), path.with_file_name(name)));
            }
        }
        place += 1;
    }
    renames
}

/// Returns `name` with `new_stem` instead of `old_stem`, or `None` when it does not begin with that and a dot. The letter case makes no difference.
fn name_with_stem(name: &str, old_stem: &str, new_stem: &str) -> Option<String> {
    let end = name.char_indices().nth(old_stem.chars().count()).map(|(end, _)| end)?;
    let (stem, rest) = name.split_at_checked(end)?;
    (stem.to_lowercase() == old_stem.to_lowercase() && rest.starts_with('.')).then(|| format!("{new_stem}{rest}"))
}

#[cfg(test)]
#[path = "../tests/unit/rename_plan.rs"]
mod tests;
