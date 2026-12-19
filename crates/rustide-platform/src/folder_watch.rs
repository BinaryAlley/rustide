//! The [`FolderWatch`] type.

use std::{
    mem,
    path::{Path, PathBuf},
    sync::Arc,
};

use parking_lot::Mutex;

use crate::{
    FolderChangeReporter, FolderDepth, FolderWatchError, FolderWatchEvents,
    followed_folder::FollowedFolder,
    system_watcher::{SystemWatcher, check_system},
};

/// Reports what changes in folders, whichever program changes it.
///
/// The [`FolderWatchEvents`] that come with a watch say where to look:
///
/// - A reported path says that something may have changed there, not what. It begins with the folder as it was given to [`Self::watch`].
/// - A path can name a folder, such as a new one or one that was moved in. It is followed from then on, but what it already held is not reported, so whoever
///   gets the path has to look into it.
/// - Each path that waits to be read is there once. When more than [`Self::MAXIMUM_WAITING_PATHS`] would wait, or the operating system lost changes because too
///   many came at once, one [`ChangesLost`](crate::FolderWatchEvent::ChangesLost) replaces them all, and the watch goes on.
/// - Reading files is not reported.
/// - A file that [`write_whole_file`](crate::write_whole_file) writes is reported, and the temporary one beside it is not.
/// - When a followed folder itself is deleted, renamed or moved, its own path is reported and it is no longer followed. It can be followed again once it is
///   back. The same happens when a folder above it goes, as long as both are inside another followed folder. Elsewhere that is not noticed.
///
/// The folders are followed independently of each other, also when one lies inside another. Dropping the watch ends the events after what was still waiting.
///
/// Windows lets no program rename or move a folder while a watched one lies somewhere below it. So a folder inside one that is followed with its subfolders is
/// not watched a second time, and everything in a folder that is followed with its subfolders can be renamed, moved and deleted. The folders above the
/// outermost followed ones cannot be renamed or moved on Windows until [`Self::unwatch`] is called for those, also when those have gone themselves.
#[derive(Debug)]
pub struct FolderWatch {
    /// The folders in the order they were added. The watchers take out those that have gone.
    folders: Arc<Mutex<Vec<FollowedFolder>>>,
    /// What watches the folders. Each watcher serves at least one of them, or did until that folder went. One goes on as long as it serves any, also when the
    /// folder it was started for is no longer followed, so that no change is missed by passing the others on to a new watcher.
    watchers: Vec<SystemWatcher>,
    /// Where the changes are reported.
    reporter: FolderChangeReporter,
    /// Whether the operating system is asked to report changes in the folders.
    is_system_asked: bool,
}

impl FolderWatch {
    /// How many changed paths can wait to be read. When there are more, such as after switching to a very different branch, looking at everything once is no
    /// more work than looking at each of them.
    pub const MAXIMUM_WAITING_PATHS: usize = 10_000;

    /// Starts a watch that follows no folder yet, and returns it with its events.
    ///
    /// # Errors
    ///
    /// Returns [`FolderWatchError::CannotStart`] when the operating system offers no way to watch folders.
    pub fn start() -> Result<(Self, FolderWatchEvents), FolderWatchError> {
        check_system().map_err(|error| FolderWatchError::CannotStart { reason: error.to_string() })?;
        Ok(Self::new(true))
    }

    /// Creates a watch that gets its changes from the returned reporter instead of the operating system, for tests. Its folders need not exist.
    pub fn with_reporter() -> (Self, FolderWatchEvents, FolderChangeReporter) {
        let (watch, events) = Self::new(false);
        let reporter = watch.reporter.clone();
        (watch, events, reporter)
    }

