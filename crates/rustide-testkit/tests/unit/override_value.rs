//! Unit tests for [`Override`].

use crate::Override;

#[test]
fn resolve_when_fixed_should_return_the_pinned_value_without_generating() {
    // Act
    let value = Override::Fixed(7).resolve(|| 99);

    // Assert
    assert_eq!(value, 7);
}

#[test]
fn resolve_when_random_should_return_the_generated_value() {
    // Act
    let value = Override::<u8>::default().resolve(|| 99);

    // Assert
    assert_eq!(value, 99);
}
