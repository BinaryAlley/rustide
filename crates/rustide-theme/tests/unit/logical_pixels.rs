//! Unit tests for [`LogicalPixels`].

use crate::LogicalPixels;

#[test]
fn get_when_created_should_return_the_length() {
    // Act
    let length = LogicalPixels::new(19.0).get();

    // Assert
    assert!((length - 19.0).abs() < f32::EPSILON);
}
