//! The [`SnapshotStorage`], [`SnapshotStorageLimits`] and [`StoredSnapshot`] types.

#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt as _;
use std::{
    cell::Cell,
    ffi::OsStr,
    fs::{self, File},
    io::{self, ErrorKind, Read as _, Seek as _, SeekFrom, Write as _},
    path::{Path, PathBuf},
    process,
    sync::{
        Arc, Weak,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, SystemTime},
};

use parking_lot::Mutex;
use rustide_heap_snapshot::AnalysisProgress;

use crate::{
    KeptHeap, MemorySnapshotError, SnapshotFileError,
    left_copies::remove_if_there,
    memory_tools::FreeSpace,
    read_snapshot::read_snapshot,
    snapshot_description::{MAXIMUM_DESCRIPTION_LENGTH, SnapshotDescription},
    snapshot_file::SnapshotFile,
    snapshot_file_table::SnapshotFileTable,
    snapshot_part_kind::PartKind,
    written_snapshot::WrittenSnapshot,
};

/// How the name of every kept file begins. When it was taken, the number of the process and a number follow.
const NAME_START: &str = "snapshot-";
/// The ending of files with a snapshot.
const ENDING: &str = "rtsnapshot";
/// The ending of a file that is still being written.
const UNFINISHED_ENDING: &str = "part";
/// How long one day is.
const DAY: Duration = Duration::from_hours(24);

/// Which snapshots are kept when their session is closed (MEMPROF-101). The default keeps none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SnapshotStorageLimits {
    /// The folder for their files.
    pub folder: Option<PathBuf>,
    /// How many bytes all files have at most together. The ones that were not opened for the longest time go first. 0 keeps none.
    pub maximum_bytes: u64,
    /// After how many days a snapshot goes that nobody has opened.
    pub maximum_days: u64,
}

impl SnapshotStorageLimits {
    /// How many bytes stay free on the drive of the folder, whatever the limits are (MEMPROF-153).
    pub const MINIMUM_FREE_SPACE: u64 = 5 * 1024 * 1024 * 1024;
}

/// A snapshot that was kept when its session was closed (MEMPROF-101).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredSnapshot {
    /// Where its file is.
    pub path: PathBuf,
    /// The name of the snapshot.
    pub name: String,
    /// The name of its program, which the program chose.
    pub program: String,
    /// When it was taken.
    pub taken_at: SystemTime,
    /// How many bytes the file has.
    pub bytes: u64,
}

/// The folder in which snapshots are kept. All of this waits for the drive.
///
/// The folder can be one of the user's. So only files with the names that Rustide gives here are ever listed or deleted.
#[derive(Debug, Default)]
pub(crate) struct SnapshotStorage {
    /// The folder that is taken when the user chose none.
    default_folder: Mutex<Option<PathBuf>>,
    /// Which snapshots are kept.
    limits: Mutex<SnapshotStorageLimits>,
    /// The files that this Rustide uses now, which are not deleted.
    used: Mutex<Vec<Weak<SnapshotFile>>>,
    /// The number in the name of the next file.
    next_number: AtomicU64,
}

impl SnapshotStorage {
    /// Uses `limits` from now on.
    pub(crate) fn set_limits(&self, limits: SnapshotStorageLimits) {
        *self.limits.lock() = limits;
    }

    /// Uses `folder` from now on when the user chose none.
    pub(crate) fn set_default_folder(&self, folder: PathBuf) {
        *self.default_folder.lock() = Some(folder);
    }

    /// Returns the folder that is taken when the user chose none, if there is one.
    pub(crate) fn default_folder(&self) -> Option<PathBuf> {
        self.default_folder.lock().clone()
    }

    /// Returns the folder, or `None` when no snapshot is kept.
    pub(crate) fn folder(&self) -> Option<PathBuf> {
        let limits = self.limits.lock();
        limits.folder.clone().filter(|_| limits.maximum_bytes > 0)
    }

