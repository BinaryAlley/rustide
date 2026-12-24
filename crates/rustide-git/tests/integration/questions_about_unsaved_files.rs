//! Integration tests for [`rustide_git::GitService`]: the question about documents with unsaved changes when something has changed by the time it is answered
//! (QUESTION-022), and what it says.

use gpui::Entity;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_git::{
    ChangeKind, ChangeSection, GitOperation, RepositoryReading, RepositorySnapshot,
    fixtures::{RepositorySnapshotFixture, RepositorySnapshotOverrides},
};
use rustide_testkit::Override;
use rustide_user_interface::{CommandDispatcher, StateRegistry, StatusMessage};
use serde_json::{Value, json};

use crate::git_shell::{FakeDocumentView, GitShell, changed, work_folder, work_path};

/// Returns the sample repository, in which the files `names` changed and are listed in `section`.
fn sample_snapshot(names: &[&str], section: ChangeSection) -> RepositorySnapshot {
    let mut snapshot_fixture = RepositorySnapshotFixture::default();
    snapshot_fixture.create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        files: Override::Fixed(names.iter().map(|name| changed(name, section, ChangeKind::Modified)).collect()),
        ..RepositorySnapshotOverrides::default()
    })
}

/// Returns the shell with the sample repository, in which `names` changed, and a commit message.
///
/// # Errors
///
/// Returns why it could not be set up.
fn shell_with(names: &[&str]) -> Result<GitShell, String> {
    let mut shell = GitShell::with_snapshot(&sample_snapshot(names, ChangeSection::Changes))?;
    shell.run("git.set-commit-message", &[("text", "the message")]);
    Ok(shell)
}

/// Opens a document for `name` with unsaved changes.
fn open_changed(shell: &mut GitShell, name: &str) -> Entity<FakeDocumentView> {
    let document = shell.open_document(&work_path(name));
    set_unsaved(shell, &document, true);
    document
}

/// Gives `document` unsaved changes, or takes them away as saving does.
fn set_unsaved(shell: &mut GitShell, document: &Entity<FakeDocumentView>, is_unsaved: bool) {
    document.update(&mut shell.context, |view, view_context| view.set_dirty(is_unsaved, view_context));
    shell.context.run_until_parked();
}

/// Returns the state of the open question; its number is null when there is none.
fn question(shell: &GitShell) -> Value {
    shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default()
}

/// Returns how many files the open question lists.
fn listed_count(shell: &GitShell) -> Option<usize> {
    question(shell).get("items").and_then(Value::as_array).map(Vec::len)
}

/// Gives the open question `answer`.
fn answer(shell: &mut GitShell, answer: &str) -> CommandOutcome {
    let number = question(shell).get("id").map_or_default(Value::to_string);
    shell.run("window.answer-question", &[("question", &number), ("answer", answer)])
}

/// Covers QUESTION-022 and QUESTION-065: the answer was about other documents, so it is not carried out, and who started it stays known.
#[test]
fn answer_when_another_document_is_unsaved_by_now_should_ask_again() {
    for given in ["save", "dont-save"] {
        // Arrange
        let mut shell = shell_with(&["a.txt", "b.txt"]).expect("the repository is read");
        let first = open_changed(&mut shell, "a.txt");
        shell.context.update(|app| {
            CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| {
                CommandDispatcher::run(CommandId::new("git.stage-all"), &CommandArguments::default(), agent_app)
            })
        });
        let before = question(&shell);
        open_changed(&mut shell, "b.txt");

        // Act
        answer(&mut shell, given);

        // Assert
        let after = question(&shell);
        assert!(shell.next_operation().is_none(), "case: {given}");
        assert_eq!(listed_count(&shell), Some(2), "case: {given}");
        assert_ne!(before.get("id"), after.get("id"), "case: {given}");
        assert_eq!((before.get("causedBy"), after.get("causedBy")), (Some(&json!("agent")), Some(&json!("agent"))), "case: {given}");
        assert!(shell.context.read(|app| first.read(app).has_unsaved_changes()), "nothing was saved: {given}");
        answer(&mut shell, "dont-save");
        assert!(shell.next_operation().is_some(), "case: {given}");
    }
}

