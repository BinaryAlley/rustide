//! Integration tests for opening project files from the Solution Explorer: by its command, with Enter and with a double click, as the setting of SETREE-034
//! says, and for the arrow keys that expand projects in their place.

use std::{fs, path::Path};

use gpui::{MouseButton, MouseDownEvent, MouseUpEvent, VisualTestContext};
use rustide_commands::{CommandAvailability, CommandId, CommandOutcome};
use rustide_theme::Theme;
use rustide_user_interface::{CommandDispatcher, SettingsRegistry, StateRegistry};
use serde_json::{Value, json};

use crate::search_shell::{Focus, PAUSE, SOLUTION_ROW, SearchShell, bounds_of, point_at, row_selector, wait};

/// The command that opens a project file (SETREE-034).
const EDIT_PROJECT_FILE: &str = "solution-explorer.edit-project-file";

/// The command that opens a file.
const OPEN: &str = "solution-explorer.open";

/// The setting that opens project files with Enter and a double click (SETREE-034).
const OPEN_PROJECT_FILES: &str = "solution-explorer.open-project-files-with-enter-or-double-click";

/// The command that selects a node.
const SELECT_NODE: &str = "solution-explorer.select-node";

/// The command that expands a node.
const EXPAND_NODE: &str = "solution-explorer.expand-node";

/// Returns the shell with the sample solution loaded, the window, and the focus in the tree.
fn open_shell() -> Result<(SearchShell, VisualTestContext), String> {
    let mut shell = SearchShell::with_solution()?;
    let window = shell.open_window();
    Ok((shell, window))
}

/// Returns the key of the first row below the node called `parent` whose text is `text`.
fn key_below(shell: &SearchShell, parent: &str, text: &str) -> Option<String> {
    let state = shell.state();
    let rows = state.get("rows")?.as_array()?;
    let start = rows.iter().position(|row| row.get("text") == Some(&json!(parent)))?;
    rows.iter().skip(start + 1).find(|row| row.get("text") == Some(&json!(text)))?.get("key")?.as_str().map(str::to_owned)
}

/// Double-clicks the first row whose text is `text`. The test fails when there is none, because no row is drawn at the last index there is.
fn double_click(shell: &SearchShell, window: &mut VisualTestContext, text: &str) {
    let index = shell.state().get("rows").and_then(Value::as_array).and_then(|rows| rows.iter().position(|row| row.get("text") == Some(&json!(text))));
    let position = bounds_of(window, row_selector(index.unwrap_or(usize::MAX))).center();
    for click_count in [1, 2] {
        window.simulate_event(MouseDownEvent { button: MouseButton::Left, position, click_count, ..MouseDownEvent::default() });
        window.simulate_event(MouseUpEvent { button: MouseButton::Left, position, click_count, ..MouseUpEvent::default() });
        window.run_until_parked();
    }
}

/// Selects the first row whose text is `text` and presses `keys` in the tree.
fn press_on(shell: &SearchShell, window: &mut VisualTestContext, text: &str, keys: &str) {
    shell.run_on(SELECT_NODE, text);
    window.simulate_keystrokes(keys);
    window.run_until_parked();
}

/// Covers SETREE-034, NOTDONE-001 and ADR 0004.
#[test]
fn create_when_called_should_register_the_command_and_the_setting_for_project_files() {
    // Act
    let shell = SearchShell::new().expect("the shell can be set up");

    // Assert
    let command = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(EDIT_PROJECT_FILE)));
    let parameters: Option<Vec<(&str, bool)>> =
        command.as_ref().map(|command| command.parameters.iter().map(|parameter| (parameter.name, parameter.is_required)).collect());
    assert_eq!(command.map(|command| command.availability), Some(CommandAvailability::Available));
    assert_eq!(parameters, Some(vec![("node", false)]), "like the command that opens a file");
    let settings = shell.context.read(SettingsRegistry::settings);
    assert!(settings.iter().any(|(name, description)| *name == OPEN_PROJECT_FILES && !description.is_empty()), "settings: {settings:?}");
}