    /// Writes `heap` with its `description` to a file that stays, and returns the heap as the file has it. Where files cannot be read as if they were memory,
    /// that is the same heap. Returns `None` when no snapshot is kept. How many bytes are free on the drive of a folder is what `free_space` says.
    ///
    /// # Errors
    ///
    /// Returns a [`MemorySnapshotError`] when the file cannot be written, it would leave less than [`SnapshotStorageLimits::MINIMUM_FREE_SPACE`] free, or
    /// `progress` is canceled. Then there is none.
    pub(crate) fn keep(
        &self,
        heap: &KeptHeap,
        description: &SnapshotDescription,
        free_space: &FreeSpace,
        progress: &AnalysisProgress,
    ) -> Result<Option<(KeptHeap, Arc<SnapshotFile>)>, MemorySnapshotError> {
        let Some(folder) = self.folder() else { return Ok(None) };
        fs::create_dir_all(&folder).map_err(|error| unwritable(&error))?;
        let number = self.next_number.fetch_add(1, Ordering::Relaxed);
        let path = folder.join(format!("{NAME_START}{}-{}-{number}.{ENDING}", description.taken_at, process::id()));
        let unfinished = path.with_extension(UNFINISHED_ENDING);
        // Others write to the drive too, so what is free is looked at again before each piece.
        let is_too_full = Cell::new(false);
        let check = |bytes: u64| {
            is_too_full.set(!leaves_enough(free_space(&folder)?, bytes));
            if is_too_full.get() { Err(io::Error::from(ErrorKind::StorageFull)) } else { Ok(()) }
        };
        let begin = |length: u64| check(length).and_then(|()| new_file(&unfinished));
        let write = |file: &mut File, bytes: &[u8]| check(u64::try_from(bytes.len()).unwrap_or(u64::MAX)).and_then(|()| file.write_all(bytes));
        let written = WrittenSnapshot::new(heap, description)?.write(begin, write, progress);
        let written = written.map_err(|error| if is_too_full.get() { too_full().into() } else { error });
        // The file has to be closed before it gets its name.
        let named = written.map(drop).and_then(|()| Ok(fs::rename(&unfinished, &path).map_err(|error| unwritable(&error))?));
        if let Err(error) = named {
            delete(&unfinished);
            return Err(error);
        }
        let kept = Self::kept_heap(&path, heap, progress).inspect_err(|_| delete(&path))?;
        self.used.lock().push(Arc::downgrade(&kept.1));
        self.clean();
        Ok(Some(kept))
    }

    /// Returns the heap in the new file at `path`, or `heap`, which was written there, when the system cannot read files as if they were memory.
    fn kept_heap(path: &Path, heap: &KeptHeap, progress: &AnalysisProgress) -> Result<(KeptHeap, Arc<SnapshotFile>), MemorySnapshotError> {
        if cfg!(windows) {
            let file = Arc::new(SnapshotFile::open(path)?.kept_by_storage());
            if file.is_mapped() {
                let (read, _) = read_snapshot(&file, |_, _| Ok(Arc::clone(&heap.objects.reservation)), progress)?;
                return Ok((read, file));
            }
        }
        Ok((heap.clone(), Arc::new(SnapshotFile::unread(path).kept_by_storage())))
    }

    /// Opens the file at `path`, wherever it is. One that is kept here counts as used now.
    ///
    /// # Errors
    ///
    /// Returns [`SnapshotFileError::Unreadable`].
    pub(crate) fn open(&self, path: &Path) -> Result<Arc<SnapshotFile>, SnapshotFileError> {
        if !self.keeps(path) {
            return SnapshotFile::open(path).map(Arc::new);
        }
        let touched = File::options().append(true).open(path).and_then(|file| file.set_modified(SystemTime::now()));
        if let Err(error) = touched {
            tracing::debug!(%error, "it is not noted that a kept snapshot was opened");
        }
        let file = Arc::new(SnapshotFile::open(path)?.kept_by_storage());
        self.used.lock().push(Arc::downgrade(&file));
        Ok(file)
    }

    /// Returns whether `path` is a file that is kept here.
    fn keeps(&self, path: &Path) -> bool {
        path.parent().is_some_and(|parent| self.limits.lock().folder.as_deref() == Some(parent)) && has_name_with(path, ENDING)
    }

    /// Returns the kept snapshots, the one that was taken last at the beginning. Files that are damaged are left out.
    pub(crate) fn list(&self) -> Vec<StoredSnapshot> {
        let Some(folder) = self.limits.lock().folder.clone() else { return Vec::new() };
        let files = files_in(&folder).into_iter().filter(|(path, _)| has_name_with(path, ENDING));
        let mut stored: Vec<StoredSnapshot> = files.filter_map(|(path, file)| stored_in(path, file.len())).collect();
        stored.sort_by(|left, right| right.taken_at.cmp(&left.taken_at).then_with(|| right.path.cmp(&left.path)));
        stored
    }

