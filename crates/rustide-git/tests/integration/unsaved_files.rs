//! Integration tests for [`rustide_git::GitService`]: the question about documents with unsaved changes before an operation reads files (GITBASE-050), and the
//! setting that replaces it (GITBASE-053).

use gpui::{App, Entity};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_git::{
    ASK_BEFORE_USING_UNSAVED_FILES, COMMIT, ChangeKind, ChangeSection, GitOperation, OperationOutcome, RepositorySnapshot,
    fixtures::{RepositorySnapshotFixture, RepositorySnapshotOverrides},
};
use rustide_testkit::Override;
use rustide_user_interface::{CommandDispatcher, DELETE_FILES, DISCARD_UNSAVED_WORK, SettingsRegistry, StateRegistry, StatusMessage};
use serde_json::{Value, json};

use crate::git_shell::{FakeDocumentView, GitShell, changed, field, work_folder, work_path};

/// The save prompt, asked by an operation of Git. Everything these tests know about how a question is asked, read and answered is here.
struct Question;

impl Question {
    /// The answer that gives the operation up.
    const CANCEL: &str = "cancel";
    /// The answer that goes on with what is on disk.
    const DONT_SAVE: &str = "dont-save";
    /// The answer that saves the documents and goes on.
    const SAVE: &str = "save";

    /// Returns the number of the open question, or `None` while there is none.
    fn number(shell: &GitShell) -> Option<u64> {
        shell.context.read(|app| StateRegistry::read(app, "shell.question"))?.get("id")?.as_u64()
    }

    /// Returns the files that the open question lists, or `None` while there is none.
    fn files(shell: &GitShell) -> Option<Vec<String>> {
        Self::number(shell)?;
        let state = shell.context.read(|app| StateRegistry::read(app, "shell.question"))?;
        Some(state.get("items")?.as_array()?.iter().filter_map(|item| item.get("path")?.as_str().map(str::to_owned)).collect())
    }

    /// Gives the open question `answer`.
    fn answer(shell: &mut GitShell, answer: &str) -> CommandOutcome {
        let number = Self::number(shell);
        Self::answer_to(shell, number, answer)
    }

    /// Gives the question `number` the answer `answer`, whether it is still open or not.
    fn answer_to(shell: &mut GitShell, number: Option<u64>, answer: &str) -> CommandOutcome {
        let number = number.map_or_default(|shown| shown.to_string());
        shell.run("window.answer-question", &[("question", &number), ("answer", answer)])
    }
}

/// Returns a repository in which `a.txt` and `src/b.txt` changed and `staged.txt` is staged, unless `is_anything_staged` is false.
fn sample_snapshot(is_anything_staged: bool) -> RepositorySnapshot {
    let mut files = vec![changed("a.txt", ChangeSection::Changes, ChangeKind::Modified), changed("src/b.txt", ChangeSection::Changes, ChangeKind::Modified)];
    if is_anything_staged {
        files.push(changed("staged.txt", ChangeSection::Staged, ChangeKind::Modified));
    }
    let mut snapshot_fixture = RepositorySnapshotFixture::default();
    snapshot_fixture.create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        files: Override::Fixed(files),
        ..RepositorySnapshotOverrides::default()
    })
}

/// Returns the path of `name` in the sample repository as a command takes it.
fn path(name: &str) -> String {
    work_path(name).to_string_lossy().into_owned()
}

/// Opens a document for `name` with unsaved changes.
fn open_changed(shell: &mut GitShell, name: &str) -> Entity<FakeDocumentView> {
    let document = shell.open_document(path(name).as_ref());
    document.update(&mut shell.context, |view, view_context| view.set_dirty(true, view_context));
    shell.context.run_until_parked();
    document
}

/// Returns the shell with the sample repository, a commit message, and `a.txt` open with unsaved changes.
///
/// # Errors
///
/// Returns why it could not be set up.
fn shell_with_changed_document(is_anything_staged: bool) -> Result<(GitShell, Entity<FakeDocumentView>), String> {
    let mut shell = GitShell::with_snapshot(&sample_snapshot(is_anything_staged))?;
    shell.run("git.set-commit-message", &[("text", "the message")]);
    let document = open_changed(&mut shell, "a.txt");
    Ok((shell, document))
}

/// Returns whether `document` has unsaved changes.
fn has_unsaved_changes(shell: &GitShell, document: &Entity<FakeDocumentView>) -> bool {
    shell.context.read(|app| document.read(app).has_unsaved_changes())
}

/// Returns everything that tells the user what went wrong: the message bar and the status bar.
fn shown_texts(shell: &GitShell) -> String {
    format!("{} {}", field(&shell.repository(), "/message").unwrap_or_default(), shell.context.read(StatusMessage::text))
}