/// Covers SETREE-034 and SECTX-012: the command opens the project file of the given node or the selected one, and expands nothing.
#[test]
fn edit_project_file_when_run_should_open_the_project_file_and_leave_the_tree_as_it_was() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    let rows = shell.rows();

    // Act
    let given = shell.run_on(EDIT_PROJECT_FILE, "Sample.App");
    let focus = shell.focus(&mut window);
    shell.run_on(SELECT_NODE, "Sample.Library");
    let selected = shell.run(EDIT_PROJECT_FILE, &[]);

    // Assert
    assert_eq!((given, selected), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(shell.opened(), ["Sample.App.csproj", "Sample.Library.csproj"]);
    assert_eq!(focus, Focus::Document("Sample.App.csproj".to_owned()), "the editor gets the focus");
    assert_eq!(shell.rows(), rows, "opening the file expands nothing");
}

/// Covers SETREE-034: the command refuses what is no project, as the one that opens files goes on to refuse projects, and the reason names the node.
#[test]
fn edit_project_file_when_the_node_is_no_project_should_refuse_it_and_open_nothing() {
    // Arrange
    let (shell, _window) = open_shell().expect("the shell can be set up");
    for text in ["docs", "Sample.App"] {
        shell.run_on(EXPAND_NODE, text);
    }
    let cases = [
        (EDIT_PROJECT_FILE, SOLUTION_ROW),
        (EDIT_PROJECT_FILE, "docs"),
        (EDIT_PROJECT_FILE, "readme.md"),
        (EDIT_PROJECT_FILE, "Dependencies"),
        (EDIT_PROJECT_FILE, "Models"),
        (OPEN, "Sample.App"),
    ];

    for (command, text) in cases {
        // Act
        let outcome = shell.run_on(command, text);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains(text)), "{command} on {text}: {outcome:?}");
    }
    let unknown = shell.run(EDIT_PROJECT_FILE, &[("node", "no-such-node")]);
    assert!(matches!(&unknown, CommandOutcome::Failed { message } if message.contains("no-such-node")), "{unknown:?}");
    assert_eq!(shell.opened(), Vec::<String>::new());
}

/// Covers SETREE-034 without a solution and without a selection.
#[test]
fn edit_project_file_when_there_is_no_node_to_use_should_fail() {
    // Arrange
    let empty = SearchShell::new().expect("the shell can be set up");

    // Act
    let outcome = empty.run(EDIT_PROJECT_FILE, &[]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert_eq!(empty.opened(), Vec::<String>::new());
}

/// Covers SETREE-033 and SETREE-034 with the default: Enter and a double click open the project file, and the project stays as expanded as it was.
#[test]
fn enter_and_double_click_when_on_a_project_should_open_its_file_and_expand_nothing() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    shell.run_on(EXPAND_NODE, "Sample.Library");
    let rows = shell.rows();

    // Act
    press_on(&shell, &mut window, "Sample.App", "enter");
    let after_enter = shell.focus(&mut window);
    double_click(&shell, &mut window, "Sample.Library");
    let after_double_click = shell.focus(&mut window);
    double_click(&shell, &mut window, "Sample.Library.Tests");

    // Assert
    assert_eq!(shell.opened(), ["Sample.App.csproj", "Sample.Library.csproj", "Sample.Library.Tests.csproj"]);
    assert_eq!(after_enter, Focus::Document("Sample.App.csproj".to_owned()), "the editor gets the focus");
    assert_eq!(after_double_click, Focus::Document("Sample.Library.csproj".to_owned()), "the editor gets the focus");
    assert_eq!(shell.rows(), rows, "opening the file does not change what is expanded");
    assert_eq!(shell.selected().as_deref(), Some("Sample.Library.Tests"));
}

