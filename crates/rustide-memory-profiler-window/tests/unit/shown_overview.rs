//! Unit tests for the bars of the overview.

use rustide_heap_snapshot::{FillSlice, TypeNumber};

use crate::{
    shown_overview::{FillPiece, RingPart, bar_pieces},
    type_text::TypeText,
};

/// Covers MEMPROF-066: the number of objects stands before the name, also when there is only one.
#[test]
fn count_text_when_called_should_have_the_number_and_the_sign() {
    // Arrange
    let name = TypeText { name: "Order".to_owned(), namespace: "Shop".to_owned(), full_name: "Shop.Order".to_owned() };
    let part = |object_count| RingPart { number: TypeNumber::new(0), name: name.clone(), object_count, bytes: 100 };

    // Act
    let texts = [1, 252, 10_895].map(|count| part(count).count_text());

    // Assert
    assert_eq!(texts, ["1 \u{D7}", "252 \u{D7}", "10,895 \u{D7}"]);
}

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
