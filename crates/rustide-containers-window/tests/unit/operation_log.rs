//! Unit tests for [`OperationLog`] (CONTAINERS-070, CONTAINERS-071).

use serde_json::json;

use crate::{
    operation_log::OperationLog,
    window_commands::{PRUNE, START, STOP},
};

/// Covers CONTAINERS-070.
#[test]
fn begin_when_actions_follow_each_other_should_number_them_from_one_and_list_the_newest_first() {
    // Arrange
    let mut log = OperationLog::default();

    // Act
    let first = log.begin(START, "builder");
    log.end(first, None);
    let second = log.begin(PRUNE, "");

    // Assert
    assert_eq!((first, second), (1, 2));
    let expected = json!([
        { "number": 2, "action": "containers.prune", "target": "", "state": "running", "message": null },
        { "number": 1, "action": "containers.start", "target": "builder", "state": "done", "message": null },
    ]);
    assert_eq!(log.to_json(), expected);
}

/// Covers CONTAINERS-070: only one action runs at a time, and the log says whether one does.
#[test]
fn is_running_when_an_action_began_and_has_not_ended_should_be_true() {
    // Arrange
    let mut log = OperationLog::default();
    let before = log.is_running();

    // Act
    let number = log.begin(STOP, "web-shop");
    let while_running = log.is_running();
    log.end(number, None);

    // Assert
    assert_eq!((before, while_running, log.is_running()), (false, true, false));
}

/// Covers CONTAINERS-071.
#[test]
fn end_when_the_action_failed_should_keep_the_reason() {
    // Arrange
    let mut log = OperationLog::default();
    let number = log.begin(STOP, "web-shop");

    // Act
    log.end(number, Some("the container is gone".to_owned()));
    log.end(number.saturating_add(7), Some("an action that never began".to_owned()));

    // Assert
    let expected = json!([{ "number": 1, "action": "containers.stop", "target": "web-shop", "state": "failed", "message": "the container is gone" }]);
    assert_eq!(log.to_json(), expected);
}

/// Covers CONTAINERS-070: the log keeps the last twenty actions, and the numbers go on.
#[test]
fn begin_when_the_log_is_full_should_drop_the_oldest_action() {
    // Arrange
    let mut log = OperationLog::default();

    // Act
    for _ in 0..25 {
        let number = log.begin(START, "builder");
        log.end(number, None);
    }

    // Assert
    let state = log.to_json();
    let numbers: Vec<u64> = state.as_array().into_iter().flatten().filter_map(|operation| operation["number"].as_u64()).collect();
    assert_eq!(numbers, (6..=25).rev().collect::<Vec<u64>>());
}
