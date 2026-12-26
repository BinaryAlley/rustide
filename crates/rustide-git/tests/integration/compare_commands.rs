//! Integration tests for Compare with Unmodified (GITLINK-010, GITLINK-012, GITCHANGES-054, COMPARE-070).

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use rustide_commands::{CommandOutcome, MenuItem};
use rustide_editor_view::{ComparisonDocument, EDITOR_GIT_ROWS, MAXIMUM_COMPARED_BYTES, register_text_editor};
use rustide_git::{CommittedVersion, GitMessage, OPEN_FILE_AS_DEFAULT_ACTION, RepositoryReading, RepositorySnapshot, fixtures::RepositorySnapshotOverrides};
use rustide_testkit::{Override, link_folder};
use rustide_text::{ByteOffset, ComparedSide, LineEnding, TextEncoding, TextError};
use rustide_user_interface::{SettingsRegistry, StateRegistry, menu_group_rows};
use rustide_workspace::TextFile;
use serde_json::{Value, json};

use crate::{
    agent_folders::run_as_agent,
    changes_window::{ChangesWindow, modified, row_selector, sample_files, snapshot_of},
    git_shell::{GitShell, work_path},
};

/// The command.
const COMPARE: &str = "git.compare-with-unmodified";

/// Opens the window with the sample files, whose last commit has `text` as the text of `src/Cart.cs`.
///
/// # Errors
///
/// Returns why the window could not be opened, or that the repository has no commit.
fn window_with_committed(text: Option<&str>) -> Result<ChangesWindow, String> {
    let changes = ChangesWindow::with_files(sample_files())?;
    let repository = changes.git.shell.repository();
    let commit = repository.get("commit").and_then(|commit| commit.as_str()).ok_or("the repository has no commit")?;
    changes.git.shell.reader.answer_committed_file(commit, "src/Cart.cs", text);
    Ok(changes)
}

/// Returns the title and the left text of the comparison in the active tab, if there is one.
fn shown_comparison(changes: &ChangesWindow) -> Option<(String, String)> {
    changes.git.shell.context.read(|app| {
        let entry = changes.git.shell.documents.read(app).active()?.clone();
        let comparison = entry.view().clone().downcast::<ComparisonDocument>().ok()?;
        let left = comparison.read(app).editor(ComparedSide::Left).read(app).model()?.snapshot().to_text();
        Some((entry.title(app).to_string(), left))
    })
}

/// Covers GITLINK-010 and COMPARE-070: the command shows the text of the last commit at the left of the file.
#[test]
fn compare_with_unmodified_when_the_file_has_a_commit_should_show_its_text() {
    // Arrange
    let mut changes = window_with_committed(Some("class Cart { }\n")).expect("the window opens");

    // Act
    let outcome = changes.run(COMPARE, &[("path", &work_path("src/Cart.cs").to_string_lossy())]);
    changes.git.window.run_until_parked();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shown_comparison(&changes), Some(("Diff - Cart.cs".to_owned(), "class Cart { }\n".to_owned())));
}

/// Covers GITCHANGES-054: a double click on a changed file compares it.
#[test]
fn double_click_when_the_file_is_modified_should_compare_it() {
    // Arrange
    let mut changes = window_with_committed(Some("class Cart { }\n")).expect("the window opens");
    let row = changes.index_of("changes", "Cart.cs").expect("the row is there");

    // Act
    changes.double_click(row_selector("changes", row));
    changes.git.window.run_until_parked();

    // Assert
    assert!(shown_comparison(&changes).is_some());
}

/// Returns the open documents as `shell.documents` lists them: whether each is a comparison, and whether it is the preview.
fn previews(changes: &ChangesWindow) -> Vec<(bool, bool)> {
    let state = changes.git.shell.context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or_default();
    let documents = state.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    let is_comparison = |document: &Value| document.get("path").and_then(Value::as_str).is_some_and(|path| path.starts_with("comparison:"));
    documents.iter().map(|document| (is_comparison(document), document.get("isPreview") == Some(&json!(true)))).collect()
}

