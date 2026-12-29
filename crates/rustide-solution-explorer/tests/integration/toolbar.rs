//! Integration tests for the toolbar of [`rustide_solution_explorer::SolutionExplorer`]: how its buttons are drawn, and which are there for what is selected
//! (specs/solution-explorer/toolbar.md).

use gpui::{Modifiers, VisualTestContext, px, size};
use rustide_commands::CommandOutcome;
use rustide_theme::Theme;
use rustide_user_interface::{StatePart, to_color};
use serde_json::{Value, json};

use crate::search_shell::{SearchShell, bounds_of, click};

/// The button that shows files the project does not include (SETOOL-008).
const SHOW_ALL_FILES: &str = "solution-explorer.show-all-files";

/// The button that reads a project of the older format again (SETOOL-006).
const REFRESH: &str = "solution-explorer.refresh";

/// The button that switches file nesting (SETOOL-009).
const FILE_NESTING: &str = "solution-explorer.file-nesting";

/// The command of the mark at the right end of a toolbar that is too narrow: it opens the bar with the buttons left out (SETOOL-022).
const TOOLBAR_OVERFLOW: &str = "solution-explorer.toolbar-overflow";

/// The debug selector of that mark.
const OVERFLOW_MARK: &str = "solution-explorer.toolbar-overflow-button";

/// The debug selector of the bar with the buttons left out.
const OVERFLOW_BAR: &str = "solution-explorer.toolbar-overflow-bar";

/// Returns the commands of `entries` in order, leaving out separators.
fn commands_in(entries: Option<&Value>) -> Vec<String> {
    let entries = entries.and_then(Value::as_array).cloned().unwrap_or_default();
    entries.iter().filter_map(|entry| entry.get("command").and_then(Value::as_str).map(str::to_owned)).collect()
}

/// Returns the commands of the toolbar's buttons, in order.
fn buttons(shell: &SearchShell) -> Vec<String> {
    commands_in(shell.state().get("toolbar"))
}

/// Returns the commands of the buttons that the state says do not fit, in order, or `None` when it says nothing about that.
fn left_out(shell: &SearchShell) -> Option<Vec<String>> {
    let state = shell.state();
    let commands = state.pointer("/toolbarOverflow/leftOut")?.as_array()?;
    Some(commands.iter().filter_map(Value::as_str).map(str::to_owned).collect())
}

/// Returns whether the state says that the bar with the buttons left out is open.
fn is_bar_open(shell: &SearchShell) -> Option<bool> {
    shell.state().pointer("/toolbarOverflow/isOpen").and_then(Value::as_bool)
}

/// Returns the debug selector of the button of `command`.
fn button(command: &str) -> &'static str {
    Box::leak(format!("{command}-button").into_boxed_str())
}

/// Makes the main window `width` pixels wide, a quarter of which the Solution Explorer has, and lets it draw.
fn make_window_wide(window: &VisualTestContext, width: f32) {
    window.simulate_resize(size(px(width), px(800.0)));
    window.run_until_parked();
}

/// Returns whether a separator of the toolbar is drawn between the button of `command` and the mark.
fn has_separator_after(window: &mut VisualTestContext, command: &str) -> bool {
    let (last, mark) = (bounds_of(window, button(command)), bounds_of(window, OVERFLOW_MARK));
    let (quads, scale_factor) = window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
    let (left, right, middle) = (last.right().scale(scale_factor), mark.left().scale(scale_factor), last.center().y.scale(scale_factor));
    let color = to_color(Theme::dark().colors.separator);
    quads.iter().any(|quad| {
        let bounds = quad.bounds;
        quad.background.as_solid() == Some(color) && bounds.left() >= left && bounds.right() <= right && bounds.top() <= middle && bounds.bottom() >= middle
    })
}

/// Returns the key of the project whose row has the text `text`, not of a reference to it, or of the first row with that text when no project has it.
fn project_or_first_key(shell: &SearchShell, text: &str) -> String {
    let is_project = |row: &Value| row.get("kind").and_then(Value::as_str).is_some_and(|kind| kind.starts_with("Project("));
    let rows = shell.rows_in_parts_of(StatePart::MAXIMUM_COUNT);
    let project = rows.iter().find(|row| row.get("text") == Some(&json!(text)) && is_project(row));
    project.and_then(|row| row.get("key")).and_then(Value::as_str).map_or_else(|| shell.key(text), str::to_owned)
}

