//! Behavior tests for the files of two compared commits as a tree or a list, their filter and their "..." menu (specs/editor/comparison.md, COMPARE-041,
//! COMPARE-078, COMPARE-102, COMPARE-105; specs/git/git-changes.md, GITCHANGES-080 to GITCHANGES-082).

use gpui::px;
use rustide_commands::CommandOutcome;
use rustide_git::{CHANGES_FILTER_SHOWN, CHANGES_LIST_VIEW, fixtures::TestRepository, register_git_changes_window};
use rustide_user_interface::{Setting, SettingsRegistry};
use serde_json::{Value, json};

use crate::{
    agent_folders::{OUTSIDE_REFUSAL, end_of_command, run_as_agent},
    compared_commits_tab::{compare_four_files, compare_with_a_lane, finished_comparison, lead_outside, read_as_connected_agent, state, stop_after},
    git_shell::GitShell,
    git_window::GitWindow,
};

/// Opens the main window with the Git Changes window beside the comparison of `folder/a.txt`, `folder/b.png`, `c.txt` and `d.txt` in two commits.
#[expect(clippy::expect_used, reason = "the window must be possible to open, or the test that asks for it fails")]
fn window_with_four_files() -> (TestRepository, GitWindow) {
    let (repository, shell) = compare_four_files();
    let add_changes_window =
        GitWindow::with_tool_windows(shell, |app, service, docking| register_git_changes_window(app, service, docking).map_err(|error| error.to_string()));
    (repository, add_changes_window.expect("the window can be opened"))
}

/// Runs `command` with `arguments`, and waits until the files are arranged anew.
fn run(shell: &mut GitShell, command: &'static str, arguments: &[(&'static str, &str)]) -> CommandOutcome {
    let outcome = shell.run(command, arguments);
    shell.context.run_until_parked();
    outcome
}

/// Returns the state of the files.
fn files(shell: &GitShell) -> Value {
    state(shell, "comparison.files")
}

/// Returns whether `setting` is on.
fn is_on(shell: &GitShell, setting: &Setting<bool>) -> bool {
    shell.context.read(|app| SettingsRegistry::get(app, setting))
}

/// Switches `setting`, as another window does.
fn set(shell: &GitShell, setting: &Setting<bool>, is_on: bool) {
    shell.context.update(|app| SettingsRegistry::set(app, setting, is_on));
    shell.context.run_until_parked();
}

/// Chooses the file at `path` and goes `steps` times on with `command`. Returns the file that is compared then.
fn file_after(shell: &mut GitShell, path: &str, command: &'static str, steps: usize) -> String {
    shell.run("git.choose-compared-file", &[("path", path)]);
    finished_comparison(shell);
    (0..steps).map(|_| stop_after(shell, command).0).last().unwrap_or_default()
}

