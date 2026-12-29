//! The [`SnapshotFile`] and [`FilePart`] types.

use std::{
    fs::{self, File},
    io::Read as _,
    marker::PhantomData,
    ops::Range,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use bytemuck::Pod;
use parking_lot::Mutex;
use rustide_heap_snapshot::NumberArray;
use rustide_platform::FileBytes;

use crate::{SnapshotFileError, left_copies::remove_if_there, snapshot_description::checked_name};

/// The most bytes of a name beside a file. A session gives names of at most 200 characters.
const MAXIMUM_NAME_BYTES: u64 = 4 * 200;

/// A file with a snapshot that is read as if it were memory (MEMPROF-120). Everything in it is whatever its writer wanted.
#[derive(Debug)]
pub(crate) struct SnapshotFile {
    /// The bytes. They are `None` only while this is dropped.
    bytes: Option<FileBytes>,
    /// Where the file is.
    path: PathBuf,
    /// Whether Rustide keeps the file, and not the user.
    is_kept: bool,
    /// The name that the snapshot got after its file was written.
    name: Mutex<String>,
    /// Lets one thread at a time write that name.
    naming: Mutex<()>,
    /// Whether the file goes when nobody reads it any more, because its snapshot was deleted (MEMPROF-038).
    is_deleted: AtomicBool,
}

impl SnapshotFile {
    /// Opens the file at `path`. This blocks.
    ///
    /// # Errors
    ///
    /// Returns [`SnapshotFileError::Unreadable`] with what the operating system reported.
    pub(crate) fn open(path: &Path) -> Result<Self, SnapshotFileError> {
        let bytes = FileBytes::open(path).map_err(|error| SnapshotFileError::Unreadable { reason: error.to_string() })?;
        let mut file = Self::unread(path);
        file.bytes = Some(bytes);
        Ok(file)
    }

    /// Creates what stands for the file at `path` whose content nobody reads, because the heap is in memory.
    pub(crate) fn unread(path: &Path) -> Self {
        let (name, naming, is_deleted) = (Mutex::default(), Mutex::default(), AtomicBool::new(false));
        Self { bytes: None, path: path.to_owned(), is_kept: false, name, naming, is_deleted }
    }

    /// Notes that Rustide keeps the file, so that it goes with its snapshot.
    pub(crate) const fn kept_by_storage(mut self) -> Self {
        self.is_kept = true;
        self
    }

    /// Returns whether Rustide keeps the file, and not the user.
    pub(crate) const fn is_kept(&self) -> bool {
        self.is_kept
    }

    /// Returns whether the bytes stay in the file and take no memory of their own.
    pub(crate) fn is_mapped(&self) -> bool {
        self.bytes.as_ref().is_some_and(FileBytes::is_mapped)
    }

    /// Notes beside a kept file that its snapshot is called `name` now. The file itself cannot be changed while it is read. This does not wait.
    pub(crate) fn note_name(self: &Arc<Self>, name: &str) {
        if !self.is_kept {
            return;
        }
        name.clone_into(&mut self.name.lock());
        let file = Arc::clone(self);
        let spawned = thread::Builder::new().name("snapshot name".to_owned()).spawn(move || {
            // Whichever thread comes last writes the name of that moment, so the last one stays.
            let _naming = file.naming.lock();
            let present = file.name.lock().clone();
            if let Err(error) = fs::write(Self::name_file(&file.path), present) {
                tracing::warn!(%error, "the new name of a kept snapshot is lost when its session is closed");
            }
        });
        if let Err(error) = spawned {
            tracing::warn!(%error, "the new name of a kept snapshot is lost when its session is closed");
        }
    }

    /// Returns where the name is that the snapshot in the file `path` got later.
    pub(crate) fn name_file(path: &Path) -> PathBuf {
        path.with_extension("name")
    }

    /// Returns the name that the snapshot in the kept file `path` got later, if there is one that makes sense.
    pub(crate) fn later_name(path: &Path) -> Option<String> {
        let mut bytes = Vec::new();
        File::open(Self::name_file(path)).ok()?.take(MAXIMUM_NAME_BYTES).read_to_end(&mut bytes).ok()?;
        checked_name(str::from_utf8(&bytes).ok()?).ok().filter(|name| !name.is_empty())
    }

    /// Returns the bytes. The first one is where a number of 64 bits can be.
    pub(crate) fn bytes(&self) -> &[u8] {
        self.bytes.as_ref().map(FileBytes::bytes).unwrap_or_default()
    }

    /// Returns where the file is.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Lets the file go as soon as nobody reads it any more, unless it is one of the user. On Windows that is not possible before.
    pub(crate) fn delete_when_unused(&self) {
        self.is_deleted.store(self.is_kept, Ordering::Release);
    }
}

impl Drop for SnapshotFile {
    fn drop(&mut self) {
        drop(self.bytes.take());
        if !self.is_deleted.load(Ordering::Acquire) {
            return;
        }
        for path in [&self.path, &Self::name_file(&self.path)] {
            if let Err(error) = remove_if_there(path) {
                tracing::warn!(%error, "the file of a deleted snapshot stays");
            }
        }
    }
}

/// A stretch of a [`SnapshotFile`] as an array of numbers.
#[derive(Debug)]
struct FilePart<Value> {
    /// The file, which stays open as long as somebody has a part of it.
    file: Arc<SnapshotFile>,
    /// Where the bytes are.
    range: Range<usize>,
    /// What they are.
    values: PhantomData<Value>,
}

impl<Value: Pod> AsRef<[Value]> for FilePart<Value> {
    fn as_ref(&self) -> &[Value] {
        numbers_in(self.file.bytes(), &self.range).unwrap_or_default()
    }
}

/// Returns the numbers in `range` of `file` without copying them, or `None` when there is no whole number of them, or none can begin there.
pub(crate) fn shared_numbers<Value: Pod + Send + Sync>(file: &Arc<SnapshotFile>, range: Range<usize>) -> Option<NumberArray<Value>> {
    numbers_in::<Value>(file.bytes(), &range)?;
    Some(NumberArray::shared(Arc::new(FilePart { file: Arc::clone(file), range, values: PhantomData })))
}

/// Returns the numbers in `range` of `bytes`.
pub(crate) fn numbers_in<'bytes, Value: Pod>(bytes: &'bytes [u8], range: &Range<usize>) -> Option<&'bytes [Value]> {
    bytemuck::try_cast_slice(bytes.get(range.clone())?).ok()
}
