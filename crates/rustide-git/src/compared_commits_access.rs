//! What an agent may read of the files of two compared commits: only those whose paths are in its folders, by their names and by where they lead (COMPARE-105).
//! Which places those are is decided by [`FileAccess`] alone.

use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_commands::CommandOrigin;
use rustide_platform::{PathDestination, PathMap, PathSet};
use rustide_user_interface::FileAccess;

use crate::{CommitFile, RepositoryPath, agent_paths::NO_SUCH_NAME, changes_filter::ChangesFilter, changes_rows::absolute_os_path};

/// Where the paths of the files that differ were found to lead.
///
/// Two commits can differ in thousands of files, so each folder is followed once, and a file by itself only when it is a link or nobody can say so.
#[derive(Debug, Default)]
pub(crate) struct FollowedPlaces {
    /// Where the folders of the files lead, and the files that were followed by themselves.
    destinations: PathMap<PathDestination>,
}

impl FollowedPlaces {
    /// Follows the paths of `files`, both of a renamed one, in the repository at `top_folder`. The disk is asked about none whose name whoever `access` belongs
    /// to may not use (MCPOPTIONS-062). This reads the disk, so it belongs on a background thread.
    pub(crate) fn of(top_folder: &Path, files: &[CommitFile], access: &FileAccess) -> Self {
        Self::of_paths(top_folder, files.iter().flat_map(|file| [file.old_path.as_ref(), Some(&file.path)]).flatten(), access)
    }

    /// Follows `paths` as [`Self::of`] does. Of a path that this computer cannot have, the deepest folder that it can have is followed.
    pub(crate) fn of_paths<'path>(top_folder: &Path, paths: impl Iterator<Item = &'path RepositoryPath>, access: &FileAccess) -> Self {
        let mut folders = PathMap::<Vec<PathBuf>>::default();
        for relative in paths {
            let Some(path) = absolute_os_path(top_folder, relative) else {
                let (named, folder) = unnameable_place(top_folder, relative);
                if access.check(&named, None).is_ok() && folders.get(&folder).is_none() {
                    folders.insert(&folder, Vec::new());
                }
                continue;
            };
            if access.check(&path, None).is_err() {
                continue;
            }
            let Some(folder) = path.parent() else { continue };
            if let Some(known) = folders.get_mut(folder) {
                known.push(path);
            } else {
                let above = folder.to_path_buf();
                folders.insert(&above, vec![path]);
            }
        }
        let mut places = Self::default();
        for folder in folders.paths() {
            let Some(files_there) = folders.get(folder) else { continue };
            places.follow_folder(folder, files_there, access);
        }
        places
    }

    /// Follows `folder`, and those of `files` in it that are links.
    fn follow_folder(&mut self, folder: &Path, files: &[PathBuf], access: &FileAccess) {
        // The folder that an agent may use can be such a file itself, when a repository inside this one lies there. Then the folder around it is closed.
        let is_open = access.check(folder, None).is_ok();
        let destination = is_open.then(|| PathDestination::of(folder));
        let links = destination.as_ref().and_then(PathDestination::path).map_or_else(|| Err(io::ErrorKind::Other.into()), |real| links_in(real, folder));
        for path in files.iter().filter(|path| links.as_ref().is_ok_and(|known| known.contains(path)) || links.is_err()) {
            self.destinations.insert(path, PathDestination::of(path));
        }
        if let Some(followed) = destination {
            self.destinations.insert(folder, followed);
        }
    }

    /// Returns where the file at `path` leads, or its folder when it is no link. It is `None` when nobody looked.
    fn of_file(&self, path: &Path) -> Option<&PathDestination> {
        self.destinations.get(path).or_else(|| self.destinations.get(path.parent()?))
    }

    /// Returns where the nearest place at or above `path` leads that was followed.
    fn nearest(&self, path: &Path) -> Option<&PathDestination> {
        path.ancestors().find_map(|place| self.destinations.get(place))
    }

    /// Returns whether `other` holds the same. This takes a while for thousands of folders.
    pub(crate) fn is_same_as(&self, other: &Self) -> bool {
        self.destinations.len() == other.destinations.len() && self.destinations.paths().all(|path| self.destinations.get(path) == other.destinations.get(path))
    }
}

/// What was found out about the files of one comparison for those who ask about them.
#[derive(Debug, Default)]
pub(crate) struct FollowedFiles {
    /// What was found for everybody, once somebody looked.
    of_all: Option<Arc<FollowedPlaces>>,
    /// What was found for each agent that has asked, by its own look; `None` while that is under way.
    of_agents: HashMap<CommandOrigin, Option<Arc<FollowedPlaces>>>,
    /// How many of the files that are open to an agent a filter leaves, by the last look of that agent.
    counts: HashMap<CommandOrigin, (ChangesFilter, usize)>,
}

impl FollowedFiles {
    /// Notes that a look for `asker` begins: until it has ended, that one is told nothing. Those for whom `has_ended` holds are forgotten.
    pub(crate) fn begin(&mut self, asker: CommandOrigin, has_ended: impl Fn(CommandOrigin) -> bool) {
        self.of_agents.retain(|known, _| !has_ended(*known));
        self.counts.retain(|known, _| *known != asker && !has_ended(*known));
        self.of_agents.insert(asker, None);
    }