/// Covers SETOOL-021 and SETOOL-009: every button is higher than it is wide, and the box of File Nesting, which is on, is around its icon and not its arrow.
#[test]
fn render_when_a_solution_is_open_should_draw_buttons_of_one_height_and_a_checked_box_around_the_icon() {
    // Arrange
    let mut shell = SearchShell::with_solution().expect("the shell can be set up");

    // Act
    let mut window = shell.open_window();

    // Assert
    let collapse_all = bounds_of(&mut window, "solution-explorer.collapse-all-button");
    let file_nesting = bounds_of(&mut window, "solution-explorer.file-nesting-button");
    let checked_box = bounds_of(&mut window, "solution-explorer.file-nesting-checked-box");
    assert!(collapse_all.size.height > collapse_all.size.width, "{collapse_all:?}");
    assert_eq!((checked_box.origin, checked_box.size), (file_nesting.origin, collapse_all.size), "the box is as large as a button without an arrow");
    assert!(checked_box.right() < file_nesting.right(), "the arrow is outside: {checked_box:?}, {file_nesting:?}");
}

/// Covers SETOOL-002 and SETOOL-006: which buttons are there for the selected row. Sample.Library is a project of the older format and Sample.Library.Tests
/// could not be loaded.
#[test]
fn select_node_when_the_kind_of_the_row_changes_should_show_show_all_files_and_refresh_only_where_they_belong() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.load.evaluate_changed_project("Sample.Library", &["Services/OrderService.cs"], |project| project.is_sdk_style = false);
    shell.load.fail_project("Sample.Library.Tests");
    shell.context.run_until_parked();
    let solution = shell.rows().first().cloned().unwrap_or_default();
    shell.run_on("solution-explorer.expand-all-descendants", &solution);
    let not_loaded = shell.rows().into_iter().map(|row| row.trim_start().to_owned()).find(|row| row.starts_with("Sample.Library.Tests")).unwrap_or_default();
    let cases = [
        (solution.as_str(), true, false),
        ("docs", false, false),
        ("readme.md", false, false),
        ("Sample.App", true, false),
        ("Dependencies", true, false),
        ("Sample.Package (1.2.0)", true, false),
        ("Models", true, false),
        ("Customer.cs", true, false),
        ("Sample.Library", true, true),
        ("OrderService.cs", true, false),
        (&not_loaded, false, false),
    ];

    for (row, has_show_all_files, has_refresh) in cases {
        // Act
        let outcome = shell.run("solution-explorer.select-node", &[("node", &project_or_first_key(&shell, row))]);

        // Assert
        let mut expected = vec!["solution-explorer.switch-views", "solution-explorer.pending-changes-filter", "solution-explorer.sync-with-active-document"];
        expected.extend(has_refresh.then_some(REFRESH));
        expected.push("solution-explorer.collapse-all");
        expected.extend(has_show_all_files.then_some(SHOW_ALL_FILES));
        expected.extend([FILE_NESTING, "solution-explorer.properties", "solution-explorer.preview-selected-items"]);
        assert_eq!((outcome, buttons(&shell)), (CommandOutcome::Completed, expected.into_iter().map(str::to_owned).collect()), "row: {row}");
    }
}

/// Covers SETOOL-023 and SETOOL-002: a project that is still being loaded has no Show All Files, and gets it once it is loaded. With nothing selected the
/// button is there.
#[test]
fn state_when_the_selected_project_is_being_loaded_should_leave_show_all_files_out_until_it_is() {
    // Arrange
    let mut shell = SearchShell::new().expect("the shell can be set up");
    shell.open_solution();
    shell.load.read_solution();
    shell.context.run_until_parked();
    let has_show_all_files = || buttons(&shell).iter().any(|command| command == SHOW_ALL_FILES);
    let with_nothing_selected = (shell.selected(), has_show_all_files());

    // Act
    let outcome = shell.run_on("solution-explorer.select-node", "Sample.App");
    let while_loading = has_show_all_files();
    shell.load.finish_everything();
    shell.context.run_until_parked();

    // Assert
    assert_eq!(with_nothing_selected, (None, true));
    assert_eq!((outcome, while_loading), (CommandOutcome::Completed, false));
    assert_eq!((shell.selected().as_deref(), has_show_all_files()), (Some("Sample.App"), true));
}

