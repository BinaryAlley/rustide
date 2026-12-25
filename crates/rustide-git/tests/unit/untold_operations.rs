//! Unit tests for [`UntoldOperations`].

use std::{path::PathBuf, sync::Arc};

use crate::{
    repository_state::RepositoryState,
    untold_operations::{UntoldOperation, UntoldOperations},
    work_tree_before::WorkTreeBefore,
};

/// Returns operations of which those with `numbers` were started.
fn started(numbers: &[u64]) -> UntoldOperations {
    let mut operations = UntoldOperations::default();
    for number in numbers {
        operations.start(*number, WorkTreeBefore::look(Arc::new(RepositoryState::Reading)));
    }
    operations
}

/// Returns the numbers of `operations`.
fn numbers(operations: &[UntoldOperation]) -> Vec<u64> {
    operations.iter().map(|operation| operation.number).collect()
}

/// Covers DIAG-016: only an operation that has ended is told of, until that was done.
#[test]
fn ended_when_one_still_runs_should_leave_it_out() {
    // Arrange
    let mut operations = started(&[1, 2]);

    // Act
    let while_both_run = numbers(&operations.ended());
    operations.end(1);
    operations.end(7);
    let after_the_first = numbers(&operations.ended());
    let taken = numbers(&operations.take_told(&[1], &Arc::from([])));

    // Assert
    assert_eq!((while_both_run, after_the_first, taken), (vec![], vec![1], vec![1]));
    assert!(operations.ended().is_empty());
}

/// Covers DIAG-016: what the language host was told of while an operation ran has to be told once more after it, because it can bring the files back.
#[test]
fn take_told_when_another_operation_was_started_should_keep_the_files_for_it() {
    // Arrange
    let mut operations = started(&[1, 2]);
    operations.end(1);
    let paths: Arc<[PathBuf]> = Arc::from([PathBuf::from("a.cs")]);

    // Act
    operations.take_told(&[1], &paths);
    operations.end(2);
    let second = operations.ended();

    // Assert
    assert_eq!(second.iter().map(|operation| operation.told_since.clone()).collect::<Vec<_>>(), [vec![paths]]);
}

/// Covers DIAG-016: when the solution is closed, only what still runs stays.
#[test]
fn take_ended_when_called_should_keep_what_still_runs() {
    // Arrange
    let mut operations = started(&[1, 2]);
    operations.end(1);

    // Act
    let taken = numbers(&operations.take_ended());
    operations.end(2);

    // Assert
    assert_eq!((taken, numbers(&operations.ended())), (vec![1], vec![2]));
}
