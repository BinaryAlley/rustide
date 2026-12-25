//! Unit tests for [`ListUsedLast`].

use gpui::TestAppContext;
use rustide_commands::CommandId;

use crate::ListUsedLast;

/// The command of the first list.
const FIRST: CommandId = CommandId::new("first.next");
/// The command of the second list.
const SECOND: CommandId = CommandId::new("second.next");
/// A command that belongs to no list.
const OTHER: CommandId = CommandId::new("other.next");

/// Covers FINDREF-015: the keys go to the commands of the list that was used last, and to all of them while no list was used or that one is gone. A command
/// that shares its keys with no list always has them.
#[test]
fn takes_keys_when_lists_are_used_and_left_should_follow_the_one_used_last() {
    // Arrange
    let context = TestAppContext::single();
    let taken = |shown: &TestAppContext| shown.read(|app| [FIRST, SECOND, OTHER].map(|command| ListUsedLast::takes_keys(app, command)));
    let without_lists = taken(&context);
    context.update(|app| {
        ListUsedLast::share_keys(app, "first", [FIRST]);
        ListUsedLast::share_keys(app, "second", [SECOND]);
    });

    // Act
    let unused = taken(&context);
    context.update(|app| ListUsedLast::use_list(app, "first"));
    let first_used = taken(&context);
    context.update(|app| ListUsedLast::use_list(app, "second"));
    let second_used = taken(&context);
    context.update(|app| ListUsedLast::leave(app, "first"));
    let other_left = taken(&context);
    context.update(|app| ListUsedLast::leave(app, "second"));
    let left = taken(&context);

    // Assert
    assert_eq!([without_lists, unused, left], [[true; 3]; 3]);
    assert_eq!(first_used, [true, false, true]);
    assert_eq!([second_used, other_left], [[false, true, true]; 2], "leaving a list that is not in use changes nothing");
}
