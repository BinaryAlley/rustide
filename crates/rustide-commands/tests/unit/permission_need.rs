//! Unit tests for [`PermissionNeed`].

use crate::{AgentPermission, CommandArguments, PermissionNeed};

/// The permission of the tests.
const DISCARD: AgentPermission = AgentPermission { name: "Discard Unsaved Work", description: "Loses what was not saved." };

/// Covers ADR 0006, point 2.
#[test]
fn applies_to_when_the_permission_is_always_needed_should_hold_for_any_arguments() {
    // Arrange
    let need = PermissionNeed::Always(&DISCARD);

    for arguments in [CommandArguments::default(), CommandArguments::default().with("answer", "cancel")] {
        // Act
        let applies = need.applies_to(&arguments);

        // Assert
        assert!(applies, "arguments: {arguments:?}");
    }
    assert_eq!(need.permission(), &DISCARD);
}

/// Covers ADR 0006, point 2: a permission for some values of an argument only.
#[test]
fn applies_to_when_only_some_values_need_the_permission_should_hold_for_exactly_those() {
    // Arrange
    let need = PermissionNeed::ForArgument { permission: &DISCARD, parameter: "answer", values: &["dont-save", "discard-all"] };
    let cases = [
        ("the first value", CommandArguments::default().with("answer", "dont-save"), true),
        ("another value", CommandArguments::default().with("answer", "discard-all"), true),
        ("among other arguments", CommandArguments::default().with("path", "a.txt").with("answer", "dont-save"), true),
        ("a harmless value", CommandArguments::default().with("answer", "save"), false),
        ("a part of a value", CommandArguments::default().with("answer", "dont"), false),
        ("no value", CommandArguments::default().with("answer", ""), false),
        ("the value in another argument", CommandArguments::default().with("path", "dont-save"), false),
        ("no argument", CommandArguments::default(), false),
    ];

    for (case, arguments, expected) in cases {
        // Act
        let applies = need.applies_to(&arguments);

        // Assert
        assert_eq!(applies, expected, "case: {case}");
    }
    assert_eq!(need.permission(), &DISCARD);
}
