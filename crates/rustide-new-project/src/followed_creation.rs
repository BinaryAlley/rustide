//! The [`FollowedCreation`] and [`KeptFiles`] types.

use std::{
    cmp::Reverse,
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

use rustide_host_protocol::{CreateProjectRequest, MessageFromHost, ProjectCreationPlannedNotification};
use rustide_platform::PathSet;
use rustide_user_interface::FileAccess;
use rustide_workspace::{FileFingerprint, ProjectCreationProgress, ProjectCreationRecord};

use crate::creation_ground::{CreationGround, is_there};

/// How many of the files that stayed are named (NEWPROJ-093).
const NAMED_COUNT: usize = 100;

/// A creation that a host was asked for: what it has said, what was there before, and what its files were when it was done. It knows what may be taken away
/// when the creation breaks off (NEWPROJ-095). Its functions can take a while, so they belong on a background thread.
#[derive(Debug)]
pub(crate) struct FollowedCreation {
    /// What the host has said.
    record: ProjectCreationRecord,
    /// What was there before.
    ground: CreationGround,
    /// What the files were once the host had said that it was done. Before that, whatever stands at a planned place is the creation's.
    marks: Option<HashMap<PathBuf, FileMark>>,
}

/// What a file was at one moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FileMark {
    /// When it was changed last, if the disk knows.
    modified: Option<SystemTime>,
    /// Its length and its content.
    content: FileFingerprint,
}

/// The files that were not taken away after a creation that broke off.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct KeptFiles {
    /// The first of them.
    pub paths: Vec<PathBuf>,
    /// How many there are.
    pub count: usize,
}

impl FollowedCreation {
    /// Begins to follow what a host says about `request`, before which `ground` was noted.
    pub(crate) const fn new(request: CreateProjectRequest, ground: CreationGround) -> Self {
        Self { record: ProjectCreationRecord::new(request), ground, marks: None }
    }

    /// Takes the next message of the host and returns what it means. A plan with a place where something was before breaks the creation off.
    pub(crate) fn take(&mut self, message: MessageFromHost) -> ProjectCreationProgress {
        let had_plan = self.record.plan().is_some();
        let progress = self.record.take(message);
        let taken = self.record.plan().filter(|_| !had_plan).and_then(|plan| self.ground.taken_place(plan));
        taken.map_or(progress, |place| ProjectCreationProgress::Broken {
            reason: format!("The language host planned a place where something was already: {place}"),
        })
    }

    /// Returns what the host has planned, if it was right.
    pub(crate) const fn plan(&self) -> Option<&ProjectCreationPlannedNotification> {
        self.record.plan()
    }

    /// Returns what was there before.
    pub(crate) const fn ground(&self) -> &CreationGround {
        &self.ground
    }

    /// Remembers what the planned files are now, when the host has just said that all of them are there. What is changed from now on is somebody else's.
    pub(crate) fn mark_files(&mut self) {
        let files = self.record.plan().map_or_default(|plan| plan.files.as_slice());
        self.marks = Some(files.iter().map(PathBuf::from).filter_map(|path| FileMark::of(&path).map(|mark| (path, mark))).collect());
    }

    /// Takes away what the creation has left, once the host has ended: the planned files that nobody has changed since and that no document with unsaved
    /// changes shows, which are in `unsaved`, and then the planned folders in which nothing else is. Nothing is taken away when a folder leads elsewhere than
    /// before, or when the one who has `access` may no longer use it. Returns what stayed.
    pub(crate) fn take_away(&self, unsaved: &PathSet, access: &FileAccess) -> KeptFiles {
        let Some(plan) = self.record.plan() else { return KeptFiles::default() };
        if !self.ground.is_unmoved() || !self.ground.is_usable(access) {
            return KeptFiles::default();
        }
        let mut places: HashMap<&Path, Option<PathBuf>> = HashMap::new();
        for path in plan.files.iter().map(Path::new).filter(|path| !self.ground.was_there(path) && !unsaved.contains(path)) {
            let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else { continue };
            let place = places.entry(parent).or_insert_with(|| self.ground.place_of(parent));
            if let Some(file) = place.as_ref().map(|folder| folder.join(name))
                && self.is_own(path, &file)
                && let Err(error) = fs::remove_file(&file)
            {
                tracing::warn!(?path, %error, "a file of a creation that broke off could not be taken away");
            }
        }
        self.take_folders_away(plan);
        KeptFiles::of(plan.files.iter().map(PathBuf::from).filter(|path| !self.ground.was_there(path) && is_there(path)))
    }

    /// Returns every planned file that is there, for a host that nobody could end.
    pub(crate) fn keep_all(&self) -> KeptFiles {
        let files = self.record.plan().map_or_default(|plan| plan.files.as_slice());
        KeptFiles::of(files.iter().map(PathBuf::from).filter(|path| !self.ground.was_there(path) && is_there(path)))
    }

    /// Returns whether the file at `place`, which was planned as `path`, is still the creation's.
    fn is_own(&self, path: &Path, place: &Path) -> bool {
        let is_plain_file = fs::symlink_metadata(place).is_ok_and(|metadata| metadata.is_file());
        is_plain_file && self.marks.as_ref().is_none_or(|marks| marks.get(path).is_some_and(|before| FileMark::of(place) == Some(*before)))
    }

    /// Takes away the folders of `plan` that were not there before and in which nothing is, the inner ones first. Links are never folders here.
    fn take_folders_away(&self, plan: &ProjectCreationPlannedNotification) {
        let mut folders: Vec<&Path> = plan.folders.iter().map(Path::new).filter(|folder| !self.ground.was_there(folder)).collect();
        folders.sort_by_key(|folder| Reverse(folder.components().count()));
        for folder in folders {
            let is_plain_folder = fs::symlink_metadata(folder).is_ok_and(|metadata| metadata.is_dir());
            if is_plain_folder
                && let Some(place) = self.ground.place_of(folder)
                && let Err(error) = fs::remove_dir(&place)
            {
                // The system removes only an empty folder.
                tracing::debug!(?folder, %error, "a folder of a creation that broke off stays");
            }
        }
    }
}

impl FileMark {
    /// Returns what the file at `path` is now, if it is a plain file that can be read.
    fn of(path: &Path) -> Option<Self> {
        let metadata = fs::symlink_metadata(path).ok().filter(fs::Metadata::is_file)?;
        Some(Self { modified: metadata.modified().ok(), content: FileFingerprint::of(&fs::read(path).ok()?) })
    }
}

impl KeptFiles {
    /// Returns `files` as those that stayed.
    fn of(files: impl Iterator<Item = PathBuf>) -> Self {
        let mut kept = Self::default();
        for path in files {
            kept.count = kept.count.saturating_add(1);
            if kept.paths.len() < NAMED_COUNT {
                kept.paths.push(path);
            }
        }
        kept
    }

    /// Returns the sentence that says how many files stayed, if any did.
    pub(crate) fn sentence(&self) -> Option<String> {
        match self.count {
            0 => None,
            1 => Some("1 file was not taken away again.".to_owned()),
            count => Some(format!("{count} files were not taken away again.")),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/followed_creation.rs"]
mod tests;