/// Covers SETREE-033: a double click goes on to expand and collapse the other nodes with children, and does nothing to the solution.
#[test]
fn double_click_when_on_another_node_should_expand_and_collapse_it_but_not_the_solution() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");

    // Act
    double_click(&shell, &mut window, "docs");
    let expanded = shell.expansion("docs");
    double_click(&shell, &mut window, "docs");
    let collapsed = shell.expansion("docs");
    let (rows, status) = (shell.rows(), shell.status());
    double_click(&shell, &mut window, SOLUTION_ROW);

    // Assert
    assert_eq!((expanded.as_deref(), collapsed.as_deref()), (Some("expanded"), Some("collapsed")));
    assert_eq!((shell.rows(), shell.status()), (rows, status), "the solution is always expanded, and nothing is said about it");
    assert_eq!(shell.opened(), Vec::<String>::new());
}

/// Covers SETREE-034 with the setting off: Enter and a double click expand and collapse the project, and the setting takes effect at once.
#[test]
fn enter_and_double_click_when_the_setting_is_off_should_expand_and_collapse_the_project() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    shell.choose_setting(OPEN_PROJECT_FILES, json!(false));

    // Act
    press_on(&shell, &mut window, "Sample.App", "enter");
    let entered = shell.expansion("Sample.App");
    window.simulate_keystrokes("enter");
    let entered_again = shell.expansion("Sample.App");
    double_click(&shell, &mut window, "Sample.App");
    let clicked = shell.expansion("Sample.App");
    double_click(&shell, &mut window, "Sample.App");
    let clicked_again = shell.expansion("Sample.App");
    let opened = shell.opened();
    let by_command = shell.run_on(EDIT_PROJECT_FILE, "Sample.Library");
    shell.choose_setting(OPEN_PROJECT_FILES, json!(true));
    double_click(&shell, &mut window, "Sample.App");

    // Assert
    let seen = [entered, entered_again, clicked, clicked_again];
    assert_eq!(seen.each_ref().map(Option::as_deref), [Some("expanded"), Some("collapsed"), Some("expanded"), Some("collapsed")]);
    assert_eq!(opened, Vec::<String>::new());
    assert_eq!(by_command, CommandOutcome::Completed, "the command does not depend on the setting");
    assert_eq!(shell.opened(), ["Sample.Library.csproj", "Sample.App.csproj"], "on again, a double click opens the file at once");
    assert_eq!(shell.expansion("Sample.App").as_deref(), Some("collapsed"));
}

/// Covers SETREE-034 and ADR 0004: what the settings file says counts, unless it is neither on nor off.
#[test]
fn enter_when_the_settings_file_says_what_it_does_to_projects_should_follow_it() {
    // Arrange
    let cases = [
        ("off", json!(false), false),
        ("on", json!(true), true),
        ("a word", json!("false"), true),
        ("a number", json!(0), true),
        ("nothing", Value::Null, true),
    ];

    for (case, value, opens) in cases {
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        fs::write(folder.path().join("settings.json"), json!({ OPEN_PROJECT_FILES: value }).to_string()).expect("the settings file can be written");
        let (shell, mut window) = open_shell().expect("the shell can be set up");
        shell.context.update(|app| SettingsRegistry::start(app, Some(folder.path().to_path_buf())));
        shell.context.run_until_parked();

        // Act
        press_on(&shell, &mut window, "Sample.App", "enter");

        // Assert
        assert_eq!(shell.opened() == ["Sample.App.csproj"], opens, "case: {case}");
        assert_eq!(shell.expansion("Sample.App").as_deref(), Some(if opens { "collapsed" } else { "expanded" }), "case: {case}");
    }
}