/// Covers GITCHANGES-054, COMPARE-013 and DOCWELL-052: what a double click opens is a preview, a comparison or a file, and the next one takes its place.
#[test]
fn double_click_when_files_are_gone_through_should_leave_one_preview() {
    for opens_files in [false, true] {
        // Arrange
        let mut changes = window_with_committed(Some("class Cart { }\n")).expect("the window opens");
        if opens_files {
            changes.run("git.toggle-open-as-default-action", &[]);
        }
        let row = changes.index_of("changes", "Cart.cs").expect("the row is there");
        let other = work_path("other.cs");
        changes.run("file.open-file", &[("path", &other.to_string_lossy()), ("preview", "true")]);

        // Act
        changes.double_click(row_selector("changes", row));
        changes.git.window.run_until_parked();

        // Assert
        assert_eq!(previews(&changes), [(!opens_files, true)], "opens files: {opens_files}");
        assert!(!changes.git.shell.open_paths().contains(&other), "opens files: {opens_files}");
    }
}

/// Covers GITCHANGES-054: the row Open of the context menu gives the file an ordinary tab.
#[test]
fn open_changed_file_when_run_without_preview_should_open_an_ordinary_tab() {
    // Arrange
    let mut changes = window_with_committed(None).expect("the window opens");

    // Act
    let outcome = changes.run("git.open-changed-file", &[("path", &work_path("src/Cart.cs").to_string_lossy())]);
    changes.git.window.run_until_parked();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(previews(&changes), [(false, false)]);
}

/// Covers GITCHANGES-080: with the setting on, a double click opens the file, and the row has a check mark.
#[test]
fn toggle_open_as_default_action_when_run_should_make_a_double_click_open_the_file() {
    // Arrange
    let mut changes = window_with_committed(Some("class Cart { }\n")).expect("the window opens");
    let row = changes.index_of("changes", "Cart.cs").expect("the row is there");

    // Act
    let outcome = changes.run("git.toggle-open-as-default-action", &[]);
    let buttons = changes.section("changes", "buttons").unwrap_or_default();
    changes.double_click(row_selector("changes", row));
    changes.git.window.run_until_parked();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(buttons.pointer("/1/dropDown/rows/0/isChecked"), Some(&json!(true)), "{buttons}");
    assert_eq!(changes.git.shell.open_paths(), [work_path("src/Cart.cs")]);
    assert!(changes.git.shell.context.read(|app| SettingsRegistry::get(app, &OPEN_FILE_AS_DEFAULT_ACTION)));
}

/// Covers GITLINK-010 and GITLINK-025: the Git submenu of the editor has the rows of the active document's file, with its path, and none without a document.
#[test]
fn editor_git_rows_when_a_file_of_the_repository_is_active_should_compare_it() {
    // Arrange
    let mut changes = window_with_committed(Some("class Cart { }\n")).expect("the window opens");
    let file = work_path("src/Cart.cs");
    let rows = |shown: &ChangesWindow| shown.git.shell.context.read(|app| menu_group_rows(EDITOR_GIT_ROWS, app)).unwrap_or_default();
    let before = rows(&changes);

    // Act
    changes.git.shell.open_document(&file);
    let after = rows(&changes);

    // Assert
    assert_eq!(before, Vec::new());
    let compares_file =
        |row: &MenuItem| matches!(row, MenuItem::CommandRow(row) if row.command.as_str() == COMPARE && row.arguments.get("path").map(Path::new) == Some(&file));
    assert!(after.iter().any(compares_file), "{after:?}");
}

/// Covers GITLINK-010: a file that the last commit does not have is not compared, and the message bar says so.
#[test]
fn compare_with_unmodified_when_the_commit_has_no_text_should_say_so() {
    // Arrange
    let mut changes = window_with_committed(None).expect("the window opens");

    // Act
    changes.run(COMPARE, &[("path", &work_path("src/Cart.cs").to_string_lossy())]);
    changes.git.window.run_until_parked();

    // Assert
    assert!(changes.bar_text().contains("last commit"), "message bar: {}", changes.bar_text());
    assert_eq!(changes.git.shell.open_paths(), Vec::<PathBuf>::new());
}

