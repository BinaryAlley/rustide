use super::*;

/// Covers DIAGTOOLS-020: no number makes a time before the beginning of the session, or one that nothing can be compared with.
#[test]
fn from_milliseconds_when_the_number_is_nonsense_should_give_a_time_of_the_session() {
    for (number, expected) in [(-5.0, 0.0), (f64::NAN, 0.0), (f64::NEG_INFINITY, 0.0), (0.0, 0.0), (1_500.5, 1_500.5)] {
        // Act
        let time = SessionTime::from_milliseconds(number);

        // Assert
        assert!((time.milliseconds() - expected).abs() < f64::EPSILON, "{number}");
    }
    assert!(SessionTime::from_milliseconds(f64::INFINITY).milliseconds().is_finite());
}

/// Covers DIAGTOOLS-020: a duration is as long in session time.
#[test]
fn from_when_given_a_duration_should_be_as_long() {
    // Act
    let time = SessionTime::from(Duration::from_millis(1_250));

    // Assert
    assert!((time.milliseconds() - 1_250.0).abs() < 1e-6);
}

/// Covers DIAGTOOLS-020: the later one of two times is found whichever comes first.
#[test]
fn later_of_when_called_should_return_the_greater_time() {
    // Arrange
    let (early, late) = (SessionTime::from_milliseconds(1.0), SessionTime::from_milliseconds(2.0));

    // Act and assert
    assert_eq!(early.later_of(late), late);
    assert_eq!(late.later_of(early), late);
}
