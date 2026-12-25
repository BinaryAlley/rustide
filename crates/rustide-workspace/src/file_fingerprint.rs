//! The [`FileFingerprint`] type.

use xxhash_rust::xxh3::xxh3_64;

/// What is kept of the whole content of a file, byte for byte, to tell later, also in another run of Rustide, whether the file still holds it (OUTSIDE-040,
/// RECOVER-005). It takes the same room for every file. Other line breaks, another signature at the start or another encoding give another one, although the
/// text reads the same; that is the difference to [`KnownText`](crate::KnownText).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileFingerprint {
    /// How many bytes there are.
    length: u64,
    /// Their checksum.
    checksum: u64,
}

impl FileFingerprint {
    /// Creates what was kept as `length` and `checksum`.
    pub(crate) const fn new(length: u64, checksum: u64) -> Self {
        Self { length, checksum }
    }

    /// Returns what is kept of `bytes`. It reads all of them, so it belongs on a background thread.
    pub fn of(bytes: &[u8]) -> Self {
        Self { length: bytes.len() as u64, checksum: xxh3_64(bytes) }
    }

    /// Returns how many bytes there are.
    pub const fn length(self) -> u64 {
        self.length
    }

    /// Returns their checksum.
    pub(crate) const fn checksum(self) -> u64 {
        self.checksum
    }
}

#[cfg(test)]
#[path = "../tests/unit/file_fingerprint.rs"]
mod tests;
