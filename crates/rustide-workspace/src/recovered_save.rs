//! The [`RecoveredSave`] type.

use std::{
    cmp::Reverse,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use rustide_platform::{PathDestination, SaveRecovery, SavesFolder, UnfinishedSave};

use crate::SolutionSaves;

/// How often a save that is running is looked at again before it counts as one that does not end, and how long after each other. Together that is ten seconds.
pub(crate) const FURTHER_LOOKS: (usize, Duration) = (100, Duration::from_millis(100));

/// What became of a save that was cut off and was found again (FILECMD-042).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveredSave {
    /// The file that was being saved.
    pub target: PathBuf,
    /// The temporary file with the new text, which is gone once the save is finished.
    pub temporary_path: PathBuf,
    /// What became of the save.
    pub recovery: SaveRecovery,
}

impl RecoveredSave {
    /// Finishes the saves of the file at `path` that were cut off, the newest first, and returns what became of each. Whoever reads the file afterwards gets
    /// the new text. The temporary files can be beside the file and in the nearest folder for them above it, whether or not a solution is open (FILECMD-044).
    ///
    /// When the file is missing while somebody is just saving it, this waits for that. It blocks, so it belongs on a background thread.
    pub fn of_file(path: &Path) -> Vec<Self> {
        let (count, pause) = FURTHER_LOOKS;
        let mut recovered = Vec::new();
        for _ in 0..count {
            let saves: Vec<Self> = saves_of(path).iter().map(Self::of).collect();
            let is_running = saves.iter().any(|save| save.recovery == SaveRecovery::StillRunning);
            for save in saves.into_iter().filter(|save| !matches!(save.recovery, SaveRecovery::StillRunning | SaveRecovery::Gone)) {
                if !recovered.contains(&save) {
                    recovered.push(save);
                }
            }
            if !is_running || path.exists() {
                break;
            }
            thread::park_timeout(pause);
        }
        recovered
    }

    /// Finishes `save` if that is possible, and returns what became of it.
    pub(crate) fn of(save: &UnfinishedSave) -> Self {
        Self { target: save.target().to_path_buf(), temporary_path: save.temporary_path().to_path_buf(), recovery: save.recover() }
    }
}

/// Returns the saves of the file at `path` that were cut off or are running, the newest first.
fn saves_of(path: &Path) -> Vec<UnfinishedSave> {
    let destination = PathDestination::of(path);
    let in_saves_folder = nearest_saves_folder(path, &destination).map_or_else(|| Ok(Vec::new()), |folder| UnfinishedSave::in_saves_folder(&folder));
    let is_of_file = |save: &UnfinishedSave| destination.path().is_some() && PathDestination::of(save.target()) == destination;
    let found = in_saves_folder.map(|saves| saves.into_iter().filter(is_of_file).collect::<Vec<_>>());
    let mut saves = Vec::new();
    for found_saves in [UnfinishedSave::of_file(path), found] {
        match found_saves {
            Ok(some) => saves.extend(some),
            Err(error) => tracing::warn!(%error, path = %path.display(), "nobody can tell whether a save of this file was cut off"),
        }
    }
    saves.sort_by_key(|save| Reverse(save.modified()));
    saves
}

/// Returns the nearest folder for temporary files above `path`, or else above `destination`, where that leads.
fn nearest_saves_folder(path: &Path, destination: &PathDestination) -> Option<SavesFolder> {
    let folders = [Some(path), destination.path()].into_iter().flatten().flat_map(|start| start.ancestors().skip(1));
    let mut named = folders.filter_map(|folder| SolutionSaves::in_folder(folder).folder().cloned());
    named.find(SavesFolder::is_usable)
}

#[cfg(test)]
#[path = "../tests/unit/recovered_save.rs"]
mod tests;
