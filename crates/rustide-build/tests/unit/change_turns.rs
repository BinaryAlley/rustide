//! Unit tests for [`ChangeTurns`].

use rustide_user_interface::PackageRestoreEnd;

use crate::change_turns::ChangeTurns;

/// Covers NUGET-058.
#[test]
fn give_when_two_wait_should_give_the_turn_to_the_first() {
    // Arrange
    let mut turns = ChangeTurns::default();
    let (first, second) = (turns.wait(), turns.wait());

    // Act
    let given = turns.give();

    // Assert
    assert!(given.is_some() && turns.is_taken());
    first.try_recv().expect("the first has its turn");
    second.try_recv().expect_err("the second still waits");
}

/// Whoever has given up its place does not keep the others waiting.
#[test]
fn give_when_the_first_has_given_up_should_give_the_turn_to_the_next() {
    // Arrange
    let mut turns = ChangeTurns::default();
    drop(turns.wait());
    let second = turns.wait();

    // Act
    let given = turns.give();

    // Assert
    assert!(given.is_some());
    second.try_recv().expect("the second has its turn");
}

/// Covers NUGET-058.
#[test]
fn give_when_nobody_waits_should_leave_the_turn_free() {
    // Arrange
    let mut turns = ChangeTurns::default();

    // Act
    let given = turns.give();

    // Assert
    assert!(given.is_none() && !turns.is_taken());
}

/// The end of a turn is noticed late, so it can come after the solution was closed and another change has its turn.
#[test]
fn end_when_an_earlier_turn_ends_should_leave_the_present_one() {
    // Arrange
    let mut turns = ChangeTurns::default();
    let _first = turns.wait();
    let (earlier, _) = turns.give().expect("one waits");
    turns.close();
    let _second = turns.wait();
    let (present, _) = turns.give().expect("one waits");

    // Act
    let has_ended_earlier = turns.end(earlier);
    let is_taken = turns.is_taken();
    let has_ended_present = turns.end(present);

    // Assert
    assert!(!has_ended_earlier && is_taken);
    assert!(has_ended_present && !turns.is_taken());
}

/// Covers NUGET-058: nobody waits for a solution that is closed.
#[test]
fn close_when_some_wait_should_let_them_go() {
    // Arrange
    let mut turns = ChangeTurns::default();
    let waiting = turns.wait();
    let end = turns.wait_for_restore();

    // Act
    turns.close();

    // Assert
    assert!(waiting.is_closed() && end.is_closed() && !turns.is_taken());
}

/// Covers NUGET-055.
#[test]
fn tell_restore_end_when_somebody_waits_should_tell_it_once() {
    // Arrange
    let mut turns = ChangeTurns::default();
    let end = turns.wait_for_restore();

    // Act
    turns.tell_restore_end(|| PackageRestoreEnd::Cancelled);
    turns.tell_restore_end(|| PackageRestoreEnd::Succeeded);

    // Assert
    assert_eq!(end.try_recv(), Ok(PackageRestoreEnd::Cancelled));
    end.try_recv().expect_err("the end is told once");
}