/// Covers COMPARE-078 and GITCHANGES-080: the menu beside Changes switches to the list view and shows the filter, for the Git Changes window too, and the
/// keyboard goes into the box of the tab.
#[test]
fn compared_files_menu_when_its_rows_are_clicked_should_switch_the_view_and_show_the_filter() {
    // Arrange
    let (_repository, mut window) = window_with_four_files();
    let before = files(&window.shell);
    let heading = window.bounds("git-compared-changes").expect("the heading is drawn");
    let button = window.bounds("git-compared-menu-button").expect("the button is drawn");

    // Act
    window.click("git-compared-menu-button");
    let menu = window.bounds("menu-0").expect("the menu is open");
    window.click("menu-0-row-0");
    let in_list = files(&window.shell);
    window.click("git-compared-menu-button");
    window.click("menu-0-row-2");
    let filter_box = window.bounds("git-filter-compared").expect("the box is drawn");
    window.window.simulate_input("FOLDER");
    window.window.run_until_parked();

    // Assert
    let filtered = files(&window.shell);
    let part = window.bounds("git-compared-part").expect("the part is drawn");
    let headings = window.bounds("git-compared-files-headings").expect("the list has headings");
    assert_eq!((&before["view"], &before["sort"], &before["filter"]), (&json!("tree"), &Value::Null, &Value::Null));
    assert!(button.left() >= heading.left() && button.right() <= part.right() && button.center().y > heading.top(), "{button:?} beside {heading:?}");
    assert!(menu.top() >= button.bottom() - px(1.0) && menu.right() <= part.right(), "{menu:?} under {button:?}");
    assert_eq!((&in_list["view"], &in_list["sort"]), (&json!("list"), &json!({ "column": "path", "isAscending": true })));
    assert!(is_on(&window.shell, &CHANGES_LIST_VIEW) && is_on(&window.shell, &CHANGES_FILTER_SHOWN));
    assert!(filter_box.top() >= heading.bottom() && filter_box.bottom() <= headings.top(), "{filter_box:?} between {heading:?} and {headings:?}");
    assert_eq!(filtered["filter"], json!({ "text": "FOLDER", "isShown": true, "isFiltering": true, "shownCount": 2 }));
    assert_eq!((&filtered["fileCount"], filtered["files"].as_array().map(Vec::len)), (&json!(4), Some(4)), "the state lists all files");
    assert_eq!(window.state("git.changes")["filter"]["text"], "", "the text is that of the tab");
    assert!(window.bounds("git-compared-files-row-1").is_some() && window.bounds("git-compared-files-row-2").is_none());
}

/// Covers COMPARE-078 and GITCHANGES-082: Esc empties the box, and a second Esc hides it.
#[test]
fn escape_when_pressed_in_the_filter_box_should_empty_and_then_hide_it() {
    // Arrange
    let (_repository, mut window) = window_with_four_files();
    run(&mut window.shell, "git.toggle-compared-filter", &[]);
    window.bounds("git-filter-compared").expect("the box is drawn");
    window.window.simulate_input("c.t");
    window.window.run_until_parked();
    let typed = files(&window.shell)["filter"].clone();

    // Act
    let after = [(); 2].map(|()| {
        window.window.simulate_keystrokes("escape");
        window.window.run_until_parked();
        files(&window.shell)["filter"].clone()
    });

    // Assert
    assert_eq!((&typed["text"], &typed["shownCount"]), (&json!("c.t"), &json!(1)));
    assert_eq!(after, [json!({ "text": "", "isShown": true, "isFiltering": false, "shownCount": null }), Value::Null]);
    assert!(window.bounds("git-filter-compared").is_none());
}

/// Covers COMPARE-078: the tab follows the settings of the Git Changes window, a new one takes them over, and hiding the filter there empties it here.
#[test]
fn settings_when_changed_elsewhere_should_change_the_tab_too() {
    // Arrange
    let (_repository, mut shell) = compare_four_files();

    // Act
    set(&shell, &CHANGES_LIST_VIEW, true);
    let view = files(&shell)["view"].clone();
    run(&mut shell, "git.set-compared-filter", &[("text", "c.txt")]);
    let filter = files(&shell)["filter"].clone();
    let is_box_remembered = is_on(&shell, &CHANGES_FILTER_SHOWN);
    set(&shell, &CHANGES_FILTER_SHOWN, false);
    let hidden = files(&shell)["filter"].clone();

    // Assert
    assert_eq!(view, "list");
    assert_eq!((&filter["isShown"], &filter["shownCount"], is_box_remembered), (&json!(true), &json!(1), true));
    assert_eq!(hidden, Value::Null);
}

