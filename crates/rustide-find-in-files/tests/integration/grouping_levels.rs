//! Integration tests for grouping the results by the levels Path, File and Extension in any order (FINDFILES-074, FINDFILES-088). The three groupings that the
//! box in the toolbar always offers are tested in `result_grouping.rs`.

use gpui::{px, size};
use rustide_commands::CommandOutcome;
use rustide_user_interface::CLOSE_TOOL_WINDOW;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    find_shell::{REFRESH, refusal, value_at},
    results_menu::{checked, choose_in, names, submenu_rows},
    results_window::toolbar_control,
    window_shell::{GROUP_BY, SEARCH_RESULTS, WindowShell, button, choice_row, click, double_click, press, row_selector},
};

/// Switches the level that the argument `level` names on or off.
const TOGGLE_GROUPING: &str = "find-in-files.toggle-grouping";

/// The results of [`grouped_files`], each with the folder, the extension and the file that it is in.
const RESULTS: [(&str, [&str; 3]); 6] = [
    ("Cart.cs:1", ["App", ".cs", "Cart.cs"]),
    ("Cart.cs:2", ["App", ".cs", "Cart.cs"]),
    ("notes.txt:1", ["App", ".txt", "notes.txt"]),
    ("LICENSE:1", ["Library", "", "LICENSE"]),
    ("Price.CS:1", ["Library", ".cs", "Price.CS"]),
    ("more.txt:1", ["Library", ".txt", "more.txt"]),
];

/// Returns the shell after a search for `Total` in two folders with files of several extensions, of which one has none, without groups, and the solution's
/// files. `settings` is the folder with the settings file.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn grouped_files(settings: &tempfile::TempDir) -> Result<(WindowShell, SolutionOnDisk), String> {
    let mut files = SolutionOnDisk::new();
    let names = ["Shop/App/Cart.cs", "Shop/App/notes.txt", "Shop/Library/LICENSE", "Shop/Library/Price.CS", "Shop/Library/more.txt"];
    files.write(names[0], "Total\nTotal\n");
    for name in &names[1..] {
        files.write(name, "Total\n");
    }
    files.add_project("App", &names);
    let windows = WindowShell::with_settings(Some(&files), Some(settings.path()))?;
    // Higher than a screen, so that all groups of all levels are in view.
    windows.main.simulate_resize(size(px(1_600.0), px(4_000.0)));
    windows.shell.run(GROUP_BY, &[("grouping", "none")]);
    windows.shell.find("Total", &[]);
    Ok((windows, files))
}

/// Switches the level `level`.
fn toggle(windows: &WindowShell, level: &str) {
    assert_eq!(windows.shell.run(TOGGLE_GROUPING, &[("level", level)]), CommandOutcome::Completed, "{level}");
}

/// Returns each result on the screen with the texts of the groups that it is in, from the outermost on, sorted by the result.
fn groups_of_results(windows: &WindowShell) -> Vec<(String, Vec<String>)> {
    let field = |row: &Value, name: &str| value_at(row, name).as_str().unwrap_or_default().to_owned();
    let mut around: Vec<String> = Vec::new();
    let mut found = Vec::new();
    for row in windows.rows() {
        around.truncate(value_at(&row, "/level").as_u64().and_then(|level| usize::try_from(level).ok()).unwrap_or_default());
        if value_at(&row, "/kind") == "group" {
            around.push(field(&row, "/text"));
        } else {
            found.push((format!("{}:{}", field(&row, "/file"), field(&row, "/line")), around.clone()));
        }
    }
    found.sort();
    found
}

