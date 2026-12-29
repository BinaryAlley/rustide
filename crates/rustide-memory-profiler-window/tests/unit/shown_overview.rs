//! Unit tests for the bars of the overview.

use rustide_heap_snapshot::FillSlice;

use crate::shown_overview::{FillPiece, bar_pieces};

/// Covers MEMPROF-068: the bar shows what is used, pinned and free at its place, and neighbors of the same kind are one piece.
#[test]
fn bar_pieces_when_neighbors_are_alike_should_join_them_and_keep_the_order() {
    // Arrange
    let slices = [FillSlice { used: 10, pinned: 0, free: 0 }, FillSlice { used: 5, pinned: 0, free: 5 }, FillSlice { used: 0, pinned: 8, free: 2 }];

    // Act
    let pieces = bar_pieces(&slices);

    // Assert
    assert_eq!(pieces, [(15, FillPiece::Used), (5, FillPiece::Free), (8, FillPiece::Pinned), (2, FillPiece::Free)]);
}

/// Covers MEMPROF-068: a part of the heap without memory has no pieces.
#[test]
fn bar_pieces_when_there_is_nothing_should_be_empty() {
    // Act and assert
    assert_eq!(bar_pieces(&[FillSlice { used: 0, pinned: 0, free: 0 }]), Vec::<(u64, FillPiece)>::new());
}