/// Covers COMPARE-041 and COMPARE-078: F8 and Shift+F8 go through the files in the order of the list, also when that is turned around.
#[test]
fn next_difference_when_the_files_are_a_list_should_follow_its_order() {
    // Arrange
    let (_repository, mut shell) = compare_four_files();
    let can_sort_the_tree = shell.is_enabled("git.sort-compared-files");
    set(&shell, &CHANGES_LIST_VIEW, true);

    // Act
    let by_path = file_after(&mut shell, "d.txt", "comparison.next-difference", 3);
    let back = file_after(&mut shell, "folder/a.txt", "comparison.previous-difference", 2);
    let sorted = [(); 2].map(|()| run(&mut shell, "git.sort-compared-files", &[("column", "name")]));
    let sort = files(&shell)["sort"].clone();
    let by_name_down = file_after(&mut shell, "d.txt", "comparison.next-difference", 3);
    let unknown = run(&mut shell, "git.sort-compared-files", &[("column", "size")]);

    // Assert
    assert!(!can_sort_the_tree, "a tree has no columns");
    assert_eq!((by_path.as_str(), back.as_str()), ("folder/a.txt", "d.txt"));
    assert_eq!((sorted, sort), ([CommandOutcome::Completed, CommandOutcome::Completed], json!({ "column": "name", "isAscending": false })));
    assert_eq!(by_name_down, "c.txt");
    assert!(matches!(unknown, CommandOutcome::Failed { .. }), "{unknown:?}");
}

/// Covers COMPARE-041 and COMPARE-078: F8 and Shift+F8 pass over the files that the filter leaves out, and go on from such a file at the place that it
/// would have. It stays chosen, and can be chosen.
#[test]
fn next_difference_when_files_are_filtered_should_pass_over_those_left_out() {
    // Arrange
    let (_repository, mut shell) = compare_four_files();
    shell.run("git.choose-compared-file", &[("path", "c.txt")]);
    finished_comparison(&shell);

    // Act
    run(&mut shell, "git.set-compared-filter", &[("text", "D")]);
    let chosen = files(&shell)["chosenFile"]["path"].clone();
    let over_it = file_after(&mut shell, "folder/b.png", "comparison.next-difference", 2);
    let from_it = file_after(&mut shell, "c.txt", "comparison.next-difference", 2);
    let back_from_it = file_after(&mut shell, "c.txt", "comparison.previous-difference", 2);

    // Assert
    assert_eq!(chosen, "c.txt");
    assert_eq!((over_it.as_str(), from_it.as_str(), back_from_it.as_str()), ("d.txt", "d.txt", "folder/b.png"));
}

/// Covers COMPARE-105: no text of a filter tells an agent whether a file that is withheld from it has that name, neither by a number nor by what a command
/// answers.
#[test]
fn filter_when_an_agent_tries_names_should_count_only_the_files_open_to_it() {
    // Arrange
    let (repository, mut shell) = compare_with_a_lane();
    lead_outside(&repository, "folder/lane");
    let cases = [("closed", 0, 1), ("lane", 0, 1), ("open", 1, 1), ("folder", 3, 5), ("no such name", 0, 0)];

    for (text, open_count, whole_count) in cases {
        // Act
        let set_by_agent = run_as_agent(&shell, None, &[], "git.set-compared-filter", &[("text", text)]);
        shell.context.run_until_parked();
        let (_, early, told) = read_as_connected_agent(&shell);
        let toggled = ["folder", "other"].map(|path| run_as_agent(&shell, None, &[], "git.toggle-compared-folder", &[("path", path)]));

        // Assert
        assert_eq!(set_by_agent, CommandOutcome::Completed, "{text}");
        assert_eq!((&told["filter"]["shownCount"], &early["filter"]["shownCount"]), (&json!(open_count), &Value::Null), "{text}: {told}");
        assert_eq!(files(&shell)["filter"]["shownCount"], json!(whole_count), "{text}: the person sees them all");
        assert_eq!(end_of_command(&shell, &toggled[0]), ("finished".to_owned(), None), "{text}: the answer does not say whether the filter leaves the folder");
        assert!(matches!(&toggled[1], CommandOutcome::Failed { message } if message.contains(OUTSIDE_REFUSAL)), "{text}: {toggled:?}");
    }
    set(&shell, &CHANGES_LIST_VIEW, true);
    assert!(matches!(run(&mut shell, "git.toggle-compared-folder", &[("path", "folder")]), CommandOutcome::Failed { .. }), "a list has no folders");
}