/// Covers FINDFILES-074 and FINDFILES-088: the levels stand inside each other in the order in which they were switched on. The state joins their names in that
/// order, and the box in the toolbar says it. Only the outermost level can split folders into the one that all share and those below it: inside of another
/// level a folder is named as a whole.
#[test]
fn toggle_grouping_when_levels_are_switched_on_should_make_each_new_one_the_innermost() {
    // Where each level stands in the second part of [`RESULTS`].
    let levels = ["path", "extension", "file"];
    let cases = [
        (&[][..], "none", "No Grouping"),
        (&["path"], "path", "Path only"),
        (&["extension"], "extension", "Extension only"),
        (&["path", "file"], "path-then-file", "Path then File"),
        (&["path", "extension"], "path-then-extension", "Path then Extension"),
        (&["extension", "path"], "extension-then-path", "Extension then Path"),
        (&["extension", "file"], "extension-then-file", "Extension then File"),
        (&["extension", "file", "path"], "extension-then-file-then-path", "Extension, File then Path"),
        (&["path", "extension", "file"], "path-then-extension-then-file", "Path, Extension then File"),
    ];
    for (switched, grouping, label) in cases {
        // Arrange
        let settings = tempfile::tempdir().expect("a temporary folder can be made");
        let (windows, files) = grouped_files(&settings).expect("the shell can be set up");
        let solution = files.path("Shop").display().to_string();

        // Act
        for level in switched {
            toggle(&windows, level);
        }

        // Assert
        assert_eq!((windows.results_window("grouping"), &toolbar_control(&windows, GROUP_BY)["text"]), (json!(grouping), &json!(label)));
        let shown = groups_of_results(&windows);
        assert_eq!(shown.len(), RESULTS.len(), "{grouping}: {shown:?}");
        for (result, parts) in RESULTS {
            let groups = shown.iter().find(|(name, _)| name == result).map(|(_, groups)| groups.clone()).expect("the result is shown");
            let part_of = |level: &str| levels.iter().zip(parts).find(|(name, _)| **name == level).map_or("", |(_, part)| part);
            let is_path_outermost = switched.first() == Some(&"path");
            // The folder that all share has a row of its own above the outermost level.
            let innermost = groups.get(groups.len().saturating_sub(switched.len())..).unwrap_or_default();
            assert!(innermost.len() == switched.len() && (groups.len() == switched.len() || is_path_outermost), "{grouping}, {result}: {groups:?}");
            for (group, level) in innermost.iter().zip(switched) {
                let is_whole = *level != "path" || is_path_outermost || group.contains(&solution);
                assert!(group.to_lowercase().contains(&part_of(level).to_lowercase()) && is_whole, "{grouping}, {result}, {level}: {groups:?}");
            }
        }
    }
}

/// Covers FINDFILES-088: when a level is switched off the others keep their order, and when it is switched on again it is the innermost.
#[test]
fn toggle_grouping_when_a_level_is_switched_off_and_on_should_move_it_to_the_end() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be made");
    let (windows, _files) = grouped_files(&settings).expect("the shell can be set up");
    let steps = [
        ("path", "path"),
        ("extension", "path-then-extension"),
        ("file", "path-then-extension-then-file"),
        ("extension", "path-then-file"),
        ("extension", "path-then-file-then-extension"),
        ("path", "file-then-extension"),
        ("file", "extension"),
        ("extension", "none"),
    ];

    for (level, expected) in steps {
        // Act
        toggle(&windows, level);

        // Assert
        assert_eq!(windows.results_window("grouping"), expected, "after {level}");
    }
}

/// Covers FINDFILES-072 and FINDFILES-088: results whose extensions differ only in capitals are in one group, whatever folder they are in. The group of the
/// files without one has only its number and stands first. Each counts those that are shown.
#[test]
fn toggle_grouping_when_it_is_extension_only_should_have_one_group_for_each() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be made");
    let (windows, _files) = grouped_files(&settings).expect("the shell can be set up");
    let groups = || -> Vec<(String, Value)> {
        let rows = windows.rows();
        let groups = rows.iter().filter(|row| row["kind"] == "group");
        groups.map(|row| (row["text"].as_str().unwrap_or_default().to_lowercase(), row["count"].clone())).collect()
    };

    // Act
    toggle(&windows, "extension");
    let of_all = groups();
    windows.shell.run(SEARCH_RESULTS, &[("text", "Library")]);

    // Assert
    let named = |names: [(&str, u64); 3]| names.map(|(name, count)| (name.to_owned(), json!(count))).to_vec();
    assert_eq!(of_all, named([("(1)", 1), (".cs (3)", 3), (".txt (2)", 2)]));
    assert_eq!(groups(), named([("(1)", 1), (".cs (1)", 1), (".txt (1)", 1)]));
}

/// Covers FINDFILES-074 and FINDFILES-088: a row of the submenu switches its level and has a check mark while it is on. Those that are on come first, from the
/// outermost to the innermost.
#[test]
fn grouping_rows_when_clicked_should_switch_their_levels_and_show_their_order() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be made");
    let (windows, _files) = grouped_files(&settings).expect("the shell can be set up");
    let steps = [
        ("Extension", "extension", &["Extension"][..]),
        ("Path", "extension-then-path", &["Extension", "Path"]),
        ("File", "extension-then-path-then-file", &["Extension", "Path", "File"]),
        ("Extension", "path-then-file", &["Path", "File"]),
        ("Extension", "path-then-file-then-extension", &["Path", "File", "Extension"]),
    ];

    for (label, grouping, expected) in steps {
        // Act
        choose_in(&windows, "Grouping", label);

        // Assert
        let rows = submenu_rows(&windows, "Grouping");
        let labels: Vec<String> = rows.iter().map(|row| row["label"].as_str().unwrap_or_default().to_owned()).collect();
        assert_eq!((windows.results_window("grouping"), checked(&windows, "Grouping")), (json!(grouping), names(expected)), "{label}");
        assert!(labels.len() == 3 && labels.starts_with(&names(expected)), "{label}: {labels:?}");
    }
}

