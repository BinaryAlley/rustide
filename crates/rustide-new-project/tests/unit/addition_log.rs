//! Unit tests for [`AdditionLog`].

use std::path::PathBuf;

use serde_json::{Value, json};

use crate::{addition_log::AdditionLog, error::AdditionProblem};

/// Returns the field `field` of every addition in `log`.
fn fields(log: &AdditionLog, field: &str) -> Vec<Value> {
    let state = log.to_json();
    state.get("additions").and_then(Value::as_array).into_iter().flatten().filter_map(|addition| addition.get(field).cloned()).collect()
}

/// Covers NEWPROJ-068: an addition runs until it ended, and then says how and why.
#[test]
fn finish_when_an_addition_ended_should_say_how() {
    let cases = [
        (Ok("done".to_owned()), "succeeded", "done"),
        (Err(AdditionProblem::Cancelled("given up".to_owned())), "cancelled", "given up"),
        (Err(AdditionProblem::Refused("not this one".to_owned())), "failed", "not this one"),
        (Err(AdditionProblem::Failed("broken".to_owned())), "failed", "broken"),
    ];
    for (outcome, result, message) in cases {
        // Arrange
        let mut log = AdditionLog::default();
        log.finish(&outcome);
        let number = log.start(PathBuf::from("App.csproj"), "adding".to_owned());
        let (was_running, first_result) = (log.is_running(), fields(&log, "result"));

        // Act
        log.finish(&outcome);

        // Assert
        assert_eq!((number, was_running, first_result), (1, true, vec![json!("running")]));
        assert!(!log.is_running(), "case: {result}");
        assert_eq!((fields(&log, "result"), fields(&log, "message")), (vec![json!(result)], vec![json!(message)]));
        assert_eq!(fields(&log, "project"), [json!("App.csproj")]);
    }
}

/// Covers NEWPROJ-068: only the last additions are kept, and their numbers go on.
#[test]
fn start_when_there_were_many_additions_should_forget_the_oldest() {
    // Arrange
    let mut log = AdditionLog::default();

    // Act
    for _ in 0..30 {
        log.start(PathBuf::from("App.csproj"), String::new());
        log.finish(&Ok(String::new()));
    }

    // Assert
    let numbers = fields(&log, "number");
    assert!(numbers.len() < 30 && !numbers.contains(&json!(1)), "{numbers:?}");
    assert_eq!(numbers.last(), Some(&json!(30)));
}
