//! Unit tests for [`HeapSnapshotError`].

use crate::{HeapSnapshotError, MAXIMUM_TYPE_COUNT, SnapshotPart};

#[test]
fn to_string_when_there_is_too_much_should_name_the_part_the_limit_and_the_count() {
    // Arrange
    let error = HeapSnapshotError::TooMany { part: SnapshotPart::Types, limit: 1_000_000, count: 1_000_001 };

    // Act
    let text = error.to_string();

    // Assert
    assert!(["types", &MAXIMUM_TYPE_COUNT.to_string(), "1000001"].iter().all(|word| text.contains(word)), "unexpected text: {text}");
}

#[test]
fn to_string_when_parts_differ_should_name_each_in_its_own_words() {
    // Arrange
    let parts = [
        SnapshotPart::Addresses,
        SnapshotPart::Types,
        SnapshotPart::Sizes,
        SnapshotPart::LargeSizes,
        SnapshotPart::Bytes,
        SnapshotPart::References,
        SnapshotPart::Roots,
        SnapshotPart::Dominators,
        SnapshotPart::RetainedSizes,
        SnapshotPart::RootDistances,
        SnapshotPart::Survivors,
        SnapshotPart::Contents,
        SnapshotPart::Layouts,
    ];

    // Act
    let mut texts = parts.map(|part| part.to_string()).to_vec();

    // Assert
    texts.sort_unstable();
    texts.dedup();
    assert_eq!(texts.len(), parts.len());
}
