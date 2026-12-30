//! Integration tests for Show All Files: the rows of what a project does not include, and the button (specs/solution-explorer/toolbar.md, SETOOL-023 to
//! SETOOL-028).

use std::fs;

use rustide_commands::CommandOutcome;
use rustide_platform::FolderWatchEvent;
use rustide_user_interface::{SolutionState, fixtures::expect_other_threads};
use rustide_workspace::RememberedShownFiles;
use serde_json::{Value, json};

use crate::file_shell::FileShell;

/// The command of the button.
pub(crate) const SHOW_ALL_FILES: &str = "solution-explorer.show-all-files";

/// The command that expands a row.
const EXPAND_NODE: &str = "solution-explorer.expand-node";

/// The command that selects a row.
const SELECT_NODE: &str = "solution-explorer.select-node";

/// The project that most tests show all files of.
const LIBRARY: &str = "Sample.Library";

/// Returns the shell with the project [`LIBRARY`] expanded and showing all files.
///
/// # Panics
///
/// Panics when the shell cannot be set up, which makes the test fail.
#[expect(clippy::expect_used, reason = "a shell that cannot be set up must fail the test")]
pub(crate) fn shell_showing_all() -> FileShell {
    let files = FileShell::new().expect("the shell can be set up");
    // The folder of the project is followed, which has a thread of the system.
    expect_other_threads(&files.shell.context);
    files.shell.run_on(EXPAND_NODE, LIBRARY);
    files.shell.run_on(SELECT_NODE, LIBRARY);
    files.shell.run(SHOW_ALL_FILES, &[]);
    files
}

/// Returns the texts of the rows, without what is in the solution folder or the other projects.
fn library_rows(files: &FileShell) -> Vec<String> {
    let rows = files.shell.rows();
    rows.into_iter().skip_while(|row| row.trim() != LIBRARY).take_while(|row| row.trim() != "Sample.Listing").collect()
}

/// Returns the field `name` of the row whose text is `text`.
fn field(files: &FileShell, text: &str, name: &str) -> Value {
    files.shell.row(text).and_then(|row| row.get(name).cloned()).unwrap_or_default()
}

/// Returns whether the button is drawn checked and can be pressed.
fn button(files: &FileShell) -> (Value, Value) {
    let toolbar = files.shell.state().get("toolbar").and_then(Value::as_array).cloned().unwrap_or_default();
    let shown = toolbar.into_iter().find(|entry| entry.get("command") == Some(&json!(SHOW_ALL_FILES))).unwrap_or_default();
    let value = |name: &str| shown.get(name).cloned().unwrap_or_default();
    (value("isChecked"), value("isEnabled"))
}

/// Covers SETOOL-024: folders and files that the project does not include stand among the others in the order of names, the project file is not among them, and
/// the other projects stay as they are.
#[test]
fn show_all_files_when_a_project_is_selected_should_show_what_it_does_not_include() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    expect_other_threads(&files.shell.context);
    fs::write(files.files.path("Sample.Standard/words.log"), "").expect("the file can be written");
    fs::create_dir_all(files.files.path("Sample.Library/obj")).expect("the folder can be made");
    files.shell.run_on(EXPAND_NODE, LIBRARY);
    files.shell.run_on(EXPAND_NODE, "Sample.Standard");
    files.shell.run_on(SELECT_NODE, "Models");

    // Act
    let outcome = files.shell.run(SHOW_ALL_FILES, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let rows: Vec<String> = library_rows(&files).iter().map(|row| row.trim().to_owned()).collect();
    assert_eq!(rows, [LIBRARY, "Dependencies", "bin", "Models", "Nothing", "obj", "Services"]);
    let excluded = ["bin", "Models", "obj"].map(|text| field(&files, text, "isExcluded"));
    assert_eq!(excluded, [json!(true), json!(false), json!(true)]);
    assert_eq!(["bin", "obj"].map(|text| field(&files, text, "expansion")), [json!("collapsed"), json!("none")], "an empty folder has no chevron");
    assert_eq!(files.shell.row("words.log"), None, "the other project does not show all files");
}

