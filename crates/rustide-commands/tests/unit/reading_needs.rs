//! Unit tests for [`ReadingNeeds`].

use crate::{AgentPermission, ReadingNeeds};

/// A permission.
const FIRST: AgentPermission = AgentPermission { name: "First", description: "The first one." };

/// Another one, whose name comes after that of [`FIRST`].
const SECOND: AgentPermission = AgentPermission { name: "Second", description: "The second one." };

/// Covers DEBUGRUN-082: what is made of two sensitive things needs the permissions of both, in whichever order they come together, and each only once.
#[test]
fn and_when_several_needs_come_together_should_name_each_permission_once() {
    // Arrange
    let [first, second] = [&FIRST, &SECOND].map(|permission| ReadingNeeds::from(Some(permission)));

    // Act
    let both = second.clone().and(&first).and(second.clone());

    // Assert
    assert_eq!(both, first.and(second));
    assert_eq!(both.permissions().map(|permission| permission.name).collect::<Vec<_>>(), ["First", "Second"]);
}

#[test]
fn is_empty_when_no_permission_is_needed_should_say_so() {
    // Arrange
    let nothing = ReadingNeeds::from(None);

    // Act
    let answers = [nothing.is_empty(), nothing.clone().and(None).is_empty(), nothing.and(Some(&FIRST)).is_empty()];

    // Assert
    assert_eq!(answers, [true, true, false]);
}
