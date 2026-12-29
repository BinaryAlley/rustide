//! Unit tests for the places of the rows.

use super::*;

/// Covers NUGET-010 and NUGET-012: rows of different heights stand below each other.
#[test]
fn edges_when_heights_differ_should_put_each_row_below_the_one_before() {
    // Arrange
    let places = RowPlaces::new(10.0, [20.0, 30.0, 40.0]);

    // Act
    let edges = [0, 1, 2, 3].map(|row| places.edges(row));

    // Assert
    assert_eq!(edges, [Some((10.0, 30.0)), Some((30.0, 60.0)), Some((60.0, 100.0)), None]);
    assert!((places.height() - 100.0).abs() < f32::EPSILON);
}

/// Covers NUGET-010 and NUGET-089: only the rows of which something is in view are drawn, and never more than the most.
#[test]
fn between_when_a_part_is_in_view_should_name_the_rows_in_it() {
    let cases = [
        ("the room above", (0.0, 10.0, 200), 0..0),
        ("the end of one and the beginning of the next", (25.0, 35.0, 200), 0..2),
        ("within one row", (35.0, 40.0, 200), 1..2),
        ("exactly one row", (30.0, 60.0, 200), 1..2),
        ("everything", (0.0, 1_000.0, 200), 0..3),
        ("more than the most", (0.0, 1_000.0, 2), 0..2),
        ("below the last", (100.0, 200.0, 200), 3..3),
    ];
    let places = RowPlaces::new(10.0, [20.0, 30.0, 40.0]);
    for (name, (top, bottom, most), expected) in cases {
        // Act
        let rows = places.between(top, bottom, most);

        // Assert
        assert_eq!(rows, expected, "{name}");
    }
}
