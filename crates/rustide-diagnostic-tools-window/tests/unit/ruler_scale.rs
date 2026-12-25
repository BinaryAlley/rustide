use super::*;
use crate::session_time::SessionTime;

/// Covers DIAGTOOLS-022: the labels are 10 seconds apart at the first scale, and a round number of time at every other.
#[test]
fn at_when_zoomed_should_choose_a_round_distance_with_room_for_a_label() {
    let first = 10_000.0 / 140.0;
    let cases = [
        (first, 10_000.0),
        (first / 2.0, 5_000.0),
        (first / 4.0, 2_000.0),
        (first / 8.0, 1_000.0),
        (first * 2.0, 20_000.0),
        (first * 8.0, 100_000.0),
        (13.0 / 387.0, 5.0),
        (30_000.0, 3_600_000.0),
    ];
    for (scale, expected) in cases {
        // Act
        let distance = RulerScale::at(scale).label_distance();

        // Assert
        assert!((distance - expected).abs() < 1e-9, "{scale}: {distance}");
    }
}

/// Covers DIAGTOOLS-022: at the first scale each second has a short mark, each fifth a longer one, and each tenth a line over the full height.
#[test]
fn marks_when_at_the_first_scale_should_differ_in_length() {
    // Arrange
    let view = TimeView::default();

    // Act
    let marks = RulerScale::at(view.milliseconds_per_pixel()).marks(&view);

    // Assert
    let size_at = |seconds: f64| marks.iter().find(|mark| mark.time == SessionTime::from_milliseconds(seconds * 1_000.0)).map(|mark| mark.size);
    assert_eq!(size_at(1.0), Some(MarkSize::Short));
    assert_eq!(size_at(5.0), Some(MarkSize::Long));
    assert_eq!(size_at(10.0), Some(MarkSize::Full));
    assert_eq!(size_at(20.0), Some(MarkSize::Full));
}

/// Covers DIAGTOOLS-110: how many marks are drawn depends on the width alone, also after eight hours and at every scale.
#[test]
fn marks_when_the_session_is_long_should_be_as_many_as_the_width_has_room_for() {
    // Arrange
    let now = SessionTime::from_milliseconds(8.0 * 3_600_000.0);
    let mut view = TimeView::default();
    view.advance(now);

    for _ in 0..30 {
        // Act
        view.zoom_out(now, false);
        let marks = RulerScale::at(view.milliseconds_per_pixel()).marks(&view);

        // Assert
        assert!(marks.len() <= 45, "{}", marks.len());
        assert!(marks.iter().any(|mark| mark.size == MarkSize::Full));
    }
}
