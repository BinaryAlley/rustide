//! Behavior tests for the section menu, the list view and the filter box of the Git Changes window (specs/git/git-changes.md, GITCHANGES-080 to
//! GITCHANGES-082, GITBASE-020).

use gpui::px;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_git::{CHANGES_FILTER_SHOWN, CHANGES_LIST_VIEW, GitOperation, RepositoryPath};
use rustide_theme::Theme;
use rustide_user_interface::{CommandDispatcher, SettingsRegistry};
use serde_json::{Value, json};

use crate::{
    changes_window::{CONTENT, ChangesWindow, forever, header, joined, modified, sample_files, staged, tree},
    git_shell::work_folder,
};

/// Returns the rows of `section` as the list view shows them: the name and letter of each file, in order.
fn list_names(outline: &[String]) -> Vec<String> {
    outline.iter().map(|line| line.trim_start().to_owned()).collect()
}

/// Covers GITCHANGES-080: both sections have the same menu, row 1 works and has no check mark, because a file is compared by default (GITCHANGES-054), the menu
/// opens under its button and ends near the window's right edge, and its rows switch the list view and the filter.
#[test]
fn section_menu_when_opened_should_open_under_its_button_near_the_right_edge_and_toggle_the_view_and_filter() {
    // Arrange
    let files = vec![modified("src/Cart.cs"), staged("src/Other.cs")];
    let mut changes = ChangesWindow::with_files(files).expect("the window opens");
    let content = changes.bounds(CONTENT);

    // Act
    changes.click("git-section-changes-menu-button");
    let menu = changes.bounds("menu-0");
    let opener = changes.bounds("git-section-changes-menu-button");
    let header_bounds = changes.bounds(header("changes"));
    let buttons = changes.section("changes", "buttons").unwrap_or_default();
    let drop_down = buttons.pointer("/1/dropDown/rows").cloned().unwrap_or_default();
    let row_labels: Vec<&str> = drop_down.as_array().into_iter().flatten().filter_map(|row| row.get("label")?.as_str()).collect();
    let first_row = drop_down.as_array().and_then(|items| items.first()).cloned().unwrap_or_default();
    changes.click("menu-0-row-2");
    let in_list = (changes.field("/view"), changes.text("/sections/2/name"));
    let menu_after = changes.section("changes", "buttons").and_then(|section_buttons| section_buttons.pointer("/1/dropDown/rows/2/label").cloned());
    changes.click("git-section-staged-menu-button");
    let staged_menu_rows =
        changes.section("staged", "buttons").and_then(|section_buttons| section_buttons.pointer("/1/dropDown/rows").cloned()).unwrap_or_default();
    let staged_labels: Vec<&str> = staged_menu_rows.as_array().into_iter().flatten().filter_map(|row| row.get("label")?.as_str()).collect();
    changes.press("escape");

    // Assert
    assert_eq!(row_labels, ["Open File as Default Action", "Switch to List View", "Show Filter"], "{drop_down}");
    assert_eq!(first_row.get("isChecked"), Some(&json!(false)), "the default action compares: {first_row}");
    assert_eq!(first_row.get("isImplemented"), Some(&json!(true)));
    assert!(menu.top() >= opener.bottom() - px(1.0), "below its button: {menu:?}, {opener:?}");
    assert!(opener.bottom() <= header_bounds.bottom() + px(1.0), "the button is in the header: {opener:?}, {header_bounds:?}");
    assert!(content.right() - menu.right() <= px(16.0) && menu.right() <= content.right(), "near the right edge: {menu:?}, {content:?}");
    assert_eq!(in_list.0, Some(json!("list")));
    assert_eq!(menu_after, Some(json!("Switch to Tree View")), "the row then reads Switch to Tree View");
    assert_eq!(staged_labels, ["Open File as Default Action", "Switch to Tree View", "Show Filter"], "both sections share the menu");
    changes.click("git-section-changes-menu-button");
    changes.click("menu-0-row-2");
    changes.click("git-section-changes-menu-button");
    let show_filter_label = changes.section("changes", "buttons").and_then(|section_buttons| section_buttons.pointer("/1/dropDown/rows/4/label").cloned());
    changes.click("menu-0-row-4");
    let filter_shown = changes.field("/filter/isShown");
    changes.click("git-section-changes-menu-button");
    let hide_filter_label = changes.section("changes", "buttons").and_then(|section_buttons| section_buttons.pointer("/1/dropDown/rows/4/label").cloned());
    changes.click("menu-0-row-4");

    // Assert
    assert_eq!(changes.field("/view"), Some(json!("tree")));
    assert_eq!(show_filter_label, Some(json!("Show Filter")));
    assert_eq!(filter_shown, Some(json!(true)));
    assert_eq!(hide_filter_label, Some(json!("Hide Filter")));
    assert_eq!(changes.field("/filter"), Some(Value::Null), "hiding the filter takes the empty filter away");
}

