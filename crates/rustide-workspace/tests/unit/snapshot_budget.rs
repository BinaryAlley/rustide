//! Unit tests for [`SnapshotBudget`].

use std::{sync::Arc, thread, time::Duration};

use crate::{MemorySnapshotError, snapshot_budget::SnapshotBudget};

/// Covers MEMPROF-124: the limits hold for all snapshots together, and exactly as much is enough.
#[test]
fn reserve_when_all_together_have_too_many_should_fail_until_room_is_given_back() {
    // Arrange
    let budget = Arc::new(SnapshotBudget::new(10, 20));
    let first = budget.reserve(6, 5).expect("there is room");
    let _second = budget.reserve(4, 15).expect("exactly as much as there is left is enough");
    let expected = MemorySnapshotError::TooManyTogether { maximum_objects: 10, maximum_references: 20 };

    // Act
    let refused = [(1, 0), (0, 1), (u64::MAX, u64::MAX)].map(|(objects, references)| budget.reserve(objects, references).err());
    drop(first);
    let afterwards = budget.reserve(6, 5).err();

    // Assert
    assert_eq!(refused, [Some(expected.clone()), Some(expected.clone()), Some(expected)]);
    assert_eq!(afterwards, None);
}

/// Covers MEMPROF-100: whoever exits can wait for the end of the work, but not without a limit.
#[test]
fn wait_until_idle_when_somebody_works_should_wait_for_the_end_or_the_limit() {
    // Arrange
    let budget = Arc::new(SnapshotBudget::new(1, 1));
    let long = Duration::from_secs(120);

    // Act
    let at_first = budget.wait_until_idle(Duration::ZERO);
    let slot = budget.begin_work();
    let while_working = budget.wait_until_idle(Duration::from_millis(1));
    let worker = thread::spawn(move || drop(slot));
    let afterwards = budget.wait_until_idle(long);

    // Assert
    worker.join().expect("the thread ends");
    assert_eq!((at_first, while_working, afterwards), (true, false, true));
}

/// Covers MEMPROF-039.
#[test]
fn begin_work_when_somebody_works_should_return_none_until_that_ends() {
    // Arrange
    let budget = Arc::new(SnapshotBudget::new(1, 1));

    // Act
    let slot = budget.begin_work();
    let (while_working, is_refused) = (budget.is_working(), budget.begin_work().is_none());
    drop(slot);

    // Assert
    assert!(while_working && is_refused);
    assert!(!budget.is_working() && budget.begin_work().is_some());
}