    /// Follows `folder` as deep as `depth` says, from now on. A folder that is followed already gets the new depth.
    ///
    /// This can take a while for a large folder, so it MUST NOT be called on the user interface thread (AGENTS.md rule 24). When folders inside `folder` were
    /// followed before it, they change over to its watcher, and [`ChangesLost`](crate::FolderWatchEvent::ChangesLost) is reported in case something was missed
    /// meanwhile. Following the outer folder first avoids that.
    ///
    /// # Errors
    ///
    /// Returns [`FolderWatchError::NoFolder`] when there is no such folder, and [`FolderWatchError::CannotWatch`] when the operating system does not let it be
    /// watched. The folders that were followed before still are.
    pub fn watch(&mut self, folder: &Path, depth: FolderDepth) -> Result<(), FolderWatchError> {
        let real_path = if self.is_system_asked { self.watch_with_system(folder, depth)? } else { folder.to_owned() };
        let followed = FollowedFolder { path: folder.to_owned(), real_path, depth };
        let mut folders = self.folders.lock();
        match folders.iter_mut().find(|other| other.path == folder) {
            Some(existing) => *existing = followed,
            None => folders.push(followed),
        }
        drop(folders);
        // Nobody would have noticed that the folder went before it was in the list.
        if self.is_system_asked && !folder.is_dir() {
            self.unwatch(folder);
            return Err(FolderWatchError::NoFolder { path: folder.to_owned() });
        }
        Ok(())
    }

    /// Stops following `folder`. Nothing happens when it is not followed.
    pub fn unwatch(&mut self, folder: &Path) {
        self.folders.lock().retain(|followed| followed.path != folder);
        self.end_unused_watchers();
    }

    /// Returns the followed folders in the order they were added, each with how deep it is followed.
    pub fn folders(&self) -> Vec<(PathBuf, FolderDepth)> {
        self.folders.lock().iter().map(|followed| (followed.path.clone(), followed.depth)).collect()
    }

    /// Creates a watch that follows nothing, and its events.
    fn new(is_system_asked: bool) -> (Self, FolderWatchEvents) {
        let (reporter, events) = FolderChangeReporter::new(Self::MAXIMUM_WAITING_PATHS);
        (Self { folders: Arc::default(), watchers: Vec::new(), reporter, is_system_asked }, events)
    }

    /// Makes sure that a watcher serves `folder` as deep as `depth` says, and returns the folder's real path.
    fn watch_with_system(&mut self, folder: &Path, depth: FolderDepth) -> Result<PathBuf, FolderWatchError> {
        if !folder.is_dir() {
            return Err(FolderWatchError::NoFolder { path: folder.to_owned() });
        }
        let cannot_watch = |error: notify::Error| FolderWatchError::CannotWatch { path: folder.to_owned(), reason: error.to_string() };
        // Some systems report the real path whatever they were asked for, and only real paths show which folder lies inside another.
        let real_path = folder.canonicalize().map_err(|error| cannot_watch(error.into()))?;
        // A watcher whose folder has gone reports nothing about a new folder at the same place.
        self.end_unused_watchers();
        if self.watchers.iter().any(|watcher| watcher.serves(&real_path, depth)) {
            return Ok(real_path);
        }
        let watcher = SystemWatcher::start(real_path.clone(), depth, Arc::clone(&self.folders), self.reporter.clone()).map_err(cannot_watch)?;
        if depth == FolderDepth::WithSubfolders && self.end_watchers(|other| other.is_below(&real_path)) {
            self.reporter.changes_lost();
        }
        self.watchers.push(watcher);
        Ok(real_path)
    }

    /// Ends the watchers that serve none of the followed folders.
    fn end_unused_watchers(&mut self) {
        let served: Vec<(PathBuf, FolderDepth)> = self.folders.lock().iter().map(|followed| (followed.real_path.clone(), followed.depth)).collect();
        self.end_watchers(|watcher| !served.iter().any(|(real_path, depth)| watcher.serves(real_path, *depth)));
    }

    /// Ends the watchers for which `should_end` holds, and returns whether there were any.
    fn end_watchers(&mut self, should_end: impl Fn(&SystemWatcher) -> bool) -> bool {
        let (ended, remaining): (Vec<_>, Vec<_>) = mem::take(&mut self.watchers).into_iter().partition(should_end);
        self.watchers = remaining;
        let folders = self.folders.lock();
        ended.iter().for_each(SystemWatcher::retire);
        drop(folders);
        !ended.is_empty()
    }
}

impl Drop for FolderWatch {
    fn drop(&mut self) {
        self.end_watchers(|_| true);
        self.reporter.close();
    }
}
