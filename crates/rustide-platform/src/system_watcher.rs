//! The [`SystemWatcher`] type.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use notify::{
    Config, EventHandler, EventKind, EventKindMask, RecommendedWatcher, RecursiveMode, Watcher as _,
    event::{ModifyKind, RenameMode},
};
use parking_lot::Mutex;

use crate::{FolderChangeReporter, FolderDepth, followed_folder::FollowedFolder, temporary_file::is_temporary_file};

/// Keeps the operating system reporting the changes in a folder, for every followed folder that it contains.
#[derive(Debug)]
pub(crate) struct SystemWatcher {
    /// The folder as the operating system names it.
    real_path: PathBuf,
    /// How deep it is watched.
    depth: FolderDepth,
    /// Whether the changes still count, shared with [`FolderChanges`]. It is only used while the list of the followed folders is locked.
    is_in_use: Arc<AtomicBool>,
    /// The watcher itself, which works until it is dropped.
    _watcher: RecommendedWatcher,
}

impl SystemWatcher {
    /// Makes the operating system report what changes in the folder `real_path`, as deep as `depth` says, to `reporter`, as far as it is in one of `folders`.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when it does not let the folder be watched.
    pub(crate) fn start(
        real_path: PathBuf,
        depth: FolderDepth,
        folders: Arc<Mutex<Vec<FollowedFolder>>>,
        reporter: FolderChangeReporter,
    ) -> notify::Result<Self> {
        let is_in_use = Arc::new(AtomicBool::new(true));
        let changes = FolderChanges { real_path: real_path.clone(), is_in_use: Arc::clone(&is_in_use), folders, reporter };
        let watcher = start_watcher(changes, &real_path, depth)?;
        Ok(Self { real_path, depth, is_in_use, _watcher: watcher })
    }

    /// Returns whether the changes in the folder `real_path`, as deep as `depth` says, are all reported by this watcher.
    pub(crate) fn serves(&self, real_path: &Path, depth: FolderDepth) -> bool {
        match self.depth {
            FolderDepth::FolderOnly => self.real_path == real_path && depth == FolderDepth::FolderOnly,
            FolderDepth::WithSubfolders => real_path.starts_with(&self.real_path),
        }
    }

    /// Returns whether this watches a folder somewhere below `real_path`.
    pub(crate) fn is_below(&self, real_path: &Path) -> bool {
        self.real_path != real_path && self.real_path.starts_with(real_path)
    }

    /// Makes what still arrives while the watcher ends count no longer. The caller has the list of the followed folders locked, and drops the watcher only
    /// after that, because ending it can wait for a change that is just being handled.
    pub(crate) fn retire(&self) {
        self.is_in_use.store(false, Ordering::Relaxed);
    }
}

/// Finds out whether the operating system lets folders be watched at all.
///
/// # Errors
///
/// Returns the error of the operating system when it does not.
pub(crate) fn check_system() -> notify::Result<()> {
    RecommendedWatcher::new(|_: notify::Result<notify::Event>| {}, configuration()).map(drop)
}

/// Passes what the operating system reports on to the reader of the events.
#[derive(Debug)]
struct FolderChanges {
    /// The watched folder as the operating system names it.
    real_path: PathBuf,
    /// Whether the changes still count, shared with [`SystemWatcher`].
    is_in_use: Arc<AtomicBool>,
    /// The followed folders. One that has gone is taken out.
    folders: Arc<Mutex<Vec<FollowedFolder>>>,
    /// Where the changes go.
    reporter: FolderChangeReporter,
}

impl EventHandler for FolderChanges {
    fn handle_event(&mut self, result: notify::Result<notify::Event>) {
        let mut folders = self.folders.lock();
        if !self.is_in_use.load(Ordering::Relaxed) {
            return;
        }
        match result {
            Ok(event) if event.need_rescan() => self.reporter.changes_lost(),
            Ok(event) => {
                let paths = event.paths.iter().flat_map(|path| reported_paths(&mut folders, path, event.kind));
                self.reporter.changed(paths);
            }
            Err(error) => {
                tracing::warn!(folder = %self.real_path.display(), %error, "changes in a folder may have been missed");
                // An error that names the folder itself is the last thing that is heard of it.
                if error.paths.contains(&self.real_path) {
                    folders.retain(|followed| !followed.real_path.starts_with(&self.real_path));
                }
                self.reporter.changes_lost();
            }
        }
    }
}

/// Makes the operating system report what changes in the folder `real_path`, as deep as `depth` says, to `handler`.
fn start_watcher(handler: impl EventHandler, real_path: &Path, depth: FolderDepth) -> notify::Result<RecommendedWatcher> {
    let mut watcher = RecommendedWatcher::new(handler, configuration())?;
    // Windows reports that the folder itself was renamed or moved only to whoever watches the folder around it.
    if cfg!(windows)
        && let Some(parent) = real_path.parent()
        && let Err(error) = watcher.watch(parent, RecursiveMode::NonRecursive)
    {
        tracing::warn!(folder = %real_path.display(), %error, "cannot watch the parent of a folder, so renaming the folder may go unnoticed");
    }
    let mode = match depth {
        FolderDepth::FolderOnly => RecursiveMode::NonRecursive,
        FolderDepth::WithSubfolders => RecursiveMode::Recursive,
    };
    watcher.watch(real_path, mode)?;
    Ok(watcher)
}

/// Returns what the operating system is asked for: everything but opening and reading files, which would be reported without end on Linux. Closing a file that
/// was open for writing is asked for, because there it is the only sign of a change that a program made through mapped memory.
fn configuration() -> Config {
    Config::default().with_event_kinds(EventKindMask::CORE | EventKindMask::ACCESS_CLOSE).with_follow_symlinks(false)
}

/// Returns the paths to report for an event of the kind `kind` at `real_path`, one for each of `folders` that it concerns. Folders that have gone with what was
/// there are reported by their own path and taken out of `folders`. The files that Rustide itself needs for a moment while it saves are reported to nobody, and
/// neither is a folder that only something in it has changed.
fn reported_paths(folders: &mut Vec<FollowedFolder>, real_path: &Path, kind: EventKind) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if is_temporary_file(real_path) || is_touched_folder(real_path, kind) {
        return paths;
    }
    folders.retain(|followed| {
        let has_gone = is_departure(kind) && followed.real_path.starts_with(real_path);
        paths.extend(if has_gone { Some(followed.path.clone()) } else { followed.reported_path(real_path) });
        !has_gone
    });
    paths
}

/// Returns whether an event of the kind `kind` only says that the times or attributes of the folder at `path` are others. Windows reports that when something
/// in the folder has changed, which it reports too, and sometimes when the folder was only read. It would look like a folder that has just come.
fn is_touched_folder(path: &Path, kind: EventKind) -> bool {
    matches!(kind, EventKind::Modify(ModifyKind::Any | ModifyKind::Data(_) | ModifyKind::Metadata(_) | ModifyKind::Other))
        && fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_dir())
}

/// Returns whether an event of the kind `kind` says that what its path named is no longer there.
const fn is_departure(kind: EventKind) -> bool {
    matches!(kind, EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(RenameMode::From | RenameMode::Any)))
}

#[cfg(test)]
#[path = "../tests/unit/system_watcher.rs"]
mod tests;
