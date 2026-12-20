//! Behavior tests for the message bar of the Git Changes window, also while an operation takes long (specs/git/shared-behavior.md, GITBASE-031 to GITBASE-036).

use std::time::Duration;

use gpui::px;
use rustide_git::{FailureReason, GitMessage, OperationOutcome, RepositoryReading};
use rustide_user_interface::{OutputService, ToolWindowId};
use serde_json::{Value, json};

use crate::{
    changes_window::{BRANCH_BOX, CONTENT, ChangesWindow, MESSAGE_BAR, PROGRESS_LINE, modified, snapshot_with},
    git_shell::work_folder,
};

/// The link in the message bar that stops the operation.
const CANCEL: &str = "git-message-bar-cancel";

/// The link in the message bar that shows everything that Git wrote.
const DETAILS: &str = "git-message-bar-details";

/// The button that closes the message bar.
const CLOSE: &str = "git-message-bar-close";

/// The window with the outputs.
const OUTPUT: ToolWindowId = ToolWindowId::new("output");

/// An output of another feature.
const OTHER_OUTPUT: &str = "Other";

/// What Git and a hook write when they refuse a commit.
const REFUSAL: &str = "checking the style\nerror: line 3 is too long\nerror: the commit was refused";

/// Opens the window with one changed file and starts a commit.
///
/// # Errors
///
/// Returns why the window could not be opened.
fn while_committing() -> Result<ChangesWindow, String> {
    let mut changes = ChangesWindow::with_files(vec![modified("one.txt")])?;
    changes.run("git.set-commit-message", &[("text", "Fix")]);
    changes.run("git.commit-all", &[]);
    Ok(changes)
}

/// Opens the window and lets a commit fail with the message [`REFUSAL`].
///
/// # Errors
///
/// Returns why the window could not be opened, or that nothing was committed.
fn after_a_failure() -> Result<ChangesWindow, String> {
    let changes = while_committing()?;
    let outcome = OperationOutcome::Failed { reason: FailureReason::Other, message: GitMessage::from_output(REFUSAL.as_bytes()) };
    changes.git.shell.end_next_operation(outcome, &snapshot_with(vec![modified("one.txt")]))?;
    Ok(changes)
}

/// Covers GITCHANGES-003 and GITBASE-034: the bar is there only while there is a message, above everything else, and its button closes it.
#[test]
fn message_bar_when_an_operation_failed_should_push_the_window_down_until_it_is_closed() {
    // Arrange
    let mut untouched = ChangesWindow::with_files(vec![modified("one.txt")]).expect("the window opens");
    let without_message = (untouched.is_drawn(MESSAGE_BAR), untouched.bounds(BRANCH_BOX).top());
    let mut changes = after_a_failure().expect("the commit fails");

    // Act
    let (bar, content_top) = (changes.bounds(MESSAGE_BAR), changes.bounds(CONTENT).top());
    let pushed = changes.bounds(BRANCH_BOX).top();
    changes.click(CLOSE);

    // Assert
    assert!(!without_message.0, "there is no message at first");
    assert!((bar.top() - content_top).abs() <= px(1.0) && bar.bottom() <= pushed, "above the branch box: {bar:?}, {pushed:?}");
    assert!(pushed > without_message.1, "the rest is lower");
    assert_eq!((changes.is_drawn(MESSAGE_BAR), changes.bounds(BRANCH_BOX).top(), changes.bar_text()), (false, without_message.1, String::new()));
}

/// Covers GITBASE-034: a text that is too long for one line wraps, so that the bar gets higher.
#[test]
fn message_bar_when_the_window_is_narrow_should_wrap_its_text() {
    // Arrange
    let mut changes = after_a_failure().expect("the commit fails");
    changes.resize(4_000.0, 1_000.0);
    let wide = changes.bounds(MESSAGE_BAR).size.height;

    // Act
    changes.resize(1_100.0, 1_000.0);
    let narrow = changes.bounds(MESSAGE_BAR).size.height;

    // Assert
    assert!(narrow > wide, "narrow: {narrow:?}, wide: {wide:?}");
}

/// Covers GITBASE-035: everything that Git and the hook wrote is in the output "Git", and the link shows it there.
#[test]
fn details_when_clicked_should_show_everything_that_git_wrote() {
    // Arrange
    let mut changes = after_a_failure().expect("the commit fails");
    changes.git.add_stand_in(OUTPUT, "view.output").expect("there is no such window yet");
    changes.git.shell.context.update(|app| OutputService::register(app, OTHER_OUTPUT)).expect("there is no such output yet");
    let is_other_chosen = changes.git.shell.context.update(|app| OutputService::choose(app, OTHER_OUTPUT));

    // Act
    changes.click(DETAILS);

    // Assert
    assert!(is_other_chosen, "another output was shown before");
    let state = changes.git.state("output.text");
    let lines = state.get("lines").and_then(Value::as_array).cloned().unwrap_or_default();
    let texts: Vec<&str> = lines.iter().filter_map(|line| line.get("text")?.as_str()).collect();
    assert_eq!(state.get("selected"), Some(&json!("Git")), "state: {state}");
    assert!(REFUSAL.lines().all(|line| texts.contains(&line)), "lines: {texts:?}");
    assert!(changes.git.is_open(OUTPUT), "the window with the output is shown");
}

