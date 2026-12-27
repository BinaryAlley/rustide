//! Integration tests for Blame (Annotate), its tab and its state (specs/git/connections-to-other-features.md, GITLINK-040 to GITLINK-045), most of them with
//! the installed Git.

use std::{fs, path::PathBuf};

use rustide_commands::{CommandOrigin, CommandOutcome, MenuItem};
use rustide_editor_view::{EDITOR_GIT_ROWS, EditorView, register_text_editor};
use rustide_git::{
    AnnotatedCommit, AnnotatedLines, CommitPerson, RepositoryPath, RepositoryReading,
    fixtures::{FakeAnnotationRead, RepositorySnapshotOverrides, TestRepository},
};
use rustide_testkit::Override;
use rustide_user_interface::{CommandDispatcher, StateRegistry, menu_group_rows};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    agent_folders::{OUTSIDE_REFUSAL, run_as_agent},
    branches_support::shell_with_repository,
    changes_window::{modified, snapshot_of},
    compared_commits_tab::state,
    git_shell::{GitShell, PAUSE, field},
    repository_window::RepositoryWindow,
};

/// The command.
const ANNOTATE: &str = "git.toggle-annotate";

/// The command that shows who changed the lines of an earlier version.
const ANNOTATE_VERSION: &str = "git.annotate-version";

/// The state.
const ANNOTATIONS: &str = "git.annotations";

/// Returns the absolute path of the file `name` of `repository` as a command takes it.
fn path_of(repository: &TestRepository, name: &str) -> String {
    repository.path(name).to_string_lossy().into_owned()
}

/// Returns a repository with `a.txt`, whose second line another commit has changed, and with a line in it that is not committed.
#[expect(clippy::expect_used, reason = "a test helper: without what it sets up the test cannot go on")]
fn repository_with_two_commits() -> TestRepository {
    let repository = TestRepository::new().expect("a repository can be made");
    repository.commit_file("a.txt", "one\ntwo\nthree\n").expect("the file can be committed");
    repository.commit_file("a.txt", "one\nTWO\nthree\n").expect("the file can be committed");
    repository.write("a.txt", "one\nTWO\nthree\nfour\n").expect("the file can be written");
    repository
}

/// Waits until Git has told of every line in the active tab, and returns the state.
fn finished(shell: &GitShell) -> Value {
    shell.wait_until("Git has told who changed the lines", |waiting| field(&state(waiting, ANNOTATIONS), "/isReading") == Some(json!(false)));
    state(shell, ANNOTATIONS)
}

/// Returns the commit, or null, and whether it is committed of each line in `annotations`.
fn commits(annotations: &Value) -> Vec<(Value, Value)> {
    let lines = annotations.get("lines").and_then(Value::as_array).cloned().unwrap_or_default();
    lines.iter().map(|line| (line.get("commit").cloned().unwrap_or_default(), line.get("isCommitted").cloned().unwrap_or_default())).collect()
}

/// Returns the title of the active tab.
fn title(shell: &GitShell) -> String {
    shell.context.read(|app| shell.documents.read(app).active().map(|entry| entry.title(app).to_string())).unwrap_or_default()
}

