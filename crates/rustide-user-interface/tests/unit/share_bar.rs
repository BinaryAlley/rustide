//! Unit tests for [`ShareBar`].

use crate::ShareBar;

/// Covers COVERAGE-053: the share is cut and not rounded, so that only the whole fills the bar, and without a whole there is no share.
#[test]
fn of_when_called_should_cut_the_share_to_thousandths() {
    // Arrange
    let shares = [(7, 8), (26, 30), (99_999, 100_000), (5, 5), (0, 5), (9, 5), (0, 0), (u64::MAX, u64::MAX)];

    // Act
    let bars = shares.map(|(part, whole)| ShareBar::of(part, whole));

    // Assert
    let share = ShareBar::Thousandths;
    assert_eq!(bars, [share(875), share(866), share(999), share(1000), share(0), share(1000), ShareBar::Empty, share(1000)]);
}

/// Covers COVERAGE-053: what the bar draws lies between nothing and all of it.
#[test]
fn fraction_when_called_should_stay_within_the_bar() {
    // Act
    let [empty, none, half, all, too_much] =
        [ShareBar::Empty, ShareBar::Thousandths(0), ShareBar::Thousandths(500), ShareBar::Thousandths(1000), ShareBar::Thousandths(u16::MAX)]
            .map(ShareBar::fraction);

    // Assert
    assert_eq!((empty, none, half, all, too_much), (None, Some(0.0), Some(0.5), Some(1.0), Some(1.0)));
}
