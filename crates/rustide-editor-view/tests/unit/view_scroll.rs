//! Unit tests for how far the view scrolls.

use super::{CoveredCorner, Span, first_beside_corner, first_to_show};

/// Returns the rows or columns from `start` to before `end`.
const fn span(start: f32, end: f32) -> Span {
    Span { start, end }
}

#[test]
fn first_to_show_when_something_is_wanted_should_move_no_further_than_it_takes() {
    let cases = [
        ("in view", span(12.0, 13.0), 10.0),
        ("at both edges", span(10.0, 30.0), 10.0),
        ("before the view", span(4.0, 5.0), 4.0),
        ("behind the view", span(40.0, 41.0), 21.0),
        ("over the end", span(28.0, 32.0), 12.0),
        ("longer than the view", span(40.0, 90.0), 40.0),
    ];
    for (case, wanted, expected) in cases {
        // Act
        let first = first_to_show(wanted, 10.0, 20.0);

        // Assert
        assert!((first - expected).abs() < f32::EPSILON, "{case}: {first}");
    }
}

/// Covers QUICKFIND-007.
#[test]
fn first_beside_corner_when_a_place_is_under_the_box_should_show_it_beside_it() {
    let corner = CoveredCorner { rows: 3.5, free_columns: 50.5 };
    let cases = [
        ("left of the box", (span(21.0, 22.0), span(10.0, 20.0)), (20.0, 0.0), (20.0, 0.0)),
        ("below the box", (span(24.0, 25.0), span(60.0, 64.0)), (20.0, 0.0), (20.0, 0.0)),
        ("under the box", (span(21.0, 22.0), span(60.0, 64.0)), (20.0, 0.0), (17.0, 0.0)),
        ("partly under the box", (span(23.0, 24.0), span(48.0, 52.0)), (20.0, 0.0), (19.0, 0.0)),
        ("in the first rows", (span(1.0, 2.0), span(60.0, 64.0)), (0.0, 0.0), (0.0, 14.0)),
        ("in the first rows, too wide", (span(1.0, 2.0), span(0.0, 64.0)), (0.0, 0.0), (0.0, 0.0)),
        ("from line to line", (span(21.0, 23.0), span(3.0, f32::INFINITY)), (20.0, 0.0), (17.0, 0.0)),
        ("from line to line in the first rows", (span(1.0, 3.0), span(3.0, f32::INFINITY)), (0.0, 0.0), (0.0, 0.0)),
        ("over more rows than are free", (span(21.0, 39.0), span(60.0, 61.0)), (20.0, 0.0), (20.0, 11.0)),
    ];
    for (case, (rows, columns), first, expected) in cases {
        // Act
        let moved = first_beside_corner(rows, columns, first, 20.0, corner);

        // Assert
        assert!((moved.0 - expected.0).abs() < f32::EPSILON && (moved.1 - expected.1).abs() < f32::EPSILON, "{case}: {moved:?}");
    }
}

#[test]
fn first_beside_corner_when_the_view_is_narrower_than_the_box_should_still_show_what_is_below_it() {
    // Arrange
    let corner = CoveredCorner { rows: 4.0, free_columns: -10.0 };

    // Act
    let (further_down, at_the_start) = (
        first_beside_corner(span(30.0, 31.0), span(0.0, 4.0), (30.0, 0.0), 20.0, corner),
        first_beside_corner(span(1.0, 2.0), span(0.0, 4.0), (0.0, 0.0), 20.0, corner),
    );

    // Assert
    assert!((further_down.0 - 26.0).abs() < f32::EPSILON, "{further_down:?}");
    assert!(at_the_start.0.abs() < f32::EPSILON && at_the_start.1.abs() < f32::EPSILON, "nothing helps: {at_the_start:?}");
}
