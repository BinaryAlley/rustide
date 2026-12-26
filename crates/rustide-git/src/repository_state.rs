//! The [`RepositoryState`] type.

use std::{collections::BTreeSet, path::PathBuf, sync::Arc};

use rustide_platform::{FolderWatchEvent, normalize_lexically, path_from_bytes};
use rustide_user_interface::StatePart;
use serde_json::{Value, json};

use crate::{
    ChangeKind, ChangeSection, ChangedFile, GitMessage, OngoingOperation, OngoingOperationKind, RepositoryPath, RepositoryReading, RepositorySnapshot,
    changed_file::{conflict_text, letter_of},
    changes_model::ChangeTrees,
    solution_explorer_status::SolutionExplorerStatus,
};

/// What is known about the repository of the open solution, with everything that takes long to find out from it (GITBASE-020).
#[derive(Debug)]
pub(crate) enum RepositoryState {
    /// No solution is open.
    NoSolution,
    /// The repository is read for the first time.
    Reading,
    /// The repository was not read yet, and Rustide waits for a person before it does (GITBASE-103).
    NotRead,
    /// The repository was read.
    Read {
        /// What was found.
        reading: RepositoryReading,
        /// How many files have changed, when the repository can be read.
        counts: Option<FileCounts>,
        /// The changed files as the trees of the Git Changes window, built from the snapshot away from the user interface thread (GITCHANGES-045).
        trees: Option<Arc<ChangeTrees>>,
        /// The absolute paths of the changed files, once each, built from the snapshot away from the user interface thread (GITLINK-024).
        changed_paths: Arc<[PathBuf]>,
        /// What the Solution Explorer provider answers about paths, built from the snapshot away from the user interface thread (GITLINK-020, GITLINK-025).
        solution_explorer_status: Option<Arc<SolutionExplorerStatus>>,
    },
}

/// How many files have changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FileCounts {
    /// The files in conflict.
    pub(crate) unmerged: usize,
    /// The staged files.
    pub(crate) staged: usize,
    /// The files with changes that are not staged.
    pub(crate) changes: usize,
    /// The files with changes that are not staged, without new ones.
    pub(crate) changes_to_known_files: usize,
    /// The files in any of the sections, each counted once (GITBAR-002).
    pub(crate) changed_files: usize,
}

impl RepositoryState {
    /// Returns the state after a read that found `reading`, or that ended before it had finished, or `None` when that is the same as this one. The work grows
    /// with the number of changed files.
    pub(crate) fn after_read(&self, reading: Option<RepositoryReading>) -> Option<Self> {
        let found = match (reading, self) {
            (Some(reading), _) => reading,
            (None, Self::Reading | Self::NotRead) => {
                RepositoryReading::Unreadable { message: GitMessage::from_output(b"Reading the repository ended before it had finished.") }
            }
            (None, Self::NoSolution | Self::Read { .. }) => return None,
        };
        if matches!(self, Self::Read { reading: known, .. } if *known == found) {
            return None;
        }
        let counts = found.snapshot().map(|snapshot| FileCounts::new(&snapshot.files));
        let trees = found.snapshot().map(|snapshot| Arc::new(ChangeTrees::new(snapshot)));
        let changed_paths = found.snapshot().map_or_else(|| Arc::from([]), changed_file_paths);
        let solution_explorer_status = found.snapshot().map(|snapshot| Arc::new(SolutionExplorerStatus::new(snapshot)));
        Some(Self::Read { reading: found, counts, trees, changed_paths, solution_explorer_status })
    }

    /// Returns whether a change on disk can change this state. Where no repository was found, only the user makes Rustide look again (GITBASE-005).
    pub(crate) const fn can_change(&self) -> bool {
        match self {
            Self::Reading | Self::NotRead | Self::Read { reading: RepositoryReading::Ready(_) | RepositoryReading::Unreadable { .. }, .. } => true,
            Self::NoSolution
            | Self::Read { reading: RepositoryReading::NoRepository | RepositoryReading::GitNotFound | RepositoryReading::GitTooOld { .. }, .. } => false,
        }
    }

    /// Returns the folders whose changes matter, the outermost ones first, or `None` when those that are followed already stay: a repository that cannot be
    /// read right now may be readable after the next change.
    pub(crate) fn folders_to_follow(&self) -> Option<Vec<PathBuf>> {
        let Some(snapshot) = self.snapshot() else { return (!self.can_change()).then(Vec::new) };
        let mut folders = vec![snapshot.top_folder.clone()];
        folders.extend(snapshot.data_folders.iter().cloned());
        folders.sort_by_key(|folder| folder.components().count());
        Some(folders)
    }

    /// Returns whether what `event` reports can change this state. It looks at the disk and can take a while when a lot has changed.
    pub(crate) fn is_changed_by(&self, event: &FolderWatchEvent) -> bool {
        self.can_change()
            && match event {
                FolderWatchEvent::ChangesLost => true,
                FolderWatchEvent::Changed { paths } => self.snapshot().is_none_or(|snapshot| paths.iter().any(|path| !snapshot.is_ignored(path))),
            }
    }

