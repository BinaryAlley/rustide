//! Unit tests for [`IndexStage`].

use crate::IndexStage;

#[test]
fn from_name_when_it_is_the_name_of_a_stage_should_return_that_stage() {
    for stage in IndexStage::ALL {
        // Act
        let found = IndexStage::from_name(stage.name());

        // Assert
        assert_eq!(found, Some(stage));
    }
}

#[test]
fn from_name_when_it_is_anything_else_should_return_none() {
    for name in ["", ":", ":4", "0", "HEAD", "a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0"] {
        // Act
        let found = IndexStage::from_name(name);

        // Assert
        assert_eq!(found, None, "case: {name}");
    }
}