/// Covers COMPARE-105 and MCPOPTIONS-059: a file whose name is in the agent's folders, but which a link leads out of them, is not compared for it. The link is
/// followed before Git reads anything.
#[test]
fn compare_with_unmodified_when_a_link_leads_out_of_the_agents_folders_should_read_and_show_nothing() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be created");
    let (repository, outside) = (folder.path().join("Repository"), folder.path().join("Outside"));
    fs::create_dir_all(&repository).and_then(|()| fs::create_dir_all(&outside)).expect("the folders can be created");
    fs::write(outside.join("secret.txt"), "secret\n").expect("the file can be written");
    link_folder(&outside, &repository.join("link")).expect("a folder can be linked");
    let snapshot = snapshot_of(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(repository.clone()),
        files: Override::Fixed(vec![modified("link/secret.txt")]),
        ..RepositorySnapshotOverrides::default()
    });
    let mut shell = GitShell::new().expect("the service can be created");
    shell.open_solution(&repository);
    shell.answer_next(RepositoryReading::Ready(Box::new(snapshot))).expect("the repository is read");
    let changes = ChangesWindow::new(shell).expect("the window opens");
    let path = repository.join("link").join("secret.txt");

    // Act
    run_as_agent(&changes.git.shell, None, &[], COMPARE, &[("path", &path.to_string_lossy())]);

    // Assert
    assert_eq!(changes.git.shell.reader.committed_file_reads().len(), 0);
    assert_eq!(shown_comparison(&changes), None);
}

/// Returns the names of both texts of the comparison in the active tab, if there is one.
fn shown_names(changes: &ChangesWindow) -> Option<[String; 2]> {
    changes.git.shell.context.read(|app| {
        let entry = changes.git.shell.documents.read(app).active()?.clone();
        let comparison = entry.view().clone().downcast::<ComparisonDocument>().ok()?;
        Some([ComparedSide::Left, ComparedSide::Right].map(|side| comparison.read(app).name(side).to_string()))
    })
}

/// Covers COMPARE-064 and GITLINK-011: a deleted file shows its text of the last commit beside nothing.
#[test]
fn compare_with_unmodified_when_the_file_is_deleted_should_show_what_was_there() {
    // Arrange
    let mut changes = window_with_committed(None).expect("the window opens");
    let commit = changes.git.shell.repository()["commit"].as_str().map(str::to_owned).expect("there is a commit");
    changes.git.shell.reader.answer_committed_file(&commit, "src/Basket.cs", Some("class Basket { }\n"));

    // Act
    changes.run(COMPARE, &[("path", &work_path("src/Basket.cs").to_string_lossy())]);
    changes.git.window.run_until_parked();

    // Assert
    assert_eq!(shown_comparison(&changes), Some(("Diff - Basket.cs".to_owned(), "class Basket { }\n".to_owned())), "{}", changes.bar_text());
    assert_eq!(shown_names(&changes).map(|[_, right]| right), Some("Basket.cs (Does not exist)".to_owned()));
}

/// Covers COMPARE-064 and GITLINK-011: a new file is shown beside nothing, and Git is not asked for a version that is not there.
#[test]
fn compare_with_unmodified_when_the_file_is_new_should_show_nothing_at_the_left() {
    // Arrange
    let mut changes = window_with_committed(None).expect("the window opens");
    let reads = changes.git.shell.reader.committed_file_reads().len();

    // Act
    changes.run(COMPARE, &[("path", &work_path("samples/images/logo.png").to_string_lossy())]);
    changes.git.window.run_until_parked();

    // Assert
    assert_eq!(shown_comparison(&changes), Some(("Diff - logo.png".to_owned(), String::new())), "{}", changes.bar_text());
    assert_eq!(shown_names(&changes).map(|[left, _]| left), Some("logo.png (Does not exist)".to_owned()));
    assert_eq!(changes.git.shell.reader.committed_file_reads().len(), reads);
}

