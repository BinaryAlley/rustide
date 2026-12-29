//! Integration tests for accepting and discarding a merge in a real repository (MERGEEDITOR-060 to MERGEEDITOR-066, MERGEEDITOR-070).

use std::{fs, io};

use rustide_commands::CommandOutcome;
use rustide_editor_view::{EditorView, register_text_editor};
use rustide_git::fixtures::TestRepository;
use rustide_user_interface::{DocumentView as _, StateRegistry, active_document};
use serde_json::{Value, json};

use crate::git_shell::GitShell;

/// Returns a repository in which merging `topic` into `main` stopped with a conflict in the second line of `a.txt`.
///
/// # Errors
///
/// Returns why Git could not make it.
fn repository_in_conflict() -> io::Result<TestRepository> {
    let repository = TestRepository::new()?;
    repository.commit_file("a.txt", "one\ntwo\nthree\n")?;
    repository.git(["checkout", "--quiet", "-b", "topic"])?;
    repository.commit_file("a.txt", "one\nTWO topic\nthree\n")?;
    repository.git(["checkout", "--quiet", "main"])?;
    repository.commit_file("a.txt", "one\nTWO main\nthree\n")?;
    // It ends with an error, because it stops.
    if repository.git(["merge", "--quiet", "topic"]).is_ok() {
        return Err(io::Error::other("the merge has no conflict"));
    }
    Ok(repository)
}

/// Returns a shell with the merge editor of `a.txt` in `repository` open.
#[expect(clippy::expect_used, reason = "The test shell must be created, or the test cannot run")]
fn merging(repository: &TestRepository) -> GitShell {
    let mut shell = GitShell::with_program(&repository.program()).expect("the service can be created");
    shell.context.update(register_text_editor).expect("the editor can be registered");
    shell.open_solution(&repository.folder());
    shell.finish_reading();
    shell.run("git.merge-file", &[("path", &repository.path("a.txt").to_string_lossy())]);
    shell.wait_until("the versions are read", |waiting| merge(waiting).get("blockCount") == Some(&json!(1)));
    shell
}

/// Returns the state of the merge editor.
fn merge(shell: &GitShell) -> Value {
    shell.context.read(|app| StateRegistry::read(app, "git.merge-editor")).unwrap_or_default()
}

/// Returns the open question, or null.
fn question(shell: &GitShell) -> Value {
    shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default()
}

/// Gives the open question the answer `given`.
fn answer(shell: &mut GitShell, given: &str) -> CommandOutcome {
    let number = question(shell).get("id").map_or_default(Value::to_string);
    let outcome = shell.run("window.answer-question", &[("question", &number), ("answer", given)]);
    shell.finish_reading();
    outcome
}

/// Returns the text of `a.txt` on the disk.
fn text_on_disk(repository: &TestRepository) -> String {
    fs::read_to_string(repository.path("a.txt")).unwrap_or_default()
}

/// Returns how many files are in conflict.
fn unmerged(shell: &GitShell) -> Option<Value> {
    shell.repository().pointer("/fileCounts/unmerged").cloned()
}

/// Covers MERGEEDITOR-060: with every conflict decided, accepting asks nothing, writes the result, stages it and closes the tab.
#[test]
fn accept_merge_when_every_conflict_is_decided_should_write_stage_and_close() {
    // Arrange
    let repository = repository_in_conflict().expect("git works");
    let mut shell = merging(&repository);
    shell.run("git.merge-take-incoming", &[]);
    shell.run("git.merge-take-current", &[]);

    // Act
    let outcome = shell.run("git.accept-merge", &[]);
    shell.finish_reading();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(text_on_disk(&repository), "one\nTWO topic\nTWO main\nthree\n");
    assert_eq!(unmerged(&shell), Some(json!(0)));
    assert_eq!(merge(&shell), Value::Null, "the tab is closed");
}