/// Covers QUESTION-022: when nothing is left to ask, what the user started goes on.
#[test]
fn answer_when_the_documents_have_been_saved_meanwhile_should_go_on() {
    for given in ["save", "dont-save"] {
        // Arrange
        let mut shell = shell_with(&["a.txt"]).expect("the repository is read");
        let document = open_changed(&mut shell, "a.txt");
        shell.run("git.commit-all", &[]);
        set_unsaved(&mut shell, &document, false);

        // Act
        answer(&mut shell, given);

        // Assert
        let operation = shell.next_operation();
        assert!(operation.is_some_and(|started| matches!(started.operation(), GitOperation::Commit { .. })), "case: {given}");
        assert_eq!(question(&shell).get("id"), Some(&Value::Null), "case: {given}");
    }
}

/// Covers QUESTION-022 and GITCHANGES-035: something was staged in a terminal while the question was open, so Commit All is not possible any more.
#[test]
fn answer_when_the_command_is_not_possible_any_more_should_start_nothing_and_say_why() {
    // Arrange
    let mut shell = shell_with(&["a.txt"]).expect("the repository is read");
    open_changed(&mut shell, "a.txt");
    shell.run("git.commit-all", &[]);
    shell.run("git.refresh", &[]);
    shell.answer_next(RepositoryReading::Ready(sample_snapshot(&["a.txt"], ChangeSection::Staged).into())).expect("a read runs");

    // Act
    answer(&mut shell, "dont-save");

    // Assert
    assert!(shell.next_operation().is_none());
    assert!(shell.context.read(StatusMessage::text).contains("staged"));
}

/// Covers QUESTION-023: what is typed while the files are written is neither lost nor left out silently.
#[test]
fn answer_when_a_document_is_changed_while_it_is_saved_should_ask_again() {
    // Arrange
    let mut shell = shell_with(&["a.txt", "b.txt"]).expect("the repository is read");
    // The files are written in the order of the tabs, and the tab of the document opened last is the first one.
    let second = open_changed(&mut shell, "b.txt");
    let first = open_changed(&mut shell, "a.txt");
    let typed = first.downgrade();
    let _typing = shell.context.update(|app| {
        app.observe(&second, move |saved, typing_app| {
            if !saved.read(typing_app).has_unsaved_changes()
                && let Err(error) = typed.update(typing_app, |view, view_context| view.set_dirty(true, view_context))
            {
                panic!("the document is open: {error}");
            }
        })
    });
    shell.run("git.stage-all", &[]);

    // Act
    answer(&mut shell, "save");

    // Assert
    assert!(shell.next_operation().is_none());
    assert_eq!(listed_count(&shell), Some(1));
}

/// Covers GITCHANGES-040: what lies in Git's own folder is never part of a commit.
#[test]
fn commit_all_when_only_a_file_of_git_is_unsaved_should_not_ask() {
    // Arrange
    let mut shell = shell_with(&["a.txt"]).expect("the repository is read");
    open_changed(&mut shell, ".git/config");

    // Act
    let outcome = shell.run("git.commit-all", &[]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
}

/// Covers QUESTION-013: many files are counted, and all of them are listed.
#[test]
fn stage_all_when_many_documents_are_unsaved_should_say_how_many() {
    // Arrange
    let names: Vec<String> = (0..12).map(|number| format!("{number}.txt")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut shell = shell_with(&names).expect("the repository is read");
    for name in &names {
        open_changed(&mut shell, name);
    }

    // Act
    shell.run("git.stage-all", &[]);

    // Assert
    assert!(question(&shell).get("question").and_then(Value::as_str).is_some_and(|text| text.contains("12")));
    assert_eq!(listed_count(&shell), Some(12));
}