/// Covers COMPARE-051: after another commit the open comparison shows the version of that one, in the same tab, and a read without one reads nothing.
#[test]
fn comparison_when_there_is_another_commit_should_show_its_version() {
    // Arrange
    const LATER: &str = "e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0c1d2e3f4";
    let mut changes = window_with_committed(Some("class Cart { }\n")).expect("the window opens");
    changes.git.shell.reader.answer_committed_file(LATER, "src/Cart.cs", Some("class Cart { int count; }\n"));
    changes.run(COMPARE, &[("path", &work_path("src/Cart.cs").to_string_lossy())]);
    changes.git.window.run_until_parked();
    let later = || {
        let overrides =
            RepositorySnapshotOverrides { commit: Override::Fixed(Some(LATER.to_owned())), files: Override::Fixed(sample_files()), ..Default::default() };
        RepositoryReading::Ready(Box::new(snapshot_of(overrides)))
    };

    // Act
    changes.git.shell.refresh();
    changes.git.shell.answer_next(later()).expect("the read is wanted");
    changes.git.window.run_until_parked();

    // Assert
    let reads = changes.git.shell.reader.committed_file_reads().len();
    assert_eq!(shown_comparison(&changes), Some(("Diff - Cart.cs".to_owned(), "class Cart { int count; }\n".to_owned())));
    assert!(shown_names(&changes).is_some_and(|[left, _]| left.contains("e5f6a7b")), "{:?}", shown_names(&changes));
    changes.git.shell.refresh();
    changes.git.shell.answer_next(later()).expect("the read is wanted");
    assert_eq!(changes.git.shell.reader.committed_file_reads().len(), reads, "the same commit is not read again");
    assert_eq!(changes.git.shell.context.read(|app| changes.git.shell.documents.read(app).documents().len()), 1);
}

/// Returns every answer about a committed version that has no text, with what it says that the message bar must not repeat.
fn versions_without_a_text() -> [(CommittedVersion, &'static str); 4] {
    let date = Some(SystemTime::UNIX_EPOCH);
    [
        (CommittedVersion::NotText { reason: TextError::InvalidUtf8 { offset: ByteOffset::new(4_711) }, size: 81_234, date }, "81"),
        (CommittedVersion::TooLarge { size: Some(98_765_432), date }, "98"),
        (CommittedVersion::NotThere, "Cart"),
        (CommittedVersion::Unreadable { message: GitMessage::from_output(b"fatal: a secret reason") }, "secret"),
    ]
}

/// Covers GITLINK-027 and COMPARE-105: a committed version without a text opens no comparison, and the message bar, which agents can read, says neither its
/// size nor the reason. The next comparison is shown as ever.
#[test]
fn compare_with_unmodified_when_the_version_has_no_text_should_say_so_without_details_and_go_on() {
    for (version, detail) in versions_without_a_text() {
        // Arrange
        let mut changes = window_with_committed(None).expect("the window opens");
        let commit = changes.git.shell.repository()["commit"].as_str().map(str::to_owned).expect("there is a commit");
        changes.git.shell.reader.answer_committed_version(&commit, "src/Cart.cs", version.clone());
        changes.git.shell.reader.answer_committed_file(&commit, "src/Basket.cs", Some("class Basket { }\n"));

        // Act
        changes.run(COMPARE, &[("path", &work_path("src/Cart.cs").to_string_lossy())]);
        changes.git.window.run_until_parked();

        // Assert
        let said = changes.bar_text();
        assert!(said.contains("last commit") && !said.contains(detail), "case: {version:?}, message bar: {said}");
        assert_eq!(changes.git.shell.open_paths(), Vec::<PathBuf>::new(), "case: {version:?}");
        changes.run(COMPARE, &[("path", &work_path("src/Basket.cs").to_string_lossy())]);
        changes.git.window.run_until_parked();
        assert_eq!(shown_comparison(&changes).map(|(_, text)| text).as_deref(), Some("class Basket { }\n"), "case: {version:?}");
    }
}

/// Covers GITLINK-027: the comparison gets the version as Git tells it, with its line ending, whichever one the system has.
#[test]
fn compare_with_unmodified_when_the_version_has_a_line_ending_should_hand_it_to_the_comparison() {
    for (text, expected) in [("a\nb\n", LineEnding::LineFeed), ("a\r\nb\r\n", LineEnding::CarriageReturnLineFeed)] {
        // Arrange
        let mut changes = window_with_committed(Some(text)).expect("the window opens");

        // Act
        changes.run(COMPARE, &[("path", &work_path("src/Cart.cs").to_string_lossy())]);
        changes.git.window.run_until_parked();

        // Assert
        let line_ending = changes.git.shell.context.read(|app| {
            let entry = changes.git.shell.documents.read(app).active()?.clone();
            let comparison = entry.view().clone().downcast::<ComparisonDocument>().ok()?;
            Some(comparison.read(app).editor(ComparedSide::Left).read(app).model()?.line_ending())
        });
        assert_eq!(line_ending, Some(expected), "case: {text:?}");
    }
}

/// Covers GITLINK-027 and COMPARE-051: when the version of a later commit has no text, the open comparison keeps the one it has.
#[test]
fn comparison_when_the_version_of_another_commit_has_no_text_should_keep_the_one_it_shows() {
    // Arrange
    const LATER: &str = "e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0c1d2e3f4";
    for (version, _) in versions_without_a_text() {
        let mut changes = window_with_committed(Some("class Cart { }\n")).expect("the window opens");
        changes.git.shell.reader.answer_committed_version(LATER, "src/Cart.cs", version.clone());
        changes.run(COMPARE, &[("path", &work_path("src/Cart.cs").to_string_lossy())]);
        changes.git.window.run_until_parked();
        let names = shown_names(&changes);
        let overrides =
            RepositorySnapshotOverrides { commit: Override::Fixed(Some(LATER.to_owned())), files: Override::Fixed(sample_files()), ..Default::default() };

        // Act
        changes.git.shell.refresh();
        changes.git.shell.answer_next(RepositoryReading::Ready(Box::new(snapshot_of(overrides)))).expect("the read is wanted");
        changes.git.window.run_until_parked();

        // Assert
        assert_eq!(shown_comparison(&changes).map(|(_, text)| text).as_deref(), Some("class Cart { }\n"), "case: {version:?}");
        assert_eq!(shown_names(&changes), names, "case: {version:?}");
        assert!(changes.bar_text().contains("last commit"), "case: {version:?}, message bar: {}", changes.bar_text());
    }
}

/// The commit that [`window_on_disk`] has.
const COMMIT: &str = "a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0";

/// Returns the reading of a repository at `folder` whose last commit is `commit` and in which the file `name` is modified.
fn reading_on_disk(folder: &Path, name: &str, commit: &str) -> RepositorySnapshot {
    snapshot_of(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(folder.to_path_buf()),
        commit: Override::Fixed(Some(commit.to_owned())),
        files: Override::Fixed(vec![modified(name)]),
        ..RepositorySnapshotOverrides::default()
    })
}

