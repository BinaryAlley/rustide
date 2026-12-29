//! Unit tests for [`DominatorChart`].

use super::*;

/// Returns a chart whose middle has 1,000 bytes: 600 and 300 around it, 599 below the first and 1 that is too small.
fn chart() -> DominatorChart {
    let mut chart = DominatorChart::default();
    let first = chart.add_level(None, &[(1, 600), (2, 300), (3, 1), (4, 0)], 1_000);
    chart.add_level(first.first().copied(), &[(5, 599)], 1_000);
    chart
}

/// Returns a drawing in `form` that is 200 wide and high.
const fn shape(form: ChartForm) -> ChartShape {
    ChartShape { form, width: 200.0, height: 200.0, bar_height: 20.0 }
}

/// Covers MEMPROF-071: the angle of a part is its size, what it holds lies outside of it, and what is below half a degree is one gray part.
#[test]
fn add_level_when_rows_have_sizes_should_give_each_its_share() {
    // Act
    let chart = chart();

    // Assert
    let facts: Vec<_> = chart.parts().iter().map(|part| (part.row, part.level, part.start, part.end, part.color.is_some())).collect();
    let together = (None, 1, 900_000, 901_000, false);
    assert_eq!(facts, [(Some(1), 1, 0, 600_000, true), (Some(2), 1, 600_000, 900_000, true), together, (Some(5), 2, 0, 599_000, true)]);
    assert_eq!((chart.color_of(3), chart.level_count()), (None, 2));
    assert_ne!(chart.color_of(1), chart.color_of(2), "neighbors differ");
}

#[test]
fn add_level_when_nothing_has_a_size_should_draw_nothing() {
    // Arrange
    let mut chart = DominatorChart::default();

    // Act
    let added = chart.add_level(None, &[(1, 0)], 0);

    // Assert
    assert!(added.is_empty() && chart.parts().is_empty());
}

/// Covers MEMPROF-071 and MEMPROF-072: in both forms the point in the middle of a part finds that part.
#[test]
fn spot_at_when_a_place_is_in_a_part_should_return_it() {
    // Arrange
    let chart = chart();
    let place_of = |row| chart.parts().iter().position(|part| part.row == Some(row)).expect("the row is drawn");
    let cases = [
        // The rings are 200 / 2 / 3.5 wide, so that the first one begins 43 from the center and the second one 71.
        (ChartForm::Rings, (100.0, 100.0), Some(ChartSpot::Middle)),
        (ChartForm::Rings, (157.0, 100.0), Some(ChartSpot::Part(place_of(1)))),
        (ChartForm::Rings, (185.0, 100.0), Some(ChartSpot::Part(place_of(5)))),
        (ChartForm::Rings, (43.0, 100.0), Some(ChartSpot::Part(place_of(2)))),
        (ChartForm::Rings, (0.0, 0.0), None),
        (ChartForm::Bars, (100.0, 10.0), Some(ChartSpot::Middle)),
        (ChartForm::Bars, (10.0, 30.0), Some(ChartSpot::Part(place_of(1)))),
        (ChartForm::Bars, (150.0, 30.0), Some(ChartSpot::Part(place_of(2)))),
        (ChartForm::Bars, (10.0, 50.0), Some(ChartSpot::Part(place_of(5)))),
        (ChartForm::Bars, (150.0, 50.0), None),
        (ChartForm::Bars, (10.0, 150.0), None),
    ];

    for (form, place, expected) in cases {
        // Act
        let spot = chart.spot_at(&shape(form), place);

        // Assert
        assert_eq!(spot, expected, "{form:?} {place:?}");
    }
}

/// Covers MEMPROF-071.
#[test]
fn corners_when_bars_are_drawn_should_be_as_wide_as_the_share() {
    // Arrange
    let chart = chart();
    let part = chart.parts().iter().find(|part| part.row == Some(2));

    // Act
    let corners = shape(ChartForm::Bars).corners(part, chart.level_count());

    // Assert
    let width = corners.get(1).zip(corners.first()).map(|(right, left)| right.0 - left.0);
    assert!(width.is_some_and(|found| (found - 60.0).abs() < 0.01), "{corners:?}");
}

#[test]
fn spot_at_when_the_drawing_has_no_room_should_return_none() {
    // Act
    let spot = chart().spot_at(&ChartShape { form: ChartForm::Rings, width: 0.0, height: 0.0, bar_height: 20.0 }, (0.0, 0.0));

    // Assert
    assert_eq!(spot, None);
}