/// Covers SETOOL-006 and AGENTS.md rule 30: Refresh is there, marked as not implemented, for a project of the older format, but not for its files or for a
/// project of the newer one.
#[test]
fn select_node_when_a_project_has_the_older_format_should_show_refresh_marked_as_not_implemented() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.load.evaluate_changed_project("Sample.Library", &["Lamp.cs"], |project| project.is_sdk_style = false);
    shell.context.run_until_parked();
    shell.run_on("solution-explorer.expand-node", "Sample.Library");
    let cases = [("Sample.Library", Some(json!(false))), ("Lamp.cs", None), ("Sample.App", None)];

    for (row, expected) in cases {
        // Act
        let outcome = shell.run_on("solution-explorer.select-node", row);

        // Assert
        let toolbar = shell.state().get("toolbar").and_then(Value::as_array).cloned().unwrap_or_default();
        let refresh = toolbar.iter().find(|entry| entry.get("command") == Some(&json!(REFRESH)));
        assert_eq!(outcome, CommandOutcome::Completed, "row: {row}");
        assert_eq!(refresh.and_then(|entry| entry.get("isImplemented")).cloned(), expected, "row: {row}");
    }
}

/// Covers SETOOL-007: the solution keeps its direct children, the nodes inside them are collapsed too, and a shown row is selected: the nearest one above a row
/// that is hidden now.
#[test]
fn collapse_all_when_the_selected_row_is_hidden_should_select_the_nearest_shown_row_above_it() {
    for (selected, expected) in [("MyCustomerHelper.cs", "Sample.Library"), ("readme.md", "docs"), ("Sample.App", "Sample.App")] {
        // Arrange
        let shell = SearchShell::with_solution().expect("the shell can be set up");
        let solution = shell.rows().first().cloned().unwrap_or_default();
        shell.run_on("solution-explorer.expand-all-descendants", &solution);
        let selecting = shell.run_on("solution-explorer.select-node", selected);

        // Act
        let outcome = shell.run("solution-explorer.collapse-all", &[]);

        // Assert
        let rows = shell.rows();
        assert_eq!([selecting, outcome], [const { CommandOutcome::Completed }; 2], "selected: {selected}");
        assert_eq!(rows, [solution.as_str(), "  docs", "  Sample.App", "  Sample.Library", "  Sample.Library.Tests"], "selected: {selected}");
        assert_eq!(shell.selected().as_deref(), Some(expected), "selected: {selected}");
        shell.run_on("solution-explorer.expand-node", "Sample.Library");
        assert_eq!(shell.expansion("Helpers").as_deref(), Some("collapsed"), "the nodes inside are collapsed too, selected: {selected}");
    }
}

/// Covers SETOOL-022: buttons are left out from the right, the mark shows only then, at the right of what is left, and no separator stands before it.
#[test]
fn render_when_the_window_is_too_narrow_should_leave_buttons_out_from_the_right_and_show_the_mark() {
    // Arrange
    let mut shell = SearchShell::with_solution().expect("the shell can be set up");
    let mut window = shell.open_window();
    let all = buttons(&shell);
    make_window_wide(&window, 1600.0);
    let wide = (left_out(&shell), window.debug_bounds(OVERFLOW_MARK));
    let mut counts = Vec::new();

    // The widths are so close together that the end of what is left falls between any two buttons, also beside a separator.
    for width in (0_u8..14).map(|step| f32::from(step).mul_add(40.0, 360.0)) {
        // Act
        make_window_wide(&window, width);

        // Assert
        let missing = left_out(&shell).expect("the state says which buttons are left out");
        let shown = all.strip_suffix(missing.as_slice()).expect("the buttons are left out from the right, in their order");
        let drawn: Vec<&String> = all.iter().filter(|command| window.debug_bounds(button(command)).is_some()).collect();
        assert_eq!(drawn, shown.iter().collect::<Vec<_>>(), "width: {width}");
        assert_eq!(window.debug_bounds(OVERFLOW_MARK).is_some(), !missing.is_empty(), "width: {width}, left out: {missing:?}");
        if let (Some(last), false) = (shown.last(), missing.is_empty()) {
            assert!(bounds_of(&mut window, button(last)).right() <= bounds_of(&mut window, OVERFLOW_MARK).left(), "width: {width}");
            assert!(!has_separator_after(&mut window, last), "width: {width}, last button: {last}");
        }
        counts.push(missing.len());
    }
    assert_eq!(wide, (Some(Vec::new()), None), "everything fits in a wide window");
    assert!(counts.is_sorted_by(|narrower, wider| narrower >= wider) && counts.first() > counts.last(), "a wider window leaves out fewer: {counts:?}");
}

