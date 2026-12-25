//! Unit tests for [`LineSpacing`].

use crate::LineSpacing;

/// Every value, from the smallest to the largest.
const VALUES: [LineSpacing; 6] =
    [LineSpacing::Single, LineSpacing::OneFifteen, LineSpacing::OneAndAHalf, LineSpacing::Double, LineSpacing::TwoAndAHalf, LineSpacing::Triple];

/// Covers LINESPACE-001: the default leaves the height as it is, and each further value makes it larger.
#[test]
fn factor_when_the_values_go_up_should_begin_at_one_and_grow() {
    // Act
    let factors = VALUES.map(LineSpacing::factor);

    // Assert
    assert_eq!(LineSpacing::default(), LineSpacing::Single);
    assert!((LineSpacing::default().factor() - 1.0).abs() < f32::EPSILON);
    assert!(factors.windows(2).all(|pair| pair.first() < pair.last()), "{factors:?}");
}

/// Covers LINESPACE-001: each value is as high as its hundredths say.
#[test]
fn percent_when_asked_should_be_a_hundred_times_the_factor() {
    for spacing in VALUES {
        // Act
        let percent = spacing.percent();

        // Assert
        assert!((f32::from(percent) - spacing.factor() * 100.0).abs() < 0.01, "{spacing:?}: {percent}");
    }
}