/// Covers GITBASE-034 and GITBASE-035: a message without details has no link to them.
#[test]
fn details_when_there_are_none_should_not_be_offered() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![modified("one.txt")]).expect("the window opens");

    // Act
    changes.run("git.commit-all", &[]);

    // Assert
    assert_eq!([MESSAGE_BAR, DETAILS, CANCEL].map(|part| changes.is_drawn(part)), [true, false, false]);
}

/// Covers GITBASE-032: after two seconds the message bar names the commit, which can be cancelled there until it ends.
#[test]
fn cancel_when_a_commit_takes_long_should_be_offered_after_two_seconds() {
    // Arrange
    let mut changes = while_committing().expect("the window opens");
    let commit = changes.git.shell.next_operation().expect("a commit was started");

    // Act
    changes.git.shell.pass(Duration::from_millis(1_900));
    let early = (changes.is_drawn(CANCEL), changes.bar_text());
    changes.git.shell.pass(Duration::from_millis(200));
    let running_text = changes.bar_text();
    changes.click(CANCEL);
    let is_cancelled = commit.is_cancelled();
    commit.end(OperationOutcome::Cancelled);
    changes.git.shell.answer_reads(&snapshot_with(vec![modified("one.txt")]));

    // Assert
    assert_eq!((early, &*running_text, is_cancelled), ((false, String::new()), "Committing...", true), "the bar names the operation");
    assert!(!changes.is_drawn(CANCEL), "there is nothing left to cancel");
    assert_eq!((changes.bar_text(), changes.message()), ("The commit was cancelled.".to_owned(), "Fix".to_owned()));
}

/// Covers GITBASE-032: what cannot be cancelled does not offer it.
#[test]
fn cancel_when_files_are_staged_should_not_be_offered() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![modified("one.txt")]).expect("the window opens");
    changes.run("git.stage-all", &[]);

    // Act
    changes.git.shell.pass(Duration::from_secs(5));

    // Assert
    assert_eq!((changes.is_drawn(BRANCH_BOX), changes.is_drawn(CANCEL)), (true, false));
}

/// Covers GITBASE-032, GITBASE-034 and GITCHANGES-003: the bar is drawn only once there is a message; before two seconds an operation running has
/// none, and then the bar names the operation and offers Cancel.
#[test]
fn message_bar_when_a_commit_has_run_less_than_two_seconds_should_not_be_drawn() {
    // Arrange
    let mut changes = while_committing().expect("the window opens");
    let at_start = (changes.is_drawn(MESSAGE_BAR), changes.is_drawn(CANCEL));

    // Act
    changes.git.shell.pass(Duration::from_millis(1_900));
    let before_named = (changes.is_drawn(MESSAGE_BAR), changes.is_drawn(CANCEL), changes.bar_text());
    changes.git.shell.pass(Duration::from_millis(200));
    let named = (changes.is_drawn(MESSAGE_BAR), changes.bar_text());

    // Assert
    assert_eq!(at_start, (false, false), "no message yet");
    assert_eq!(before_named, (false, false, String::new()), "still none before two seconds");
    assert_eq!(named, (true, "Committing...".to_owned()), "then the bar names the commit");
}

/// Covers GITBASE-015, GITBASE-031 and GITBASE-032: an operation of the repository that was opened before keeps its name and its Cancel link out of the Git
/// Changes window of the repository opened meanwhile.
#[test]
fn message_bar_when_an_operation_of_a_closed_repository_takes_long_should_not_name_it_in_the_new_repository() {
    // Arrange
    let mut changes = while_committing().expect("the window opens");
    let mut other = snapshot_with(vec![modified("one.txt")]);
    other.top_folder = work_folder().join("Other");
    changes.git.shell.close_solution();
    changes.git.shell.open_solution(&other.top_folder);
    changes.git.shell.answer_next(RepositoryReading::Ready(Box::new(other))).expect("the other repository is read");

    // Act
    changes.git.shell.pass(Duration::from_millis(2_100));
    let named = (changes.bar_text(), changes.is_drawn(CANCEL), changes.is_drawn(PROGRESS_LINE));

    // Assert
    assert_eq!(named, (String::new(), false, false), "the other repository shows no operation of the closed one");
}
