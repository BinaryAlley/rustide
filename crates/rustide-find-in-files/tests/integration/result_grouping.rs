//! Integration tests for how the results are grouped (FINDFILES-032, FINDFILES-033, FINDFILES-072, FINDFILES-078).

use std::fs;

use rustide_commands::CommandOutcome;
use rustide_user_interface::SettingsRegistry;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    find_shell::{refusal, value_at},
    results_window::{results_of, searched, selected, three_lines, toolbar_control},
    window_shell::{GROUP_BY, SEARCH_RESULTS, WindowShell, button, choice_row, click},
};

/// Returns a solution in which the folder `App` has two files with the word `Total` and the folder `Models`, with a third one, between them.
fn folder_between_files() -> SolutionOnDisk {
    let mut files = SolutionOnDisk::new();
    let names = ["Shop/App/Cart.cs", "Shop/App/Models/Item.cs", "Shop/App/Zone.cs", "Shop/Library/Price.cs"];
    for name in names {
        files.write(name, "Total\n");
    }
    files.add_project("App", &names);
    files
}

/// Returns the rows on the screen, each with its kind, its level, its number of matching lines and its file.
fn outline(windows: &WindowShell) -> Vec<Value> {
    let field = |row: &Value, name: &str| value_at(row, name).clone();
    windows.rows().iter().map(|row| json!([field(row, "/kind"), field(row, "/level"), field(row, "/count"), field(row, "/file")])).collect()
}

/// Covers FINDFILES-032 and FINDFILES-072: Path only leaves out the rows of the files, so that a result stands right below its folder, and No Grouping leaves
/// out all of them. The results and the last line stay as they are.
#[test]
fn group_by_when_run_should_change_only_the_rows_of_the_groups() {
    // Arrange
    let files = folder_between_files();
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    let results = windows.shell.find("Total", &[]);
    let summary = windows.results_window("summary");
    let path_only = vec![
        json!(["group", 0, 4, null]),
        json!(["group", 1, 3, null]),
        json!(["result", 2, null, "Cart.cs"]),
        json!(["group", 2, 1, null]),
        json!(["result", 3, null, "Item.cs"]),
        json!(["result", 2, null, "Zone.cs"]),
        json!(["group", 1, 1, null]),
        json!(["result", 2, null, "Price.cs"]),
    ];
    let without_groups = ["Cart.cs", "Item.cs", "Zone.cs", "Price.cs"].map(|name| json!(["result", 0, null, name])).to_vec();

    for (grouping, label, expected) in [("path", "Path only", path_only), ("none", "No Grouping", without_groups)] {
        // Act
        let outcome = windows.shell.run(GROUP_BY, &[("grouping", grouping)]);

        // Assert
        assert_eq!((outcome, windows.results_window("grouping")), (CommandOutcome::Completed, json!(grouping)));
        assert_eq!(outline(&windows), expected, "{grouping}");
        assert_eq!(toolbar_control(&windows, GROUP_BY)["text"], label);
        assert_eq!((windows.shell.results(), windows.results_window("summary")), (results.clone(), summary.clone()), "{grouping}");
    }
}

/// Covers FINDFILES-032: the box has the three groupings in the order of the spec, and a click on one shows the results so.
#[test]
fn group_by_box_when_a_row_is_clicked_should_group_the_results_so() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    let mut main = windows.main.clone();
    let at_first = windows.rows();

    for (index, grouping, group_count) in [(0, "path", 3), (2, "none", 0), (1, "path-then-file", 5)] {
        // Act
        click(&mut main, button(GROUP_BY));
        let is_listed = [0, 1, 2, 3].map(|row| main.debug_bounds(choice_row(row)).is_some());
        click(&mut main, choice_row(index));

        // Assert
        assert_eq!(is_listed, [true, true, true, false], "{grouping}");
        assert!(main.debug_bounds(choice_row(0)).is_none(), "{grouping}: the list stays open");
        assert_eq!(windows.results_window("grouping"), grouping);
        assert_eq!(windows.rows().len() - results_of(&windows).len(), group_count, "{grouping}");
    }
    assert_eq!(windows.rows(), at_first);
}

/// Covers FINDFILES-072: grouping changes only what is shown, so the selected result stays selected.
#[test]
fn group_by_when_a_result_is_selected_should_keep_it_selected() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    click(&mut windows.main.clone(), windows.result_row(1));

    for grouping in ["none", "path", "path-then-file"] {
        // Act
        let outcome = windows.shell.run(GROUP_BY, &[("grouping", grouping)]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{grouping}");
        assert_eq!((selected(&windows), results_of(&windows).len()), (vec![1], 3), "{grouping}");
    }
}