/// Covers GITCHANGES-081: the list view shows one row per file, without the repository or folders, with headings, sorted by path with the arrow, paths
/// in the second column, and letters at the right edge; both sections change together.
#[test]
fn list_view_when_switched_on_should_show_each_file_in_two_columns_sorted_by_path() {
    // Arrange
    let files = sample_files().into_iter().chain([staged("src/Other.cs")]).collect();
    let mut changes = ChangesWindow::with_files(files).expect("the window opens");
    let metrics = Theme::dark().metrics;

    // Act
    changes.run("git.toggle-changes-list-view", &[]);
    let changes_rows = changes.outline("changes");
    let staged_rows = changes.outline("staged");
    let headings = changes.bounds("git-changes-headings");
    let first_row = changes.bounds("git-changes-row-0");
    let name_heading = changes.bounds("git-changes-heading-name");
    let path_heading = changes.bounds("git-changes-heading-path");
    let first_name = changes.bounds("git-changes-row-0-text");
    let first_path = changes.bounds("git-changes-row-0-path");
    let first_letter = changes.bounds("git-changes-row-0-letter");
    let sort_up = changes.is_drawn("git-changes-heading-path-sorted-up");
    let staged_headings = changes.is_drawn("git-staged-headings");

    // Assert
    let expected_changes = ["app.txt M", "Readme.md M", "logo.png A", "Basket.cs D", "Cart.cs M"];
    assert_eq!(list_names(&changes_rows), expected_changes, "one row for each file, sorted by path: {changes_rows:?}");
    assert_eq!(list_names(&staged_rows), ["Other.cs M"], "the other section shows a list too: {staged_rows:?}");
    assert!(staged_headings, "the other section has headings too");
    assert!(headings.bottom() <= first_row.top() + px(1.0), "the headings stand above the rows: {headings:?}, {first_row:?}");
    assert_eq!((name_heading.left(), path_heading.left() - name_heading.left()), (first_name.left(), px(metrics.git_changes_list_path_offset.get())));
    assert_eq!(path_heading.left() - name_heading.left(), first_path.left() - first_name.left(), "the columns of the rows line up with the headings");
    assert!(path_heading.left() - name_heading.left() > px(100.0), "the Path column stands to the right of Name");
    assert!(first_letter.left() > first_path.left(), "the letter stays at the right edge");
    assert!(sort_up, "the arrow says it is sorted by path from the start");
    assert_eq!(changes.field("/view"), Some(json!("list")));
    assert_eq!(changes.section("changes", "name"), Some(json!("Changes")), "the name stays what it was");
}

