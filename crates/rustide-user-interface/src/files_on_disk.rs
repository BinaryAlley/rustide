//! Changing files on disk, their texts and their names, in all of them or in none, for global actions and for changes of several files (UNDOREDO-052,
//! RENAME-032, RENAME-037).

use std::{
    collections::BTreeSet,
    future::ready,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

use gpui::BackgroundExecutor;
use parking_lot::Mutex;
use rustide_workspace::{FailureReason, FileChange, SolutionSaves, TextFileError};

use crate::{ChangedFile, FileRenameError, LeftFile, UndoDirection, file_rename::PlacedRename, writing_start::WritingStart};

/// How many files are written at the same time at most. Each waits for the disk most of the time.
const MAXIMUM_WRITER_COUNT: usize = 8;

/// How long Rustide waits before it tries again to rename or delete a file that another program uses.
pub(crate) const TIME_BETWEEN_TRIES: Duration = Duration::from_millis(100);

/// How often it tries again, so that it gives up after a second (FILEOP-181).
pub(crate) const FURTHER_TRY_COUNT: usize = 10;

/// A file on disk with what one or several actions did to it.
#[derive(Debug, Clone)]
pub(crate) struct FileOnDisk {
    /// The file, as the first of the actions knows it.
    pub(crate) file: ChangedFile,
    /// What each of them did, in the order in which they are gone through.
    pub(crate) changes: Vec<ChangedFile>,
}

/// Files on disk that are changed all or none. Whoever changes them holds them for that long ([`crate::FilesInChange`]).
///
/// Each file is replaced as a whole, and only while it holds the text that its change expects. So nothing is lost that another program has written, and when
/// this process ends in the middle, every file has either its earlier text or the new one. The names come after the texts, and never replace another file.
#[derive(Debug, Clone)]
pub(crate) struct FilesOnDisk {
    /// The files.
    pub(crate) files: Arc<[FileOnDisk]>,
    /// Which way their changes are gone through.
    pub(crate) direction: UndoDirection,
    /// The files that get another name once all texts are written, open or not, in this order.
    pub(crate) renames: Arc<[PlacedRename]>,
    /// How they are written.
    pub(crate) saves: SolutionSaves,
    /// Whether nobody wants it any more.
    pub(crate) is_given_up: Arc<AtomicBool>,
    /// Whether the first of them may still be changed. Whoever has to forbid that until a thread begins keeps a clone.
    pub(crate) start: WritingStart,
    /// Whether a name that another program is in the way of is tried again for a second (FILEOP-181).
    pub(crate) is_patient: bool,
    /// Whether the texts say the names, as the entries of a project file do. Then they stay when a name does that cannot be taken back (FILEOP-002).
    pub(crate) are_names_in_texts: bool,
}

/// Why files on disk were not changed.
#[derive(Debug)]
pub(crate) struct UnchangedFiles {
    /// What stopped it, or `None` when nobody wanted it any more, such as an agent that is gone.
    pub(crate) cause: Option<DiskProblem>,
    /// The files that were written before and could not be put back.
    pub(crate) left: Vec<LeftFile>,
}

/// What stopped a change of files on disk.
#[derive(Debug)]
pub(crate) enum DiskProblem {
    /// The file at the path could not be written.
    Text(PathBuf, TextFileError),
    /// A file could not get its name.
    Rename(FileRenameError),
    /// The agent that wanted it may not have it any more, for the reason given, and nothing had begun.
    Refused(String),
}

/// Files that several threads go through at the same time.
struct FileWork {
    /// The files and how they are written.
    on_disk: FilesOnDisk,
    /// The places among them of those to go through.
    places: Vec<usize>,
    /// Which way to go: that of the files, or the other one to put them back.
    now: UndoDirection,
    /// How many some thread has taken.
    taken_count: AtomicUsize,
    /// The places of the files that were written.
    written: Mutex<Vec<usize>>,
    /// The places of the files that could not be, with the reasons.
    failed: Mutex<Vec<(usize, TextFileError)>>,
}

impl FilesOnDisk {
    /// Goes through the changes of the files, several at the same time, and then gives those their names that get another one. When one cannot be written or
    /// renamed, or nobody wants it any more, everything is put back. The caller has just asked whether it may, but the threads that write can have to wait for
    /// their turn: with [`Self::start`] it can still be forbidden until the first of them begins. Whether the names can be given is best looked at before
    /// that ([`PlacedRename::check_all`]), so that nothing is written in vain.
    ///
    /// # Errors
    ///
    /// Returns what stopped it.
    pub(crate) async fn write(&self, executor: &BackgroundExecutor) -> Result<(), UnchangedFiles> {
        let (written, mut failed) = self.go_through((0..self.files.len()).collect(), self.direction, executor).await;
        if !failed.is_empty() || written.len() != self.files.len() {
            failed.sort_by_key(|(place, _)| *place);
            let left = self.put_back_at(written, executor).await;
            let cause = failed.into_iter().next().and_then(|(place, error)| Some(DiskProblem::Text(self.path_at(place)?, error)));
            return Err(UnchangedFiles { cause: cause.or_else(|| self.refused()), left });
        }
        let Err((renamed_count, cause)) = self.rename_all(executor).await else { return Ok(()) };
        let left = self.put_back_from(renamed_count, executor).await;
        Err(UnchangedFiles { cause: cause.or_else(|| self.refused()), left })
    }

    /// Returns that the start was forbidden with a reason, if so.
    fn refused(&self) -> Option<DiskProblem> {
        self.start.refusal().map(DiskProblem::Refused)
    }

    /// Puts all files back, which were written and renamed before. Returns those that cannot be, such as because another program has written them since.
    pub(crate) async fn put_back(&self, executor: &BackgroundExecutor) -> Vec<LeftFile> {
        self.put_back_from(self.renames.len(), executor).await
    }

    /// Returns the paths of the files, by which people know them, with the old and the new ones of those that get another name.
    pub(crate) fn paths(&self) -> Vec<PathBuf> {
        let written = self.files.iter().map(|file| file.file.path());
        let renamed = self.renames.iter().flat_map(|rename| [rename.names().old_path(), rename.names().new_path()]);
        let paths: BTreeSet<&Path> = written.chain(renamed).collect();
        paths.into_iter().map(Path::to_path_buf).collect()
    }

    /// Gives the files their new names, one after the other.
    ///
    /// # Errors
    ///
    /// Returns how many have theirs, and what stopped it, or `None` when nobody wanted it any more.
    async fn rename_all(&self, executor: &BackgroundExecutor) -> Result<(), (usize, Option<DiskProblem>)> {
        for (place, rename) in self.renames.iter().enumerate() {
            if self.is_given_up.load(Ordering::Relaxed) {
                return Err((place, None));
            }
            let made = self.make_name(rename.clone(), executor).await.ok_or((place, None))?;
            made.map_err(|error| (place, Some(DiskProblem::Rename(error))))?;
        }
        Ok(())
    }

    /// Makes `rename`, and tries it again for a second while another program is in the way, if that is wanted. Returns `None` when nothing was changed yet and
    /// somebody has forbidden to begin.
    ///
    /// # Errors
    ///
    /// Returns why the file has its old name still.
    async fn make_name(&self, rename: PlacedRename, executor: &BackgroundExecutor) -> Option<Result<(), FileRenameError>> {
        let further_try_count = if self.is_patient { FURTHER_TRY_COUNT } else { 0 };
        let make = || {
            let (wanted, start) = (rename.clone(), self.start.clone());
            executor.spawn(async move { start.try_begin().then(|| wanted.make()) })
        };
        let mut outcome = make().await;
        for _ in 0..further_try_count {
            let can_pass = matches!(&outcome, Some(Err(FileRenameError::Failed { reason: FailureReason::InUse | FailureReason::InUseOrNoPermission, .. })));
            if !can_pass {
                break;
            }
            executor.timer(TIME_BETWEEN_TRIES).await;
            outcome = make().await;
        }
        outcome
    }

    /// Gives the first `renamed_count` files their old names again, and then puts all texts back. A file that keeps its new name keeps its text too,
    /// and with [`Self::are_names_in_texts`] so do all files.
    async fn put_back_from(&self, renamed_count: usize, executor: &BackgroundExecutor) -> Vec<LeftFile> {
        let mut left = Vec::new();
        let mut kept_keys = Vec::new();
        for rename in self.renames.iter().take(renamed_count).rev() {
            if let Some(Err(error)) = self.make_name(rename.reversed(), executor).await {
                kept_keys.push(rename.old_key());
                left.push(LeftFile { path: rename.names().new_path().to_path_buf(), reason: format!("did not get its old name back, because {error}") });
            }
        }
        if self.are_names_in_texts && !left.is_empty() {
            return left;
        }
        let places = self.files.iter().enumerate().filter(|(_, file)| !kept_keys.contains(file.file.key())).map(|(place, _)| place).collect();
        left.extend(self.put_back_at(places, executor).await);
        left
    }

    /// Puts the files at `places` back, as [`Self::put_back`] does it.
    async fn put_back_at(&self, places: Vec<usize>, executor: &BackgroundExecutor) -> Vec<LeftFile> {
        let (_, mut failed) = self.go_through(places, self.direction.opposite(), executor).await;
        failed.sort_by_key(|(place, _)| *place);
        failed.into_iter().filter_map(|(place, error)| Some(LeftFile { path: self.path_at(place)?, reason: error.reason() })).collect()
    }

    /// Goes through the changes of the files at `places` as `now` says. Returns the places of those that were written, and of those that could not be. Going
    /// forward ends with the first of these; going back never does.
    async fn go_through(&self, places: Vec<usize>, now: UndoDirection, executor: &BackgroundExecutor) -> (Vec<usize>, Vec<(usize, TextFileError)>) {
        // Half of the processors stay free for typing and everything else.
        let writer_count = places.len().min(executor.num_cpus().div_euclid(2).clamp(1, MAXIMUM_WRITER_COUNT));
        let work =
            Arc::new(FileWork { on_disk: self.clone(), places, now, taken_count: AtomicUsize::new(0), written: Mutex::default(), failed: Mutex::default() });
        let writers: Vec<_> = (0..writer_count).map(|_| executor.spawn(Arc::clone(&work).write_files(executor.clone()))).collect();
        for writer in writers {
            writer.await;
        }
        let (written, failed) = (work.written.lock().split_off(0), work.failed.lock().split_off(0));
        (written, failed)
    }

    /// Returns the path of the file at `place`.
    fn path_at(&self, place: usize) -> Option<PathBuf> {
        self.files.get(place).map(|file| file.file.path().to_path_buf())
    }
}

impl FileWork {
    /// Writes one file after the other until there is none left or it is stopped.
    async fn write_files(self: Arc<Self>, executor: BackgroundExecutor) {
        while let Some((place, file)) = self.next_file() {
            match self.change(file) {
                Ok(()) => self.written.lock().push(place),
                Err(error) => self.failed.lock().push((place, error)),
            }
            // Waiting for a task that does nothing lets other work in the background have its turn.
            executor.spawn(ready(())).await;
        }
    }

    /// Returns the next file that nobody has taken yet, with its place, unless it is stopped.
    fn next_file(&self) -> Option<(usize, &FileOnDisk)> {
        let is_forward = self.now == self.on_disk.direction;
        if is_forward && (self.on_disk.is_given_up.load(Ordering::Relaxed) || !self.failed.lock().is_empty() || !self.on_disk.start.try_begin()) {
            return None;
        }
        let place = *self.places.get(self.taken_count.fetch_add(1, Ordering::Relaxed))?;
        self.on_disk.files.get(place).map(|file| (place, file))
    }

    /// Goes through the changes of `file`, which are in the order of the direction of the files, or the other way round to put it back.
    ///
    /// # Errors
    ///
    /// Returns why the file could not be written. Then it is as it was.
    fn change(&self, file: &FileOnDisk) -> Result<(), TextFileError> {
        let mut changes: Vec<FileChange<'_>> = file.changes.iter().map(|change| change.on_disk_change(self.now)).collect();
        if self.now != self.on_disk.direction {
            changes.reverse();
        }
        self.on_disk.saves.change(file.file.real_path(), &changes)
    }
}