/// Covers GITBASE-050, GITCHANGES-040 and QUESTION-064: which documents each command asks about, and that its result gives the number of the question. What is
/// not read from disk needs no question.
#[test]
fn commands_when_documents_have_unsaved_changes_should_ask_about_those_they_read() {
    // Arrange
    let cases = [
        ("git.stage", Some("a.txt"), false, Some(vec!["a.txt"])),
        ("git.stage", Some("src"), false, Some(vec!["src/b.txt"])),
        ("git.stage", Some("src/b.txt"), false, Some(vec!["src/b.txt"])),
        ("git.stage-all", None, false, Some(vec!["src/b.txt", "a.txt"])),
        ("git.commit-all", None, false, Some(vec!["untouched.txt", "src/b.txt", "a.txt"])),
        ("git.commit-staged", None, true, None),
        ("git.unstage", Some("staged.txt"), true, None),
        ("git.unstage-all", None, true, None),
        ("git.set-commit-message", None, true, None),
    ];

    for (command, argument, is_anything_staged, expected) in cases {
        let (mut shell, _document) = shell_with_changed_document(is_anything_staged).expect("the repository is read");
        for name in ["src/b.txt", "untouched.txt", "../Elsewhere/c.txt"] {
            open_changed(&mut shell, name);
        }
        let given = argument.map(path);
        let mut arguments: Vec<(&str, &str)> = given.iter().map(|value| ("path", value.as_str())).collect();
        if command == "git.set-commit-message" {
            arguments.push(("text", "another"));
        }

        // Act
        let outcome = shell.run(command, &arguments);

        // Assert
        let expected = expected.map(|names| names.into_iter().map(path).collect::<Vec<_>>());
        assert_eq!(Question::files(&shell), expected, "case: {command} {argument:?}");
        assert_eq!(shell.next_operation().is_none(), expected.is_some() || command == "git.set-commit-message", "case: {command} {argument:?}");
        let asked = if let CommandOutcome::Asked { question } = outcome { Some(question.to_string()) } else { None };
        assert_eq!(asked, Question::number(&shell).map(|number| number.to_string()), "case: {command} {argument:?}");
    }
}

/// Covers GITBASE-050: what follows each answer. The documents stay open in any case.
#[test]
fn answer_when_an_operation_asked_should_go_on_or_stop() {
    // Arrange
    let cases = [(Question::SAVE, true, false), (Question::DONT_SAVE, true, true), (Question::CANCEL, false, true)];

    for command in ["git.stage-all", "git.commit-all"] {
        for (answer, goes_on, stays_unsaved) in cases {
            let (mut shell, document) = shell_with_changed_document(false).expect("the repository is read");
            shell.run(command, &[]);

            // Act
            Question::answer(&mut shell, answer);

            // Assert
            let operation = shell.next_operation();
            assert_eq!(Question::files(&shell), None, "case: {command}, {answer}");
            assert_eq!(operation.is_some(), goes_on, "case: {command}, {answer}");
            assert_eq!(has_unsaved_changes(&shell, &document), stays_unsaved, "case: {command}, {answer}");
            assert_eq!(shell.context.read(|app| shell.documents.read(app).documents().len()), 1, "case: {command}, {answer}");
            let is_commit = operation.is_some_and(|started| matches!(started.operation(), GitOperation::Commit { .. }));
            assert_eq!(is_commit, goes_on && command == "git.commit-all", "case: {command}, {answer}");
            assert_eq!(shell.commit_message(), "the message", "case: {command}, {answer}");
        }
    }
}

/// Covers GITBASE-082: the operation that was asked about is listed under its own number once it runs.
#[test]
fn answer_when_the_operation_goes_on_should_list_it_as_running() {
    // Arrange
    let (mut shell, _document) = shell_with_changed_document(false).expect("the repository is read");
    shell.run("git.stage-all", &[]);
    let while_asking = field(&shell.repository(), "/operations");

    // Act
    Question::answer(&mut shell, Question::DONT_SAVE);

    // Assert
    assert_eq!(while_asking, Some(json!([])), "nothing has started");
    assert_eq!(field(&shell.repository(), "/operations/0/result"), Some(json!("running")));
    shell.end_next_operation(OperationOutcome::Succeeded { commit: None }, &sample_snapshot(false)).expect("the operation runs");
    assert_eq!(field(&shell.repository(), "/operations/0/result"), Some(json!("succeeded")));
}

