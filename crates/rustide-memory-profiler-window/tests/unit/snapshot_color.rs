//! Unit tests for the colors of the snapshots.

use rustide_theme::Theme;
use rustide_workspace::MemorySnapshotId;

use crate::snapshot_color::{color_number, snapshot_color};

/// Covers MEMPROF-019: eight snapshots in a row differ, and the ninth has the color of the first.
#[test]
fn snapshot_color_when_there_are_many_snapshots_should_go_round() {
    // Arrange
    let colors = Theme::dark().colors;

    // Act
    let shown: Vec<_> = (1..=9).map(|number| snapshot_color(MemorySnapshotId::new(number), &colors)).collect();

    // Assert
    assert_eq!(shown.first(), shown.last());
    let differ = shown.iter().take(8).enumerate().all(|(place, color)| shown.iter().take(place).all(|other| other != color));
    assert!(differ, "{shown:?}");
    assert_eq!(color_number(MemorySnapshotId::new(0)), 0, "no number leads to a mistake");
}
