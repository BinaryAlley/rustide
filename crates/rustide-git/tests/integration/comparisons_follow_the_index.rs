//! Integration tests for what an open comparison does when one of its versions is another one now, after staging and after a commit (COMPARE-051).

use std::{fs, path::Path};

use rustide_commands::CommandOutcome;
use rustide_editor_view::register_text_editor;
use rustide_git::{
    ChangeKind, ChangeSection, ChangedFile, CommittedVersion, IndexStage, RepositoryReading,
    fixtures::{RepositorySnapshotOverrides, TestRepository},
};
use rustide_testkit::Override;
use rustide_user_interface::active_document;
use serde_json::json;

use crate::{
    changes_window::{ChangesWindow, modified, snapshot_of, staged},
    compare_staged::shown,
    git_shell::{changed, work_path},
    repository_window::RepositoryWindow,
};

/// The command.
const COMPARE: &str = "git.compare-with-unmodified";

/// The last commit at first.
const FIRST: &str = "a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0";

/// A later commit.
const LATER: &str = "e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0c1d2e3f4";

/// The file.
const FILE: &str = "src/Cart.cs";

/// Returns what Git reads when `commit` is the last one and `files` are changed.
fn reading(commit: &str, files: Vec<ChangedFile>) -> RepositoryReading {
    let overrides = RepositorySnapshotOverrides {
        commit: Override::Fixed(Some(commit.to_owned())),
        files: Override::Fixed(files),
        ..RepositorySnapshotOverrides::default()
    };
    RepositoryReading::Ready(Box::new(snapshot_of(overrides)))
}

/// Opens the window with [`FILE`] staged and changed again, with a text for the first commit and for the staged version, and compares it from `section`.
///
/// # Errors
///
/// Returns why that could not be set up.
fn window_comparing(section: &str) -> Result<ChangesWindow, String> {
    let RepositoryReading::Ready(snapshot) = reading(FIRST, vec![staged(FILE), modified(FILE)]) else { return Err("there is no repository".to_owned()) };
    let mut changes = ChangesWindow::with_snapshot(&snapshot)?;
    changes.git.shell.reader.answer_committed_file(FIRST, FILE, Some("committed\n"));
    stage(&changes, "staged\n");
    let outcome = changes.run(COMPARE, &[("path", &work_path(FILE).to_string_lossy()), ("section", section)]);
    changes.git.window.run_until_parked();
    if outcome == CommandOutcome::Completed { Ok(changes) } else { Err(format!("{outcome:?}")) }
}

/// Lets the index have `text`.
fn stage(changes: &ChangesWindow, text: &str) {
    changes.git.shell.reader.answer_committed_file(IndexStage::Staged.name(), FILE, Some(text));
}

/// Reads the repository again, which is as `now` says.
fn read_again(changes: &mut ChangesWindow, now: RepositoryReading) {
    changes.git.shell.refresh();
    let answered = changes.git.shell.answer_next(now);
    changes.git.window.run_until_parked();
    assert_eq!(answered, Ok(()));
}

/// Returns how many tabs are open.
fn tab_count(changes: &ChangesWindow) -> usize {
    changes.git.shell.context.read(|app| changes.git.shell.documents.read(app).documents().len())
}

/// Covers COMPARE-051: after the file was staged again, the staged version is read again on the side where it is, in the same tab, even when the list of
/// changed files is the same as before.
#[test]
fn comparison_when_the_file_is_staged_again_should_show_the_new_staged_version() {
    for (section, side) in [("staged", 1), ("changes", 0)] {
        // Arrange
        let mut changes = window_comparing(section).expect("the comparison opens");
        stage(&changes, "staged again\n");

        // Act
        read_again(&mut changes, reading(FIRST, vec![staged(FILE), modified(FILE)]));

        // Assert
        let (names, texts) = shown(&changes).expect("a comparison is shown");
        assert_eq!(texts[side], "staged again\n", "section: {section}");
        assert_eq!(names[side], "Cart.cs (Index)", "section: {section}");
        assert_eq!(tab_count(&changes), 1, "section: {section}");
    }
}

