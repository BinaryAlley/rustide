//! Integration tests for Compare with Unmodified (GITLINK-010, GITLINK-012, GITCHANGES-054, COMPARE-070).

use std::path::{Path, PathBuf};

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome, MenuItem};
use rustide_editor_view::{ComparisonDocument, EDITOR_GIT_ROWS};
use rustide_git::OPEN_FILE_AS_DEFAULT_ACTION;
use rustide_text::ComparedSide;
use rustide_user_interface::{CommandDispatcher, SettingsRegistry, menu_group_rows};
use serde_json::json;

use crate::{
    changes_window::{ChangesWindow, row_selector, sample_files},
    git_shell::work_path,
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

/// Covers COMPARE-070 for agents: the command refuses them and reads nothing.
#[test]
fn compare_with_unmodified_when_an_agent_asks_should_refuse() {
    // Arrange
    let changes = window_with_committed(Some("class Cart { }\n")).expect("the window opens");
    let reads = changes.git.shell.reader.committed_file_reads().len();
    let arguments = CommandArguments::default().with("path", work_path("src/Cart.cs").to_string_lossy());

    // Act
    let outcome = changes.git.shell.context.update(|app| {
        CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| CommandDispatcher::run(CommandId::new(COMPARE), &arguments, agent_app))
    });
    changes.git.shell.context.run_until_parked();

    // Assert
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("not available to agents yet")), "{outcome:?}");
    assert_eq!(changes.git.shell.reader.committed_file_reads().len(), reads);
    assert_eq!(shown_comparison(&changes), None);
}
