use proptest::{collection, prelude::*};

use super::*;

/// The milliseconds between two values, as measured (DIAGTOOLS-046).
const STEP: f64 = 220.0;

/// Returns a time in milliseconds.
fn at(milliseconds: f64) -> SessionTime {
    SessionTime::from_milliseconds(milliseconds)
}

/// Returns a series that keeps `capacity` values and was given `values`, one each [`STEP`].
fn series_of(capacity: usize, values: impl IntoIterator<Item = f64>) -> ValueSeries {
    let mut series = ValueSeries::with_capacity(capacity);
    let mut time = 0.0;
    for value in values {
        series.push(at(time), value);
        time += STEP;
    }
    series
}

/// Returns all values between 0 and 100 that a program makes in `hours` hours.
fn waves(hours: u32) -> impl Iterator<Item = f64> {
    (0..hours * 3_600_000 / 220).map(|number| 50.0 + 50.0 * (f64::from(number) / 40.0).sin())
}

/// Covers DIAGTOOLS-110, DIAGTOOLS-111: after eight hours at most the lowest and the highest value of each column of pixels are drawn, whether all of it is in
/// view or the end alone, and the memory is limited.
#[test]
fn runs_when_a_session_was_eight_hours_long_should_draw_two_values_a_column_at_most() {
    // Arrange
    let series = series_of(ValueSeries::CAPACITY, waves(8));
    let now = at(8.0 * 3_600_000.0);
    let mut view = TimeView::default();
    view.set_width(1_000.0, now);
    assert!(series.length() <= ValueSeries::CAPACITY);

    for zoom in 0..20 {
        // Act
        view.show_whole(now);
        (0..zoom).for_each(|_| view.zoom_in());
        let drawn: usize = series.runs(&view).iter().map(Vec::len).sum();

        // Assert
        assert!(drawn <= 2 * 1_000 + 4, "{drawn} at {zoom}");
        assert!(drawn > 0);
    }
}

/// Covers DIAGTOOLS-110: a single high value among many can be seen, however many values share its column.
#[test]
fn runs_when_one_value_of_many_is_high_should_show_it() {
    // Arrange
    let series = series_of(100_000, (0..50_000).map(|number| if number == 23_456 { 900.0 } else { 10.0 }));
    let mut view = TimeView::default();
    view.show_whole(at(50_000.0 * STEP));

    // Act
    let runs = series.runs(&view);

    // Assert
    let highest = runs.iter().flatten().max_by(|one, other| one.value.total_cmp(&other.value)).copied();
    let highest = highest.expect("something is drawn");
    assert!((highest.value - 900.0).abs() < f64::EPSILON);
    assert!((highest.x - view.x_of(at(23_456.0 * STEP))).abs() <= 1.0);
}

/// Covers DIAGTOOLS-046: with enough zoom each value is a dot, and at the first scale none is.
#[test]
fn has_dots_when_the_scale_changes_should_need_room_between_the_values() {
    // Arrange
    let series = series_of(1_000, waves(1).take(100));
    let mut view = TimeView::default();

    // Assert
    assert!(!series.has_dots(&view));

    // Act
    (0..3).for_each(|_| view.zoom_in());

    // Assert
    assert!(series.has_dots(&view));
}

/// Covers the edge case of a computer that sleeps: a stretch without values is a gap, not a line, also between values that were joined.
#[test]
fn runs_when_no_value_came_for_long_should_leave_a_gap() {
    for capacity in [1_000, 40] {
        // Arrange
        let mut series = series_of(capacity, waves(1).take(50));
        for number in 0..50 {
            series.push(at(60_000.0 + f64::from(number) * STEP), 5.0);
        }
        let mut view = TimeView::default();
        view.show_whole(at(80_000.0));

        // Act
        let runs = series.runs(&view);

        // Assert
        assert_eq!(runs.len(), 2, "{capacity}");
        assert_eq!(series.value_at(at(30_000.0)), None);
    }
}