/// Covers GITBASE-050 and AGENTS.md rule 30: what could not be saved would be missing from the commit, so nothing starts.
#[test]
fn answer_when_a_document_cannot_be_saved_should_start_nothing_and_say_why() {
    // Arrange
    let (mut shell, document) = shell_with_changed_document(false).expect("the repository is read");
    document.update(&mut shell.context, |view, _| view.refuse_saving("the disk is full"));
    shell.run("git.commit-all", &[]);

    // Act
    Question::answer(&mut shell, Question::SAVE);

    // Assert
    assert!(shell.next_operation().is_none());
    assert!(has_unsaved_changes(&shell, &document));
    assert!(shown_texts(&shell).contains("the disk is full"), "{}", shown_texts(&shell));
    assert!(shell.is_enabled("git.commit-all"), "it can be tried again");
}

/// Covers GITBASE-053: the setting, with both of its values and a change while Rustide runs.
#[test]
fn commands_when_asking_is_switched_off_should_save_the_documents_first() {
    // Arrange
    let (mut shell, document) = shell_with_changed_document(false).expect("the repository is read");
    let elsewhere = open_changed(&mut shell, "../Elsewhere/c.txt");
    let registered = shell.context.read(SettingsRegistry::settings).into_iter().map(|(name, _)| name).collect::<Vec<_>>();
    let default = shell.context.read(|app| SettingsRegistry::get(app, &ASK_BEFORE_USING_UNSAVED_FILES));

    // Act
    shell.context.update(|app| SettingsRegistry::set(app, &ASK_BEFORE_USING_UNSAVED_FILES, false));
    shell.run("git.stage-all", &[]);

    // Assert
    assert!(registered.contains(&"git.ask-before-using-unsaved-files"), "settings: {registered:?}");
    assert!(default);
    assert_eq!(Question::files(&shell), None);
    assert!(!has_unsaved_changes(&shell, &document), "it is saved before its file is read");
    assert!(has_unsaved_changes(&shell, &elsewhere), "it has nothing to do with the repository");
    shell.end_next_operation(OperationOutcome::Succeeded { commit: None }, &sample_snapshot(false)).expect("the operation runs");
    document.update(&mut shell.context, |view, view_context| view.set_dirty(true, view_context));
    shell.context.update(|app| SettingsRegistry::set(app, &ASK_BEFORE_USING_UNSAVED_FILES, true));
    shell.run("git.stage-all", &[]);
    assert_eq!(Question::files(&shell), Some(vec![path("a.txt")]));
    assert!(shell.next_operation().is_none());
}

/// Covers GITBASE-053: one document that cannot be saved stops the operation.
#[test]
fn commands_when_asking_is_switched_off_and_saving_fails_should_start_nothing() {
    // Arrange
    let (mut shell, document) = shell_with_changed_document(false).expect("the repository is read");
    document.update(&mut shell.context, |view, _| view.refuse_saving("the disk is full"));
    shell.context.update(|app| SettingsRegistry::set(app, &ASK_BEFORE_USING_UNSAVED_FILES, false));

    // Act
    shell.run("git.commit-all", &[]);

    // Assert
    assert!(shell.next_operation().is_none());
    assert_eq!(Question::files(&shell), None);
    assert!(shown_texts(&shell).contains("the disk is full"), "{}", shown_texts(&shell));
    assert_eq!(shell.commit_message(), "the message");
    assert_eq!(field(&shell.repository(), "/runningOperation"), Some(Value::Null));
}

/// Covers OUTSIDE-041, OUTSIDE-102 and GITBASE-098: an operation that a person started waits for the question which version of a file is kept. An agent cannot
/// let it go on, whatever permissions it has, but it can give Cancel, and a person can give every answer.
#[test]
fn answer_when_a_started_operation_waits_for_a_changed_file_should_let_only_a_person_go_on() {
    for by_person in [true, false] {
        // Arrange
        let (mut shell, document) = shell_with_changed_document(false).expect("the repository is read");
        document.update(&mut shell.context, |view, _| view.change_on_disk("theirs"));
        shell.context.update(|app| SettingsRegistry::set(app, &ASK_BEFORE_USING_UNSAVED_FILES, false));
        shell.run("git.stage-all", &[]);
        let number = Question::number(&shell).map_or_default(|shown| shown.to_string());
        let arguments = CommandArguments::default().with("question", &number).with("answer", "load");
        let answer = |app: &mut App| CommandDispatcher::run(CommandId::new("window.answer-question"), &arguments, app);

        // Act
        let permissions = [DELETE_FILES.name, DISCARD_UNSAVED_WORK.name, COMMIT.name].into();
        let refused = shell.context.update(|app| CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), permissions, answer));
        shell.context.run_until_parked();
        let is_still_open = Question::number(&shell).is_some();
        let has_begun = shell.next_operation().is_some();
        Question::answer(&mut shell, if by_person { "save-mine" } else { Question::CANCEL });

        // Assert
        assert!(matches!(&refused, CommandOutcome::Failed { message } if message.contains("only the user")), "{refused:?}");
        assert_eq!((is_still_open, has_begun), (true, false));
        assert_eq!(shell.next_operation().is_some(), by_person);
        assert_eq!(has_unsaved_changes(&shell, &document), !by_person);
    }
}

