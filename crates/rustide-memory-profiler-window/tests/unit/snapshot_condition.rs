//! Unit tests for the condition on which snapshots are taken.

use rustide_commands::CommandArguments;
use rustide_user_interface::SessionTime;

use crate::snapshot_condition::{ActiveCondition, ConditionKind, ConditionValues};

/// The bytes of a megabyte.
const MEGABYTE: u64 = 1_024 * 1_024;

/// Returns the condition with the number `number` for `kind` alone, started at the beginning with 100 MB of memory.
fn only(kind: ConditionKind, number: u32) -> ActiveCondition {
    let values = ConditionValues::new(ConditionKind::ALL.map(|other| (other == kind).then_some(number))).expect("it says when");
    ActiveCondition::start(values, SessionTime::default(), 100 * MEGABYTE, None)
}

/// Returns whether `condition` wants a snapshot after `seconds` with `megabytes` of memory.
fn look(condition: &mut ActiveCondition, seconds: u32, megabytes: u64) -> bool {
    condition.look(at(seconds), megabytes * MEGABYTE)
}

/// Returns the time after `seconds`.
fn at(seconds: u32) -> SessionTime {
    SessionTime::from_milliseconds(f64::from(seconds) * 1_000.0)
}

/// Covers MEMPROF-026: each condition holds from its number on and not before.
#[test]
fn look_when_a_number_is_reached_should_want_a_snapshot() {
    let cases = [
        (ConditionKind::GrownMegabytes, 50, (20, 149), (20, 150)),
        (ConditionKind::GrownPercent, 20, (20, 119), (20, 120)),
        (ConditionKind::PassedMegabytes, 200, (20, 200), (20, 201)),
        (ConditionKind::Minutes, 2, (119, 100), (120, 100)),
    ];
    for (kind, number, before, after) in cases {
        // Arrange
        let mut condition = only(kind, number);

        // Act
        let wanted = [before, after].map(|(seconds, megabytes)| look(&mut condition, seconds, megabytes));

        // Assert
        assert_eq!(wanted, [false, true], "{kind:?}");
    }
}

/// Covers MEMPROF-026: growth counts from the last snapshot, and there is none within ten seconds after one.
#[test]
fn look_when_a_snapshot_was_just_taken_should_wait_and_count_from_it() {
    // Arrange
    let mut condition = only(ConditionKind::GrownMegabytes, 50);
    condition.note_snapshot(at(100), 200 * MEGABYTE);

    // Act
    let wanted = [(105, 300), (111, 240), (112, 250)].map(|(seconds, megabytes)| look(&mut condition, seconds, megabytes));

    // Assert
    assert_eq!(wanted, [false, false, true]);
}

/// Covers MEMPROF-026: memory that stays above the limit has passed it once, also when that was while no snapshot could be taken.
#[test]
fn look_when_memory_stays_above_the_limit_should_want_one_snapshot() {
    // Arrange
    let mut condition = only(ConditionKind::PassedMegabytes, 200);
    condition.note_snapshot(at(0), 100 * MEGABYTE);

    // Act
    let passed = [(5, 300), (12, 300)].map(|(seconds, megabytes)| look(&mut condition, seconds, megabytes));
    condition.note_snapshot(at(12), 300 * MEGABYTE);
    let above = look(&mut condition, 60, 400);
    let again = [(70, 100), (80, 201)].map(|(seconds, megabytes)| look(&mut condition, seconds, megabytes));

    // Assert
    assert_eq!((passed, above, again), ([false, true], false, [false, true]));
}

/// Covers MEMPROF-026: the number of snapshots is limited.
#[test]
fn count_when_the_last_snapshot_was_taken_should_say_so() {
    let numbers = ConditionValues::new([Some(1), None, None, None, Some(2)]).expect("it says when");
    let mut condition = ActiveCondition::start(numbers, SessionTime::default(), 0, None);
    assert_eq!([condition.count(), condition.count()], [false, true]);
    assert_eq!(condition.state()["taken"], 2);
}

/// Covers MEMPROF-026 and MEMPROF-140: numbers that make no sense, and a limit alone, are refused.
#[test]
fn from_arguments_when_the_numbers_make_no_sense_should_be_refused() {
    for (name, value) in [("grown-megabytes", "0"), ("minutes", "-1"), ("grown-percent", "many"), ("passed-megabytes", "1000001"), ("most", "3")] {
        let outcome = ConditionValues::from_arguments(&CommandArguments::default().with(name, value));
        assert!(outcome.is_err(), "{name} {value}: {outcome:?}");
    }
    assert_eq!(ConditionValues::from_arguments(&CommandArguments::default()), Ok(None));
}
