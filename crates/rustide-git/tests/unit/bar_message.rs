//! Unit tests for [`BarMessage`].

use serde_json::json;

use crate::{FailureReason, GitMessage, OperationOutcome, bar_message::BarMessage, operation_kind::OperationKind};

/// Returns the failure that Git describes with `text`.
fn failed(text: &str) -> OperationOutcome {
    OperationOutcome::Failed { reason: FailureReason::Other, message: GitMessage::from_output(text.as_bytes()) }
}

/// Covers GITBASE-035: our own words, then the line of Git that names the reason.
#[test]
fn for_outcome_when_an_operation_failed_should_name_it_and_the_reason() {
    // Arrange
    let cases = [
        (OperationKind::Stage, "warning: line endings\nfatal: no space left\nmore", "Could not stage the files. fatal: no space left"),
        (OperationKind::Unstage, "hint: try again\n\nbroken", "Could not unstage the files. broken"),
        (OperationKind::Commit, "On branch main\nnothing to commit", "Could not commit. nothing to commit"),
        (OperationKind::SetIdentity, "", "Could not set the name and e-mail address."),
    ];

    for (kind, output, expected) in cases {
        // Act
        let message = BarMessage::for_outcome(kind, Some(&failed(output)), false);

        // Assert
        assert_eq!(message.as_ref().map(BarMessage::text), Some(expected), "case: {kind:?}");
        assert!(message.is_some_and(|message| message.is_warning()), "case: {kind:?}");
    }
}

/// Covers GITBASE-034: only a commit has something to say when it succeeds.
#[test]
fn for_outcome_when_nothing_failed_should_have_information_about_commits_only() {
    // Arrange
    let succeeded = |commit: Option<&str>| OperationOutcome::Succeeded { commit: commit.map(str::to_owned) };
    let cases = [
        (OperationKind::Stage, succeeded(None), None),
        (OperationKind::SetIdentity, succeeded(None), None),
        (OperationKind::Commit, succeeded(Some("1a2b3c4d")), Some("Commit 1a2b3c4d was created.")),
        (OperationKind::Commit, succeeded(None), Some("The commit was created.")),
        (OperationKind::Commit, OperationOutcome::Cancelled, Some("The commit was cancelled.")),
    ];

    for (kind, outcome, expected) in cases {
        // Act
        let message = BarMessage::for_outcome(kind, Some(&outcome), false);

        // Assert
        assert_eq!(message.as_ref().map(BarMessage::text), expected, "case: {kind:?} {outcome:?}");
        assert!(message.is_none_or(|message| !message.is_warning()), "case: {kind:?} {outcome:?}");
    }
}

#[test]
fn to_json_when_there_are_details_should_hold_all_that_git_wrote() {
    // Arrange
    let failure = BarMessage::for_outcome(OperationKind::Commit, Some(&failed("first\nsecond")), false).expect("a failure has a message");

    // Act
    let states = [failure.to_json(), BarMessage::information("Done.").to_json()];

    // Assert
    let expected = [
        json!({ "kind": "warning", "text": "Could not commit. first", "details": "first\nsecond", "isShortened": false }),
        json!({ "kind": "information", "text": "Done.", "details": null, "isShortened": false }),
    ];
    assert_eq!(states, expected);
}
