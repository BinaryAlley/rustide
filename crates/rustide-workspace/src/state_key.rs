//! The [`StateKey`] type.

use std::{
    fmt,
    fs::{self, File},
    io::{self, Read as _},
    path::Path,
};

use hmac::{Hmac, KeyInit as _, Mac as _};
use rustide_platform::{create_private_folder, write_private_file};
use sha2::Sha256;

use crate::{folder_lock::FolderLock, hidden_folder::in_the_way};

/// The name of the file that holds the key.
pub(crate) const KEY_FILE_NAME: &str = "solution-folder.key";

/// The name of the lock file that keeps two Rustides from making a key at the same time.
const LOCK_FILE_NAME: &str = "solution-folder.lock";

/// How many bytes a key has.
const KEY_LENGTH: usize = 32;

/// What comes before the content of a file in its checksum, so that no checksum of a value is one of a file.
const FILE_PURPOSE: &[u8] = b"rustide-file\n";

/// What comes before a value in its checksum.
const VALUE_PURPOSE: &[u8] = b"rustide-value\n";

/// The secret of this user on this computer that marks what Rustide remembers about solutions (SOLSTATE-005; ADR 0007, point 5).
pub(crate) struct StateKey([u8; KEY_LENGTH]);

impl StateKey {
    /// Reads the key in `folder`, or returns `None` when there is none that can be used: it is missing, damaged, or no file at all.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when there may be a key that cannot be read now, and one of its own when a folder is in its place.
    pub(crate) fn read(folder: &Path) -> io::Result<Option<Self>> {
        let path = folder.join(KEY_FILE_NAME);
        let metadata = match fs::metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        if metadata.is_dir() {
            return Err(in_the_way(&path));
        }
        // Opening something else than a file, such as a pipe, could wait for ever.
        if !metadata.is_file() || usize::try_from(metadata.len()) != Ok(KEY_LENGTH) {
            return Ok(None);
        }
        let mut key = [0; KEY_LENGTH];
        match File::open(&path).and_then(|mut file| file.read_exact(&mut key)) {
            // A power failure can leave a file of zeros, and everybody can guess those.
            Ok(()) => Ok((key != [0; KEY_LENGTH]).then_some(Self(key))),
            Err(error) if matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::UnexpectedEof) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Reads the key in `folder`, or makes a new one when there is none that can be used. Rustides that do this at the same time get the same key.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::read`] returns, and the error of the operating system when no key can be made.
    pub(crate) fn read_or_make(folder: &Path) -> io::Result<Self> {
        if let Some(key) = Self::read(folder)? {
            return Ok(key);
        }
        create_private_folder(folder)?;
        let _lock = FolderLock::take(folder, LOCK_FILE_NAME)?;
        // Another Rustide can have made one meanwhile.
        if let Some(key) = Self::read(folder)? {
            return Ok(key);
        }
        let mut key = [0; KEY_LENGTH];
        getrandom::fill(&mut key).map_err(io::Error::other)?;
        write_private_file(&folder.join(KEY_FILE_NAME), &key)?;
        Ok(Self(key))
    }

    /// Returns the mark of a file that holds `content`, as 64 hexadecimal digits.
    pub(crate) fn mark_of_file(&self, content: &[u8]) -> String {
        self.checksum(FILE_PURPOSE, content)
    }

    /// Returns the checksum of `value`, as 64 hexadecimal digits.
    pub(crate) fn checksum_of_value(&self, value: &[u8]) -> String {
        self.checksum(VALUE_PURPOSE, value)
    }

    /// Returns the HMAC-SHA-256 of `purpose` and `content`.
    #[expect(clippy::expect_used, reason = "HMAC takes a key of any length, so making one never fails.")]
    fn checksum(&self, purpose: &[u8], content: &[u8]) -> String {
        let mut checksum = Hmac::<Sha256>::new_from_slice(&self.0).expect("a key of any length is taken");
        checksum.update(purpose);
        checksum.update(content);
        hexadecimal(checksum.finalize().into_bytes())
    }
}

/// Returns `bytes` as hexadecimal digits, two for each.
pub(crate) fn hexadecimal(bytes: impl IntoIterator<Item = u8>) -> String {
    let digits = bytes.into_iter().flat_map(|byte| [byte >> 4, byte & 0xF]);
    digits.filter_map(|digit| char::from_digit(u32::from(digit), 16)).collect()
}

impl fmt::Debug for StateKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The secret must not get into a log.
        formatter.write_str("StateKey")
    }
}

#[cfg(test)]
#[path = "../tests/unit/state_key.rs"]
mod tests;