/// Covers SETOOL-024: a folder is read when it is opened, and not before.
#[test]
fn expand_node_when_a_folder_was_not_read_should_read_that_folder_alone() {
    // Arrange
    let files = shell_showing_all();
    let listed = |shown: &FileShell| {
        shown.shell.context.read(|app| {
            let session = shown.shell.solution.read(app).session();
            let mut names: Vec<String> = session
                .into_iter()
                .flat_map(|open| open.shown_disk().listed_folders())
                .map(|folder| folder.file_name().unwrap_or_default().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        })
    };
    let before = listed(&files);

    // Act
    let outcome = files.shell.run_on(EXPAND_NODE, "bin");

    // Assert
    assert_eq!(before, [LIBRARY]);
    assert_eq!((outcome, listed(&files)), (CommandOutcome::Completed, vec![LIBRARY.to_owned(), "bin".to_owned()]));
    assert_eq!(field(&files, "Debug", "isExcluded"), json!(true));
}

/// Covers SETOOL-024 and SETOOL-008: the button is checked for the project that shows all files and not for another one, and turns it off again.
#[test]
fn show_all_files_when_it_is_on_should_turn_it_off_for_that_project() {
    // Arrange
    let files = shell_showing_all();
    let on = button(&files);
    files.shell.run_on(SELECT_NODE, "Sample.Standard");
    let for_another = button(&files);
    files.shell.run_on(SELECT_NODE, LIBRARY);

    // Act
    let outcome = files.shell.run(SHOW_ALL_FILES, &[]);

    // Assert
    assert_eq!((on, for_another), ((json!(true), json!(true)), (json!(false), json!(true))));
    assert_eq!((outcome, button(&files).0, files.shell.row("bin")), (CommandOutcome::Completed, json!(false), None));
}

/// Covers SETOOL-023: with the solution selected there is no project to do it for.
#[test]
fn show_all_files_when_the_solution_is_selected_should_say_that_a_project_is_needed() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    let solution = files.shell.rows().first().cloned().unwrap_or_default();
    files.shell.run_on(SELECT_NODE, &solution);

    // Act
    let outcome = files.shell.run(SHOW_ALL_FILES, &[]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "outcome: {outcome:?}");
    assert_eq!(button(&files), (json!(false), json!(false)));
}

/// Covers SETOOL-025: the row above is selected when the selected one goes, also from inside a folder that goes with it.
#[test]
fn show_all_files_when_a_row_that_goes_is_selected_should_select_the_one_above() {
    for (opened, selected) in [(vec![], "bin"), (vec!["bin"], "Debug")] {
        // Arrange
        let files = shell_showing_all();
        for folder in &opened {
            files.shell.run_on(EXPAND_NODE, folder);
        }
        files.shell.run_on(SELECT_NODE, selected);

        // Act
        let outcome = files.shell.run(SHOW_ALL_FILES, &[]);

        // Assert
        assert_eq!((outcome, files.shell.selected().as_deref()), (CommandOutcome::Completed, Some("Dependencies")), "selected: {selected}");
    }
}

/// Covers SETOOL-024: what another program makes and deletes in an open folder shows, and a file that the project's patterns take joins it.
#[test]
fn follow_disk_event_when_files_come_and_go_should_show_them() {
    // Arrange
    let mut files = shell_showing_all();
    let paths = ["Sample.Library/notes.log", "Sample.Library/bin"].map(|name| files.files.path(name));
    fs::write(&paths[0], "").expect("the file can be written");
    fs::remove_dir_all(&paths[1]).expect("the folder can be deleted");

    // Act
    let event = FolderWatchEvent::Changed { paths: paths.to_vec() };
    files.shell.solution.update(&mut files.shell.context, |solution, context| solution.follow_disk_event(event, context));
    files.shell.context.run_until_parked();

    // Assert
    assert!(files.shell.row("notes.log").is_some());
    assert_eq!(files.shell.row("bin"), None);
}

/// Covers SETOOL-024 and FILEOP-012: a deleted file of the project does not come back as one that it does not include.
#[test]
fn follow_removed_files_when_a_file_of_the_project_is_gone_should_not_show_it() {
    // Arrange
    let mut files = shell_showing_all();
    files.shell.run_on(EXPAND_NODE, "Models");
    let before = field(&files, "Customer.cs", "isExcluded");
    let path = files.files.path("Sample.Library/Models/Customer.cs");
    fs::remove_file(&path).expect("the file can be deleted");

    // Act
    files.shell.solution.update(&mut files.shell.context, |solution, context| solution.follow_files([path].into(), context));
    files.shell.context.run_until_parked();

    // Assert
    assert_eq!((before, files.shell.row("Customer.cs")), (json!(false), None));
}

/// Covers SETOOL-026: the project is remembered, and forgotten when it is turned off.
#[test]
fn show_all_files_when_things_are_remembered_should_remember_the_project() {
    // Arrange
    let files = FileShell::loading(0).expect("the shell can be set up");
    expect_other_threads(&files.shell.context);
    let key_folder = files.files.path("Computer");
    files.shell.context.update(|app| SolutionState::start(app, Some(key_folder)));
    files.files.finish_everything();
    files.shell.context.run_until_parked();
    files.shell.run_on(SELECT_NODE, LIBRARY);
    let remembered = |shown: &FileShell| {
        shown.shell.context.read(|app| {
            let session = shown.shell.solution.read(app).session()?;
            Some(RememberedShownFiles::read(&SolutionState::folder(app)?, session.solution()).projects)
        })
    };

    // Act
    files.shell.run(SHOW_ALL_FILES, &[]);
    let while_on = remembered(&files);
    files.shell.run(SHOW_ALL_FILES, &[]);

    // Assert
    assert_eq!((while_on, remembered(&files)), (Some(vec![files.files.project_path(LIBRARY)]), Some(Vec::new())));
}

