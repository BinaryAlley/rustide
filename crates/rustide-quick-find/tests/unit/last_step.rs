//! Unit tests for [`LastStep`].

use serde_json::json;

use crate::last_step::{LastStep, LastStepStatus};

/// Covers QUICKFIND-025 and QUICKFIND-044: every step has its number, how far it is and a message, and only one that replaces has the number of matches.
#[test]
fn to_json_when_the_step_replaces_should_have_the_number_of_replacements_only_then() {
    let cases = [
        (LastStepStatus::Running, None, json!({ "operation": 7, "status": "running", "message": null })),
        (LastStepStatus::Found, Some(3), json!({ "operation": 7, "status": "found", "message": null, "replacements": 3 })),
        (LastStepStatus::NotFound("No.".to_owned()), Some(0), json!({ "operation": 7, "status": "not-found", "message": "No.", "replacements": 0 })),
    ];

    for (status, replacement_count, expected) in cases {
        // Act
        let shown = LastStep { operation: 7, status, replacement_count }.to_json();

        // Assert
        assert_eq!(shown, expected);
    }
}