    /// Keeps what a look has found for `asker`, or for everybody when an agent is none.
    pub(crate) fn keep(&mut self, asker: CommandOrigin, places: Arc<FollowedPlaces>) {
        match asker {
            CommandOrigin::Agent(_) => {
                self.of_agents.insert(asker, Some(places));
            }
            CommandOrigin::User | CommandOrigin::Rustide => self.of_all = Some(places),
        }
    }

    /// Keeps that `filter` leaves `count` of the files that are open to `asker`.
    pub(crate) fn keep_count(&mut self, asker: CommandOrigin, filter: ChangesFilter, count: usize) {
        self.counts.insert(asker, (filter, count));
    }

    /// Returns how many of the files that are open to `asker` are left by `filter`, when its last look has counted them. It is never told what was counted
    /// for others, because that would tell of files that are closed to it (COMPARE-105).
    pub(crate) fn count_for(&self, asker: CommandOrigin, filter: &ChangesFilter) -> Option<usize> {
        self.counts.get(&asker).filter(|(counted, _)| counted == filter).map(|(_, count)| *count)
    }

    /// Returns what is known for `asker` now.
    pub(crate) fn known_to(&self, asker: CommandOrigin) -> Option<&Arc<FollowedPlaces>> {
        self.of_agents.get(&asker).map_or(self.of_all.as_ref(), Option::as_ref)
    }
}

/// The one who asks about files, with what is known for them.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Asker<'tab> {
    /// Which files they may use.
    pub(crate) access: &'tab FileAccess,
    /// Where the paths of the files lead, if somebody looked.
    pub(crate) places: Option<&'tab FollowedPlaces>,
}

impl Asker<'_> {
    /// Checks whether they may be told of `file` in the repository at `top_folder` and use it, by both its paths (COMPARE-105).
    ///
    /// # Errors
    ///
    /// Returns the sentence that the agent gets.
    pub(crate) fn check_file(&self, top_folder: &Path, file: &CommitFile) -> Result<(), String> {
        [file.old_path.as_ref(), Some(&file.path)].into_iter().flatten().try_for_each(|path| match absolute_os_path(top_folder, path) {
            Some(named) => self.check_told(&named),
            None if self.access.is_unrestricted() => Ok(()),
            None => Err(NO_SUCH_NAME.to_owned()),
        })
    }

    /// Returns how many of `files` in the repository at `top_folder` are open to them and left by `filter`. For thousands of files this takes a while.
    pub(crate) fn count_left(&self, top_folder: &Path, files: &[CommitFile], filter: &ChangesFilter) -> usize {
        files.iter().filter(|file| filter.matches(&file.path) && self.check_file(top_folder, file).is_ok()).count()
    }

    /// Checks whether they may be told of the file at `path`. While nobody knows where it leads, it is closed to an agent.
    ///
    /// # Errors
    ///
    /// Returns the sentence that the agent gets.
    pub(crate) fn check_told(&self, path: &Path) -> Result<(), String> {
        self.access.check_told_file(path, self.places.and_then(|places| places.of_file(path)))
    }

    /// Checks whether they may be told of `path` in the repository at `top_folder`, which this computer cannot have. No link can lie there, so where the
    /// deepest folder leads that it can have decides (GITLINK-045).
    ///
    /// # Errors
    ///
    /// Returns the sentence that the agent gets.
    pub(crate) fn check_told_unnameable(&self, top_folder: &Path, path: &RepositoryPath) -> Result<(), String> {
        let (named, folder) = unnameable_place(top_folder, path);
        self.access.check_told_file(&named, self.places.and_then(|places| places.destinations.get(&folder)))
    }

    /// Checks whether they may name `path`, as far as that is known without asking the disk. Whoever goes on follows the path first.
    ///
    /// # Errors
    ///
    /// Returns the sentence that the agent gets.
    pub(crate) fn check_named(&self, path: &Path) -> Result<(), String> {
        self.access.check(path, self.places.and_then(|places| places.nearest(path)))
    }
}

/// Returns where `path` would lie below `top_folder`, with replacement characters for what is no text, and the deepest folder of it whose name is one.
fn unnameable_place(top_folder: &Path, path: &RepositoryPath) -> (PathBuf, PathBuf) {
    let parts: Vec<&[u8]> = path.as_bytes().split(|byte| *byte == b'/').collect();
    let folders = parts.split_last().map_or(&[][..], |(_, above)| above);
    let folder = folders.iter().map_while(|part| str::from_utf8(part).ok()).fold(top_folder.to_path_buf(), |above, part| above.join(part));
    let named = parts.iter().fold(top_folder.to_path_buf(), |above, part| above.join(&*String::from_utf8_lossy(part)));
    (named, folder)
}

/// Returns the links in the folder at `real`, by their paths in `folder`, which leads there. A folder that is not there has none.
///
/// # Errors
///
/// Returns why the folder cannot be read.
fn links_in(real: &Path, folder: &Path) -> io::Result<PathSet> {
    let entries = match fs::read_dir(real) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(PathSet::default()),
        Err(error) => return Err(error),
    };
    let link = |entry: io::Result<fs::DirEntry>| {
        let known = entry?;
        Ok(known.file_type()?.is_symlink().then(|| folder.join(known.file_name())))
    };
    entries.map(link).filter_map(io::Result::transpose).collect()
}

#[cfg(test)]
#[path = "../tests/unit/compared_commits_access.rs"]
mod tests;