/// Covers GITCHANGES-081: a click on a heading sorts its section by it, and another click turns the order around; the other section keeps its own sort.
#[test]
fn list_view_when_a_heading_is_clicked_should_sort_its_section_and_turn_the_order() {
    // Arrange
    let files = vec![modified("z/Alpha.cs"), modified("Beta.cs"), modified("src/Gamma.cs"), staged("z.txt"), staged("a.txt")];
    let mut changes = ChangesWindow::with_files(files).expect("the window opens");
    changes.run("git.toggle-changes-list-view", &[]);
    let before = changes.outline("changes");

    // Act
    changes.click("git-changes-heading-name");
    let by_name_up = changes.outline("changes");
    let arrow_up = changes.is_drawn("git-changes-heading-name-sorted-up");
    changes.click("git-changes-heading-name");
    let by_name_down = changes.outline("changes");
    let arrow_down = changes.is_drawn("git-changes-heading-name-sorted-down");
    let staged_rows = changes.outline("staged");

    // Assert
    assert_eq!(list_names(&before), ["Beta.cs M", "Gamma.cs M", "Alpha.cs M"], "path order: {before:?}");
    assert_eq!(list_names(&by_name_up), ["Alpha.cs M", "Beta.cs M", "Gamma.cs M"], "name order, without regard to case: {by_name_up:?}");
    assert!(arrow_up);
    assert_eq!(list_names(&by_name_down), ["Gamma.cs M", "Beta.cs M", "Alpha.cs M"], "descending: {by_name_down:?}");
    assert_eq!(list_names(&staged_rows), ["a.txt M", "z.txt M"], "the other section keeps its sort: {staged_rows:?}");
    assert!(arrow_down);
}

/// Covers GITCHANGES-080 and ADR 0004: the list view and filter shown are settings that are followed when they change and kept over a restart.
#[test]
fn settings_when_changed_should_switch_the_view_and_the_filter_box() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![modified("a.txt")]).expect("the window opens");
    let default = (
        changes.git.shell.context.read(|app| SettingsRegistry::get(app, &CHANGES_LIST_VIEW)),
        changes.git.shell.context.read(|app| SettingsRegistry::get(app, &CHANGES_FILTER_SHOWN)),
    );

    // Act
    changes.git.shell.context.update(|app| SettingsRegistry::set(app, &CHANGES_LIST_VIEW, true));
    changes.git.shell.context.run_until_parked();
    let followed_list = changes.field("/view");
    changes.git.shell.context.update(|app| SettingsRegistry::set(app, &CHANGES_FILTER_SHOWN, true));
    changes.git.shell.context.run_until_parked();
    let followed_filter = changes.field("/filter/isShown");
    changes.run("git.toggle-changes-list-view", &[]);
    let set_list = changes.git.shell.context.read(|app| SettingsRegistry::get(app, &CHANGES_LIST_VIEW));
    changes.run("git.toggle-changes-filter", &[]);
    let set_filter = changes.git.shell.context.read(|app| SettingsRegistry::get(app, &CHANGES_FILTER_SHOWN));

    // Assert
    assert_eq!(default, (false, false));
    assert_eq!(followed_list, Some(json!("list")));
    assert_eq!(followed_filter, Some(json!(true)));
    assert!(!set_list);
    assert!(!set_filter);
}

/// Returns the files of `sample_files` and one staged file, for the filter tests.
fn filter_files() -> Vec<rustide_git::ChangedFile> {
    let mut files = sample_files();
    files.push(staged("src/Cart.cs"));
    files.push(staged("src/Other.cs"));
    files
}