/// Covers SETOOL-022 and AGENTS.md rule 45: a click on the mark opens the bar with the buttons left out, below the toolbar at the right edge and in one row; a
/// button in it works as in the toolbar and closes the bar.
#[test]
fn toolbar_overflow_when_a_button_in_the_bar_is_clicked_should_run_its_command_and_close_the_bar() {
    // Arrange
    let mut shell = SearchShell::with_solution().expect("the shell can be set up");
    let mut window = shell.open_window();
    make_window_wide(&window, 400.0);
    let missing = left_out(&shell).expect("the state says which buttons are left out");
    assert!(missing.iter().any(|command| command == FILE_NESTING), "File Nesting does not fit: {missing:?}");
    let mark = bounds_of(&mut window, OVERFLOW_MARK);

    // Act
    click(&mut window, OVERFLOW_MARK);
    let opened = is_bar_open(&shell);
    let bar = bounds_of(&mut window, OVERFLOW_BAR);
    let places: Vec<_> = missing.iter().map(|command| bounds_of(&mut window, button(command))).collect();
    let icon = bounds_of(&mut window, "solution-explorer.file-nesting-checked-box").center();
    window.simulate_click(icon, Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!(opened, Some(true));
    assert!(bar.top() >= mark.center().y && bar.left() < mark.left(), "the bar is below, at the right edge: {bar:?}, {mark:?}");
    let is_one_row = places.iter().all(|place| bar.contains(&place.center()) && places.iter().all(|other| other.top() == place.top()));
    assert!(is_one_row, "one row in the bar: {places:?}, {bar:?}");
    assert!(places.is_sorted_by(|left, right| left.right() <= right.left()), "the buttons keep their order: {places:?}");
    let toolbar = shell.state().get("toolbar").and_then(Value::as_array).cloned().unwrap_or_default();
    let is_nesting = toolbar.iter().find(|entry| entry.get("command") == Some(&json!(FILE_NESTING))).and_then(|entry| entry.get("isChecked"));
    assert_eq!(is_nesting, Some(&json!(false)), "the button in the bar switched nesting off");
    assert_eq!((is_bar_open(&shell), window.debug_bounds(OVERFLOW_BAR)), (Some(false), None), "the bar closed");
}

/// Covers SETOOL-022: the bar closes with Escape, with a click elsewhere and by command, and nothing else happens.
#[test]
fn toolbar_overflow_when_the_bar_is_left_should_close_it_and_change_nothing_else() {
    for way in ["Escape", "a click elsewhere", "the command"] {
        // Arrange
        let mut shell = SearchShell::with_solution().expect("the shell can be set up");
        let mut window = shell.open_window();
        make_window_wide(&window, 400.0);
        let before = shell.state();
        let opening = shell.run(TOOLBAR_OVERFLOW, &[]);
        let opened = is_bar_open(&shell);

        // Act
        match way {
            "Escape" => window.simulate_keystrokes("escape"),
            "a click elsewhere" => click(&mut window, "document-area"),
            _ => assert_eq!(shell.run("solution-explorer.close-toolbar-overflow", &[]), CommandOutcome::Completed),
        }
        window.run_until_parked();

        // Assert
        assert_eq!((opening, opened), (CommandOutcome::Completed, Some(true)), "way: {way}");
        assert_eq!(shell.state(), before, "way: {way}");
        assert_eq!(window.debug_bounds(OVERFLOW_BAR), None, "way: {way}");
    }
}