/// Covers SETOOL-027: an unloaded project has no such button and no such rows, and shows all its files again, as they are then, once it is loaded.
#[test]
fn unload_project_when_it_shows_all_files_should_show_them_again_after_it_is_loaded() {
    // Arrange
    let files = FileShell::loading(0).expect("the shell can be set up");
    expect_other_threads(&files.shell.context);
    files.files.read_solution();
    for project in [LIBRARY, "Sample.Listing", "Sample.Standard"] {
        files.files.evaluate_project(project);
    }
    files.shell.context.run_until_parked();
    files.shell.run_on(EXPAND_NODE, LIBRARY);
    files.shell.run_on(SELECT_NODE, LIBRARY);
    files.shell.run(SHOW_ALL_FILES, &[]);
    let node = files.key(LIBRARY);
    let before = field(&files, "bin", "isExcluded");

    // Act
    files.shell.run("solution-explorer.unload-project", &[("node", &node)]);
    let refused = files.shell.run(SHOW_ALL_FILES, &[("node", &node)]);
    let (unloaded_button, unloaded_row) = (button(&files), files.shell.row("bin"));
    // The patterns of the project leave this folder out, so it does not join the project (SETOOL-028).
    fs::create_dir_all(files.files.path("Sample.Library/obj")).expect("the folder can be made");
    // Without a language host it fails at once, and then the test plays what the host says.
    files.shell.run("solution-explorer.reload-project", &[("node", &node)]);
    files.files.evaluate_project(LIBRARY);
    files.shell.context.run_until_parked();
    files.shell.run(EXPAND_NODE, &[("node", &node)]);
    files.shell.run(SELECT_NODE, &[("node", &node)]);

    // Assert
    assert_eq!(before, json!(true));
    assert!(matches!(refused, CommandOutcome::Failed { .. }), "outcome: {refused:?}");
    assert_eq!((unloaded_button, unloaded_row), ((json!(false), json!(false)), None));
    assert_eq!(button(&files), (json!(true), json!(true)));
    assert_eq!(["bin", "obj"].map(|text| field(&files, text, "isExcluded")), [json!(true), json!(true)]);
}

/// Lets the solution hear of changes at `names`, as from the operating system.
fn report(files: &mut FileShell, names: &[&str]) {
    let paths = names.iter().map(|name| files.files.path(name)).collect();
    let event = FolderWatchEvent::Changed { paths };
    files.shell.solution.update(&mut files.shell.context, |solution, context| solution.follow_disk_event(event, context));
    files.shell.context.run_until_parked();
}

/// Covers SETOOL-028: a file that another program makes is in the project at once when a pattern takes it, and outside of it when none does.
#[test]
fn follow_disk_event_when_files_come_should_have_the_project_take_them() {
    // Arrange
    let mut files = shell_showing_all();
    for name in ["Later.cs", "bin/Later.log"] {
        fs::write(files.files.path(&format!("{LIBRARY}/{name}")), "").expect("the file can be written");
    }
    files.shell.run_on(EXPAND_NODE, "bin");

    // Act
    report(&mut files, &["Sample.Library/Later.cs", "Sample.Library/bin/Later.log"]);

    // Assert
    assert_eq!(["Later.cs", "Later.log"].map(|text| field(&files, text, "isExcluded")), [json!(false), json!(true)]);
}

/// Covers SETOOL-028: a folder that comes from elsewhere is in the project with everything that its patterns take, and gone with it when it goes.
#[test]
fn follow_disk_event_when_a_folder_comes_and_goes_should_follow_everything_in_it() {
    // Arrange
    let mut files = shell_showing_all();
    let (outside, inside) = (files.files.path("Data"), files.files.path("Sample.Library/Data"));
    fs::create_dir_all(outside.join("Old")).expect("the folder can be made");
    fs::create_dir_all(outside.join("obj")).expect("the folder can be made");
    for name in ["Cart.cs", "Old/Line.cs"] {
        fs::write(files.files.path(&format!("Data/{name}")), "").expect("the file can be written");
    }
    fs::rename(&outside, &inside).expect("the folder can be moved");

    // Act
    report(&mut files, &["Sample.Library/Data"]);
    for name in ["Data", "Old"] {
        files.shell.run_on(EXPAND_NODE, name);
    }
    let while_there = ["Data", "Cart.cs", "Old", "Line.cs"].map(|text| field(&files, text, "isExcluded"));
    fs::rename(&inside, &outside).expect("the folder can be moved");
    report(&mut files, &["Sample.Library/Data"]);

    // Assert
    assert_eq!(while_there, [json!(false), json!(false), json!(false), json!(false)]);
    assert_eq!(["Data", "Cart.cs", "Old", "Line.cs"].map(|text| files.shell.row(text)), [None, None, None, None]);
}