    /// Returns the repository, for something that is to be done in it.
    ///
    /// # Errors
    ///
    /// Returns why there is none that can be used, in a sentence (GITBASE-004).
    pub(crate) fn usable_snapshot(&self) -> Result<&RepositorySnapshot, String> {
        let problem = match self {
            Self::NoSolution => "No solution is open.".to_owned(),
            Self::Reading => "The repository is still being read.".to_owned(),
            Self::NotRead => "The repository has not been read yet. Refresh to read it.".to_owned(),
            Self::Read { reading, .. } => match reading {
                RepositoryReading::Ready(snapshot) => return Ok(snapshot),
                RepositoryReading::NoRepository => "The solution is not in a Git repository.".to_owned(),
                RepositoryReading::GitNotFound => "Git was not found on this computer.".to_owned(),
                RepositoryReading::GitTooOld { installed, needed } => format!("Rustide needs Git {needed} or later. This computer has {installed}."),
                RepositoryReading::Unreadable { message } => format!("The repository could not be read. {}", message.reason()),
            },
        };
        Err(problem)
    }

    /// Returns the state `git.repository` (GITBASE-081), where `number` is the number of this state.
    pub(crate) fn to_repository_json(&self, number: u64, is_reading: bool) -> Value {
        let (installed, needed, problem) = match self.reading() {
            Some(RepositoryReading::GitTooOld { installed, needed }) => (Some(installed.to_string()), Some(needed.to_string()), None),
            Some(RepositoryReading::Unreadable { message }) => (None, None, Some(message.as_str())),
            Some(RepositoryReading::Ready(_) | RepositoryReading::NoRepository | RepositoryReading::GitNotFound) | None => (None, None, None),
        };
        let snapshot = self.snapshot();
        let counts = self.counts();
        let commit_counts = snapshot.and_then(|ready| ready.commit_counts);
        json!({
            "status": self.status(),
            "problem": problem,
            "installedVersion": installed,
            "neededVersion": needed,
            "name": snapshot.map(RepositorySnapshot::name),
            "topFolder": snapshot.map(|ready| ready.top_folder.to_string_lossy()),
            "branch": snapshot.map(|ready| &ready.branch),
            "commit": snapshot.map(|ready| &ready.commit),
            "followedBranch": snapshot
                .and_then(|ready| ready.followed_branch.as_ref())
                .map(|followed| json!({ "name": followed.name, "isGone": followed.is_gone })),
            "outgoingCount": commit_counts.map(|commits| commits.outgoing),
            "incomingCount": commit_counts.map(|commits| commits.incoming),
            "ongoingOperation": snapshot
                .and_then(|ready| ready.ongoing_operation.as_ref())
                .map(|operation| operation_json(operation, counts.is_some_and(|files| files.unmerged > 0))),
            "fileCounts": counts.map(|files| json!({ "unmerged": files.unmerged, "staged": files.staged, "changes": files.changes })),
            "changedFileCount": counts.map(|files| files.changed_files),
            "isReading": is_reading,
            "stateNumber": number,
        })
    }

    /// Returns the part `part` of the state `git.changed-files` (GITCHANGES-092), where `number` is the number of this state.
    pub(crate) fn to_files_json(&self, number: u64, part: StatePart) -> Value {
        let files = self.snapshot().map_or(&[][..], |snapshot| &snapshot.files);
        json!({
            "stateNumber": number,
            "fileCount": files.len(),
            "firstFile": part.start(),
            "files": part.read_items(files.iter().skip(part.start()).map(file_json)),
        })
    }