/// Covers SETREE-043: a file from outside the project's folder has the arrow over the lower left of its icon, and the state says so; the project's own have
/// not.
#[test]
fn render_when_a_file_is_linked_from_outside_the_project_should_have_an_arrow_over_its_icon() {
    // Arrange
    let mut shell = SearchShell::with_solution().expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.load.evaluate_project_with("Sample.Library", &["Own.cs"]);
    shell.context.run_until_parked();
    shell.run_on(EXPAND_NODE, "Sample.Library");
    window.run_until_parked();
    let is_drawn_without_a_link = window.debug_bounds("icon-linked-file-arrow").is_some();

    // Act
    shell.load.evaluate_project_with("Sample.Library", &["Own.cs", "../Shared/Linked.yaml"]);
    shell.context.run_until_parked();
    window.run_until_parked();

    // Assert
    let is_linked = |text: &str| shell.row(text).and_then(|row| row.get("isLinked").cloned());
    assert!(!is_drawn_without_a_link);
    assert_eq!((is_linked("Own.cs"), is_linked("Linked.yaml"), is_linked("Sample.Library")), (Some(json!(false)), Some(json!(true)), Some(json!(false))));
    let index = shell.rows().iter().position(|row| row.trim() == "Linked.yaml").expect("the file is shown");
    let row = bounds_of(&mut window, row_selector(index));
    let arrow = window.debug_bounds("icon-linked-file-arrow").expect("the arrow is drawn");
    assert!(row.contains(&arrow.center()), "the arrow is in the row of the linked file: {arrow:?}, {row:?}");
    assert_eq!(Some(arrow), window.debug_bounds("icon-yaml-file"), "it lies over the icon");
}

/// Covers SETREE-034: a project file opens also while its project still loads.
#[test]
fn enter_when_the_project_is_loading_should_open_its_file() {
    // Arrange
    let mut shell = SearchShell::new().expect("the shell can be set up");
    shell.open_solution();
    shell.load.read_solution();
    shell.context.run_until_parked();
    let mut window = shell.open_window();

    // Act: the rows are the solution, docs, Sample.App and others.
    window.simulate_keystrokes("down down down enter");
    window.run_until_parked();

    // Assert
    let app_file = "Sample.App.csproj".to_owned();
    assert_eq!((shell.opened(), shell.focus(&mut window)), (vec![app_file.clone()], Focus::Document(app_file)));
}

/// Covers SETREE-033, SETREE-034 and SETREE-042: Enter and a double click on a project that failed to load show and hide the row below it and open nothing,
/// whatever the setting says, and its file still opens by the command.
#[test]
fn enter_and_double_click_when_the_project_failed_to_load_should_show_and_hide_its_row() {
    for opens in [true, false] {
        // Arrange
        let mut shell = SearchShell::with_solution().expect("the shell can be set up");
        shell.choose_setting(OPEN_PROJECT_FILES, json!(opens));
        shell.load.fail_project("Sample.App");
        shell.context.run_until_parked();
        let mut window = shell.open_window();
        let name = "Sample.App (unloaded)";
        let shown = |after: &SearchShell| after.rows().iter().filter(|row| row.trim() == name).cloned().collect::<Vec<_>>();
        let collapsed = shown(&shell);

        // Act
        press_on(&shell, &mut window, name, "enter");
        let expanded = shown(&shell);
        press_on(&shell, &mut window, name, "down enter");
        let on_its_row = shown(&shell);
        press_on(&shell, &mut window, name, "enter");
        let hidden_again = shown(&shell);
        double_click(&shell, &mut window, name);
        let after_double_click = shown(&shell);

        // Assert
        assert_eq!(collapsed, [format!("  {name}")], "setting: {opens}");
        assert_eq!(expanded, [format!("  {name}"), format!("    {name}")], "setting: {opens}");
        assert_eq!((&on_its_row, &after_double_click), (&expanded, &expanded), "setting: {opens}");
        assert_eq!(hidden_again, collapsed, "setting: {opens}");
        assert_eq!(shell.opened(), Vec::<String>::new(), "setting: {opens}");
        assert_eq!(shell.run_on(EDIT_PROJECT_FILE, name), CommandOutcome::Completed);
        assert_eq!(shell.opened(), ["Sample.App.csproj"], "setting: {opens}");
    }
}