    /// Deletes what the limits do not allow: files that nobody has opened for too long, and then the ones not opened for the longest time while all together
    /// are too large. What this Rustide uses stays, and so does what another one uses where the system keeps it.
    pub(crate) fn clean(&self) {
        let limits = self.limits.lock().clone();
        let Some(folder) = limits.folder else { return };
        let used: Vec<PathBuf> = {
            let mut files = self.used.lock();
            files.retain(|file| file.strong_count() > 0);
            files.iter().filter_map(Weak::upgrade).map(|file| file.path().to_path_buf()).collect()
        };
        let now = SystemTime::now();
        let age_of = |file: &fs::Metadata| file.modified().ok().and_then(|modified| now.duration_since(modified).ok()).unwrap_or_default();
        let maximum_age = DAY.saturating_mul(u32::try_from(limits.maximum_days).unwrap_or(u32::MAX));
        let mut kept = Vec::new();
        for (path, file) in files_in(&folder) {
            if has_name_with(&path, ENDING) {
                kept.push((age_of(&file), file.len(), path));
            } else if has_name_with(&path, UNFINISHED_ENDING) && age_of(&file) > DAY {
                // Nobody writes for a day, so a crash has left it.
                delete(&path);
            }
        }
        kept.sort();
        let mut total = 0_u64;
        for (age, bytes, path) in kept {
            total = total.saturating_add(bytes);
            if (age > maximum_age || total > limits.maximum_bytes) && !used.contains(&path) {
                total = total.saturating_sub(bytes);
                delete(&path);
            }
        }
    }
}

/// Returns that a file would leave too little room.
const fn too_full() -> SnapshotFileError {
    SnapshotFileError::DriveFull { minimum: SnapshotStorageLimits::MINIMUM_FREE_SPACE }
}

/// Returns whether `bytes` more on a drive with `free` free bytes leave enough of them.
const fn leaves_enough(free: u64, bytes: u64) -> bool {
    free >= SnapshotStorageLimits::MINIMUM_FREE_SPACE.saturating_add(bytes)
}

/// Returns the file `path` as one that is there now and that only the user can read.
fn new_file(path: &Path) -> io::Result<File> {
    let mut options = File::options();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);
    options.open(path)
}

/// Returns the files in `folder`. Without the folder there are none.
fn files_in(folder: &Path) -> Vec<(PathBuf, fs::Metadata)> {
    let Ok(entries) = fs::read_dir(folder) else { return Vec::new() };
    entries.flatten().filter_map(|entry| Some((entry.path(), entry.metadata().ok()?))).filter(|(_, file)| file.is_file()).collect()
}

/// Returns whether the file `path` has a name that [`SnapshotStorage::keep`] gives, with the ending `ending`.
fn has_name_with(path: &Path, ending: &str) -> bool {
    let is_number = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    let numbers = path.file_stem().and_then(OsStr::to_str).and_then(|name| name.strip_prefix(NAME_START));
    path.extension() == Some(OsStr::new(ending)) && numbers.is_some_and(|numbers| numbers.split('-').count() == 3 && numbers.split('-').all(is_number))
}

/// Returns what the file at `path` with `length` bytes tells of its snapshot. It reads only the beginning.
fn stored_in(path: PathBuf, length: u64) -> Option<StoredSnapshot> {
    let mut file = File::open(&path).ok()?;
    let mut beginning = Vec::new();
    (&mut file).take(u64::try_from(SnapshotFileTable::MAXIMUM_LENGTH).ok()?).read_to_end(&mut beginning).ok()?;
    let table = SnapshotFileTable::read(&beginning, length).ok()?;
    let range = table.range_of(PartKind::Description).filter(|range| range.len() <= MAXIMUM_DESCRIPTION_LENGTH)?;
    file.seek(SeekFrom::Start(u64::try_from(range.start).ok()?)).ok()?;
    let mut described = vec![0; range.len()];
    file.read_exact(&mut described).ok()?;
    let description = SnapshotDescription::read(&described).ok().filter(|_| table.is_sound(PartKind::Description, &described))?;
    let name = SnapshotFile::later_name(&path).unwrap_or_else(|| description.name.clone());
    Some(StoredSnapshot { name, taken_at: description.time(), program: description.program, bytes: length, path })
}

/// Deletes the file `path` and the name that its snapshot got later.
fn delete(path: &Path) {
    for file in [path, &SnapshotFile::name_file(path)] {
        if let Err(error) = remove_if_there(file) {
            tracing::debug!(%error, "a file of a snapshot stays");
        }
    }
}

/// Returns that a file cannot be written because of `error`.
fn unwritable(error: &io::Error) -> SnapshotFileError {
    SnapshotFileError::Unwritable { reason: error.to_string() }
}