/// Covers MERGEEDITOR-061: with an open conflict accepting asks once. Cancel leaves everything as it was, and Accept uses the common text without markers.
#[test]
fn accept_merge_when_a_conflict_is_open_should_ask_once() {
    for (given, text, count) in [("cancel", None, 1), ("accept", Some("one\ntwo\nthree\n"), 0)] {
        // Arrange
        let repository = repository_in_conflict().expect("git works");
        let mut shell = merging(&repository);
        let before = text_on_disk(&repository);

        // Act
        shell.run("git.accept-merge", &[]);
        let asked = question(&shell);
        answer(&mut shell, given);

        // Assert
        assert_eq!(asked["kind"], json!("git.accept-merge-with-conflicts"), "{given}: {asked}");
        assert_eq!(text_on_disk(&repository), text.map_or(before, str::to_owned), "{given}");
        assert_eq!(unmerged(&shell), Some(json!(count)), "{given}");
        assert_eq!(merge(&shell).is_null(), count == 0, "{given}: the tab stays when nothing was accepted");
        assert_ne!(merge(&shell)["isAccepting"], json!(true), "{given}: it can be accepted again");
    }
}

/// Covers MERGEEDITOR-063: saving the tab accepts the merge.
#[test]
fn save_when_every_conflict_is_decided_should_accept_the_merge() {
    // Arrange
    let repository = repository_in_conflict().expect("git works");
    let mut shell = merging(&repository);
    shell.run("git.merge-take-current", &[]);

    // Act
    let saving = shell.context.update(|app| active_document(app).map(|entry| entry.save(app)));
    shell.finish_reading();

    // Assert
    assert!(saving.is_some(), "the merge editor is the active tab");
    assert_eq!(text_on_disk(&repository), "one\nTWO main\nthree\n");
    assert_eq!(unmerged(&shell), Some(json!(0)));
}

/// Covers MERGEEDITOR-064: closing without accepting asks once. Cancel keeps the tab, Discard closes it with the file as it was, and Accept Merge asks nothing
/// more.
#[test]
fn close_when_the_merge_is_not_accepted_should_ask_and_follow_the_answer() {
    for (given, is_open, is_accepted) in [("cancel", true, false), ("discard", false, false), ("accept", false, true)] {
        // Arrange
        let repository = repository_in_conflict().expect("git works");
        let mut shell = merging(&repository);
        let before = text_on_disk(&repository);

        // Act
        shell.run("window.close-document", &[]);
        let asked = question(&shell);
        answer(&mut shell, given);

        // Assert
        assert_eq!(asked["kind"], json!("git.close-merge-editor"), "{given}: {asked}");
        assert_eq!(!merge(&shell).is_null(), is_open, "{given}");
        assert_eq!(unmerged(&shell), Some(json!(u64::from(!is_accepted))), "{given}");
        let expected = if is_accepted { "one\ntwo\nthree\n".to_owned() } else { before };
        assert_eq!(text_on_disk(&repository), expected, "{given}");
        assert!(question(&shell).get("kind").is_none_or(Value::is_null), "{given}: nothing more is asked");
    }
}

/// Returns the bars that the text editor in the active tab has above its text.
fn bars(shell: &GitShell) -> Value {
    shell.context.read(|app| {
        let editor = active_document(app).and_then(|entry| entry.view().clone().downcast::<EditorView>().ok());
        editor.and_then(|view| view.read(app).state(app).get("bars").cloned()).unwrap_or_default()
    })
}

/// Covers MERGEEDITOR-005: a file in conflict has the bar in the text editor until it is closed or the conflict is resolved.
#[test]
fn conflict_bar_when_a_file_is_in_conflict_should_lead_to_the_merge_editor() {
    for is_closed in [true, false] {
        // Arrange
        let repository = repository_in_conflict().expect("git works");
        let mut shell = merging(&repository);
        shell.run("git.merge-take-current", &[]);
        let path = repository.path("a.txt").to_string_lossy().into_owned();
        shell.run("file.open-file", &[("path", &path)]);
        shell.wait_until("the text is there", |waiting| bars(waiting).as_array().is_some_and(|shown| !shown.is_empty()));
        let shown = bars(&shell);

        // Act
        if is_closed {
            shell.run("git.close-conflict-bar", &[("path", &path)]);
        } else {
            shell.run("git.merge-file", &[("path", &path)]);
            shell.run("git.accept-merge", &[]);
            shell.finish_reading();
            shell.run("file.open-file", &[("path", &path)]);
        }

        // Assert
        assert_eq!(shown[0]["link"], json!("Open Merge Editor"), "{shown}");
        assert_eq!(shown[0]["linkRuns"]["command"], json!("git.merge-file"), "{shown}");
        assert_eq!(bars(&shell), json!([]), "closed: {is_closed}");
    }
}