/// Covers SETREE-042: the row below a project that failed to load says why in its tooltip, though its text is not cut off, on one line per line of the reason;
/// the project's own row has no tooltip.
#[test]
fn hover_when_on_the_row_below_a_project_that_failed_to_load_should_show_why() {
    // Arrange
    let mut shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.load.fail_project_with("Sample.App", "The SDK was not found.\r\n\r\nIt is named in global.json.\n");
    shell.context.run_until_parked();
    let name = "Sample.App (unloaded)";
    shell.run_on(EXPAND_NODE, name);
    let mut window = shell.open_window();
    let project_row = shell.rows().iter().position(|row| row.trim() == name).expect("the project has a row");
    let hover = |drawn: &mut VisualTestContext, row: usize| {
        point_at(drawn, "solution-explorer.collapse-all-button");
        let position = bounds_of(drawn, row_selector(row)).center();
        drawn.simulate_mouse_move(position, None, gpui::Modifiers::none());
        wait(drawn, PAUSE);
        drawn.debug_bounds("tooltip")
    };

    // Act
    let on_the_project = hover(&mut window, project_row);
    let on_the_row_below = hover(&mut window, project_row + 1);

    // Assert
    let tooltips: Vec<Option<Value>> = shell.part(None, None)["rows"].as_array().into_iter().flatten().map(|row| row.get("tooltip").cloned()).collect();
    let line_height = f64::from(Theme::dark().metrics.tooltip_height.get());
    assert_eq!(on_the_project, None);
    let shown = on_the_row_below.expect("the row has a tooltip");
    assert!((f64::from(shown.size.height) - 2.0 * line_height).abs() < 0.5, "two lines: {shown:?}");
    assert!(shown.top() >= bounds_of(&mut window, row_selector(project_row + 1)).bottom(), "below the row: {shown:?}");
    assert_eq!(tooltips.get(project_row), Some(&Some(Value::Null)), "the state says that the project has none");
    assert_eq!(tooltips.get(project_row + 1), Some(&Some(json!("The SDK was not found.\nIt is named in global.json."))));
}

/// Covers SETREE-042: the tooltip follows the reason, and is gone with it.
#[test]
fn state_when_a_project_fails_for_another_reason_should_have_the_new_one() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    let below = |after: &SearchShell| {
        let rows = after.state().get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
        rows.iter().find(|row| row.get("kind") == Some(&json!("UnloadedProjectText"))).and_then(|row| row.get("tooltip").cloned())
    };
    shell.load.fail_project_with("Sample.App", "first");
    shell.context.run_until_parked();
    shell.run_on(EXPAND_NODE, "Sample.App (unloaded)");
    let first = below(&shell);

    // Act
    shell.load.fail_project_with("Sample.App", "second");
    shell.context.run_until_parked();
    let second = below(&shell);
    shell.load.fail_project_with("Sample.App", " \n\t\n");
    shell.context.run_until_parked();
    let without_words = below(&shell);

    // Assert
    assert_eq!((first, second), (Some(json!("first")), Some(json!("second"))));
    assert_eq!(without_words, Some(Value::Null), "there is nothing to show");
}

/// Covers SETREE-034 and SESEARCH-026: in the searched tree it is the same.
#[test]
fn enter_and_double_click_when_on_a_project_in_the_searched_tree_should_open_its_file() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    shell.search_for("order");
    let rows = shell.rows();

    // Act
    press_on(&shell, &mut window, "Sample.Library", "enter");
    double_click(&shell, &mut window, "Sample.App");

    // Assert
    assert_eq!(shell.opened(), ["Sample.Library.csproj", "Sample.App.csproj"]);
    assert_eq!(shell.rows(), rows, "the results stay as they were");
}

