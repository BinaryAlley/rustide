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

/// Covers GITBASE-035: for an unknown author the bar keeps its own words and adds Git's line, and no line when Git said none.
#[test]
fn for_outcome_when_the_author_is_unknown_should_add_only_what_git_said() {
    // Arrange
    let prefix = "Could not commit, because Git does not know the name and e-mail address for your commits.";
    let cases = [
        ("Author identity unknown\n\n*** Please tell me who you are.\n", format!("{prefix} Author identity unknown")),
        ("", prefix.to_owned()),
        ("hint: please configure your name\n", prefix.to_owned()),
        ("https://ada:s3cret@example.invalid/x\n", format!("{prefix} https://***@example.invalid/x")),
    ];

    for (output, expected) in cases {
        let outcome = OperationOutcome::Failed { reason: FailureReason::UnknownAuthor, message: GitMessage::from_output(output.as_bytes()) };

        // Act
        let message = BarMessage::for_outcome(OperationKind::Commit, Some(&outcome), false);
        let text = message.as_ref().map_or_default(BarMessage::text).to_owned();

        // Assert
        assert_eq!(text, expected, "case: {output:?}");
        assert!(!text.contains("s3cret"), "case: {output:?}");
    }
}

/// Covers GITBASE-035: when Git names no reason for a lock, the bar's sentences are joined by one space.
#[test]
fn for_outcome_when_a_locked_failure_has_no_reason_should_join_its_sentences_with_one_space() {
    // Arrange
    let outcome = OperationOutcome::Failed { reason: FailureReason::Locked, message: GitMessage::from_output(b"") };

    // Act
    let message = BarMessage::for_outcome(OperationKind::Stage, Some(&outcome), false);
    let text = message.as_ref().map_or_default(BarMessage::text).to_owned();

    // Assert
    assert!(text.contains("repository.") && text.contains("The lock file"), "{text}");
    assert!(!text.contains("  "), "the sentences are joined by one space: {text:?}");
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

/// Covers GITBASE-090: a name with control characters or marks that turn the direction of writing is drawn with replacement characters.
#[test]
fn shown_text_when_a_name_changes_how_it_is_written_should_replace_its_marks() {
    // Arrange
    let message = BarMessage::warning("The branch \u{202E}niam\u{1b}[31m was not found.\nTry another one.");

    // Act
    let shown = message.shown_text();

    // Assert
    assert_eq!(shown, "The branch \u{FFFD}niam\u{FFFD}[31m was not found.\nTry another one.");
}