/// Covers FINDFILES-072: in every grouping the rows of the groups count only what is shown, and those without any result are gone. Whether the folders above
/// the only folder that is left keep rows of their own is left open.
#[test]
fn group_by_when_results_are_filtered_should_count_those_that_are_shown() {
    for (grouping, has_folders, has_files) in [("path", true, false), ("path-then-file", true, true), ("none", false, false)] {
        // Arrange
        let (windows, _files) = searched().expect("the shell can be set up");
        windows.shell.run(SEARCH_RESULTS, &[("text", "Total + 1")]);

        // Act
        windows.shell.run(GROUP_BY, &[("grouping", grouping)]);

        // Assert
        let groups: Vec<Value> = windows.rows().into_iter().filter(|row| row["kind"] == "group").collect();
        let has_group = |name: &str| groups.iter().any(|row| row["text"].as_str().is_some_and(|text| text.contains(name)));
        assert_eq!(windows.shown(), ["Cart.cs:4"], "{grouping}");
        assert!(groups.iter().all(|row| row["count"] == 1), "{grouping}: {groups:?}");
        assert_eq!([has_group("App"), has_group("Cart.cs"), has_group("Library")], [has_folders, has_files, false], "{grouping}: {groups:?}");
    }
}

/// Covers FINDFILES-072 and FINDFILES-078: the grouping stays for the next search and is kept in a setting, which the next Rustide starts with.
#[test]
fn group_by_when_rustide_is_started_again_should_be_as_it_was() {
    // Arrange
    let files = three_lines();
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let windows = WindowShell::with_settings(Some(&files), Some(folder.path())).expect("the shell can be set up");
    let at_first = windows.results_window("grouping");
    windows.shell.run(GROUP_BY, &[("grouping", "none")]);
    windows.shell.find("Total", &[]);
    let after_searching = (windows.results_window("grouping"), windows.rows().len());
    drop(windows);

    // Act
    let restarted = WindowShell::with_settings(Some(&files), Some(folder.path())).expect("the shell can be set up");

    // Assert
    assert_eq!((at_first, after_searching), (json!("path-then-file"), (json!("none"), 3)));
    restarted.shell.find("Total", &[]);
    assert_eq!((restarted.results_window("grouping"), restarted.rows().len()), (json!("none"), 3));
    let registered = restarted.shell.context.read(SettingsRegistry::settings);
    assert!(registered.iter().any(|(name, description)| *name == GROUP_BY && !description.trim().is_empty()));
}

/// Covers AGENTS.md rule 57 and ADR 0004: the results follow the setting when it changes, and one that makes no sense is the default.
#[test]
fn group_by_when_its_setting_is_changed_should_follow_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    fs::write(folder.path().join("settings.json"), json!({ GROUP_BY: "by-color" }).to_string()).expect("the file can be written");
    let files = three_lines();
    let windows = WindowShell::with_settings(Some(&files), Some(folder.path())).expect("the shell can be set up");
    windows.shell.find("Total", &[]);
    let with_nonsense = (windows.results_window("grouping"), windows.rows().len());

    // Act
    windows.shell.choose_setting(GROUP_BY, json!("none"));

    // Assert
    assert_eq!(with_nonsense, (json!("path-then-file"), 8));
    assert_eq!((windows.results_window("grouping"), windows.rows().len()), (json!("none"), 3));
}

/// Covers FINDFILES-078 and FINDFILES-088: the command takes every combination of the levels, in the order that is named.
#[test]
fn group_by_when_another_combination_is_named_should_group_the_results_so() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");

    for grouping in ["extension", "file-then-path", "extension-then-path-then-file"] {
        // Act
        let outcome = windows.shell.run(GROUP_BY, &[("grouping", grouping)]);

        // Assert
        assert_eq!((outcome, windows.results_window("grouping")), (CommandOutcome::Completed, json!(grouping)));
    }
}

/// Covers FINDFILES-078 and FINDFILES-088: a grouping with a level that does not exist or is there twice, or none at all, is refused with the reason.
#[test]
fn group_by_when_there_is_no_such_grouping_should_refuse_and_change_nothing() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    let before = (windows.results_window("grouping"), windows.rows());

    for arguments in [&[("grouping", "color")][..], &[("grouping", "file-then-file")], &[("grouping", "")], &[]] {
        // Act
        let outcome = windows.shell.run(GROUP_BY, arguments);

        // Assert
        assert!(refusal(&outcome).is_some_and(|reason| !reason.is_empty()), "{arguments:?}: {outcome:?}");
        assert_eq!((windows.results_window("grouping"), windows.rows()), before, "{arguments:?}");
    }
    assert_eq!(before.0, "path-then-file");
}