/// Opens the window for a repository at `folder`, in which the file `name` has a text on the disk and is `version` in [`COMMIT`], with the text
/// editor and its commands. Returns the file too.
///
/// # Errors
///
/// Returns why that could not be set up.
fn window_on_disk(folder: &Path, name: &str, version: CommittedVersion) -> Result<(ChangesWindow, PathBuf), String> {
    let file = folder.join(name);
    fs::write(&file, "class Cart { }\n").map_err(|error| error.to_string())?;
    let changes = ChangesWindow::with_snapshot(&reading_on_disk(folder, name, COMMIT))?;
    changes.git.shell.context.update(register_text_editor).map_err(|error| error.to_string())?;
    changes.git.shell.reader.answer_committed_version(COMMIT, name, version);
    Ok((changes, file))
}

/// Returns the state of the comparison in the active tab.
fn comparison_state(changes: &ChangesWindow) -> Value {
    changes.git.shell.context.read(|app| StateRegistry::read(app, "comparison.active")).unwrap_or_default()
}

/// Covers COMPARE-062, COMPARE-063 and GITLINK-027: a committed version that is no text, too large or not readable is told at the left, with what Git says of
/// it, and Git tells whether the file differs from it. The message bar says nothing.
#[test]
fn compare_with_unmodified_when_the_version_has_no_text_should_show_what_git_tells() {
    let date = SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(1_000));
    let no_text = CommittedVersion::NotText { reason: TextError::InvalidUtf8 { offset: ByteOffset::new(4_711) }, size: 81_234, date };
    let too_large = CommittedVersion::TooLarge { size: None, date: None };
    let unreadable = CommittedVersion::Unreadable { message: GitMessage::from_output(b"fatal: a reason") };
    let cases = [
        (no_text.clone(), Some(true), "The versions are the same.", json!({ "size": 81_234, "date": 1_000 }), "4711"),
        (no_text, Some(false), "The versions differ.", json!({ "size": 81_234, "date": 1_000 }), "4711"),
        (too_large, None, "Not compared", json!({ "size": null, "date": null }), "16 MiB"),
        (unreadable, None, "a reason", Value::Null, ""),
    ];
    for (version, is_same, message, facts, reason) in cases {
        // Arrange
        let folder = tempfile::tempdir().expect("a folder can be created");
        let (mut changes, file) = window_on_disk(folder.path(), "Cart.cs", version.clone()).expect("the window opens");
        if let Some(is_same) = is_same {
            changes.git.shell.reader.answer_same_as_committed(COMMIT, "Cart.cs", is_same);
        }
        let before = changes.bar_text();

        // Act
        changes.run(COMPARE, &[("path", &file.to_string_lossy())]);
        changes.git.window.run_until_parked();

        // Assert
        let state = comparison_state(&changes);
        let told = &state["left"]["withoutText"];
        assert!(state["message"].as_str().is_some_and(|said| said.contains(message)), "case: {version:?}, {state}");
        assert_eq!((&told["size"], &told["date"]), (&facts["size"], &facts["date"]), "case: {version:?}, {state}");
        assert!(told.is_null() || told["reason"].as_str().is_some_and(|said| said.contains(reason)), "case: {version:?}, {state}");
        assert_eq!(told.is_null(), facts.is_null(), "case: {version:?}, {state}");
        assert_eq!(changes.bar_text(), before, "case: {version:?}");
        assert_eq!(changes.git.shell.reader.committed_version_limits(), [MAXIMUM_COMPARED_BYTES], "a comparison takes more than the change marks do");
    }
}