/// Covers GITCHANGES-082: the filter box appears in both sections between header and rows, as wide as the rows, with its placeholder and magnifier; the
/// box of the section whose menu was used gets the focus, typing shows only matching files with their folders, and the header says how many.
#[test]
fn filter_when_shown_from_a_section_menu_should_focus_that_box_and_filter_with_folders_and_counts() {
    // Arrange
    let mut changes = ChangesWindow::with_files(filter_files()).expect("the window opens");

    // Act
    changes.click("git-section-staged-menu-button");
    changes.click("menu-0-row-4");
    let filter = changes.field("/filter").unwrap_or_default();
    let boxes = ["changes", "staged"].map(|section| changes.bounds(forever(format!("git-filter-{section}"))));
    let placeholders = ["git-filter-changes-placeholder", "git-filter-staged-placeholder"].map(|selector| changes.is_drawn(selector));
    let icons = ["git-filter-changes-icon", "git-filter-staged-icon"].map(|selector| changes.is_drawn(selector));
    let changes_tree = changes.bounds(tree("changes"));
    let changes_header = changes.bounds(header("changes"));
    changes.type_text("cart");
    let text_after_typing = changes.text("/filter/text");
    let changes_label = changes.text("/sections/2/label");
    let staged_label = changes.text("/sections/1/label");
    let changes_rows = changes.outline("changes");
    let staged_rows = changes.outline("staged");

    // Assert
    assert_eq!(filter.get("isShown"), Some(&json!(true)), "{filter}");
    assert_eq!(filter.get("text"), Some(&json!("")), "{filter}");
    assert_eq!(filter.get("focusedSection"), Some(&json!("staged")), "the box of the section whose menu was used has the focus: {filter}");
    assert_eq!(boxes[0].size.width, boxes[1].size.width, "both boxes are as wide as the rows");
    assert!((boxes[0].size.width - changes_tree.size.width).abs() <= px(2.0), "as wide as the rows: {:?}, {changes_tree:?}", boxes[0]);
    assert!(boxes[0].top() >= changes_header.bottom(), "below the header: {:?}, {changes_header:?}", boxes[0]);
    assert!(boxes[0].bottom() <= changes_tree.top(), "above the rows: {:?}, {changes_tree:?}", boxes[0]);
    assert_eq!(placeholders, [true, true]);
    assert_eq!(icons, [true, true]);
    assert_eq!(text_after_typing, "cart", "typing goes into the focused box");
    assert_eq!(changes_label, "Changes (1 of 5)", "{changes_label}");
    assert_eq!(staged_label, "Staged Changes (1 of 2)", "{staged_label}");
    assert_eq!(
        changes_rows,
        [work_folder().display().to_string(), "  src".to_owned(), "    Cart.cs M".to_owned()],
        "the folder that leads to the file stays: {changes_rows:?}"
    );
    assert_eq!(staged_rows, [work_folder().display().to_string(), "  src".to_owned(), "    Cart.cs M".to_owned()], "{staged_rows:?}");
}

/// Covers GITCHANGES-082: the filter matches names and folders without regard to case, works in the list view too, and the header counts what is shown.
#[test]
fn filter_when_typing_should_match_names_and_folders_without_regard_to_case_in_both_views() {
    // Arrange
    let mut changes = ChangesWindow::with_files(filter_files()).expect("the window opens");

    // Act
    changes.run("git.set-changes-filter", &[("text", "SAMPLES")]);
    let in_tree = changes.outline("changes");
    let tree_label = changes.text("/sections/2/label");
    changes.run("git.toggle-changes-list-view", &[]);
    let in_list = changes.outline("changes");
    changes.run("git.set-changes-filter", &[("text", "CART")]);
    let folder_and_name = changes.outline("changes");
    changes.run("git.set-changes-filter", &[("text", "zzz")]);
    let none = (changes.outline("changes"), changes.text("/sections/2/label"), changes.section("changes", "text"));

    // Assert
    assert_eq!(in_tree, [work_folder().display().to_string(), format!("  {}", joined("samples/images")), "    logo.png A".to_owned()], "{in_tree:?}");
    assert_eq!(tree_label, "Changes (1 of 5)");
    assert_eq!(in_list, ["  logo.png A"], "the list view is filtered too: {in_list:?}");
    assert_eq!(folder_and_name, ["  Cart.cs M"], "the name contains the text without regard to case: {folder_and_name:?}");
    assert_eq!(none.0, Vec::<String>::new(), "nothing matches");
    assert_eq!(none.1, "Changes (0 of 5)");
    assert_eq!(none.2, Some(Value::Null), "no empty-section text while a filter is on");
}