/// Covers COMPARE-051: after a commit the left side is that commit, by name and text. It stays the comparison of the staged version.
#[test]
fn comparison_when_the_staged_file_is_committed_should_show_the_new_commit_at_the_left() {
    // Arrange
    let mut changes = window_comparing("staged").expect("the comparison opens");
    changes.git.shell.reader.answer_committed_file(LATER, FILE, Some("staged\n"));

    // Act
    read_again(&mut changes, reading(LATER, Vec::new()));

    // Assert
    let expected = (["Cart.cs (e5f6a7b8)", "Cart.cs (Index)"], ["staged\n", "staged\n"]);
    assert_eq!(shown(&changes), Some((expected.0.map(str::to_owned), expected.1.map(str::to_owned))));
    assert_eq!(tab_count(&changes), 1);
}

/// Covers COMPARE-051 and COMPARE-064: a staged version that is not there any more, as after a new file was unstaged, is empty.
#[test]
fn comparison_when_nothing_is_staged_any_more_should_show_that_the_version_does_not_exist() {
    // Arrange
    let mut changes = window_comparing("staged").expect("the comparison opens");
    changes.git.shell.reader.answer_committed_file(IndexStage::Staged.name(), FILE, None);

    // Act
    read_again(&mut changes, reading(FIRST, vec![modified(FILE)]));

    // Assert
    let (names, texts) = shown(&changes).expect("a comparison is shown");
    assert_eq!((names[1].as_str(), texts[1].as_str()), ("Cart.cs (Does not exist)", ""));
}

/// Covers COMPARE-051 and GITLINK-027: beside the file, a staged version without a text does not take the place of a text, and the message bar says so once.
#[test]
fn comparison_when_the_staged_version_has_no_text_any_more_should_keep_the_one_it_shows() {
    // Arrange
    let mut changes = window_comparing("changes").expect("the comparison opens");
    let version = CommittedVersion::TooLarge { size: Some(98_765_432), date: None };
    changes.git.shell.reader.answer_committed_version(IndexStage::Staged.name(), FILE, version);

    // Act
    read_again(&mut changes, reading(FIRST, vec![staged(FILE), modified(FILE)]));

    // Assert
    assert_eq!(shown(&changes).map(|(_, [left, _])| left).as_deref(), Some("staged\n"));
    assert!(changes.bar_text().contains("staged version"), "message bar: {}", changes.bar_text());
}

/// Covers COMPARE-051 and COMPARE-071: a comparison from the section Changes has the staged version at its left as soon as there is one, and the last commit
/// again when there is none any more, in one tab. One that was opened without a section stays that with the last commit.
#[test]
fn comparison_when_something_is_staged_or_nothing_any_more_should_show_what_is_not_staged_yet() {
    for (section, expected) in [(Some("changes"), ["committed\n", "staged\n", "committed\n"]), (None, ["committed\n"; 3])] {
        // Arrange
        let RepositoryReading::Ready(snapshot) = reading(FIRST, vec![modified(FILE)]) else { continue };
        let mut changes = ChangesWindow::with_snapshot(&snapshot).expect("the window opens");
        changes.git.shell.reader.answer_committed_file(FIRST, FILE, Some("committed\n"));
        let path = work_path(FILE).to_string_lossy().into_owned();
        let arguments: Vec<(&str, &str)> = [("path", path.as_str())].into_iter().chain(section.map(|name| ("section", name))).collect();
        changes.run(COMPARE, &arguments);
        changes.git.window.run_until_parked();
        let left = |known: &ChangesWindow| shown(known).map_or_default(|([name, _], [text, _])| (name, text));
        let at_first = left(&changes);

        // Act
        stage(&changes, "staged\n");
        read_again(&mut changes, reading(FIRST, vec![staged(FILE), modified(FILE)]));
        let while_staged = left(&changes);
        changes.git.shell.reader.answer_committed_file(IndexStage::Staged.name(), FILE, None);
        read_again(&mut changes, reading(FIRST, vec![modified(FILE)]));
        let after = left(&changes);

        // Assert
        assert_eq!([&at_first.1, &while_staged.1, &after.1], expected, "section: {section:?}");
        let is_index = [&at_first, &while_staged, &after].map(|(name, _)| name == "Cart.cs (Index)");
        assert_eq!(is_index, [section.is_some(); 3], "COMPARE-012, section: {section:?}, {at_first:?}, {while_staged:?}");
        assert_eq!((after, tab_count(&changes)), (at_first, 1), "section: {section:?}");
    }
}