/// Covers SETREE-034 and NAVHIST-024: opening a project file records the explorer with the project selected, and then the file, as opening any file does.
#[test]
fn edit_project_file_when_run_should_record_the_explorer_and_then_the_file() {
    // Arrange
    let (shell, _window) = open_shell().expect("the shell can be set up");
    shell.run_on(SELECT_NODE, "Sample.App");

    // Act
    shell.run(EDIT_PROJECT_FILE, &[]);

    // Assert
    let history = shell.context.read(|app| StateRegistry::read(app, "shell.navigation-history")).unwrap_or_default();
    let rows = history.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let kinds: Vec<Option<&str>> = rows.iter().map(|row| row.get("kind").and_then(Value::as_str)).collect();
    assert_eq!(kinds, [Some("document"), Some("toolWindow")], "history: {history}");
    assert_eq!(rows.get(1).and_then(|row| row.get("selectedItem")), Some(&json!(shell.key("Sample.App"))), "history: {history}");
}

/// Covers SETREE-034: Right Arrow expands a node and then goes to its first child, Left Arrow collapses it and goes to its parent, with either value of the
/// setting, and neither does anything to the solution or at the end of a branch.
#[test]
fn right_and_left_when_pressed_in_the_tree_should_expand_collapse_and_walk_it() {
    for opens_project_files in [true, false] {
        // Arrange
        let (shell, mut window) = open_shell().expect("the shell can be set up");
        shell.choose_setting(OPEN_PROJECT_FILES, json!(opens_project_files));
        shell.run("solution-explorer.preview-selected-items", &[]);
        shell.run_on(SELECT_NODE, "docs");
        let steps = [
            ("right", "docs", Some("expanded")),
            ("right", "Big Customer Notes.txt", None),
            ("right", "Big Customer Notes.txt", None),
            ("left", "docs", Some("expanded")),
            ("left", "docs", Some("collapsed")),
            ("down", "Sample.App", Some("collapsed")),
            ("right", "Sample.App", Some("expanded")),
            ("right", "Dependencies", Some("collapsed")),
            ("right", "Dependencies", Some("expanded")),
            ("left", "Dependencies", Some("collapsed")),
            ("left", "Sample.App", Some("expanded")),
            ("left", "Sample.App", Some("collapsed")),
            ("left", SOLUTION_ROW, None),
            ("left", SOLUTION_ROW, None),
            ("right", SOLUTION_ROW, None),
        ];

        for (index, (key, selected, expansion)) in steps.into_iter().enumerate() {
            // Act
            window.simulate_keystrokes(key);
            window.run_until_parked();

            // Assert
            let case = format!("step {index}, {key}, opens project files: {opens_project_files}");
            assert_eq!(shell.selected().as_deref(), Some(selected), "{case}");
            if let Some(expansion) = expansion {
                assert_eq!(shell.expansion(selected).as_deref(), Some(expansion), "{case}");
            }
        }
        assert_eq!(shell.focus(&mut window), Focus::Tree);
        assert_eq!(shell.opened(), Vec::<String>::new());
        assert!(shell.rows().len() > 1, "the solution stays expanded");
    }
}

/// Covers SETREE-034 and SESEARCH-026: Right and Left Arrow do the same in the searched tree.
#[test]
fn right_and_left_when_pressed_in_the_searched_tree_should_expand_collapse_and_walk_it() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    shell.search_for("order");
    shell.run_on(SELECT_NODE, "CustomerOrder.cs");
    let steps = [
        ("left", "Models", "expanded"),
        ("left", "Models", "collapsed"),
        ("left", "Sample.App", "expanded"),
        ("right", "Models", "collapsed"),
        ("right", "Models", "expanded"),
    ];

    for (index, (key, selected, expansion)) in steps.into_iter().enumerate() {
        // Act
        window.simulate_keystrokes(key);
        window.run_until_parked();

        // Assert
        assert_eq!(shell.selected().as_deref(), Some(selected), "step {index}, {key}");
        assert_eq!(shell.expansion(selected).as_deref(), Some(expansion), "step {index}, {key}");
    }
    window.simulate_keystrokes("right");
    assert_eq!(shell.selected().as_deref(), Some("CustomerOrder.cs"));
}