/// Covers GITCHANGES-082: Esc empties the box first and hides it with a second press.
#[test]
fn filter_when_escape_is_pressed_should_empty_then_hide_it() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![modified("Cart.cs"), modified("Other.cs")]).expect("the window opens");
    changes.run("git.toggle-changes-filter", &[]);
    changes.bounds("git-filter-changes");
    changes.git.window.run_until_parked();
    changes.type_text("cart");
    let filtered = changes.field("/filter/text");
    changes.git.window.run_until_parked();

    // Act
    changes.press("escape");
    let after_first = (changes.field("/filter/text"), changes.field("/filter/isShown"), changes.outline("changes").len());
    changes.press("escape");
    let after_second = (changes.field("/filter"), changes.is_drawn("git-filter-changes"));
    changes.press("escape");

    // Assert
    assert_eq!(filtered, Some(json!("cart")));
    assert_eq!(after_first.0, Some(json!("")), "the first Esc empties the box");
    assert_eq!(after_first.1, Some(json!(true)), "the box stays");
    assert_eq!(after_first.2, 3, "all rows are back");
    assert_eq!(after_second.0, Some(Value::Null), "the second Esc hides the box");
    assert!(!after_second.1);
}

/// Covers GITCHANGES-060 and GITCHANGES-082: with the filter on, Stage All and Unstage All cover only the files shown and say so in their tooltips.
#[test]
fn stage_all_and_unstage_all_with_a_filter_should_cover_only_the_files_shown() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![modified("src/Cart.cs"), modified("src/Other.cs"), staged("src/Cart.cs"), staged("src/Other.cs")])
        .expect("the window opens");
    changes.run("git.set-changes-filter", &[("text", "cart")]);
    let stage_tooltip = changes.section("changes", "buttons").and_then(|buttons| buttons.pointer("/0/tooltip").cloned());
    let unstage_tooltip = changes.section("staged", "buttons").and_then(|buttons| buttons.pointer("/0/tooltip").cloned());

    // Act
    changes.click("git.stage-all-button");
    let staged = changes.git.shell.next_operation().map(|operation| operation.operation().clone());
    changes.click("git.unstage-all-button");
    let unstaged = changes.git.shell.next_operation().map(|operation| operation.operation().clone());

    // Assert
    assert_eq!(stage_tooltip, Some(json!("Stage All Shown")));
    assert_eq!(unstage_tooltip, Some(json!("Unstage All Shown")));
    let paths = |operation: Option<GitOperation>| match operation {
        Some(GitOperation::Stage { paths } | GitOperation::Unstage { paths }) => paths.iter().map(RepositoryPath::to_text).collect::<Vec<_>>(),
        other => panic!("unexpected operation: {other:?}"),
    };
    assert_eq!(paths(staged), ["src/Cart.cs"]);
    assert_eq!(paths(unstaged), ["src/Cart.cs"]);
}

/// Covers GITCHANGES-090: the list view and the filter are commands that agents can run too, and stage-all with a filter that shows nothing fails.
#[test]
fn filter_and_list_view_commands_when_run_by_an_agent_should_work_and_empty_filtered_stage_all_should_fail() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![modified("a.txt"), modified("b.txt")]).expect("the window opens");

    // Act
    let list = changes.git.shell.context.update(|app| {
        CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| {
            CommandDispatcher::run(CommandId::new("git.toggle-changes-list-view"), &CommandArguments::default(), agent_app)
        })
    });
    changes.git.shell.context.run_until_parked();
    changes.run("git.toggle-changes-filter", &[]);
    changes.run("git.set-changes-filter", &[("text", "zzz")]);
    let view = changes.field("/view");
    let tooltip = changes.section("changes", "buttons").and_then(|buttons| buttons.pointer("/0/tooltip").cloned());
    changes.click("git.stage-all-button");
    let none_started = changes.git.shell.next_operation().is_none();

    // Assert
    assert!(matches!(list, CommandOutcome::Completed), "{list:?}");
    assert_eq!(view, Some(json!("list")));
    assert_eq!(tooltip, Some(json!("Stage All Shown")));
    assert!(none_started, "there is nothing shown to stage");
}