/// Covers DIAGTOOLS-047: between two values the pointer reads the line that joins them, and beside all of them nothing.
#[test]
fn value_at_when_between_two_values_should_be_on_the_line() {
    // Arrange
    let series = series_of(10, [100.0, 200.0]);

    // Assert
    assert_eq!(series.value_at(at(STEP / 2.0)).map(f64::round), Some(150.0));
    assert_eq!(series.value_at(at(0.0)).map(f64::round), Some(100.0));
    assert_eq!(series.value_at(at(STEP * 2.0)), None);
    assert_eq!(ValueSeries::default().value_at(at(0.0)), None);
}

/// Covers DIAGTOOLS-042: the largest value is known all the time and never gets smaller, also when values are joined.
#[test]
fn largest_when_values_fall_should_stay() {
    // Arrange
    let mut series = series_of(20, [10.0, 240.0]);

    // Act
    (0..200).for_each(|number| series.push(at(1_000.0 + f64::from(number) * STEP), 1.0));

    // Assert
    assert_eq!(series.largest(), Some(240.0));
    assert_eq!(series.latest(), Some(1.0));
}

/// Covers DIAGTOOLS-111: values that make no sense are left out, and one that comes late is put at the end.
#[test]
fn push_when_a_value_makes_no_sense_should_keep_the_series_in_order() {
    // Arrange
    let mut series = series_of(10, [1.0, 2.0, 3.0]);

    // Act
    series.push(at(1_000.0), f64::NAN);
    series.push(at(1_000.0), f64::INFINITY);
    series.push(at(1_000.0), -4.0);
    series.push(at(0.0), 4.0);

    // Assert
    assert_eq!(series.length(), 4);
    assert_eq!(series.latest(), Some(4.0));
    assert!(series.value_at(at(STEP * 2.0)).is_some());
}

/// Covers DIAGTOOLS-121: the values of a stretch are found by their places.
#[test]
fn range_when_given_a_stretch_should_hold_its_values() {
    // Arrange
    let series = series_of(100, [1.0, 2.0, 3.0, 4.0]);

    // Act
    let range = series.range(Some(TimeSpan::new(at(STEP * 0.5), at(STEP * 2.5))));

    // Assert
    assert_eq!(range, 1..3);
    assert_eq!(series.range(None), 0..4);
    assert_eq!(series.item(1).map(|item| item.highest.round()), Some(2.0));
}

/// Covers DIAGTOOLS-111: after a session that was a hundred times longer than there is room for, its first half still has a fair part of what is kept, so
/// that its graph is not one flat piece.
#[test]
fn push_when_values_are_joined_many_times_should_keep_the_beginning() {
    // Act
    let series = series_of(1_000, waves(8).take(100_000));

    // Assert
    let first_half = series.range(Some(TimeSpan::new(at(0.0), at(50_000.0 * STEP))));
    assert!(series.length() <= 1_000);
    assert!(first_half.len() > 200, "{first_half:?} of {}", series.length());
}

proptest! {
    /// Covers DIAGTOOLS-110: the lowest and the highest value of any stretch of the series are those that looking at each value finds.
    #[test]
    fn extremes_when_asked_for_any_stretch_should_be_those_of_its_values(
        values in collection::vec(0.0_f64..1_000.0, 1..700),
        one in 0_usize..700,
        other in 0_usize..700,
    ) {
        // Arrange
        let series = series_of(1_000, values.iter().copied());
        let range = one.min(other).min(values.len())..one.max(other).min(values.len());

        // Act
        let found = series.extremes(range.clone());

        // Assert
        let looked_at = values.get(range).unwrap_or_default();
        let lowest = looked_at.iter().copied().reduce(f64::min);
        let highest = looked_at.iter().copied().reduce(f64::max);
        prop_assert_eq!(found.map(|extremes| extremes.lowest), lowest);
        prop_assert_eq!(found.map(|extremes| extremes.highest), highest);
    }
}
