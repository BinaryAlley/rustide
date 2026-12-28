//! Changing files that are not open, in all of them or in none, for global actions and for changes of several files (UNDOREDO-052, RENAME-032).

use std::{
    future::ready,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use gpui::BackgroundExecutor;
use parking_lot::Mutex;
use rustide_workspace::{FileChange, SolutionSaves, TextFileError};

use crate::{ChangedFile, LeftFile, UndoDirection};

/// How many files are written at the same time at most. Each waits for the disk most of the time.
const MAXIMUM_WRITER_COUNT: usize = 8;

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
/// this process ends in the middle, every file has either its earlier text or the new one.
#[derive(Debug, Clone)]
pub(crate) struct FilesOnDisk {
    /// The files.
    pub(crate) files: Arc<[FileOnDisk]>,
    /// Which way their changes are gone through.
    pub(crate) direction: UndoDirection,
    /// How they are written.
    pub(crate) saves: SolutionSaves,
    /// Whether nobody wants it any more.
    pub(crate) is_given_up: Arc<AtomicBool>,
}

/// Why files on disk were not changed.
#[derive(Debug)]
pub(crate) struct UnchangedFiles {
    /// The file that could not be written, and why, or `None` when nobody wanted it any more.
    pub(crate) cause: Option<(PathBuf, TextFileError)>,
    /// The files that were written before and could not be put back.
    pub(crate) left: Vec<LeftFile>,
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
    /// Goes through the changes of the files, several at the same time. When one cannot be written, or nobody wants it any more, those that were written are
    /// put back.
    ///
    /// # Errors
    ///
    /// Returns what stopped it.
    pub(crate) async fn write(&self, executor: &BackgroundExecutor) -> Result<(), UnchangedFiles> {
        let (written, mut failed) = self.go_through((0..self.files.len()).collect(), self.direction, executor).await;
        if failed.is_empty() && written.len() == self.files.len() {
            return Ok(());
        }
        failed.sort_by_key(|(place, _)| *place);
        let left = self.put_back_at(written, executor).await;
        let cause = failed.into_iter().next().and_then(|(place, error)| Some((self.path_at(place)?, error)));
        Err(UnchangedFiles { cause, left })
    }

    /// Puts all files back, which were written before. Returns those that cannot be, such as because another program has written them since.
    pub(crate) async fn put_back(&self, executor: &BackgroundExecutor) -> Vec<LeftFile> {
        self.put_back_at((0..self.files.len()).collect(), executor).await
    }

    /// Returns the paths of the files, by which people know them.
    pub(crate) fn paths(&self) -> Vec<PathBuf> {
        self.files.iter().map(|file| file.file.path().to_path_buf()).collect()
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
        if is_forward && (self.on_disk.is_given_up.load(Ordering::Relaxed) || !self.failed.lock().is_empty()) {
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
