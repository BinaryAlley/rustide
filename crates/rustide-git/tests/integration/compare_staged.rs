//! Integration tests for the comparisons of staged and unstaged changes (COMPARE-071, GITLINK-011).

use rustide_commands::CommandOutcome;
use rustide_editor_view::{ComparisonDocument, register_text_editor};
use rustide_git::{ChangeKind, ChangeSection, ChangedFile, IndexStage, RepositoryPath};
use rustide_text::ComparedSide;
use rustide_user_interface::StateRegistry;
use serde_json::{Value, json};

use crate::{
    agent_folders::{OUTSIDE_REFUSAL, path_in_repository, run_as_agent, window_above_the_solution},
    changes_window::{ChangesWindow, in_conflict, modified, row_selector, staged},
    git_shell::{GitShell, changed, work_path},
    repository_window::{RepositoryWindow, example_repository},
};

/// The command.
const COMPARE: &str = "git.compare-with-unmodified";

/// The text of the last commit.
const COMMITTED: &str = "class Cart { }\n";

/// The staged text.
const STAGED: &str = "class Cart { int count; }\n";

/// What a comparison shows: the names above both texts, and the texts.
pub(crate) type Shown = ([String; 2], [String; 2]);

/// Returns what the comparison in the active tab shows, if there is one.
pub(crate) fn shown(changes: &ChangesWindow) -> Option<Shown> {
    changes.git.shell.context.read(|app| {
        let comparison = changes.git.shell.documents.read(app).active()?.view().clone().downcast::<ComparisonDocument>().ok()?;
        let view = comparison.read(app);
        let text = |side| view.editor(side).read(app).model().map_or_default(|model| model.snapshot().to_text());
        let sides = [ComparedSide::Left, ComparedSide::Right];
        Some((sides.map(|side| view.name(side).to_string()), sides.map(text)))
    })
}

/// Shows the comparison in the active tab in one editor for both texts, and returns the line above it (COMPARE-012) and what the state calls its versions.
pub(crate) fn line_above_one_editor(shell: &mut GitShell) -> Option<(String, [Value; 2])> {
    shell.run("comparison.set-view-mode", &[("mode", "inline")]);
    shell.context.run_until_parked();
    shell.context.read(|app| {
        let comparison = shell.documents.read(app).active()?.view().clone().downcast::<ComparisonDocument>().ok()?;
        let state = StateRegistry::read(app, "comparison.active")?;
        let line = comparison.read(app).name_above(ComparedSide::Right, app).to_string();
        Some((line, ["/left/version", "/right/version"].map(|place| state.pointer(place).cloned().unwrap_or_default())))
    })
}

