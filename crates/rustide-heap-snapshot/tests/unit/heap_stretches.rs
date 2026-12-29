//! Unit tests for [`HeapStretches`].

use crate::{HeapGeneration, HeapStretch, HeapStretches};

/// Returns a stretch of generation 2.
const fn stretch(start: u64, length: u64) -> HeapStretch {
    HeapStretch { start, length, generation: HeapGeneration::Generation2 }
}

/// Covers MEMPROF-077: what is outside of every stretch belongs to the part Other.
#[test]
fn generation_of_when_the_address_is_at_an_edge_should_know_what_is_inside() {
    // Arrange
    let large = HeapStretch { generation: HeapGeneration::Large, ..stretch(0x500, 0x10) };
    let stretches = HeapStretches::new(vec![large, stretch(0x100, 0x20)]);
    let addresses = [0, 0xFF, 0x100, 0x11F, 0x120, 0x500, 0x50F, 0x510, u64::MAX];

    // Act
    let found = addresses.map(|address| stretches.generation_of(address));

    // Assert
    let (old, big, other) = (HeapGeneration::Generation2, HeapGeneration::Large, HeapGeneration::Other);
    assert_eq!(found, [other, other, old, old, other, big, big, other, other]);
}

/// Covers MEMPROF-124: stretches that a program makes up neither overlap nor reach beyond the last address.
#[test]
fn new_when_stretches_reach_into_each_other_should_cut_them() {
    // Arrange
    let told = vec![stretch(0x200, u64::MAX), stretch(0x100, 0x500), stretch(0x180, 0), stretch(0x200, 4)];

    // Act
    let stretches = HeapStretches::new(told);

    // Assert
    let ends: Vec<(u64, u64)> = stretches.as_slice().iter().map(|known| (known.start, known.start.saturating_add(known.length))).collect();
    assert_eq!(ends, [(0x100, 0x200), (0x200, 0x204)]);
}

#[test]
fn place_when_asked_for_every_part_should_be_its_place_in_the_list() {
    // Act
    let places = HeapGeneration::ALL.map(HeapGeneration::place);

    // Assert
    assert_eq!(places, [0, 1, 2, 3, 4, 5]);
}
