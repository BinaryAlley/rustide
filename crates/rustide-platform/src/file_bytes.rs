//! The [`FileBytes`] type.

use std::{
    fmt,
    fs::{self, File},
    io::{self, Read as _, Seek as _},
    path::Path,
};

use memmap2::{Mmap, MmapOptions};

#[cfg(target_os = "linux")]
pub(crate) use crate::file_bytes::linux as system;
#[cfg(target_os = "macos")]
pub(crate) use crate::file_bytes::macos as system;
#[cfg(windows)]
pub(crate) use crate::file_bytes::windows as system;

#[cfg(target_os = "linux")]
pub(crate) mod linux;
#[cfg(target_os = "macos")]
pub(crate) mod macos;
#[cfg(unix)]
pub(crate) mod unlinked;
#[cfg(windows)]
pub(crate) mod windows;

/// The bytes of a file, read as if they were memory. They never change and never vanish while this lives, whatever other programs do.
///
/// - Where the operating system can promise that nobody writes or shortens the file, it is mapped: it takes no memory of its own, and the system reads a part
///   when it is looked at. That is so on Windows for files on a built-in drive with NTFS or `ReFS`, and on Linux for what [`NewFileBytes`](crate::NewFileBytes)
///   has written on one of the usual file systems.
/// - Everywhere else the whole file is read into memory when it is opened: on macOS always, on Linux for every file that has a name, because no other program
///   can be kept from writing it there, and on Windows for network and removable drives. [`Self::is_mapped`] tells.
/// - A drive that breaks or is pulled out while a mapped file is read ends this program, as it does when its own code cannot be read any more. No wrong bytes
///   are seen then.
/// - What is in the file is whatever its writer wanted. Every number in it has to be checked before it is used.
pub struct FileBytes {
    /// Where the bytes are.
    content: Content,
}

impl FileBytes {
    /// Opens the file at `path`. Its length is fixed from then on. This blocks, and may read the whole file, so it belongs on a background thread.
    ///
    /// On Windows nobody can write, rename or delete the file until this is dropped. Everybody can read it.
    ///
    /// # Errors
    ///
    /// Returns an error of the kind [`InvalidInput`](io::ErrorKind::InvalidInput) when there is something else than a file at `path`,
    /// [`OutOfMemory`](io::ErrorKind::OutOfMemory) when the file has to be read into memory and does not fit, and otherwise the error of the operating system.
    /// On Windows that is a sharing violation as long as somebody can still write the file.
    pub fn open(path: &Path) -> io::Result<Self> {
        if !fs::metadata(path)?.is_file() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "this is not a file"));
        }
        Self::from_opened(system::open(path)?)
    }

    /// Returns the bytes. The first one is where a number of 64 bits can be, so that they can be looked at as an array of numbers.
    pub fn bytes(&self) -> &[u8] {
        match &self.content {
            Content::Mapped { bytes, .. } => bytes,
            // The numbers are made for `length` bytes, so all of them are there.
            Content::Read { numbers, length } => bytemuck::cast_slice(numbers).get(..*length).unwrap_or_default(),
        }
    }

    /// Returns whether the bytes stay in the file and take no memory of their own.
    pub const fn is_mapped(&self) -> bool {
        matches!(self.content, Content::Mapped { .. })
    }

    /// Takes the bytes of `opened`, from its beginning to its present end.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when the file can neither be mapped nor read.
    pub(crate) fn from_opened(opened: OpenedFile) -> io::Result<Self> {
        let length = usize::try_from(opened.file.metadata()?.len()).map_err(|_| io::ErrorKind::OutOfMemory)?;
        // No system maps an empty file.
        if opened.is_unchanging && length > 0 { Self::map(opened.file, length) } else { Self::read(opened.file, length) }
    }

    /// Reads the first `length` bytes of `file` into memory.
    ///
    /// # Errors
    ///
    /// Returns an error of the kind [`OutOfMemory`](io::ErrorKind::OutOfMemory) when they do not fit, [`UnexpectedEof`](io::ErrorKind::UnexpectedEof) when the
    /// file is shorter by now, and otherwise the error of the operating system.
    pub(crate) fn read(mut file: File, length: usize) -> io::Result<Self> {
        let count = length.div_ceil(size_of::<u64>());
        let mut numbers: Vec<u64> = Vec::new();
        numbers.try_reserve_exact(count).map_err(|_| io::ErrorKind::OutOfMemory)?;
        numbers.resize(count, 0);
        file.rewind()?;
        file.read_exact(bytemuck::cast_slice_mut(&mut numbers).get_mut(..length).unwrap_or_default())?;
        Ok(Self { content: Content::Read { numbers, length } })
    }

    /// Maps the first `length` bytes of `file`, which must be unchanging as [`OpenedFile`] says it.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when that is not possible.
    #[expect(unsafe_code, reason = "a mapped file is memory that other programs could change, so Rust can only map it as unsafe code")]
    fn map(file: File, length: usize) -> io::Result<Self> {
        let mut options = MmapOptions::new();
        // Without looking for more rights the map is made for reading only.
        options.len(length).no_probe_handle();
        // SAFETY: The bytes must neither change nor vanish while the map lives. `from_opened` comes here only with `is_unchanging`, which only the modules of
        // the systems set. It says that nobody else can write or shorten the file, now or later, and each of them says why. In this program nobody can either:
        // `file` is its only owner, and it is not written from here on. The file has `length` bytes, or the system refuses to map it (Windows) or
        // nobody has shortened it since it was asked for its length (Linux). On Windows the promise holds as long as the file is open, and `Content` keeps it
        // open for longer than the map.
        let bytes = unsafe { options.map(&file) }?;
        // The map keeps the bytes, and nobody needs a way to the file any more.
        #[cfg(unix)]
        drop(file);
        Ok(Self {
            content: Content::Mapped {
                bytes,
                #[cfg(windows)]
                _file: file,
            },
        })
    }
}

impl fmt::Debug for FileBytes {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("FileBytes").field("length", &self.bytes().len()).field("is_mapped", &self.is_mapped()).finish()
    }
}

/// An open file and what is known about it.
#[derive(Debug)]
pub(crate) struct OpenedFile {
    /// The file, open for reading.
    pub(crate) file: File,
    /// Whether no other program can write or shorten the file: on Windows as long as `file` is open, elsewhere for good. Mapping relies on this, so it is only
    /// ever set where the operating system promises it.
    pub(crate) is_unchanging: bool,
}

/// Where the bytes of a [`FileBytes`] are.
enum Content {
    /// In the file.
    Mapped {
        /// The map. It is dropped before the file, because fields are dropped in their order.
        bytes: Mmap,
        /// The file, which keeps others from writing it as long as it is open. On Linux the promise needs no open file, and closing it takes away the last way
        /// to the file, which leads through `/proc`.
        #[cfg(windows)]
        _file: File,
    },
    /// In memory.
    Read {
        /// The bytes, in parts of the size that they have to be aligned to. The last one is filled up with zeros.
        numbers: Vec<u64>,
        /// How many bytes there are.
        length: usize,
    },
}

#[cfg(test)]
#[path = "../tests/unit/file_bytes.rs"]
mod tests;
