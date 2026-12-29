//! The [`SnapshotFileTable`] type.

use std::{collections::BTreeMap, ops::Range};

use rustide_heap_snapshot::AnalysisProgress;
use xxhash_rust::xxh3::{Xxh3, xxh3_64};

use crate::{MemorySnapshotError, SnapshotFileError, snapshot_part_kind::PartKind};

/// What every snapshot file begins with (MEMPROF-123).
const MAGIC: &[u8; 16] = b"Rustide snapshot";

/// The version of the format for a snapshot without contents.
const VERSION: u32 = 1;

/// The version of the format for one with contents. In it, objects that nothing holds are left out of all numbers (MEMPROF-105), which a Rustide that knows
/// only the first version would count.
const VERSION_WITH_CONTENTS: u32 = 2;

/// How many bytes stand before the table: the name, the version, the number of parts, and the checksum of the table.
const START_LENGTH: usize = 32;

/// How many bytes the entry of a part has in the table: its kind, the length of one entry, its place, its length, how many entries it has, and its checksum.
const ENTRY_LENGTH: usize = 40;

/// The most parts that a file can have. Every version has far fewer.
const MAXIMUM_PART_COUNT: u32 = 256;

/// Where parts begin: a place that this divides, so that they can be looked at as arrays of numbers.
const ALIGNMENT: u64 = 8;

/// How many bytes are summed up between two looks at whether somebody has canceled.
const CHUNK_LENGTH: usize = 16 * 1024 * 1024;

/// The beginning of a snapshot file: which parts it has and where they are. All of it was checked against the length of the file (MEMPROF-124).
#[derive(Debug)]
pub(crate) struct SnapshotFileTable {
    /// The known parts, with where the bytes of each are and their checksum.
    parts: BTreeMap<PartKind, (Range<usize>, u64)>,
}

impl SnapshotFileTable {
    /// The most bytes that a name, version and table can have.
    pub(crate) const MAXIMUM_LENGTH: usize = START_LENGTH + ENTRY_LENGTH * MAXIMUM_PART_COUNT as usize;

    /// Returns the beginning of a file with `parts`, and the length of the whole file. Behind each part are as many zeros as [`padding_after`] says.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`](rustide_heap_snapshot::HeapSnapshotError) in a [`MemorySnapshotError`] when `progress` is canceled.
    pub(crate) fn write(parts: &[(PartKind, &[u8])], progress: &AnalysisProgress) -> Result<(Vec<u8>, u64), MemorySnapshotError> {
        let mut table = Vec::new();
        let mut place = to_u64(START_LENGTH.saturating_add(parts.len().saturating_mul(ENTRY_LENGTH)));
        for (kind, bytes) in parts {
            let length = to_u64(bytes.len());
            table.extend(kind.number().to_le_bytes());
            table.extend(u32::try_from(kind.entry_length()).unwrap_or(u32::MAX).to_le_bytes());
            for number in [place, length, length / kind.entry_length(), checksum(bytes, progress)?] {
                table.extend(number.to_le_bytes());
            }
            place = place.saturating_add(length).saturating_add(to_u64(padding_after(bytes.len())));
        }
        let mut beginning = Vec::with_capacity(START_LENGTH.saturating_add(table.len()));
        beginning.extend(MAGIC);
        let has_contents = parts.iter().any(|(kind, _)| *kind == PartKind::Contents);
        beginning.extend(if has_contents { VERSION_WITH_CONTENTS } else { VERSION }.to_le_bytes());
        beginning.extend(u32::try_from(parts.len()).unwrap_or(u32::MAX).to_le_bytes());
        beginning.extend(xxh3_64(&table).to_le_bytes());
        beginning.extend(table);
        Ok((beginning, place))
    }

    /// Reads the table from `beginning`, the first bytes of a file with `file_length` bytes: [`Self::MAXIMUM_LENGTH`] of them, or all when there are fewer.
    ///
    /// # Errors
    ///
    /// Returns a [`SnapshotFileError`] when this is no snapshot, has another version, or a part is not where the file has bytes for it.
    pub(crate) fn read(beginning: &[u8], file_length: u64) -> Result<Self, SnapshotFileError> {
        if !beginning.starts_with(MAGIC) {
            return Err(SnapshotFileError::NoSnapshot);
        }
        let version = number_at::<4>(beginning, 16).map(u32::from_le_bytes).ok_or(SnapshotFileError::CutOff)?;
        if ![VERSION, VERSION_WITH_CONTENTS].contains(&version) {
            return Err(SnapshotFileError::UnknownVersion { version });
        }
        let count = number_at::<4>(beginning, 20).map(u32::from_le_bytes).ok_or(SnapshotFileError::CutOff)?;
        if count > MAXIMUM_PART_COUNT {
            return Err(SnapshotFileError::Damaged { part: "table" });
        }
        let told = number_at::<8>(beginning, 24).map(u64::from_le_bytes).ok_or(SnapshotFileError::CutOff)?;
        let table_length = usize::try_from(count).unwrap_or(usize::MAX).saturating_mul(ENTRY_LENGTH);
        let table_end = START_LENGTH.saturating_add(table_length);
        let table = beginning.get(START_LENGTH..table_end).ok_or(SnapshotFileError::CutOff)?;
        if xxh3_64(table) != told {
            return Err(SnapshotFileError::Damaged { part: "table" });
        }
        let mut parts = BTreeMap::new();
        for entry in table.as_chunks::<ENTRY_LENGTH>().0 {
            if let Some((kind, range, sum)) = read_entry(entry, to_u64(table_end), file_length)?
                && parts.insert(kind, (range, sum)).is_some()
            {
                return Err(SnapshotFileError::Damaged { part: kind.name() });
            }
        }
        Ok(Self { parts })
    }

