//! The [`SnapshotDescription`] type.

use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use crate::{ProfiledProgram, SnapshotFileError, shown_program_name, snapshot_part_kind::PartKind};

/// The most bytes that the description of a snapshot has in a file. Its two names have at most four bytes for each of their 4,096 characters, and JSON writes
/// some of these with six.
pub(crate) const MAXIMUM_DESCRIPTION_LENGTH: usize = 128 * 1024;

/// The most characters of a name in a file (MEMPROF-124).
pub(crate) const MAXIMUM_NAME_LENGTH: usize = 4_096;

/// What a person sees of a snapshot beside its objects, as its file has it (ADR 0009). Names that this Rustide does not know are left alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SnapshotDescription {
    /// The name of the snapshot.
    pub(crate) name: String,
    /// The name of the program.
    pub(crate) program: String,
    /// The number of its process.
    pub(crate) process_id: u32,
    /// How many seconds after 1970 began the process started, if anybody has told.
    pub(crate) program_start: Option<u64>,
    /// How many seconds after 1970 began the snapshot was taken.
    pub(crate) taken_at: u64,
    /// How many bytes the whole process had, if the operating system told it.
    pub(crate) process_bytes: Option<u64>,
    /// How many milliseconds the program stood still.
    pub(crate) standstill: Option<u64>,
}

impl SnapshotDescription {
    /// Reads the description from its part of a file.
    ///
    /// # Errors
    ///
    /// Returns a [`SnapshotFileError`] when it makes no sense or has a name that is too long.
    pub(crate) fn read(bytes: &[u8]) -> Result<Self, SnapshotFileError> {
        let damaged = SnapshotFileError::Damaged { part: PartKind::Description.name() };
        if bytes.len() > MAXIMUM_DESCRIPTION_LENGTH {
            return Err(damaged);
        }
        let read: Self = serde_json::from_slice(bytes).map_err(|_| damaged)?;
        let (name, program) = (checked_name(&read.name)?, checked_name(&read.program)?);
        Ok(Self { name, program, ..read })
    }

    /// Returns when the snapshot was taken. A time that no clock reaches is the beginning of 1970.
    pub(crate) fn time(&self) -> SystemTime {
        time_after(self.taken_at)
    }

    /// Returns the program. It is not the one that has the number of its process now.
    pub(crate) fn profiled_program(&self) -> ProfiledProgram {
        ProfiledProgram { process_id: self.process_id, name: self.program.clone(), start: self.program_start.map(time_after) }
    }

    /// Returns how long the program stood still.
    pub(crate) fn standstill_time(&self) -> Option<Duration> {
        self.standstill.map(Duration::from_millis)
    }
}

/// Returns `name`, which is in a file, as it is shown.
///
/// # Errors
///
/// Returns [`SnapshotFileError::NameTooLong`] when it has more characters than any name that Rustide writes.
pub(crate) fn checked_name(name: &str) -> Result<String, SnapshotFileError> {
    if name.chars().nth(MAXIMUM_NAME_LENGTH).is_some() {
        return Err(SnapshotFileError::NameTooLong { limit: MAXIMUM_NAME_LENGTH });
    }
    Ok(shown_program_name(name))
}

/// Returns how many seconds after 1970 began `time` is.
pub(crate) fn seconds_of(time: SystemTime) -> u64 {
    time.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs()
}

/// Returns the time `seconds` after 1970 began.
fn time_after(seconds: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(seconds)).unwrap_or(SystemTime::UNIX_EPOCH)
}
