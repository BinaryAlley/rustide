//! Unit tests for [`CommandOutcome`].

use super::CommandOutcome;

/// Covers DEBUGRUN-082: the reason of a failure can repeat a text that is kept from agents, so the form for debugging, which gets into logs, has only that the
/// command failed.
#[test]
fn fmt_when_a_command_failed_should_not_show_why() {
    // Arrange
    let outcome = CommandOutcome::Failed { message: "\"token7413\" is no expression.".to_owned() };

    // Act
    let shown = format!("{outcome:?}");

    // Assert
    assert!(shown.contains("Failed") && !shown.contains("token7413"), "{shown}");
}

/// The other outcomes have nothing that anybody has to be kept from, and a log shows them in full.
#[test]
fn fmt_when_a_command_did_not_fail_should_show_all_of_it() {
    let cases = [
        (CommandOutcome::Completed, "Completed"),
        (CommandOutcome::Started { operation: 7 }, "Started { operation: 7 }"),
        (CommandOutcome::Asked { question: 3 }, "Asked { question: 3 }"),
        (CommandOutcome::NotImplemented { message: "Later.".to_owned() }, "NotImplemented { message: \"Later.\" }"),
        (CommandOutcome::Unknown, "Unknown"),
    ];
    for (outcome, expected) in cases {
        // Act
        let shown = format!("{outcome:?}");

        // Assert
        assert_eq!(shown, expected);
    }
}