/// Covers COMPARE-051: after a commit of the staged part, a comparison from the section Changes has the new last commit at its left.
#[test]
fn comparison_when_the_staged_part_is_committed_should_compare_the_rest_with_the_new_commit() {
    // Arrange
    let mut changes = window_comparing("changes").expect("the comparison opens");
    changes.git.shell.reader.answer_committed_file(LATER, FILE, Some("staged\n"));

    // Act
    read_again(&mut changes, reading(LATER, vec![modified(FILE)]));

    // Assert
    let (names, texts) = shown(&changes).expect("a comparison is shown");
    assert_eq!((names[0].as_str(), texts[0].as_str()), ("Cart.cs (Index)", "staged\n"));
}

/// Covers COMPARE-051: a reading after which both versions are the same reads no text, and a closed comparison is not followed.
#[test]
fn comparison_when_its_versions_are_the_same_or_it_is_closed_should_read_nothing() {
    // Arrange
    let mut changes = window_comparing("staged").expect("the comparison opens");
    let count = |known: &ChangesWindow| known.git.shell.reader.committed_file_reads().len();
    let before = count(&changes);

    // Act
    read_again(&mut changes, reading(FIRST, vec![staged(FILE)]));
    let after_the_same = count(&changes);
    changes.run("file.close", &[]);
    changes.git.window.run_until_parked();
    let is_closed = tab_count(&changes) == 0;
    stage(&changes, "staged again\n");
    read_again(&mut changes, reading(FIRST, vec![staged(FILE), modified(FILE)]));

    // Assert
    assert!(before > 0, "the comparison read its versions");
    assert_eq!(after_the_same, before);
    assert!(is_closed, "the tab is closed");
    assert_eq!(count(&changes), before);
}

/// Covers COMPARE-062: a file without a text that has no tab of its own is looked at again when an operation in the working folder brought another one there.
#[test]
fn comparison_when_an_operation_replaces_the_file_without_text_should_tell_that_the_versions_are_the_same() {
    // Arrange
    let picture = "Cart.png";
    let (committed, changed) = (b"\x89PNG\0one", b"\x89PNG\0another");
    let repository = TestRepository::new().expect("git works");
    fs::write(repository.path(picture), committed).expect("the file can be written");
    repository.git(["add", "--all"]).expect("git works");
    repository.git(["commit", "--quiet", "--message", "start"]).expect("git works");
    let head = repository.git(["rev-parse", "HEAD"]).expect("git works");
    fs::write(repository.path(picture), changed).expect("the file can be written");
    let mut window = RepositoryWindow::open_changes_only(repository).expect("the window opens");
    window.git.shell.context.update(register_text_editor).expect("the editor can be registered");
    let path = window.repo.path(picture).to_string_lossy().into_owned();
    window.run(COMPARE, &[("path", &path), ("section", "changes")]);
    let before = window.wait_state("comparison.active", |state| state["message"] == json!("The versions differ."));

    // Act
    window.run("git.reset-branch", &[("commit", &head), ("mode", "delete-changes")]);
    window.wait_question("git.reset-delete-changes");
    window.answer("reset");
    let after = window.wait_state("comparison.active", |state| state["message"] == json!("The versions are the same."));

    // Assert
    assert_eq!(before["message"], json!("The versions differ."), "{before}");
    assert_eq!(after["message"], json!("The versions are the same."), "{after}");
    assert_eq!(after["right"]["withoutText"]["size"], json!(committed.len()), "{after}");
}