/// Covers MERGEEDITOR-062: when Git cannot stage the file, the tab stays with everything decided and says why, and another try goes well.
#[test]
fn accept_merge_when_the_file_cannot_be_staged_should_stay_and_work_later() {
    // Arrange
    let repository = repository_in_conflict().expect("git works");
    let mut shell = merging(&repository);
    shell.run("git.merge-take-incoming", &[]);
    let lock = repository.path(".git/index.lock");
    fs::write(&lock, "").expect("the lock can be written");

    // Act
    shell.run("git.accept-merge", &[]);
    shell.wait_until("Git has given up", |waiting| merge(waiting)["problem"].is_string());
    let (told, count) = (merge(&shell), unmerged(&shell));
    fs::remove_file(&lock).expect("the lock can be removed");
    // The repository is read again after what went wrong, and one operation runs at a time.
    shell.finish_reading();
    let again = shell.run("git.accept-merge", &[]);
    shell.finish_reading();

    // Assert
    assert_eq!((&told["blocks"][0]["taken"], &told["bar"]), (&json!(["incoming"]), &Value::Null), "{told}");
    assert_eq!(count, Some(json!(1)));
    assert!(!matches!(again, CommandOutcome::Failed { .. }), "{again:?}");
    assert_eq!((unmerged(&shell), merge(&shell)), (Some(json!(0)), Value::Null));
    assert_eq!(text_on_disk(&repository), "one\nTWO topic\nthree\n");
}

/// Covers MERGEEDITOR-065: Load Again reads the versions of a file that has changed on the disk, without what was decided, and it can be accepted then.
#[test]
fn load_merge_again_when_the_file_has_changed_should_begin_anew() {
    // Arrange
    let repository = repository_in_conflict().expect("git works");
    let mut shell = merging(&repository);
    shell.run("git.merge-take-incoming", &[]);
    repository.write("a.txt", "written by somebody else\n").expect("the file can be written");
    shell.run("git.accept-merge", &[]);
    shell.wait_until("the tab has looked at the file", |waiting| merge(waiting)["bar"] == json!("changed"));
    shell.finish_reading();

    // Act
    let outcome = shell.run("git.load-merge-again", &[]);
    shell.wait_until("the versions are read", |waiting| merge(waiting)["bar"].is_null() && merge(waiting)["isLoading"] == json!(false));
    let told = merge(&shell);
    shell.run("git.merge-take-current", &[]);
    shell.run("git.accept-merge", &[]);
    shell.finish_reading();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!((&told["openCount"], &told["blocks"][0]["taken"]), (&json!(1), &json!([])), "{told}");
    assert_eq!(text_on_disk(&repository), "one\nTWO main\nthree\n");
}

/// Covers MERGEEDITOR-013 and MERGEEDITOR-064: exiting with an open merge asks first, and Cancel leaves the tab as it was.
#[test]
fn exit_when_a_merge_is_open_should_ask_first() {
    // Arrange
    let repository = repository_in_conflict().expect("git works");
    let mut shell = merging(&repository);
    shell.run("git.merge-take-current", &[]);

    // Act
    shell.run("file.exit", &[]);
    let asked = question(&shell);
    answer(&mut shell, "cancel");

    // Assert
    assert_eq!(asked["kind"], json!("documents.save-changes-before-exit"), "{asked}");
    assert_eq!(merge(&shell)["blocks"][0]["taken"], json!(["current"]));
    assert_eq!(unmerged(&shell), Some(json!(1)));
}

/// Covers MERGEEDITOR-062, MERGEEDITOR-065 and MERGEEDITOR-066: a file that has changed since the versions were read is not written and not staged, and the tab
/// stays with everything decided.
#[test]
fn accept_merge_when_the_file_has_changed_on_the_disk_should_write_nothing() {
    // Arrange
    let repository = repository_in_conflict().expect("git works");
    let mut shell = merging(&repository);
    shell.run("git.merge-take-incoming", &[]);
    repository.write("a.txt", "written by somebody else\n").expect("the file can be written");

    // Act
    shell.run("git.accept-merge", &[]);
    shell.finish_reading();
    shell.wait_until("the tab has looked at the file", |waiting| merge(waiting)["bar"] == json!("changed"));

    // Assert
    assert_eq!(text_on_disk(&repository), "written by somebody else\n");
    assert_eq!(unmerged(&shell), Some(json!(1)));
    assert_eq!(merge(&shell)["blocks"][0]["taken"], json!(["incoming"]));
    assert!(!shell.is_enabled("git.accept-merge"), "accepting is off until the versions are read again");
}
