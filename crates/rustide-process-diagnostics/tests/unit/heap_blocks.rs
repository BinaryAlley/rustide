//! Unit tests for [`HeapBlocks`].

use std::fs;

use crate::{
    HeapBlock, HeapPart, HeapSnapshotError, address_length::AddressLength, heap_blocks::HeapBlocks, heap_event::HeapBlockKind, told_heap::HeapFileSummary,
    trace_object_reader::MAXIMUM_BLOCK_SIZE,
};

/// Returns how an event is written into the file that says of itself that its fields have `length` bytes.
fn record(kind: u8, length: usize, payload: &[u8]) -> Vec<u8> {
    let stated = u32::try_from(length).expect("a test has short events");
    [&[kind], &stated.to_le_bytes()[..], payload].concat()
}

/// Returns the event of a stretch of generation 2.
fn stretch() -> Vec<u8> {
    let payload = [&[2][..], &[0; 24]].concat();
    record(HeapBlockKind::Generation.number(), payload.len(), &payload)
}

/// Reads all blocks of a file with `content` that should have `length` bytes and `object_count` objects.
fn read_all(content: &[u8], length: usize, object_count: u64) -> Result<Vec<HeapBlock>, HeapSnapshotError> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("snapshot.heap");
    fs::write(&path, content)?;
    let length = u64::try_from(length).unwrap_or(u64::MAX);
    let summary = HeapFileSummary { length, start: 0, collection_number: 1, address_length: AddressLength::Eight, object_count, reference_count: 0 };
    let mut reader = HeapBlocks::open(&path, summary)?;
    let mut blocks = Vec::new();
    while let Some(block) = reader.next_block()? {
        blocks.push(block);
    }
    // The end stays the end.
    blocks.extend(reader.next_block()?);
    Ok(blocks)
}

#[test]
fn next_block_when_the_file_is_as_it_was_written_should_return_its_blocks() {
    // Arrange
    let content = stretch();

    // Act
    let blocks = read_all(&content, content.len(), 0).expect("the file is whole");

    // Assert
    assert!(matches!(blocks.as_slice(), [HeapBlock::Generation(told)] if told.part == HeapPart::Generation2), "{blocks:?}");
}

/// Covers MEMPROF-116: other programs can write to the folder of the file, so what is read from it is checked as if it came from the program.
#[test]
fn next_block_when_the_file_was_changed_should_fail() {
    // Arrange
    let whole = stretch();
    let generation = HeapBlockKind::Generation.number();
    let cases = [
        ("an unknown kind", record(0xEE, 0, &[]), None, 0),
        ("an event that is too large", record(generation, MAXIMUM_BLOCK_SIZE + 1, &[]), None, 0),
        ("an event without its fields", record(generation, 1, &[2]), None, 0),
        ("an event that is cut off", whole[..whole.len() - 1].to_vec(), None, 0),
        ("a file that is too short", whole.clone(), Some(whole.len() + 1), 0),
        ("an object is missing", whole, None, 1),
    ];

    for (case, content, length, object_count) in cases {
        // Act
        let result = read_all(&content, length.unwrap_or(content.len()), object_count);

        // Assert
        assert!(matches!(result, Err(HeapSnapshotError::FileFailed { .. })), "case: {case}, {result:?}");
    }
}
