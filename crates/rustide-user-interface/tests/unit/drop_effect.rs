//! Unit tests for [`DropEffect`].

use crate::DropEffect;

#[test]
fn name_when_called_should_return_what_the_state_says() {
    // Act
    let names = [DropEffect::Move, DropEffect::Copy, DropEffect::Link].map(DropEffect::name);

    // Assert
    assert_eq!(names, ["move", "copy", "link"], "FILEOP-214");
}
