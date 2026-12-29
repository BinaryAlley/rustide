//! Unit tests for "Snapshot Comparison".

use rustide_workspace::ObjectSums;

use crate::snapshot_comparison::{BarPiece, bar_pieces};

/// Covers MEMPROF-046: the older snapshot has what survived and what is dead, the newer one what survived and what is new.
#[test]
fn bar_pieces_when_it_is_known_what_survived_should_divide_the_bars() {
    // Arrange
    let sums = ObjectSums { survived_bytes: 70, new_bytes: 50, dead_bytes: 30 };

    // Act
    let [older, newer] = bar_pieces([100, 120], Some(sums));

    // Assert
    assert_eq!(older, [(BarPiece::Survived, 70), (BarPiece::Dead, 30)]);
    assert_eq!(newer, [(BarPiece::Survived, 70), (BarPiece::New, 50)]);
}

/// Covers MEMPROF-046: nothing is claimed of objects that nobody has followed.
#[test]
fn bar_pieces_when_nothing_was_followed_should_show_the_sizes_alone() {
    assert_eq!(bar_pieces([100, 120], None), [vec![(BarPiece::Objects, 100)], vec![(BarPiece::Objects, 120)]]);
}
