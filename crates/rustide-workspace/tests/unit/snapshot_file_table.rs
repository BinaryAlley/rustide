//! Unit tests for [`SnapshotFileTable`].

use rustide_heap_snapshot::AnalysisProgress;
use xxhash_rust::xxh3::xxh3_64;

use super::{ENTRY_LENGTH, START_LENGTH, SnapshotFileTable, padding_after};
use crate::{SnapshotFileError, snapshot_part_kind::PartKind};

/// Returns a file with a part of two addresses and one with a single type of an object, and the checksum of the table made right after `change` has changed
/// the bytes.
fn file_after(change: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
    let (addresses, types) = ([1_u8; 16], [2_u8; 4]);
    let parts: [(PartKind, &[u8]); 2] = [(PartKind::Addresses, &addresses), (PartKind::ObjectTypes, &types)];
    let (mut bytes, length) = SnapshotFileTable::write(&parts, &AnalysisProgress::default()).expect("nobody cancels");
    for (_, part) in parts {
        bytes.extend(part);
        bytes.extend(vec![0; padding_after(part.len())]);
    }
    assert_eq!(bytes.len() as u64, length);
    change(&mut bytes);
    if let Some(table) = bytes.get(START_LENGTH..START_LENGTH + 2 * ENTRY_LENGTH) {
        let sum = xxh3_64(table).to_le_bytes();
        bytes[24..32].copy_from_slice(&sum);
    }
    bytes
}

/// Reads the table of `bytes`, a whole file.
fn read(bytes: &[u8]) -> Result<SnapshotFileTable, SnapshotFileError> {
    SnapshotFileTable::read(bytes, bytes.len() as u64)
}

/// Covers MEMPROF-123.
#[test]
fn read_when_the_file_is_sound_should_find_each_part() {
    // Arrange
    let bytes = file_after(|_| {});

    // Act
    let table = read(&bytes).expect("the file is sound");

    // Assert
    let addresses = table.range_of(PartKind::Addresses).expect("the part is there");
    assert_eq!(bytes[addresses], [1; 16]);
    assert_eq!(table.range_of(PartKind::Roots), None);
    table.check_parts(&bytes, &AnalysisProgress::default()).expect("the checksums are right");
}

/// Covers MEMPROF-123: a later version can add parts that this one skips.
#[test]
fn read_when_a_part_is_of_an_unknown_kind_should_skip_it() {
    // Arrange
    let bytes = file_after(|bytes| bytes[START_LENGTH..START_LENGTH + 4].copy_from_slice(&900_u32.to_le_bytes()));

    // Act
    let table = read(&bytes).expect("an unknown part does no harm");

    // Assert
    assert_eq!(table.range_of(PartKind::Addresses), None);
    assert!(table.range_of(PartKind::ObjectTypes).is_some());
}

/// Covers MEMPROF-123 and MEMPROF-124.
#[test]
fn read_when_the_beginning_is_hostile_should_refuse_the_file() {
    // Arrange
    let first = START_LENGTH;
    let addresses = SnapshotFileError::Damaged { part: PartKind::Addresses.name() };
    let cases: [(usize, Vec<u8>, SnapshotFileError); 9] = [
        (0, vec![b'r'], SnapshotFileError::NoSnapshot),
        (16, 3_u32.to_le_bytes().to_vec(), SnapshotFileError::UnknownVersion { version: 3 }),
        (20, u32::MAX.to_le_bytes().to_vec(), SnapshotFileError::Damaged { part: "table" }),
        (20, 256_u32.to_le_bytes().to_vec(), SnapshotFileError::CutOff),
        // The kind of the second part, whose entries have another length.
        (first, PartKind::ObjectTypes.number().to_le_bytes().to_vec(), SnapshotFileError::Damaged { part: PartKind::ObjectTypes.name() }),
        // A place in the table, one where no number can begin, and one that no number of 64 bits reaches with the length.
        (first + 8, 0_u64.to_le_bytes().to_vec(), addresses.clone()),
        (first + 8, 113_u64.to_le_bytes().to_vec(), addresses.clone()),
        (first + 8, (u64::MAX - 7).to_le_bytes().to_vec(), addresses.clone()),
        // More entries than the length has.
        (first + 24, (1_u64 << 61).to_le_bytes().to_vec(), addresses),
    ];
    for (place, change, expected) in cases {
        // Act
        let result = read(&file_after(|bytes| bytes[place..place + change.len()].copy_from_slice(&change)));

        // Assert
        assert_eq!(result.expect_err("the beginning makes no sense"), expected, "at {place}");
    }
}

/// Covers MEMPROF-124.
#[test]
fn read_when_a_kind_is_there_twice_should_refuse_the_file() {
    // Arrange
    let bytes = file_after(|bytes| {
        let entry = bytes[START_LENGTH..START_LENGTH + ENTRY_LENGTH].to_vec();
        bytes[START_LENGTH + ENTRY_LENGTH..START_LENGTH + 2 * ENTRY_LENGTH].copy_from_slice(&entry);
    });

    // Act
    let result = read(&bytes);

    // Assert
    assert_eq!(result.expect_err("no part is there twice"), SnapshotFileError::Damaged { part: PartKind::Addresses.name() });
}

/// Covers MEMPROF-124.
#[test]
fn read_when_the_file_is_cut_anywhere_should_refuse_it() {
    // Arrange
    let whole = file_after(|_| {});
    // The last four bytes only fill up.
    for length in 0..whole.len() - 4 {
        // Act
        let result = read(&whole[..length]);

        // Assert
        let error = result.expect_err("something is missing");
        assert!(matches!(error, SnapshotFileError::CutOff | SnapshotFileError::NoSnapshot), "{length}: {error}");
    }
}

/// Covers MEMPROF-123.
#[test]
fn check_parts_when_a_byte_has_changed_should_name_the_part() {
    // Arrange
    let mut bytes = file_after(|_| {});
    let table = read(&bytes).expect("the file is sound");
    let range = table.range_of(PartKind::ObjectTypes).expect("the part is there");
    bytes[range.start] ^= 1;

    // Act
    let result = table.check_parts(&bytes, &AnalysisProgress::default());

    // Assert
    assert_eq!(result.expect_err("a byte is wrong"), SnapshotFileError::Damaged { part: PartKind::ObjectTypes.name() }.into());
}
