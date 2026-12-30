//! Unit tests for [`RegionPlace`].

use crate::{DEEPEST_REGION_PLACE, RegionName, RegionPlace};

/// Covers EDITOR-152: a place has at least the name of the block itself and at most as many as are told apart.
#[test]
fn try_new_when_there_are_no_or_too_many_names_should_return_none() {
    // Arrange
    let counts = [0, 1, DEEPEST_REGION_PLACE, DEEPEST_REGION_PLACE + 1];

    // Act
    let kept = counts.map(|count| RegionPlace::try_new(vec![RegionName::new("A", 1); count]).map(|place| place.names().len()));

    // Assert
    assert_eq!(kept, [None, Some(1), Some(DEEPEST_REGION_PLACE), None]);
}