/// Covers COMPARE-051 and COMPARE-064: when a deleted file is there again, its comparison shows it in the same place among the tabs, pinned as before.
#[test]
fn comparison_when_the_deleted_file_is_there_again_should_show_it_in_the_place_of_the_tab() {
    for section in [Some("changes"), None] {
        // Arrange
        let deleted = changed(FILE, ChangeSection::Changes, ChangeKind::Deleted);
        let RepositoryReading::Ready(snapshot) = reading(FIRST, vec![deleted, modified("src/Other.cs")]) else { panic!("there is a repository") };
        let mut changes = ChangesWindow::with_snapshot(&snapshot).expect("the window opens");
        changes.git.shell.context.update(register_text_editor).expect("the editor can be registered");
        for name in [FILE, "src/Other.cs"] {
            changes.git.shell.reader.answer_committed_file(FIRST, name, Some("committed\n"));
        }
        let (path, other) = (work_path(FILE), work_path("src/Other.cs"));
        let named = [Some(("path", path.to_str().expect("a plain path"))), section.map(|name| ("section", name))];
        let arguments: Vec<(&str, &str)> = named.into_iter().flatten().collect();
        changes.run(COMPARE, &arguments);
        changes.git.window.run_until_parked();
        let documents = changes.git.shell.documents.clone();
        changes.git.shell.context.update(|app| {
            let before = active_document(app).map_or_default(|entry| entry.path().to_path_buf());
            documents.update(app, |well, context| well.toggle_pinned(&before, context)).expect("the tab is open");
        });
        changes.run(COMPARE, &[("path", &other.to_string_lossy())]);
        changes.git.window.run_until_parked();

        // Act
        read_again(&mut changes, reading(FIRST, vec![modified(FILE), modified("src/Other.cs")]));

        // Assert
        let tabs: Vec<(String, bool)> = changes.git.shell.context.read(|app| {
            let well = documents.read(app);
            well.documents().iter().map(|entry| (entry.path().to_string_lossy().into_owned(), well.is_pinned(entry.path()))).collect()
        });
        assert_eq!(tabs.iter().map(|(_, is_pinned)| *is_pinned).collect::<Vec<_>>(), [true, false], "{section:?}: {tabs:?}");
        assert!(tabs[0].0.ends_with("Cart.cs") && !tabs[0].0.contains(":deleted:"), "{section:?}: {tabs:?}");
        changes.git.shell.context.update(|app| documents.update(app, |well, context| well.activate(Path::new(&tabs[0].0), context)).expect("the tab is open"));
        changes.git.window.run_until_parked();
        let (titles, _) = shown(&changes).expect("a comparison is shown");
        let left = if section.is_some() { "Cart.cs (Index)" } else { "Cart.cs (a1b2c3d4)" };
        assert_eq!(titles, [left, "Cart.cs (Working tree)"], "{section:?}");
    }
}

/// Covers COMPARE-051 and COMPARE-064: a deleted file stays one that does not exist when its deletion is staged.
#[test]
fn comparison_when_the_deletion_is_staged_should_go_on_showing_that_the_file_does_not_exist() {
    // Arrange
    let deleted_in = |section: ChangeSection| changed(FILE, section, ChangeKind::Deleted);
    let RepositoryReading::Ready(snapshot) = reading(FIRST, vec![deleted_in(ChangeSection::Changes)]) else { panic!("there is a repository") };
    let mut changes = ChangesWindow::with_snapshot(&snapshot).expect("the window opens");
    changes.git.shell.reader.answer_committed_file(FIRST, FILE, Some("committed\n"));
    changes.run(COMPARE, &[("path", &work_path(FILE).to_string_lossy()), ("section", "changes")]);
    changes.git.window.run_until_parked();

    // Act
    read_again(&mut changes, reading(FIRST, vec![deleted_in(ChangeSection::Staged)]));

    // Assert
    let (names, _) = shown(&changes).expect("a comparison is shown");
    assert_eq!(names[1], "Cart.cs (Does not exist)");
    assert_eq!(tab_count(&changes), 1);
}