/// Returns the short id of the last commit of the repository in `changes`.
pub(crate) fn last_commit(changes: &ChangesWindow) -> String {
    changes.git.shell.repository().get("commit").and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Returns `path` in the solution's folder, as a command takes it.
fn named(path: &str) -> String {
    work_path(path).to_string_lossy().into_owned()
}

/// Opens the window with `files`. The last commit has [`COMMITTED`] and the index has [`STAGED`] as the text of `src/Cart.cs`.
///
/// # Errors
///
/// Returns why the window could not be opened.
fn window_with(files: Vec<ChangedFile>) -> Result<ChangesWindow, String> {
    let changes = ChangesWindow::with_files(files)?;
    changes.git.shell.context.update(register_text_editor).map_err(|error| error.to_string())?;
    let reader = &changes.git.shell.reader;
    reader.answer_committed_file(&last_commit(&changes), "src/Cart.cs", Some(COMMITTED));
    reader.answer_committed_file(IndexStage::Staged.name(), "src/Cart.cs", Some(STAGED));
    Ok(changes)
}

/// Runs the comparison of `path` from the section called `section`.
fn compare(changes: &mut ChangesWindow, path: &str, section: &str) -> CommandOutcome {
    let outcome = changes.run(COMPARE, &[("path", &named(path)), ("section", section)]);
    changes.git.window.run_until_parked();
    outcome
}

/// Covers COMPARE-071 and COMPARE-012: a staged file compares the last commit with the staged version, and neither can be edited.
#[test]
fn compare_with_unmodified_when_the_file_is_staged_should_compare_the_commit_with_the_staged_version() {
    // Arrange
    let mut changes = window_with(vec![staged("src/Cart.cs")]).expect("the window opens");

    // Act
    let outcome = compare(&mut changes, "src/Cart.cs", "staged");

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let (names, texts) = shown(&changes).expect("a comparison is shown");
    assert_eq!(texts, [COMMITTED, STAGED]);
    assert_eq!(names[1], "Cart.cs (Index)");
    assert!(last_commit(&changes).starts_with(names[0].trim_start_matches("Cart.cs (").trim_end_matches(')')), "{names:?}");
    let state = changes.git.shell.context.read(|app| StateRegistry::read(app, "comparison.active")).unwrap_or_default();
    assert_eq!((&state["left"]["canEdit"], &state["right"]["canEdit"]), (&json!(false), &json!(false)), "{state}");
}

/// Covers COMPARE-071: a file that was changed again after staging compares the staged version with the file. Without a section it is the last commit's.
#[test]
fn compare_with_unmodified_when_the_file_was_changed_after_staging_should_compare_with_the_staged_version() {
    for (section, expected_text, expected_name) in [(Some("changes"), STAGED, Some("Cart.cs (Index)")), (None, COMMITTED, None)] {
        // Arrange
        let mut changes = window_with(vec![staged("src/Cart.cs"), modified("src/Cart.cs")]).expect("the window opens");

        // Act
        match section {
            Some(section) => compare(&mut changes, "src/Cart.cs", section),
            None => changes.run(COMPARE, &[("path", &named("src/Cart.cs"))]),
        };
        changes.git.window.run_until_parked();

        // Assert
        let (names, texts) = shown(&changes).expect("a comparison is shown");
        assert_eq!(texts[0], expected_text, "section: {section:?}");
        assert!(expected_name.is_none_or(|name| names[0] == name), "section: {section:?}, {names:?}");
        assert_eq!(names[1], "Cart.cs (Working tree)", "section: {section:?}");
    }
}

/// Covers COMPARE-012 and COMPARE-101: with one editor for both, the line above always names both versions. The state calls the
/// versions by names of its own.
#[test]
fn compare_with_unmodified_when_shown_in_one_editor_should_name_both_versions() {
    let cases = [
        (Some("changes"), "Cart.cs (Index) \u{2192} Cart.cs (Working tree)", Some("staged"), "workingTree"),
        (Some("staged"), "Cart.cs (COMMIT) \u{2192} Cart.cs (Index)", None, "staged"),
        (None, "Cart.cs (COMMIT) \u{2192} Cart.cs (Working tree)", None, "workingTree"),
    ];
    for (section, expected, left, right) in cases {
        // Arrange
        let repository = example_repository();
        repository.write("src/Cart.cs", "cart\nstaged\n").expect("the file can be written");
        repository.git(["add", "--all"]).expect("git works");
        repository.write("src/Cart.cs", "cart\nstaged\nchanged\n").expect("the file can be written");
        let commit = repository.git(["rev-parse", "HEAD"]).expect("the head");
        let mut window = RepositoryWindow::open(repository).expect("the window opens");
        window.git.shell.context.update(register_text_editor).expect("the editor registers once");
        let path = window.repo.path("src/Cart.cs").to_string_lossy().into_owned();
        let arguments: Vec<(&str, &str)> = [("path", path.as_str())].into_iter().chain(section.map(|name| ("section", name))).collect();

        // Act
        window.run(COMPARE, &arguments);

        // Assert
        window.wait_state("comparison.active", |state| state["differenceCount"].is_number());
        let (line, versions) = line_above_one_editor(&mut window.git.shell).expect("a comparison is shown");
        assert_eq!(line, expected.replace("COMMIT", commit.get(..8).unwrap_or_default()), "section: {section:?}");
        assert_eq!(versions, [json!(left.or_else(|| commit.get(..8))), json!(right)], "section: {section:?}");
    }
}

/// Covers COMPARE-012 and COMPARE-101: when nothing of the file is staged, "(Index)" stands above the text of the last commit, and the state names that commit.
#[test]
fn compare_with_unmodified_when_nothing_is_staged_should_name_the_commit_in_the_state() {
    // Arrange
    let repository = example_repository();
    repository.write("src/Cart.cs", "cart\nchanged\n").expect("the file can be written");
    let commit = repository.git(["rev-parse", "HEAD"]).expect("the head");
    let mut window = RepositoryWindow::open(repository).expect("the window opens");
    window.git.shell.context.update(register_text_editor).expect("the editor registers once");
    let path = window.repo.path("src/Cart.cs").to_string_lossy().into_owned();

    // Act
    window.run(COMPARE, &[("path", &path), ("section", "changes")]);

    // Assert
    window.wait_state("comparison.active", |state| state["differenceCount"].is_number());
    let (line, versions) = line_above_one_editor(&mut window.git.shell).expect("a comparison is shown");
    assert_eq!(line, "Cart.cs (Index) \u{2192} Cart.cs (Working tree)");
    assert_eq!(versions, [json!(commit.get(..8)), json!("workingTree")]);
}
/// Covers COMPARE-071 and GITLINK-011: a file in Changes of which nothing is staged is compared with the last commit.
#[test]
fn compare_with_unmodified_when_nothing_of_the_file_is_staged_should_compare_with_the_last_commit() {
    // Arrange
    let mut changes = window_with(vec![modified("src/Cart.cs")]).expect("the window opens");

    // Act
    compare(&mut changes, "src/Cart.cs", "changes");

    // Assert
    assert_eq!(shown(&changes).map(|(_, [left, _])| left).as_deref(), Some(COMMITTED));
}

/// Covers COMPARE-064 and COMPARE-071: a staged new file has nothing at its left, and a staged deletion nothing at its right.
#[test]
fn compare_with_unmodified_when_one_version_does_not_exist_should_show_nothing_there() {
    let added = changed("src/New.cs", ChangeSection::Staged, ChangeKind::Added);
    let deleted = changed("src/Old.cs", ChangeSection::Staged, ChangeKind::Deleted);
    for (file, name, is_new) in [(added, "New.cs", true), (deleted, "Old.cs", false)] {
        // Arrange
        let path = format!("src/{name}");
        let mut changes = window_with(vec![file]).expect("the window opens");
        let revision = if is_new { IndexStage::Staged.name().to_owned() } else { last_commit(&changes) };
        changes.git.shell.reader.answer_committed_file(&revision, &path, Some("text\n"));

        // Act
        compare(&mut changes, &path, "staged");

        // Assert
        let (names, texts) = shown(&changes).expect("a comparison is shown");
        let (missing, there) = if is_new { (0, 1) } else { (1, 0) };
        assert_eq!(names[missing], format!("{name} (Does not exist)"));
        assert_eq!((texts[missing].as_str(), texts[there].as_str()), ("", "text\n"), "case: {name}");
    }
}

/// Covers COMPARE-012 and COMPARE-071: a staged rename has the old name at the left.
#[test]
fn compare_with_unmodified_when_the_staged_file_was_renamed_should_read_the_earlier_path() {
    // Arrange
    let old_path = Some(RepositoryPath::from_bytes(b"src/Basket.cs".to_vec()));
    let renamed = ChangedFile { old_path, ..changed("src/Cart.cs", ChangeSection::Staged, ChangeKind::Renamed) };
    let mut changes = window_with(vec![renamed]).expect("the window opens");
    changes.git.shell.reader.answer_committed_file(&last_commit(&changes), "src/Basket.cs", Some("class Basket { }\n"));

    // Act
    compare(&mut changes, "src/Cart.cs", "staged");

    // Assert
    let (names, texts) = shown(&changes).expect("a comparison is shown");
    assert!(names[0].starts_with("Basket.cs ("), "{names:?}");
    assert_eq!(texts, ["class Basket { }\n", STAGED]);
}

/// Covers COMPARE-013 and COMPARE-071: the comparison of the staged version and that of the file are two tabs, and each is found again.
#[test]
fn compare_with_unmodified_when_run_from_both_sections_again_should_go_to_the_tabs_that_are_there() {
    // Arrange
    let mut changes = window_with(vec![staged("src/Cart.cs"), modified("src/Cart.cs")]).expect("the window opens");
    let paths = |shown: &ChangesWindow| {
        shown.git.shell.context.read(|app| shown.git.shell.documents.read(app).active().map(|entry| entry.path().to_path_buf())).unwrap_or_default()
    };

    // Act
    compare(&mut changes, "src/Cart.cs", "staged");
    let of_staged = paths(&changes);
    compare(&mut changes, "src/Cart.cs", "staged");
    let again = paths(&changes);
    compare(&mut changes, "src/Cart.cs", "changes");
    let of_file = paths(&changes);

    // Assert
    assert_eq!(of_staged, again);
    assert_ne!(of_staged, of_file);
}

/// Covers COMPARE-071 and COMPARE-100: a section that does not compare in this way is refused with a message, and nothing opens.
#[test]
fn compare_with_unmodified_when_the_section_does_not_have_the_file_should_say_so() {
    for (section, said) in [("staged", "staged"), ("unmerged", "conflict"), ("somewhere", "somewhere")] {
        // Arrange
        let mut changes = window_with(vec![modified("src/Cart.cs"), in_conflict("src/Clash.cs")]).expect("the window opens");

        // Act
        let outcome = compare(&mut changes, "src/Cart.cs", section);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains(said)), "section: {section}, {outcome:?}");
        assert_eq!(shown(&changes), None, "section: {section}");
    }
}