/// Covers COMPARE-063: "Try Again" asks Git once more for a version that could not be read.
#[test]
fn read_again_when_git_can_read_the_version_now_should_compare_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be created");
    let unreadable = CommittedVersion::Unreadable { message: GitMessage::from_output(b"fatal: a reason") };
    let (mut changes, file) = window_on_disk(folder.path(), "Cart.cs", unreadable).expect("the window opens");
    changes.run(COMPARE, &[("path", &file.to_string_lossy())]);
    changes.git.window.run_until_parked();
    let old = TextFile { text: "class Old { }\n".to_owned(), encoding: TextEncoding::Utf8, line_ending: None };
    changes.git.shell.reader.answer_committed_version(COMMIT, "Cart.cs", CommittedVersion::Text { file: old, size: 14, date: None });

    // Act
    let outcome = changes.run("comparison.read-again", &[]);

    // Assert
    changes.git.window.run_until_parked();
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shown_comparison(&changes).map(|(_, text)| text).as_deref(), Some("class Old { }\n"));
}

/// Covers GITLINK-027 and COMPARE-051: a comparison that shows no text takes the version of a later commit, whether that is a text or not.
#[test]
fn comparison_when_it_shows_no_text_should_take_the_version_of_another_commit() {
    // Arrange
    const LATER: &str = "e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0c1d2e3f4";
    let folder = tempfile::tempdir().expect("a folder can be created");
    let picture = |size: u64| CommittedVersion::NotText { reason: TextError::InvalidUtf8 { offset: ByteOffset::new(0) }, size, date: None };
    let (mut changes, file) = window_on_disk(folder.path(), "Cart.cs", picture(10)).expect("the window opens");
    changes.git.shell.reader.answer_committed_version(LATER, "Cart.cs", picture(20));
    changes.run(COMPARE, &[("path", &file.to_string_lossy())]);
    changes.git.window.run_until_parked();

    // Act
    changes.git.shell.refresh();
    let later = reading_on_disk(folder.path(), "Cart.cs", LATER);
    changes.git.shell.answer_next(RepositoryReading::Ready(Box::new(later))).expect("the read is wanted");
    changes.git.window.run_until_parked();

    // Assert
    assert_eq!(comparison_state(&changes)["left"]["withoutText"]["size"], json!(20));
    assert!(shown_names(&changes).is_some_and(|[left, _]| left.contains("e5f6a7b")), "{:?}", shown_names(&changes));
}