/// Covers FINDFILES-088: every other combination that was used joins the three entries of the box in the toolbar at their end, once, and can be chosen there
/// again. They are gone when the window was closed.
#[test]
fn group_by_box_when_other_combinations_were_used_should_offer_them_until_the_window_is_closed() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be made");
    let (windows, _files) = grouped_files(&settings).expect("the shell can be set up");
    let mut main = windows.main.clone();
    let mut offered = || -> usize {
        click(&mut main, button(GROUP_BY));
        let count = (0..9).take_while(|row| main.debug_bounds(choice_row(*row)).is_some()).count();
        press(&mut main, "escape");
        count
    };
    let at_first = offered();

    // Act
    toggle(&windows, "extension");
    let with_one = offered();
    toggle(&windows, "file");
    let with_two = offered();
    let chosen = [0, 4, 3, 2].map(|row| {
        click(&mut windows.main.clone(), button(GROUP_BY));
        click(&mut windows.main.clone(), choice_row(row));
        windows.results_window("grouping")
    });

    // Assert
    assert_eq!([at_first, with_one, with_two], [3, 4, 5]);
    assert_eq!(chosen, ["path", "extension-then-file", "extension", "none"]);
    assert_eq!(offered(), 5, "a combination is there twice, or is gone");
    let window = windows.results_tool_window(1);
    windows.shell.run(CLOSE_TOOL_WINDOW.as_str(), &[("toolWindow", window.as_str())]);
    windows.shell.find("Total", &[]);
    assert_eq!((offered(), windows.results_window("grouping")), (3, json!("none")));
}

/// Covers FINDFILES-072 and FINDFILES-088: the combination stays for the next search and over a restart, in the same order.
#[test]
fn toggle_grouping_when_rustide_is_started_again_should_be_as_it_was() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be made");
    let (windows, files) = grouped_files(&settings).expect("the shell can be set up");
    for level in ["extension", "file", "path"] {
        toggle(&windows, level);
    }
    windows.shell.run(REFRESH, &[]);
    let before = windows.results_window("grouping");
    drop(windows);

    // Act
    let restarted = WindowShell::with_settings(Some(&files), Some(settings.path())).expect("the shell can be set up");
    restarted.shell.find("Total", &[]);

    // Assert
    assert_eq!([before, restarted.results_window("grouping")], ["extension-then-file-then-path"; 2]);
    assert_eq!(toolbar_control(&restarted, GROUP_BY)["text"], "Extension, File then Path");
}

/// Covers FINDFILES-034: a click, a double click and Enter on a row of a group open nothing, neither for a folder nor for a file.
#[test]
fn group_row_when_opened_should_open_no_document() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be made");
    let (windows, _files) = grouped_files(&settings).expect("the shell can be set up");
    windows.shell.run(GROUP_BY, &[("grouping", "path-then-file")]);
    let mut main = windows.main.clone();
    let rows = windows.rows();
    let groups: Vec<usize> = rows.iter().enumerate().filter(|(_, row)| row["kind"] == "group").map(|(index, _)| index).take(3).collect();

    for row in &groups {
        // Act
        click(&mut main, row_selector(*row));
        double_click(&mut main, row_selector(*row));
        press(&mut main, "enter");

        // Assert
        assert_eq!(windows.shell.active_document(), Value::Null, "row {row} of {rows:?}");
    }
    assert_eq!(groups.len(), 3);
}

/// Covers FINDFILES-088: a level that does not exist, or none at all, is refused with the reason.
#[test]
fn toggle_grouping_when_there_is_no_such_level_should_refuse_and_change_nothing() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be made");
    let (windows, _files) = grouped_files(&settings).expect("the shell can be set up");
    toggle(&windows, "file");

    for arguments in [&[("level", "color")][..], &[("level", "")], &[]] {
        // Act
        let outcome = windows.shell.run(TOGGLE_GROUPING, arguments);

        // Assert
        assert!(refusal(&outcome).is_some_and(|reason| !reason.is_empty()), "{arguments:?}: {outcome:?}");
        assert_eq!(windows.results_window("grouping"), "file", "{arguments:?}");
    }
}