/// Returns the text of the message bar, or an empty text.
fn message(shell: &GitShell) -> String {
    shell.repository().pointer("/message/text").and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Reads the state as an agent does that is connected, which looks up where the paths lead first.
fn read_as_agent(shell: &GitShell) -> Value {
    let agent = CommandOrigin::Agent(None);
    let looking = shell.context.update(|app| CommandDispatcher::run_for(app, agent, |agent_app| StateRegistry::prepare(agent_app, ANNOTATIONS)));
    looking.detach();
    shell.context.run_until_parked();
    shell.context.update(|app| CommandDispatcher::run_for(app, agent, |agent_app| StateRegistry::read(agent_app, ANNOTATIONS))).unwrap_or_default()
}

/// Covers GITLINK-040, GITLINK-041, GITLINK-042 and GITLINK-045: the tab names the file and the commit, and each line has its last commit.
#[test]
fn toggle_annotate_when_the_file_has_commits_should_tell_who_changed_each_line() {
    // Arrange
    let repository = repository_with_two_commits();
    let [first, second] = ["HEAD~1", "HEAD"].map(|name| repository.git(["rev-parse", name]).expect("the commit is there").trim().to_owned());
    let mut shell = shell_with_repository(&repository);

    // Act
    let outcome = shell.run(ANNOTATE, &[("path", &path_of(&repository, "a.txt"))]);
    shell.wait_until("the tab is there", |waiting| !state(waiting, ANNOTATIONS).is_null());
    let annotations = finished(&shell);

    // Assert
    let short: String = second.chars().take(8).collect();
    assert_eq!((outcome, title(&shell)), (CommandOutcome::Completed, format!("a.txt ({short}) (Annotated)")));
    let committed = |id: &str| (json!(id), json!(true));
    assert_eq!(commits(&annotations), [committed(&first), committed(&second), committed(&first), (Value::Null, json!(false))], "{annotations}");
    assert_eq!((&annotations["lineCount"], &annotations["problem"], &annotations["commit"]), (&json!(4), &Value::Null, &json!(second)));
    let line = &annotations["lines"][1];
    assert_eq!((&line["line"], &line["path"], &line["originalLine"], &line["isPathWithheld"]), (&json!(2), &json!("a.txt"), &json!(2), &json!(false)));
    assert!(["author", "email", "date", "message"].iter().all(|name| line[*name].as_str().is_some_and(|text| !text.is_empty())), "{line}");
}

/// Covers GITLINK-041: running it again goes to the tab and brings its text up to date.
#[test]
fn toggle_annotate_when_the_tab_is_there_should_go_to_it_with_the_text_of_now() {
    // Arrange
    let repository = repository_with_two_commits();
    let path = path_of(&repository, "a.txt");
    let mut shell = shell_with_repository(&repository);
    shell.run(ANNOTATE, &[("path", &path)]);
    shell.wait_until("the tab is there", |waiting| !state(waiting, ANNOTATIONS).is_null());
    finished(&shell);
    shell.open_document(&repository.path("other.txt"));
    let while_away = state(&shell, ANNOTATIONS);
    repository.write("a.txt", "one\nTWO\n").expect("the file can be written");

    // Act
    shell.run(ANNOTATE, &[("path", &path)]);
    shell.wait_until("the tab is in front", |waiting| !state(waiting, ANNOTATIONS).is_null());
    let annotations = finished(&shell);

    // Assert
    assert_eq!(while_away, Value::Null, "another tab was active");
    assert_eq!((shell.open_paths().len(), &annotations["lineCount"]), (2, &json!(2)));
    assert!(commits(&annotations).iter().all(|(_, is_committed)| *is_committed == json!(true)), "{annotations}");
}

/// Covers GITLINK-041: another commit has the notes read again for the text that is shown.
#[test]
fn refresh_when_there_is_another_commit_should_read_the_notes_again() {
    // Arrange
    let repository = repository_with_two_commits();
    let mut shell = shell_with_repository(&repository);
    shell.run(ANNOTATE, &[("path", &path_of(&repository, "a.txt"))]);
    shell.wait_until("the tab is there", |waiting| !state(waiting, ANNOTATIONS).is_null());
    finished(&shell);
    repository.git(["commit", "--all", "--message", "add the fourth line"]).expect("the file can be committed");
    let last = repository.git(["rev-parse", "HEAD"]).expect("the commit is there").trim().to_owned();

    // Act
    shell.refresh();
    shell.wait_until("the notes are of the new commit", |waiting| field(&state(waiting, ANNOTATIONS), "/commit") == Some(json!(last)));
    let annotations = finished(&shell);

    // Assert
    let short: String = last.chars().take(8).collect();
    assert_eq!(title(&shell), format!("a.txt ({short}) (Annotated)"));
    assert_eq!(commits(&annotations).last(), Some(&(json!(last), json!(true))), "{annotations}");
}

/// Covers GITLINK-041: a new commit that does not have the file leaves the text without notes, and the tab says why.
#[test]
fn refresh_when_the_new_commit_does_not_have_the_file_should_say_so_and_end() {
    // Arrange
    let repository = repository_with_two_commits();
    let mut shell = shell_with_repository(&repository);
    shell.run(ANNOTATE, &[("path", &path_of(&repository, "a.txt"))]);
    shell.wait_until("the tab is there", |waiting| !state(waiting, ANNOTATIONS).is_null());
    finished(&shell);
    repository.git(["rm", "--cached", "a.txt"]).and_then(|_| repository.git(["commit", "--message", "take it out"])).expect("that can be committed");
    let last = repository.git(["rev-parse", "HEAD"]).expect("the commit is there").trim().to_owned();

    // Act
    shell.refresh();
    shell.wait_until("the tab says why", |waiting| field(&state(waiting, ANNOTATIONS), "/problem").is_some_and(|problem| problem.is_string()));

    // Assert
    let annotations = state(&shell, ANNOTATIONS);
    assert_eq!((&annotations["isReading"], &annotations["commit"], &annotations["lines"]), (&json!(false), &json!(last), &json!([])), "{annotations}");
}

/// Covers GITLINK-041: what is not saved yet has its note too, and without a path the active document is annotated.
#[test]
fn toggle_annotate_when_the_active_document_is_not_saved_should_annotate_what_it_shows() {
    // Arrange
    let repository = repository_with_two_commits();
    let mut shell = shell_with_repository(&repository);
    shell.context.update(register_text_editor).expect("nothing else has registered it");
    shell.run("file.open-file", &[("path", &path_of(&repository, "a.txt"))]);
    let entry = shell.context.read(|app| shell.documents.read(app).active().cloned()).expect("the document is open");
    let editor = shell.context.read(|app| entry.main_view(app).downcast::<EditorView>()).expect("it is a text");
    shell.wait_until("the text is there", |_| shell.context.read(|app| editor.read(app).model().is_some()));
    shell.run("editor.insert-text", &[("text", "new\n")]);
    let is_dirty = shell.context.read(|app| entry.is_dirty(app));

    // Act
    shell.run(ANNOTATE, &[]);
    shell.wait_until("the tab is there", |waiting| !state(waiting, ANNOTATIONS).is_null());
    let annotations = finished(&shell);

    // Assert
    assert!(is_dirty, "the text was changed");
    assert_eq!(
        (&annotations["lineCount"], &annotations["lines"][0]["isCommitted"], &annotations["lines"][1]["isCommitted"]),
        (&json!(5), &json!(false), &json!(true))
    );
}

/// Covers GITLINK-041 and EDITOR-048: the tab says which line endings the text has, also when it is that of an open document.
#[test]
fn toggle_annotate_when_the_document_is_open_should_show_its_line_endings() {
    for (text, expected) in [("one\ntwo\n", "LF"), ("one\r\ntwo\r\n", "CRLF")] {
        // Arrange
        let repository = repository_with_two_commits();
        repository.write("a.txt", text).expect("the file can be written");
        let mut shell = shell_with_repository(&repository);
        shell.context.update(register_text_editor).expect("nothing else has registered it");
        shell.run("file.open-file", &[("path", &path_of(&repository, "a.txt"))]);
        let shown = |waiting: &GitShell| {
            waiting.context.read(|app| {
                let editor = waiting.documents.read(app).active()?.main_view(app).downcast::<EditorView>().ok()?;
                editor.read(app).model().map(|model| model.line_ending().name())
            })
        };
        shell.wait_until("the text is there", |waiting| shown(waiting).is_some());

        // Act
        shell.run(ANNOTATE, &[]);
        shell.wait_until("the tab is there", |waiting| !state(waiting, ANNOTATIONS).is_null());
        finished(&shell);

        // Assert
        assert_eq!(shown(&shell), Some(expected));
    }
}

/// Covers GITLINK-041 and GITLINK-044: a file that nobody can be named for opens no tab and says why.
#[test]
fn toggle_annotate_when_nobody_can_be_named_should_say_why_and_open_nothing() {
    // Arrange
    let repository = repository_with_two_commits();
    fs::write(repository.path("picture.bin"), b"a\0\xFF\xFFb").expect("the file can be written");
    repository.git(["add", "picture.bin"]).and_then(|_| repository.git(["commit", "--message", "a picture"])).expect("it can be committed");
    repository.commit_file("gone.txt", "gone\n").expect("the file can be committed");
    fs::remove_file(repository.path("gone.txt")).expect("the file is there");
    repository.write("new.txt", "new\n").expect("the file can be written");
    let cases = [("new.txt", "does not have this file"), ("gone.txt", "was deleted"), ("picture.bin", "cannot tell")];

    for (name, expected) in cases {
        let mut shell = shell_with_repository(&repository);

        // Act
        shell.run(ANNOTATE, &[("path", &path_of(&repository, name))]);

        // Assert
        shell.wait_until("it is said why", |waiting| message(waiting).contains(expected));
        assert_eq!(shell.open_paths().len(), 0, "file: {name}");
    }
}

/// Covers GITLINK-041: in a repository without commits there is nothing to run it on.
#[test]
fn toggle_annotate_when_there_is_no_commit_should_be_disabled() {
    // Arrange
    let repository = TestRepository::new().expect("a repository can be made");
    repository.write("a.txt", "one\n").expect("the file can be written");
    let empty = shell_with_repository(&repository);
    let with_commits = repository_with_two_commits();

    // Act
    let is_enabled = [empty.is_enabled(ANNOTATE), shell_with_repository(&with_commits).is_enabled(ANNOTATE)];

    // Assert
    assert_eq!(is_enabled, [false, true]);
}

/// Returns a repository where `Shop/moved.txt` was `Other/first.txt` before, with a line from each time, and a shell with the solution in `Shop`, the only
/// folder that agents may use.
#[expect(clippy::expect_used, reason = "a test helper: without what it sets up the test cannot go on")]
fn moved_into_the_solution() -> (TestRepository, GitShell) {
    let repository = TestRepository::new().expect("a repository can be made");
    fs::create_dir_all(repository.path("Shop")).and_then(|()| fs::create_dir_all(repository.path("Other"))).expect("the folders can be made");
    let text = "one\ntwo\nthree\nfour\nfive\n";
    // The message of a commit is told to agents, so it names no file here.
    repository.write("Other/first.txt", text).expect("the file can be written");
    repository.git(["add", "--all"]).and_then(|_| repository.git(["commit", "--message", "begin"])).expect("the file can be committed");
    repository.git(["mv", "Other/first.txt", "Shop/moved.txt"]).expect("the file can be moved");
    repository.git(["commit", "--message", "move it"]).expect("that can be committed");
    repository.commit_file("Shop/moved.txt", &format!("{text}six\n")).expect("the file can be committed");
    repository.commit_file("Other/secret.txt", "secret\n").expect("the file can be committed");
    let mut shell = GitShell::with_program(&repository.program()).expect("the service can be created");
    shell.open_solution(&repository.path("Shop"));
    shell.finish_reading();
    (repository, shell)
}

/// Covers GITLINK-045, GITBASE-085 and GITBASE-098: an agent gets the notes of a file in its folders, without a path that is closed to it.
#[test]
fn annotations_when_a_line_comes_from_a_closed_path_should_withhold_only_that_path() {
    // Arrange
    let (repository, shell) = moved_into_the_solution();

    // Act
    let outcome = run_as_agent(&shell, None, &[], ANNOTATE, &[("path", &path_of(&repository, "Shop/moved.txt"))]);
    shell.wait_until("the tab is there", |waiting| !state(waiting, ANNOTATIONS).is_null());
    let told = finished(&shell);
    let annotations = read_as_agent(&shell);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let paths = |of: &Value, line: usize| (of["lines"][line]["path"].clone(), of["lines"][line]["isPathWithheld"].clone());
    assert_eq!([paths(&told, 0), paths(&told, 5)], [(json!("Other/first.txt"), json!(false)), (json!("Shop/moved.txt"), json!(false))]);
    assert_eq!([paths(&annotations, 0), paths(&annotations, 5)], [(Value::Null, json!(true)), (json!("Shop/moved.txt"), json!(false))]);
    assert_eq!(commits(&annotations), commits(&told));
    assert!(!annotations.to_string().contains("first.txt"), "{annotations}");
}

/// Covers GITLINK-045 and GITBASE-090: an earlier path in the folders of the agent that is not valid text is told to it in the quoted form. It cannot name such
/// a file, so the rows of the menu for that version stay disabled.
#[test]
fn annotations_when_an_open_earlier_path_is_no_text_should_tell_it_quoted() {
    // Arrange
    let (repository, mut shell) = moved_into_the_solution();
    repository.add_to_index(&[("100644", 0, b"Shop/caf\xE9/one.txt")]).expect("the index takes the name");
    repository.git(["commit", "--message", "a name"]).expect("it can be committed");
    repository.write("Shop/plain.txt", "text\n").expect("the file can be written");
    repository.git(["add", "--all"]).and_then(|_| repository.git(["commit", "--message", "another name"])).expect("it can be committed");
    shell.refresh();
    shell.finish_reading();

    // Act
    run_as_agent(&shell, None, &[], ANNOTATE, &[("path", &path_of(&repository, "Shop/plain.txt"))]);
    shell.wait_until("the tab is there", |waiting| !state(waiting, ANNOTATIONS).is_null());
    finished(&shell);
    let annotations = read_as_agent(&shell);

    // Assert
    let quoted = r#""Shop/caf\351/one.txt""#;
    let line = &annotations["lines"][0];
    assert_eq!((&line["path"], &line["isPathWithheld"]), (&json!(quoted), &json!(false)), "{annotations}");
    let compare = menu_of(&annotations["caretNote"]).into_iter().find(|(label, _)| label == "Compare with Previous...");
    assert_eq!(compare, Some(("Compare with Previous...".to_owned(), false)));
}

/// Covers GITLINK-043: Git cannot be asked who changed the lines of a file whose name is not valid text, so the row for that version is disabled for a person
/// too. The details of the commit can still be opened.
#[test]
fn caret_note_when_the_earlier_path_is_no_text_should_disable_the_notes_of_that_version() {
    // Arrange
    let (repository, mut shell) = moved_into_the_solution();
    shell.context.update(register_text_editor).unwrap_or_default();
    repository.add_to_index(&[("100644", 0, b"Shop/caf\xE9/one.txt")]).expect("the index takes the name");
    repository.git(["commit", "--message", "a name"]).expect("it can be committed");
    repository.write("Shop/plain.txt", "text\n").expect("the file can be written");
    repository.git(["add", "--all"]).and_then(|_| repository.git(["commit", "--message", "another name"])).expect("it can be committed");
    shell.refresh();
    shell.finish_reading();
    shell.run(ANNOTATE, &[("path", &path_of(&repository, "Shop/plain.txt"))]);
    shell.wait_until("the tab is there", |waiting| !state(waiting, ANNOTATIONS).is_null());
    let told = finished(&shell);

    // Act
    let note = note_at(&mut shell, "1");

    // Assert
    assert_eq!(told["lines"][0]["path"], json!(r#""Shop/caf\351/one.txt""#), "the line comes from the file with that name");
    let rows = menu_of(&note);
    let is_enabled = |wanted: &str| rows.iter().find(|(label, _)| label == wanted).map(|(_, is_enabled)| *is_enabled);
    assert_eq!((is_enabled("View Commit Details"), is_enabled("Annotate This Version")), (Some(true), Some(false)), "{note}");
}

/// Covers GITLINK-045: the path of the file and the identifier of the tab have the separators of the system.
#[test]
fn annotations_when_the_file_is_in_a_folder_should_name_it_with_the_separators_of_the_system() {
    // Arrange
    let (repository, mut shell) = moved_into_the_solution();
    let expected = repository.path("Shop").join("moved.txt").components().collect::<PathBuf>().display().to_string();

    // Act
    shell.run(ANNOTATE, &[("path", &path_of(&repository, "Shop/moved.txt"))]);
    shell.wait_until("the tab is there", |waiting| !state(waiting, ANNOTATIONS).is_null());
    let annotations = finished(&shell);

    // Assert
    assert_eq!(annotations["path"], json!(expected));
    let documents = state(&shell, "shell.documents");
    let identifier = json!(format!("annotations:{expected}"));
    assert!(documents["documents"].as_array().into_iter().flatten().any(|entry| entry["path"] == identifier), "{documents}");
}

/// Covers GITLINK-045, GITBASE-085 and MCPOPTIONS-062: a file that is closed to the agent is not read for it, nor told when a person has opened it.
#[test]
fn toggle_annotate_when_the_file_is_closed_to_the_agent_should_refuse_and_tell_nothing() {
    // Arrange
    let (repository, mut shell) = moved_into_the_solution();
    let path = path_of(&repository, "Other/secret.txt");

    // Act
    let outcome = run_as_agent(&shell, None, &[], ANNOTATE, &[("path", &path)]);
    let opened = shell.open_paths().len();
    shell.run(ANNOTATE, &[("path", &path)]);
    shell.wait_until("the tab is there", |waiting| !state(waiting, ANNOTATIONS).is_null());
    finished(&shell);

    // Assert
    assert_eq!((outcome, opened), (CommandOutcome::Failed { message: OUTSIDE_REFUSAL.to_owned() }, 0));
    assert_eq!(read_as_agent(&shell), json!({ "withheld": true }));
}

/// Opens the notes of a file of three lines whose Git tells what the test says, and returns what the test answers. The folder is there as long as the first
/// value.
#[expect(clippy::expect_used, reason = "a test helper: without what it sets up the test cannot go on")]
fn open_with_fake_git() -> (TempDir, GitShell, FakeAnnotationRead) {
    let folder = tempfile::tempdir().expect("a folder can be created");
    fs::write(folder.path().join("a.txt"), "one\ntwo\nthree\n").expect("the file can be written");
    let snapshot = snapshot_of(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(folder.path().to_owned()),
        files: Override::Fixed(vec![modified("a.txt")]),
        ..RepositorySnapshotOverrides::default()
    });
    let mut shell = GitShell::new().expect("the service can be created");
    shell.open_solution(folder.path());
    let commit = snapshot.commit.clone().expect("the repository has a commit");
    shell.reader.answer_committed_file(&commit, "a.txt", Some("one\ntwo\n"));
    shell.answer_next(RepositoryReading::Ready(Box::new(snapshot))).expect("the repository is read");
    shell.run(ANNOTATE, &[("path", &folder.path().join("a.txt").to_string_lossy())]);
    let read = shell.reader.next_annotation_read().expect("Git is asked");
    (folder, shell, read)
}

/// Covers GITLINK-044: what is there is told while Git still reads, and an end that comes too early is a problem.
#[test]
fn annotations_when_git_stops_halfway_should_keep_what_it_told_and_say_why() {
    // Arrange
    let (_folder, shell, read) = open_with_fake_git();
    let author = CommitPerson { name: "Ada Example".to_owned(), email: "ada@example.invalid".to_owned() };
    let commit = AnnotatedCommit { id: "a".repeat(40), author, author_date: None, summary: "a change".to_owned(), is_history_cut_off: true };
    let path = RepositoryPath::from_bytes(b"a.txt".to_vec());
    let lines = AnnotatedLines { commit: commit.into(), path, original_first_line: 6, lines: 0..1, previous: None };

    // Act
    let before = state(&shell, ANNOTATIONS);
    read.tell(Ok(lines));
    shell.context.run_until_parked();
    let meanwhile = state(&shell, ANNOTATIONS);
    read.tell(Err("Git was ended.".to_owned()));
    drop(read);
    shell.pass(PAUSE);
    let after = state(&shell, ANNOTATIONS);

    // Assert
    let known = |annotations: &Value| commits(annotations).into_iter().map(|(_, is_committed)| is_committed).collect::<Vec<_>>();
    assert_eq!((&before["isReading"], &meanwhile["isReading"], &after["isReading"]), (&json!(true), &json!(true), &json!(false)));
    assert_eq!(known(&meanwhile), [json!(true), Value::Null, json!(false)], "{meanwhile}");
    assert_eq!((&meanwhile["lines"][0]["originalLine"], &meanwhile["lines"][0]["isHistoryCutOff"]), (&json!(7), &json!(true)));
    assert_eq!((known(&after), &after["problem"]), (known(&meanwhile), &json!("Git was ended.")));
    assert_ne!(before["stateNumber"], meanwhile["stateNumber"]);
}

/// Covers GITLINK-041 and GITLINK-044: closing the tab ends Git.
#[test]
fn close_when_git_still_reads_should_end_it() {
    // Arrange
    let (_folder, mut shell, read) = open_with_fake_git();
    let was_wanted = !read.is_unwanted();

    // Act
    shell.run("file.close", &[]);
    shell.pass(PAUSE);

    // Assert
    assert!(was_wanted);
    assert_eq!(shell.open_paths().len(), 0);
    assert!(read.is_unwanted());
}

/// Covers GITLINK-025 and GITLINK-041: the row in the editor's menu names the file, and is disabled for one that the last commit does not have.
#[test]
fn editor_git_rows_when_the_file_is_new_should_disable_the_notes() {
    // Arrange
    let repository = repository_with_two_commits();
    repository.write("new.txt", "new\n").expect("the file can be written");

    for (name, expected) in [("a.txt", true), ("new.txt", false)] {
        let mut shell = shell_with_repository(&repository);
        shell.open_document(&repository.path(name));

        // Act
        let rows = shell.context.read(|app| menu_group_rows(EDITOR_GIT_ROWS, app)).unwrap_or_default();

        // Assert
        let row =
            rows.iter().find_map(|item| if let MenuItem::CommandRow(row) = item { Some(row).filter(|row| row.command.as_str() == ANNOTATE) } else { None });
        let found = row.map(|known| (known.is_available, known.arguments.get("path").map(PathBuf::from)));
        assert_eq!(found, Some((expected, Some(repository.path(name)))), "file: {name}");
    }
}

/// Covers GITLINK-025 and GITLINK-041: a file that is new and staged, or that was deleted, has no lines to put notes beside, so the row is disabled.
#[test]
fn editor_git_rows_when_the_file_is_staged_as_new_or_deleted_should_disable_the_notes() {
    // Arrange
    let repository = repository_with_two_commits();
    repository.commit_file("gone.txt", "gone\n").expect("the file can be committed");
    fs::remove_file(repository.path("gone.txt")).expect("the file is there");
    repository.write("staged.txt", "new\n").expect("the file can be written");
    repository.git(["add", "staged.txt"]).expect("the file can be staged");

    for name in ["gone.txt", "staged.txt"] {
        let mut shell = shell_with_repository(&repository);
        shell.open_document(&repository.path(name));

        // Act
        let rows = shell.context.read(|app| menu_group_rows(EDITOR_GIT_ROWS, app)).unwrap_or_default();

        // Assert
        let is_available = rows
            .iter()
            .find_map(|item| if let MenuItem::CommandRow(row) = item { (row.command.as_str() == ANNOTATE).then_some(row.is_available) } else { None });
        assert_eq!(is_available, Some(false), "file: {name}");
    }
}

/// Returns the whole id of the commit `name` of `repository`.
fn id_of(repository: &TestRepository, name: &str) -> String {
    repository.git(["rev-parse", name]).unwrap_or_default().trim().to_owned()
}

/// Shows who changed the lines of the file `name` of `repository` and waits until Git has told of every line.
fn annotated(repository: &TestRepository, name: &str) -> GitShell {
    let mut shell = shell_with_repository(repository);
    shell.context.update(register_text_editor).unwrap_or_default();
    shell.run(ANNOTATE, &[("path", &path_of(repository, name))]);
    shell.wait_until("the tab is there", |waiting| !state(waiting, ANNOTATIONS).is_null());
    finished(&shell);
    shell
}

/// Puts the caret into `line`, counted from 1, and returns what the state says of the note there, once everything about it is read.
fn note_at(shell: &mut GitShell, line: &str) -> Value {
    shell.run("edit.go-to-line", &[("line", line)]);
    shell.context.update(|app| StateRegistry::prepare(app, ANNOTATIONS)).detach();
    let note = |waiting: &GitShell| field(&state(waiting, ANNOTATIONS), "/caretNote").unwrap_or_default();
    shell.wait_until("the note is read", |waiting| {
        note(waiting).get("tooltip").and_then(Value::as_str).is_some_and(|told| !told.contains("Commit:") || told.contains("Committer:"))
    });
    note(shell)
}

/// Returns the label of each row of the menu of `note` with whether it can be chosen.
fn menu_of(note: &Value) -> Vec<(String, bool)> {
    let rows = note.get("contextMenu").and_then(Value::as_array).cloned().unwrap_or_default();
    let labeled = rows.iter().filter_map(|row| Some((row.get("label")?.as_str()?.to_owned(), row.get("isEnabled") == Some(&json!(true)))));
    labeled.collect()
}

/// Returns what [`menu_of`] returns when `can_compare` and `can_annotate` say which of the last two rows can be chosen.
fn menu_with(can_view: bool, can_compare: bool, can_annotate: bool) -> Vec<(String, bool)> {
    [("View Commit Details", can_view), ("View History", true), ("Compare with Previous...", can_compare), ("Annotate This Version", can_annotate)]
        .map(|(label, is_enabled)| (label.to_owned(), is_enabled))
        .to_vec()
}

/// Covers GITLINK-043, GITLINK-045 and COMPARE-089: what the tooltip of a block says, and its menu, for lines that began with the file, that were changed and
/// that are not committed.
#[test]
fn caret_note_when_the_caret_is_in_a_block_should_tell_its_tooltip_and_menu() {
    // Arrange
    let repository = repository_with_two_commits();
    let mut shell = annotated(&repository, "a.txt");

    // Act
    let [begun, changed, not_committed] = ["1", "2", "4"].map(|line| note_at(&mut shell, line));

    // Assert
    let lines = |note: &Value| (note["firstLine"].clone(), note["lastLine"].clone());
    assert_eq!([lines(&begun), lines(&changed), lines(&not_committed)], [(json!(1), json!(1)), (json!(2), json!(2)), (json!(4), json!(4))]);
    let tooltip = changed["tooltip"].as_str().unwrap_or_default();
    let top_folder = repository.path("").to_string_lossy().trim_end_matches(['/', '\\']).to_owned();
    for part in [&id_of(&repository, "HEAD"), "Author: ", "Committer: ", "@", "Changed: line 2", &top_folder, "File: a.txt"] {
        assert!(tooltip.contains(part), "{part} is missing in {tooltip}");
    }
    let message = repository.git(["log", "-1", "--format=%s"]).unwrap_or_default();
    assert!(tooltip.ends_with(message.trim()), "{tooltip}");
    assert!(begun["tooltip"].as_str().is_some_and(|told| told.contains("Added: line 1")), "{begun}");
    assert!(not_committed["tooltip"].as_str().is_some_and(|told| told.contains("Not committed") && told.contains("line 4") && told.contains("a.txt")));
    assert_eq!(menu_of(&changed), menu_with(true, true, true));
    assert_eq!(menu_of(&begun), menu_with(true, false, true), "the file began with this commit");
    assert_eq!(menu_of(&not_committed), menu_with(false, false, false));
}

/// Covers GITLINK-043: of a long message the beginning is shown.
#[test]
fn caret_note_when_the_message_is_long_should_limit_it() {
    for (case, message) in [("many lines", "line\n".repeat(100)), ("one long line", "word ".repeat(1_000))] {
        // Arrange
        let repository = repository_with_two_commits();
        repository.git(["commit", "--all", "--message", &format!("begin\n\n{message}END")]).expect("the file can be committed");
        let mut shell = annotated(&repository, "a.txt");

        // Act
        let note = note_at(&mut shell, "4");

        // Assert
        let tooltip = note["tooltip"].as_str().unwrap_or_default();
        assert!(tooltip.contains("begin") && tooltip.ends_with("...") && !tooltip.contains("END"), "case: {case}: {tooltip}");
        assert!(tooltip.chars().count() < 2_600 && tooltip.lines().count() < 45, "case: {case}: {tooltip}");
    }
}

/// Covers GITLINK-045 and GITBASE-085: an agent is told no path that is closed to it, not by the tooltip and not by the menu.
#[test]
fn caret_note_when_the_path_of_that_time_is_closed_should_leave_it_out_for_an_agent() {
    // Arrange
    let (repository, mut shell) = moved_into_the_solution();
    shell.context.update(register_text_editor).expect("nothing else has registered it");
    shell.run(ANNOTATE, &[("path", &path_of(&repository, "Shop/moved.txt"))]);
    shell.wait_until("the tab is there", |waiting| !state(waiting, ANNOTATIONS).is_null());
    finished(&shell);

    // Act
    let of_the_user = ["1", "6"].map(|line| note_at(&mut shell, line));
    let of_an_agent = ["1", "6"].map(|line| {
        shell.run("edit.go-to-line", &[("line", line)]);
        read_as_agent(&shell)["caretNote"].clone()
    });

    // Assert
    let [closed, open] = &of_an_agent;
    let top_folder = repository.path("").to_string_lossy().trim_end_matches(['/', '\\']).to_owned();
    assert!(of_the_user[0]["tooltip"].as_str().is_some_and(|told| told.contains("Other/first.txt") && told.contains(&top_folder)), "{of_the_user:?}");
    assert!(!closed.to_string().contains("first.txt") && !closed.to_string().contains("Other"), "{closed}");
    assert!(of_an_agent.iter().all(|note| !note["tooltip"].as_str().unwrap_or(&top_folder).contains("Repository:")), "{of_an_agent:?}");
    assert!(!closed["tooltip"].as_str().unwrap_or_default().contains("Added"), "that comes from a text that is closed to it: {closed}");
    assert!(open["tooltip"].as_str().is_some_and(|told| told.contains("File: Shop/moved.txt")), "{open}");
    assert_eq!(menu_of(closed), menu_with(true, false, false));
    assert_eq!(menu_of(open), menu_with(true, true, true));
}

/// Covers GITLINK-043: Annotate This Version opens the text of that version with its notes, once for each version, and another commit leaves it as it is.
#[test]
fn annotate_version_when_run_should_show_the_stored_text_with_its_notes() {
    // Arrange
    let repository = repository_with_two_commits();
    let first = id_of(&repository, "HEAD~1");
    let mut shell = annotated(&repository, "a.txt");
    let arguments = [("path", path_of(&repository, "a.txt")), ("commit", first.clone())];
    let named = [("path", arguments[0].1.as_str()), ("commit", arguments[1].1.as_str())];
    let is_first = |waiting: &GitShell| field(&state(waiting, ANNOTATIONS), "/commit") == Some(json!(first));

    // Act
    let outcome = shell.run(ANNOTATE_VERSION, &named);
    shell.wait_until("the version is shown", is_first);
    let annotations = finished(&shell);
    let shown = title(&shell);
    shell.run(ANNOTATE_VERSION, &named);
    shell.pass(PAUSE);
    let tabs = shell.open_paths().len();
    repository.git(["commit", "--all", "--message", "another"]).expect("the file can be committed");
    shell.refresh();
    shell.finish_reading();
    let after = finished(&shell);

    // Assert
    let short: String = first.chars().take(8).collect();
    assert_eq!((outcome, shown), (CommandOutcome::Completed, format!("a.txt ({short}) (Annotated)")));
    assert_eq!(commits(&annotations), vec![(json!(first), json!(true)); 3], "{annotations}");
    assert_eq!(tabs, 2, "the version has one tab beside that of the file");
    assert_eq!((&after["commit"], &after["problem"], commits(&after)), (&json!(first), &Value::Null, commits(&annotations)));
}

/// Covers GITLINK-043 and COMPARE-089: a version from before the file was renamed is found by the path of that time.
#[test]
fn annotate_version_when_the_file_was_renamed_should_take_the_path_of_that_time() {
    // Arrange
    let (repository, _shell) = moved_into_the_solution();
    let begun = id_of(&repository, "HEAD~3");
    let mut shell = shell_with_repository(&repository);

    // Act
    shell.run(ANNOTATE_VERSION, &[("path", &path_of(&repository, "Other/first.txt")), ("commit", &begun)]);
    shell.wait_until("the version is shown", |waiting| !state(waiting, ANNOTATIONS).is_null());
    let annotations = finished(&shell);

    // Assert
    assert_eq!((&annotations["commit"], &annotations["lineCount"]), (&json!(begun), &json!(5)));
}

/// Covers GITLINK-043, GITBASE-085 and MCPOPTIONS-062: a version that is not there opens nothing and says why, and an agent gets none of a closed file.
#[test]
fn annotate_version_when_it_cannot_be_shown_should_say_why() {
    // Arrange
    let (repository, mut shell) = moved_into_the_solution();
    let head = id_of(&repository, "HEAD");
    let named = path_of(&repository, "Shop/moved.txt");

    // Act
    let refused = run_as_agent(&shell, None, &[], ANNOTATE_VERSION, &[("path", &path_of(&repository, "Other/secret.txt")), ("commit", &head)]);
    shell.run(ANNOTATE_VERSION, &[("path", &named), ("commit", "0123456789012345678901234567890123456789")]);
    shell.wait_until("it is said why", |waiting| !message(waiting).is_empty());

    // Assert
    assert_eq!(refused, CommandOutcome::Failed { message: OUTSIDE_REFUSAL.to_owned() });
    assert_eq!(shell.open_paths().len(), 0);
}

/// Covers GITLINK-041: the tooltip of the tab names the path and the whole commit id, which its title has no room for.
#[test]
fn tooltip_when_the_tab_is_open_should_name_the_path_and_the_whole_commit() {
    // Arrange
    let repository = repository_with_two_commits();
    let shell = annotated(&repository, "a.txt");

    // Act
    let tooltip = shell.context.read(|app| shell.documents.read(app).active().map(|entry| entry.tooltip(app).to_string())).unwrap_or_default();

    // Assert
    let lines: Vec<&str> = tooltip.lines().collect();
    assert_eq!(lines, [path_of(&repository, "a.txt"), id_of(&repository, "HEAD")]);
}

/// Covers GITLINK-043 and COMPARE-089: a click on the id shows the details of the commit in a tab, and the menu compares the version at the block's line.
#[test]
fn margin_when_clicked_should_show_the_commit_and_compare_its_version() {
    // Arrange
    let repository = repository_with_two_commits();
    let (path, head) = (path_of(&repository, "a.txt"), id_of(&repository, "HEAD"));
    let mut window = RepositoryWindow::open(repository).expect("the window opens");
    window.git.shell.context.update(register_text_editor).expect("nothing else has registered it");
    drop(window.run(ANNOTATE, &[("path", &path)]));
    window.git.shell.wait_until("the tab is there", |shell| !state(shell, ANNOTATIONS).is_null());
    finished(&window.git.shell);

    // Act
    let is_clicked = window.click("editor-margin-link-2");
    window.git.shell.wait_until("the details are shown", |shell| title(shell).starts_with("Commit "));
    let details = state(&window.git.shell, "shell.documents").to_string();
    drop(window.run(ANNOTATE, &[("path", &path)]));
    window.git.shell.wait_until("the notes are shown", |shell| !state(shell, ANNOTATIONS).is_null());
    finished(&window.git.shell);
    window.right_click("editor-margin-note-2");
    let is_chosen = window.click("menu-0-row-3");
    let compared = window.wait_state("comparison.active", |told| told["differenceCount"].is_number());

    // Assert
    assert!(is_clicked && is_chosen, "clicked: {is_clicked}, chosen: {is_chosen}");
    assert!(details.contains(&head), "{details}");
    assert_eq!((compared["right"]["version"].as_str(), &compared["right"]["caret"]["line"]), (head.get(..8), &json!(2)), "{compared}");
}