/// Covers COMPARE-071 and GITCHANGES-054: a double click compares the versions of the section that the row is in.
#[test]
fn double_click_when_the_file_is_in_both_sections_should_compare_the_versions_of_that_section() {
    for (section, expected) in [("staged", [COMMITTED, STAGED].map(str::to_owned)), ("changes", [STAGED.to_owned(), String::new()])] {
        // Arrange
        let mut changes = window_with(vec![staged("src/Cart.cs"), modified("src/Cart.cs")]).expect("the window opens");
        let row = changes.index_of(section, "Cart.cs").expect("the row is there");

        // Act
        changes.double_click(row_selector(section, row));
        changes.git.window.run_until_parked();

        // Assert
        let (_, texts) = shown(&changes).expect("a comparison is shown");
        assert_eq!(texts[0], expected[0], "section: {section}");
        assert_eq!(section == "staged", texts[1] == expected[1] && !texts[1].is_empty(), "section: {section}, {texts:?}");
    }
}

/// Covers COMPARE-071 and GITCHANGES-083: the row of the context menu compares the versions of its section.
#[test]
fn context_menu_when_the_file_is_staged_should_compare_the_staged_version() {
    // Arrange
    let mut changes = window_with(vec![staged("src/Cart.cs"), modified("src/Cart.cs")]).expect("the window opens");
    let row = changes.index_of("staged", "Cart.cs").expect("the row is there");

    // Act
    changes.right_click(row_selector("staged", row));
    let is_chosen = changes.choose_in_context_menu("Compare with Unmodified...");
    changes.git.window.run_until_parked();

    // Assert
    assert!(is_chosen, "the menu has the row");
    assert_eq!(shown(&changes).map(|(_, texts)| texts), Some([COMMITTED, STAGED].map(str::to_owned)));
}