    /// Returns where the bytes of `kind` are, if the file has this part.
    pub(crate) fn range_of(&self, kind: PartKind) -> Option<Range<usize>> {
        self.parts.get(&kind).map(|(range, _)| range.clone())
    }

    /// Checks that the known parts in `bytes`, the whole file, are as they were written.
    ///
    /// # Errors
    ///
    /// Returns [`SnapshotFileError::Damaged`] in a [`MemorySnapshotError`] for the first that is not, or that `progress` is canceled.
    pub(crate) fn check_parts(&self, bytes: &[u8], progress: &AnalysisProgress) -> Result<(), MemorySnapshotError> {
        self.parts.keys().try_for_each(|kind| self.check_part(*kind, bytes, progress))
    }

    /// Checks that the part `kind` in `bytes`, the whole file, is as it was written, if it is there.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::check_parts`] returns.
    fn check_part(&self, kind: PartKind, bytes: &[u8], progress: &AnalysisProgress) -> Result<(), MemorySnapshotError> {
        let Some((range, told)) = self.parts.get(&kind) else { return Ok(()) };
        let part = bytes.get(range.clone()).ok_or(SnapshotFileError::CutOff)?;
        if checksum(part, progress)? == *told { Ok(()) } else { Err(SnapshotFileError::Damaged { part: kind.name() }.into()) }
    }

    /// Returns whether `part`, the bytes of the part `kind`, are as they were written.
    pub(crate) fn is_sound(&self, kind: PartKind, part: &[u8]) -> bool {
        self.parts.get(&kind).is_some_and(|(_, told)| xxh3_64(part) == *told)
    }
}

/// Returns how many zeros stand behind a part of `length` bytes, so that the next one begins where numbers can.
pub(crate) fn padding_after(length: usize) -> usize {
    let alignment = usize::try_from(ALIGNMENT).unwrap_or(8);
    length.next_multiple_of(alignment).saturating_sub(length)
}

/// Reads the `entry` of a part of a file with `file_length` bytes whose table ends at `table_end`. Returns `None` for a part that this Rustide does not know,
/// which is skipped.
///
/// # Errors
///
/// Returns a [`SnapshotFileError`] when the part is not where the file has bytes for it.
fn read_entry(entry: &[u8], table_end: u64, file_length: u64) -> Result<Option<(PartKind, Range<usize>, u64)>, SnapshotFileError> {
    let number = |place| number_at::<8>(entry, place).map(u64::from_le_bytes).ok_or(SnapshotFileError::CutOff);
    let short = |place| number_at::<4>(entry, place).map(u32::from_le_bytes).ok_or(SnapshotFileError::CutOff);
    let (kind, entry_length) = (PartKind::from_number(short(0)?), u64::from(short(4)?));
    let (place, length, entry_count, sum) = (number(8)?, number(16)?, number(24)?, number(32)?);
    let part = kind.map_or("unknown part", PartKind::name);
    let end = place.checked_add(length).ok_or(SnapshotFileError::Damaged { part })?;
    if end > file_length {
        return Err(SnapshotFileError::CutOff);
    }
    if place < table_end || !place.is_multiple_of(ALIGNMENT) || entry_count.checked_mul(entry_length) != Some(length) {
        return Err(SnapshotFileError::Damaged { part });
    }
    let Some(kind) = kind else { return Ok(None) };
    if entry_length != kind.entry_length() {
        return Err(SnapshotFileError::Damaged { part });
    }
    let range = usize::try_from(place).ok().zip(usize::try_from(end).ok());
    range.map(|(start, last)| Some((kind, start..last, sum))).ok_or(SnapshotFileError::Damaged { part })
}

/// Returns the checksum of `bytes`.
///
/// # Errors
///
/// Returns that `progress` is canceled.
fn checksum(bytes: &[u8], progress: &AnalysisProgress) -> Result<u64, MemorySnapshotError> {
    let mut sum = Xxh3::new();
    for chunk in bytes.chunks(CHUNK_LENGTH) {
        if progress.is_canceled() {
            return Err(rustide_heap_snapshot::HeapSnapshotError::Canceled.into());
        }
        sum.update(chunk);
    }
    Ok(sum.digest())
}

/// Returns the `COUNT` bytes at `place` of `bytes`.
fn number_at<const COUNT: usize>(bytes: &[u8], place: usize) -> Option<[u8; COUNT]> {
    bytes.get(place..place.checked_add(COUNT)?)?.try_into().ok()
}

/// Returns `length` as the files have it.
fn to_u64(length: usize) -> u64 {
    u64::try_from(length).unwrap_or(u64::MAX)
}

#[cfg(test)]
#[path = "../tests/unit/snapshot_file_table.rs"]
mod tests;
