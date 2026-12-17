//! Integration tests for [`DeterministicRandom`] and [`Override`] used together, as fixtures use them.

use rustide_testkit::{DeterministicRandom, Override};

#[test]
fn resolve_when_fields_mix_random_and_pinned_should_draw_only_for_random_ones() {
    // Arrange
    let mut random = DeterministicRandom::default();
    let mut untouched = DeterministicRandom::default();

    // Act
    let pinned = Override::Fixed("pinned".to_owned()).resolve(|| random.text(1..=5));
    let after_pinned = random.usize_in(0..=1_000_000);
    let expected = untouched.usize_in(0..=1_000_000);

    // Assert
    assert_eq!(pinned, "pinned");
    assert_eq!(after_pinned, expected);
}
