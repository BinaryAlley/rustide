//! Reading the three versions of a file in conflict and comparing them, in the background (MERGEEDITOR-002 to MERGEEDITOR-004, MERGEEDITOR-075).

use std::{
    path::PathBuf,
    sync::{Arc, atomic::AtomicBool},
};

use rustide_editor_view::MAXIMUM_COMPARED_BYTES;
use rustide_platform::PathDestination;
use rustide_text::{EncodingDetection, LineMerge, TextComparison, TextSnapshot, TextVersion, WhiteSpaceAtEnds};
use rustide_user_interface::FileAccess;
use rustide_workspace::{FileFingerprint, TextFile};

use crate::{
    ChangeKind, ChangeSection, CommittedVersion, ConflictKind, IndexStage, MergeResult, RepositoryPath, RepositoryReader, RepositorySnapshot,
    compare_commands::may_read, merge_run::read_ordinary_file, reading_guard::ReadingGuard,
};

/// Everything that reading the versions of a file needs.
pub(crate) struct MergeReading {
    /// What reads them.
    pub(crate) reader: Arc<dyn RepositoryReader>,
    /// What decides whether Git may read in the repository.
    pub(crate) guard: Arc<ReadingGuard>,
    /// The repository's top folder.
    pub(crate) top_folder: PathBuf,
    /// The path of the file in the repository.
    pub(crate) place: RepositoryPath,
    /// The file on disk.
    pub(crate) file: PathBuf,
    /// Where Git has the incoming and the current version.
    pub(crate) stages: [IndexStage; 2],
    /// How the encoding of the versions is found.
    pub(crate) detection: EncodingDetection,
    /// What whoever opens the merge editor may read.
    pub(crate) access: FileAccess,
}

/// What was read.
pub(crate) struct ReadMerge {
    /// The incoming version.
    pub(crate) incoming: TextFile,
    /// The current version.
    pub(crate) current: TextFile,
    /// The incoming version at the left compared with the current one at the right, for the changed words (MERGEEDITOR-023).
    pub(crate) comparison: TextComparison,
    /// The result before anything is decided.
    pub(crate) result: MergeResult,
    /// Its text.
    pub(crate) text: String,
    /// What the file on disk holds, or `None` when there is none.
    pub(crate) fingerprint: Option<FileFingerprint>,
    /// Where the path of the file leads.
    pub(crate) destination: PathDestination,
}

impl MergeReading {
    /// Reads the versions and compares them, until `is_stopped`. The file on disk is looked at first, so that a change while Git reads is noticed later
    /// (MERGEEDITOR-066).
    ///
    /// # Errors
    ///
    /// Returns the sentence that the tab shows in place of the texts.
    pub(crate) fn read(&self, is_stopped: &AtomicBool) -> Result<ReadMerge, String> {
        let destination = self.access.follow(&self.file)?;
        may_read(&self.guard, &self.top_folder)?;
        let bytes = read_ordinary_file(&self.file).map_err(|error| format!("{} cannot be merged here: {error}.", self.name()))?;
        let fingerprint = bytes.as_deref().map(FileFingerprint::of);
        let [incoming_stage, current_stage] = self.stages;
        let deleted = |side: &str| format!("The {side} side has deleted {}, so there is nothing to merge line by line.", self.name());
        let incoming = self.version(incoming_stage, "incoming")?.ok_or_else(|| deleted("incoming"))?;
        let current = self.version(current_stage, "current")?.ok_or_else(|| deleted("current"))?;
        let common = self.version(IndexStage::Common, "common")?;
        let snapshot = |file: &TextFile| TextSnapshot::new(&file.text, TextVersion::default());
        let closed = || "The merge editor was closed.".to_owned();
        let (left, right) = (snapshot(&incoming), snapshot(&current));
        let merge = LineMerge::try_new(common.as_ref().map(snapshot).as_ref(), &left, &right, is_stopped).ok_or_else(closed)?;
        let comparison = TextComparison::try_new(&left, &right, WhiteSpaceAtEnds::Counted, is_stopped).ok_or_else(closed)?;
        let (result, text) = MergeResult::new(Arc::new(merge));
        Ok(ReadMerge { incoming, current, comparison, result, text, fingerprint, destination })
    }

    /// Returns the version that Git has at `stage`, which is called `called`, or `None` when it has none.
    fn version(&self, stage: IndexStage, called: &str) -> Result<Option<TextFile>, String> {
        match self.reader.read_committed_version(&self.top_folder, stage.name(), &self.place, self.detection, MAXIMUM_COMPARED_BYTES) {
            CommittedVersion::Text { file, .. } => Ok(Some(file)),
            CommittedVersion::NotThere => Ok(None),
            CommittedVersion::NotText { .. } => Err(format!("The {called} version of {} is not text, so it cannot be merged here.", self.name())),
            CommittedVersion::TooLarge { .. } => Err(format!("The {called} version of {} is too large to be merged here.", self.name())),
            CommittedVersion::Unreadable { message } => Err(format!("Git cannot read the {called} version of {}: {}", self.name(), message.reason())),
        }
    }

    /// Returns what the file is called in a sentence.
    fn name(&self) -> String {
        self.place.to_shown_text()
    }
}

/// Returns whether the file at `place` is in conflict in `snapshot`.
pub(crate) fn is_in_conflict(snapshot: &RepositorySnapshot, place: &RepositoryPath) -> bool {
    snapshot.files.iter().any(|file| file.section == ChangeSection::Unmerged && file.path == *place)
}

/// Checks that both sides changed or added the file at `place` (MERGEEDITOR-004).
///
/// # Errors
///
/// Returns that it is not in conflict, or that a side has deleted it.
pub(crate) fn check_can_merge(snapshot: &RepositorySnapshot, place: &RepositoryPath) -> Result<(), String> {
    let name = place.to_shown_text();
    let found = snapshot.files.iter().find(|file| file.section == ChangeSection::Unmerged && file.path == *place);
    let Some(ChangeKind::InConflict(conflict)) = found.map(|file| &file.kind) else { return Err(format!("{name} is not in conflict.")) };
    match conflict {
        ConflictKind::BothModified | ConflictKind::BothAdded => Ok(()),
        ConflictKind::BothDeleted | ConflictKind::DeletedByIncoming | ConflictKind::DeletedByCurrent => {
            Err(format!("A side has deleted {name}, so there is nothing to merge line by line. Keep the file or delete it."))
        }
        ConflictKind::AddedByCurrent | ConflictKind::AddedByIncoming => {
            Err(format!("Only one side has {name}, so there is nothing to merge line by line. Keep the file or delete it."))
        }
    }
}
