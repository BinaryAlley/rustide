use super::*;

/// Returns the stretch between two times in milliseconds.
fn span(one: f64, other: f64) -> TimeSpan {
    TimeSpan::new(SessionTime::from_milliseconds(one), SessionTime::from_milliseconds(other))
}

/// Covers DIAGTOOLS-030: a stretch dragged to the left is the same as one dragged to the right.
#[test]
fn new_when_the_ends_are_turned_around_should_be_the_same_stretch() {
    assert_eq!(span(300.0, 100.0), span(100.0, 300.0));
    assert!((span(300.0, 100.0).length() - 200.0).abs() < f64::EPSILON);
}

/// Covers DIAGTOOLS-034, DIAGTOOLS-134: the pause that ends a stretch lies in it, and the pause before it does not, except at the beginning of the session.
#[test]
fn holds_when_a_time_is_at_an_end_should_count_the_later_one_only() {
    // Arrange
    let stretch = span(100.0, 300.0);
    let at = SessionTime::from_milliseconds;

    // Assert
    assert!(!stretch.holds(at(100.0)));
    assert!(stretch.holds(at(100.1)));
    assert!(stretch.holds(at(300.0)));
    assert!(!stretch.holds(at(300.1)));
    assert!(span(0.0, 300.0).holds(at(0.0)));
}