    /// Returns the word for what is known.
    const fn status(&self) -> &'static str {
        match self {
            Self::NoSolution => "no-solution",
            Self::Reading => "reading",
            Self::NotRead => "not-read",
            Self::Read { reading, .. } => match reading {
                RepositoryReading::Ready(_) => "ready",
                RepositoryReading::NoRepository => "no-repository",
                RepositoryReading::GitNotFound => "git-not-found",
                RepositoryReading::GitTooOld { .. } => "git-too-old",
                RepositoryReading::Unreadable { .. } => "unreadable",
            },
        }
    }

    /// Returns what the last read found, if there was one.
    pub(crate) const fn reading(&self) -> Option<&RepositoryReading> {
        match self {
            Self::Read { reading, .. } => Some(reading),
            Self::NoSolution | Self::Reading | Self::NotRead => None,
        }
    }

    /// Returns whether there is a repository that can be read (GITBASE-004).
    pub(crate) fn has_usable_repository(&self) -> bool {
        self.snapshot().is_some()
    }

    /// Returns whether committing commits what is staged: something is staged, or a merge waits for its commit, which finishes it
    /// even when nothing is staged (GITCONFLICT-025).
    pub(crate) fn should_commit_staged(&self) -> bool {
        let has_staged = self.counts().is_some_and(|counts| counts.staged > 0);
        let is_merging =
            self.snapshot().and_then(|snapshot| snapshot.ongoing_operation.as_ref()).is_some_and(|operation| operation.kind == OngoingOperationKind::Merge);
        has_staged || is_merging
    }

    /// Returns whether the solution is open and lies in no Git repository (GITBASE-004).
    pub(crate) fn is_in_no_repository(&self) -> bool {
        matches!(self, Self::Read { reading: RepositoryReading::NoRepository, .. })
    }

    /// Returns the repository, when it is there and can be read.
    pub(crate) fn snapshot(&self) -> Option<&RepositorySnapshot> {
        self.reading()?.snapshot()
    }

    /// Returns the trees of the changed files, built from the snapshot, when the repository was read.
    pub(crate) fn trees(&self) -> Option<&Arc<ChangeTrees>> {
        match self {
            Self::Read { trees, .. } => trees.as_ref(),
            Self::NoSolution | Self::Reading | Self::NotRead => None,
        }
    }

    /// Returns the absolute paths of the files with changes, once each, when the repository was read, or `None` while there is no state to show
    /// (GITLINK-024).
    pub(crate) fn changed_paths(&self) -> Option<Arc<[PathBuf]>> {
        match self {
            Self::Read { reading: RepositoryReading::Ready(_), changed_paths, .. } => Some(Arc::clone(changed_paths)),
            Self::NoSolution | Self::Reading | Self::NotRead | Self::Read { .. } => None,
        }
    }

    /// Returns what the Solution Explorer provider answers about paths, when the repository was read (GITLINK-020, GITLINK-025).
    pub(crate) fn solution_explorer_status(&self) -> Option<&SolutionExplorerStatus> {
        match self {
            Self::Read { solution_explorer_status, .. } => solution_explorer_status.as_deref(),
            Self::NoSolution | Self::Reading | Self::NotRead => None,
        }
    }

    /// Returns how many files have changed, when the repository is there and can be read.
    pub(crate) const fn counts(&self) -> Option<FileCounts> {
        match self {
            Self::Read { counts, .. } => *counts,
            Self::NoSolution | Self::Reading | Self::NotRead => None,
        }
    }
}

impl FileCounts {
    /// Counts `files`, which are sorted by path.
    fn new(files: &[ChangedFile]) -> Self {
        let count_in = |section| files.iter().filter(|file| file.section == section).count();
        Self {
            unmerged: count_in(ChangeSection::Unmerged),
            staged: count_in(ChangeSection::Staged),
            changes: count_in(ChangeSection::Changes),
            changes_to_known_files: files.iter().filter(|file| file.section == ChangeSection::Changes && file.kind != ChangeKind::Added).count(),
            changed_files: files.chunk_by(|one, next| one.path == next.path).count(),
        }
    }
}

/// Returns `operation`, with whether files are in conflict, as automation shows it (GITCONFLICT-050).
fn operation_json(operation: &OngoingOperation, has_conflicts: bool) -> Value {
    let kind = match operation.kind {
        OngoingOperationKind::Merge => "merge",
        OngoingOperationKind::Rebase => "rebase",
        OngoingOperationKind::CherryPick => "cherry-pick",
        OngoingOperationKind::Revert => "revert",
    };
    json!({
        "kind": kind,
        "step": operation.step.map(|step| step.number),
        "stepCount": operation.step.map(|step| step.count),
        "hasConflicts": has_conflicts,
        "current": operation.current,
        "incoming": operation.incoming,
    })
}

/// Returns `file` as automation shows it.
fn file_json(file: &ChangedFile) -> Value {
    let letter = letter_of(file.kind);
    let conflict = match file.kind {
        ChangeKind::InConflict(conflict) => Some(conflict_text(conflict)),
        ChangeKind::Modified | ChangeKind::Added | ChangeKind::Deleted | ChangeKind::Renamed | ChangeKind::Copied => None,
    };
    let section = match file.section {
        ChangeSection::Unmerged => "unmerged",
        ChangeSection::Staged => "staged",
        ChangeSection::Changes => "changes",
    };
    let old_path = file.old_path.as_ref().map(RepositoryPath::to_text);
    json!({ "path": file.path.to_text(), "section": section, "letter": letter, "oldPath": old_path, "conflict": conflict })
}

/// Returns the absolute paths of the files with changes in `snapshot`, once each, sorted.
fn changed_file_paths(snapshot: &RepositorySnapshot) -> Arc<[PathBuf]> {
    let mut paths: BTreeSet<PathBuf> = BTreeSet::new();
    for file in &snapshot.files {
        if let Some(relative) = path_from_bytes(file.path.as_bytes()) {
            paths.insert(normalize_lexically(&snapshot.top_folder.join(relative)));
        }
    }
    paths.into_iter().collect()
}