/// Covers COMPARE-071, COMPARE-104 and COMPARE-105: an agent compares staged files in its folders. One outside, or one that was outside in the last commit, is
/// refused with the sentence of the closed place, and nothing of it is read.
#[test]
fn compare_with_unmodified_when_an_agent_compares_a_staged_file_should_stay_in_its_folders() {
    let from = |old: &str, path: &str| ChangedFile {
        old_path: Some(RepositoryPath::from_bytes(old.as_bytes().to_vec())),
        ..changed(path, ChangeSection::Staged, ChangeKind::Renamed)
    };
    let cases = [
        ("inside", staged("Shop/inside.txt"), "Shop/inside.txt", true),
        ("outside", staged("Other/outside.txt"), "Other/outside.txt", false),
        ("moved in", from("Other/secret.txt", "Shop/moved-in.txt"), "Shop/moved-in.txt", false),
    ];
    for (case, file, path, is_open) in cases {
        for section in ["staged", "changes"] {
            // Arrange
            let changes = window_above_the_solution(vec![file.clone()]);
            for revision in [last_commit(&changes), IndexStage::Staged.name().to_owned()] {
                for place in ["Shop/inside.txt", "Other/outside.txt", "Other/secret.txt", "Shop/moved-in.txt"] {
                    changes.git.shell.reader.answer_committed_file(&revision, place, Some(STAGED));
                }
            }
            // Only what is at the left counts: the staged version of a file that was moved in lies in the folder.
            let is_expected = is_open || (case == "moved in" && section == "changes");

            // Act
            let outcome = run_as_agent(&changes.git.shell, None, &[], COMPARE, &[("path", &path_in_repository(path)), ("section", section)]);

            // Assert
            if is_expected {
                assert_eq!(outcome, CommandOutcome::Completed, "case: {case}, {section}");
                assert!(shown(&changes).is_some(), "case: {case}, {section}");
            } else {
                assert_eq!(outcome, CommandOutcome::Failed { message: OUTSIDE_REFUSAL.to_owned() }, "case: {case}, {section}");
                assert_eq!(changes.git.shell.reader.committed_file_reads().len(), 0, "case: {case}, {section}");
                assert_eq!(shown(&changes), None, "case: {case}, {section}");
            }
        }
    }
}