/// Covers SETREE-034: the arrow keys scroll the row they select into view.
#[test]
fn left_when_the_parent_is_out_of_view_should_scroll_it_into_view() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    let names: Vec<String> = (0..300).map(|index| format!("Invoice{index:03}.cs")).collect();
    shell.load.evaluate_project_with("Sample.Library", &names.iter().map(String::as_str).collect::<Vec<_>>());
    shell.context.run_until_parked();
    shell.run_on(EXPAND_NODE, "Sample.Library");
    shell.run_on(SELECT_NODE, "Invoice299.cs");
    window.run_until_parked();
    let project_row = shell.rows().iter().position(|row| row.trim() == "Sample.Library").expect("the project has a row");
    let is_drawn_before = window.debug_bounds(row_selector(project_row)).is_some();

    // Act
    window.simulate_keystrokes("left");
    window.run_until_parked();

    // Assert
    assert!(!is_drawn_before, "the parent was out of view");
    assert_eq!(shell.selected().as_deref(), Some("Sample.Library"));
    assert!(window.debug_bounds(row_selector(project_row)).is_some(), "the parent is in view");
}

/// Covers NOTDONE-001 and SECTX-012: the row in a project's context menu is not marked as not implemented any more, and it opens the file.
#[test]
fn context_menu_when_opened_on_a_project_should_show_edit_project_file_as_working() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    let index = shell.rows().iter().position(|row| row.trim() == "Sample.App").expect("the project has a row");
    let position = bounds_of(&mut window, row_selector(index)).center();

    // Act
    window.simulate_mouse_down(position, MouseButton::Right, gpui::Modifiers::none());
    window.run_until_parked();

    // Assert
    let state = shell.state();
    let menu = state.get("contextMenu").cloned().unwrap_or_default();
    let is_implemented = find_row(&menu, EDIT_PROJECT_FILE).and_then(|row| row.get("isImplemented").cloned());
    assert_eq!(is_implemented, Some(json!(true)), "menu: {menu}");
}

/// Returns the first object in `value`, at any depth, whose command is `command`.
fn find_row<'value>(value: &'value Value, command: &str) -> Option<&'value Value> {
    match value {
        Value::Object(fields) if fields.get("command") == Some(&json!(command)) => Some(value),
        Value::Object(fields) => fields.values().find_map(|field| find_row(field, command)),
        Value::Array(items) => items.iter().find_map(|item| find_row(item, command)),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => None,
    }
}

/// Covers SETREE-034: the node's key tells apart two nodes with the same name, so the project is found by its key, not by its text.
#[test]
fn edit_project_file_when_a_reference_has_the_projects_name_should_refuse_the_reference() {
    // Arrange: Sample.App refers to the project Sample.Library, so its references have a node of that name.
    let (shell, _window) = open_shell().expect("the shell can be set up");
    for text in ["Sample.App", "Dependencies", "Projects"] {
        shell.run_on(EXPAND_NODE, text);
    }
    let reference = key_below(&shell, "Projects", "Sample.Library").expect("the reference has a row");

    // Act
    let outcome = shell.run(EDIT_PROJECT_FILE, &[("node", &reference)]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert_eq!(shell.opened(), Vec::<String>::new());
}

/// Covers SETREE-034: the file that opens is the project file itself.
#[test]
fn edit_project_file_when_run_should_open_the_file_at_the_projects_path() {
    // Arrange
    let (shell, _window) = open_shell().expect("the shell can be set up");

    // Act
    shell.run_on(EDIT_PROJECT_FILE, "Sample.App");

    // Assert
    let documents = shell.context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or_default();
    let active = documents.get("active").and_then(Value::as_str).map(Path::new);
    assert_eq!(active, Some(shell.load.project_path("Sample.App").as_path()));
}