/// Covers GITBASE-015, GITBASE-050 and QUESTION-051: the question closes by itself when another repository is shown, and an answer that comes then must change
/// neither of the two.
#[test]
fn answer_when_another_solution_was_opened_meanwhile_should_start_nothing() {
    // Arrange
    let another = RepositorySnapshot { top_folder: work_path("../Another"), ..sample_snapshot(false) };
    for answer in [Question::SAVE, Question::DONT_SAVE] {
        let (mut shell, _document) = shell_with_changed_document(false).expect("the repository is read");
        shell.run("git.stage-all", &[]);
        let asked = Question::number(&shell);
        shell.open_solution(&another.top_folder);
        shell.answer_reads(&another);

        let still_open = Question::files(&shell);

        // Act
        Question::answer_to(&mut shell, asked, answer);

        // Assert
        assert!(asked.is_some() && shell.is_enabled("git.stage-all"), "case: {answer}");
        assert_eq!(still_open, None, "case: {answer}");
        assert!(shell.next_operation().is_none(), "case: {answer}");
        assert_eq!(field(&shell.repository(), "/runningOperation"), Some(Value::Null), "case: {answer}");
    }
}

/// Covers GITCHANGES-035 and GITBASE-030: what cannot run anyway asks nothing first.
#[test]
fn commands_when_they_are_refused_should_not_ask() {
    // Arrange
    let (mut shell, _document) = shell_with_changed_document(false).expect("the repository is read");
    shell.run("git.set-commit-message", &[("text", "")]);

    // Act
    let outcomes = [shell.run("git.commit-all", &[]), shell.run("git.commit-staged", &[]), shell.run("git.stage", &[("path", &path("unchanged.txt"))])];

    // Assert
    assert!(outcomes.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "{outcomes:?}");
    assert_eq!(Question::files(&shell), None);
}

/// Covers GITBASE-015: a save that ends after another solution was opened starts nothing and says nothing in the new solution.
#[test]
fn save_when_another_solution_was_opened_meanwhile_should_leave_the_new_repository_alone() {
    // Arrange
    let another = RepositorySnapshot { top_folder: work_path("../Another"), ..sample_snapshot(false) };
    let (mut shell, document) = shell_with_changed_document(false).expect("the repository is read");
    shell.run("git.commit-all", &[]);
    let asked = Question::number(&shell).map_or_default(|number| number.to_string());
    let status_before = shell.context.read(StatusMessage::text).to_string();

    // Act
    shell.context.update(|app| {
        let arguments = CommandArguments::default().with("question", asked.as_str()).with("answer", Question::SAVE);
        let _outcome = CommandDispatcher::run(CommandId::new("window.answer-question"), &arguments, app);
    });
    shell.open_solution(&another.top_folder);
    let _answered = shell.answer_reads(&another);
    shell.context.run_until_parked();

    // Assert
    assert!(!has_unsaved_changes(&shell, &document), "the document is still saved");
    assert_eq!(shell.context.read(StatusMessage::text).to_string(), status_before, "the new solution's status bar stays as it was");
    assert!(shell.next_operation().is_none(), "nothing starts");
    assert_eq!(field(&shell.repository(), "/runningOperation"), Some(Value::Null));
}

/// Covers GITBASE-015: a save that fails after another solution was opened shows nothing in the new repository's message bar.
#[test]
fn save_when_another_solution_was_opened_meanwhile_and_fails_should_leave_the_new_repository_alone() {
    // Arrange
    let another = RepositorySnapshot { top_folder: work_path("../Another"), ..sample_snapshot(false) };
    let (mut shell, document) = shell_with_changed_document(false).expect("the repository is read");
    document.update(&mut shell.context, |view, _| view.refuse_saving("the disk is full"));
    shell.run("git.commit-all", &[]);
    let asked = Question::number(&shell).map_or_default(|number| number.to_string());
    let status_before = shell.context.read(StatusMessage::text).to_string();

    // Act
    shell.context.update(|app| {
        let arguments = CommandArguments::default().with("question", asked.as_str()).with("answer", Question::SAVE);
        let _outcome = CommandDispatcher::run(CommandId::new("window.answer-question"), &arguments, app);
    });
    shell.open_solution(&another.top_folder);
    let _answered = shell.answer_reads(&another);
    shell.context.run_until_parked();

    // Assert
    assert_eq!(field(&shell.repository(), "/message"), Some(Value::Null), "the failure belongs to the closed repository");
    assert_eq!(shell.context.read(StatusMessage::text).to_string(), status_before, "the new solution's status bar stays as it was");
}
