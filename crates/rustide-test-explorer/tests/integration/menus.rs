//! Integration tests for the menus of the Test Explorer's window (TESTEXP-030, TESTEXP-060 and TESTEXP-070) and for the Test menu (TESTEXP-071), read as
//! automation reads them.

use std::path::Path;

use gpui::{Modifiers, MouseButton, px};
use rustide_commands::{CommandId, CommandOutcome, shortcut_keystrokes};
use rustide_user_interface::CommandDispatcher;
use serde_json::{Value, json};

use crate::test_explorer_shell::{TestExplorerShell, bounds_of, press, press_on, sample_tests};

/// What a row of a menu is expected to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    /// A row that runs the command with this identifier: its label, shortcut and icon.
    Runs(&'static str, &'static str, Option<&'static str>, Option<&'static str>),
    /// A red row that runs the command with this identifier, which does nothing yet: its label, shortcut and icon.
    Red(&'static str, &'static str, Option<&'static str>, Option<&'static str>),
    /// A red row that opens a menu of its own, with this label and these rows.
    RedMenu(&'static str, &'static [Self]),
    /// A separator line.
    Line,
}

/// The rows of Configure Run Settings (TESTEXP-070).
const RUN_SETTINGS: [Row; 2] = [
    Row::Red("test.toggle-auto-detect-run-settings", "Auto Detect runsettings Files", None, None),
    Row::Red("test.select-run-settings-file", "Select Solution Wide runsettings File", None, Some("gear")),
];

/// The rows of "Processor Architecture for `AnyCPU` Projects" (TESTEXP-070).
const ARCHITECTURES: [Row; 4] = [
    Row::Red("test.set-processor-architecture-auto", "Auto", None, None),
    Row::Red("test.set-processor-architecture-x86", "x86", None, None),
    Row::Red("test.set-processor-architecture-x64", "x64", None, None),
    Row::Red("test.set-processor-architecture-arm64", "ARM64", None, None),
];

/// The Test menu (TESTEXP-071).
const TEST_MENU: [Row; 13] = [
    Row::Runs("test.run-all", "Run All Tests", Some("Ctrl+R, A"), Some("run-all-tests-in-view")),
    Row::Runs("test.repeat-last-run", "Repeat Last Run", Some("Ctrl+R, L"), Some("repeat-last-run")),
    Row::Red("test.debug-all", "Debug All Tests", Some("Ctrl+R, Ctrl+A"), None),
    Row::Red("test.debug-last-run", "Debug Last Run", Some("Ctrl+R, D"), None),
    Row::Runs("test.clear-all-results", "Clear All Test Results", Some("Ctrl+R, Del"), None),
    Row::Line,
    Row::RedMenu("Configure Run Settings", &RUN_SETTINGS),
    Row::RedMenu("Processor Architecture for AnyCPU Projects", &ARCHITECTURES),
    Row::Red("test.toggle-play-sound", "Play a Sound When Tests Finish Running", Some("Ctrl+R, S"), None),
    Row::Line,
    Row::Runs("view.test-explorer", "Test Explorer", Some("Ctrl+E, T"), Some("test-explorer")),
    Row::Line,
    Row::Runs("test.options", "Options...", None, Some("gear")),
];

/// The menu of the Run button (TESTEXP-030).
const RUN_MENU: [Row; 14] = [
    Row::Runs("test.run", "Run", Some("Ctrl+R, T"), Some("run-tests")),
    Row::Runs("test.run-all-in-view", "Run All Tests In View", Some("Ctrl+R, V"), Some("run-all-tests-in-view")),
    Row::Runs("test.run-failed", "Run Failed Tests", Some("Ctrl+R, F"), Some("run-failed-tests")),
    Row::Runs("test.run-not-run", "Run Not Run Tests", Some("Ctrl+R, N"), None),
    Row::Runs("test.run-passed", "Run Passed Tests", Some("Ctrl+R, P"), None),
    Row::Runs("test.repeat-last-run", "Repeat Last Run", Some("Ctrl+R, L"), Some("repeat-last-run")),
    Row::Red("test.run-until-failure", "Run Until Failure", Some("Ctrl+R, U"), None),
    Row::Line,
    Row::Red("test.debug", "Debug", Some("Ctrl+R, Ctrl+T"), Some("debug-tests")),
    Row::Red("test.debug-all-in-view", "Debug All Tests In View", Some("Ctrl+R, Ctrl+V"), None),
    Row::Red("test.debug-last-run", "Debug Last Run", Some("Ctrl+R, D"), None),
    Row::Line,
    Row::Runs("test.clear-results", "Clear Test Results", Some("Del"), None),
    Row::Runs("test.clear-all-results-in-view", "Clear All Test Results In View", Some("Shift+Del"), None),
];

/// The menu of the Options button (TESTEXP-070).
const OPTIONS_MENU: [Row; 8] = [
    Row::RedMenu("Configure Run Settings", &RUN_SETTINGS),
    Row::Red("test.toggle-run-after-build", "Run Tests After Build", None, None),
    Row::RedMenu("Processor Architecture for AnyCPU Projects", &ARCHITECTURES),
    Row::Red("test.toggle-run-in-parallel", "Run Tests In Parallel", None, None),
    Row::Red("test.toggle-play-sound", "Play a Sound When Tests Finish Running", Some("Ctrl+R, S"), None),
    Row::RedMenu("Columns", &[]),
    Row::Red("test.toggle-wrap-text", "Wrap Text in Summary Pane", None, None),
    Row::Runs("test.options", "Options...", None, Some("gear")),
];

/// The menu of the Open Playlist File button (TESTEXP-002).
const PLAYLIST_MENU: [Row; 1] = [Row::Red("test.open-playlist-file", "Open Playlist File...", None, Some("open-playlist-file"))];

/// The rows of Add to Playlist (TESTEXP-060).
const ADD_TO_PLAYLIST: [Row; 1] = [Row::Red("test.add-to-playlist", "New Playlist", None, None)];

/// The context menu of a test (TESTEXP-060).
const TEST_CONTEXT_MENU: [Row; 10] = [
    Row::Runs("test.run", "Run", Some("Ctrl+R, T"), Some("run-tests")),
    Row::Red("test.debug", "Debug", Some("Ctrl+R, Ctrl+T"), Some("debug-tests")),
    Row::Red("test.run-until-failure", "Run Until Failure", Some("Ctrl+R, U"), None),
    Row::Runs("test.clear-results", "Clear Test Results", Some("Del"), None),
    Row::Line,
    Row::RedMenu("Add to Playlist", &ADD_TO_PLAYLIST),
    Row::Line,
    Row::Red("test.open-test-log", "Open Test Log", Some("Ctrl+L"), None),
    Row::Line,
    Row::Runs("test.go-to-test", "Go To Test", Some("F12"), None),
];

/// The context menu of a group (TESTEXP-060).
const GROUP_CONTEXT_MENU: [Row; 13] = [
    Row::Runs("test.run", "Run", Some("Ctrl+R, T"), Some("run-tests")),
    Row::Red("test.debug", "Debug", Some("Ctrl+R, Ctrl+T"), Some("debug-tests")),
    Row::Red("test.run-until-failure", "Run Until Failure", Some("Ctrl+R, U"), None),
    Row::Runs("test.clear-results", "Clear Test Results", Some("Del"), None),
    Row::Line,
    Row::RedMenu("Add to Playlist", &ADD_TO_PLAYLIST),
    Row::Line,
    Row::Runs("test.expand", "Expand", Some("Ctrl+Right Arrow"), None),
    Row::Runs("test.collapse", "Collapse", Some("Ctrl+Left Arrow"), None),
    Row::Line,
    Row::Red("test.open-test-log", "Open Test Log", Some("Ctrl+L"), None),
    Row::Line,
    Row::Runs("test.go-to-test", "Go To Test", Some("F12"), None),
];

/// Returns the rows of the Test menu, as the state `shell.menus` lists it, and whether its title is drawn as implemented.
fn test_menu(shell: &TestExplorerShell) -> (Vec<Value>, Value) {
    let menus = shell.state("shell.menus");
    let menu = menus.as_array().and_then(|all| all.iter().find(|menu| menu.get("label") == Some(&json!("Test")))).cloned().unwrap_or_default();
    (menu.get("rows").and_then(Value::as_array).cloned().unwrap_or_default(), menu.get("isImplemented").cloned().unwrap_or_default())
}

/// Returns the kind of the open menu of the window, or `null` when none is open.
fn open_kind(shell: &TestExplorerShell) -> Value {
    shell.window_state("openMenu").get("kind").cloned().unwrap_or_default()
}

/// Returns the rows of the open menu of the window.
fn open_rows(shell: &TestExplorerShell) -> Vec<Value> {
    shell.window_state("openMenu").get("rows").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns the icon of the command that `row` runs.
fn icon_of(shell: &TestExplorerShell, row: &Value) -> Option<&'static str> {
    let commands = shell.context.read(CommandDispatcher::commands);
    commands.into_iter().find(|command| row.get("command") == Some(&json!(command.id.as_str()))).and_then(|command| command.icon)
}

/// Returns how `rows` differ from `expected`, one line for each difference. `place` says where the rows are.
fn differences(shell: &TestExplorerShell, rows: &[Value], expected: &[Row], place: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    if rows.len() != expected.len() {
        found.push(format!("{place}: there are {} rows, not {}", rows.len(), expected.len()));
    }
    for (index, (row, expected_row)) in rows.iter().zip(expected).enumerate() {
        let shown = ["kind", "command", "label", "shortcut", "isImplemented"].map(|name| row.get(name).cloned().unwrap_or_default());
        let (command, label, shortcut, icon, is_implemented) = match *expected_row {
            Row::Line => {
                if *row != json!({ "kind": "separator" }) {
                    found.push(format!("{place}, row {index}: {row} is no separator"));
                }
                continue;
            }
            Row::RedMenu(label, inner) => {
                let [kind, _, shown_label, _, is_implemented] = shown;
                if [kind, shown_label, is_implemented] != [json!("submenu"), json!(label), json!(false)] {
                    found.push(format!("{place}, row {index}: {row} is not the red menu {label}"));
                }
                let inner_rows = row.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
                found.extend(differences(shell, &inner_rows, inner, label));
                continue;
            }
            Row::Runs(command, label, shortcut, icon) => (command, label, shortcut, icon, true),
            Row::Red(command, label, shortcut, icon) => (command, label, shortcut, icon, false),
        };
        if shown != [json!("command"), json!(command), json!(label), json!(shortcut), json!(is_implemented)] || icon_of(shell, row) != icon {
            found.push(format!("{place}, row {index}: {row} with the icon {:?} is not {expected_row:?}", icon_of(shell, row)));
        }
    }
    found
}

/// Returns whether the row of `rows` that runs `command` is enabled.
fn is_row_enabled(rows: &[Value], command: &str) -> Option<bool> {
    rows.iter().find(|row| row.get("command") == Some(&json!(command)))?.get("isEnabled")?.as_bool()
}

/// Returns every row of `rows` that runs a command, also those of the menus in them.
fn command_rows(rows: &[Row]) -> Vec<Row> {
    rows.iter()
        .flat_map(|row| match *row {
            Row::RedMenu(_, inner) => command_rows(inner),
            Row::Runs(..) | Row::Red(..) => vec![*row],
            Row::Line => Vec::new(),
        })
        .collect()
}

/// Covers TESTEXP-071, MENUBAR-035, NOTDONE-001 and NOTDONE-002: every row of the Test menu is there from the first moment, in order, those that do nothing
/// yet in red, and the title is not red, because a row works.
#[test]
fn test_menu_when_read_should_list_every_row_in_order() {
    // Arrange
    let shell = TestExplorerShell::new().expect("the shell can be set up");

    // Act
    let (rows, is_implemented) = test_menu(&shell);

    // Assert
    let differences = differences(&shell, &rows, &TEST_MENU, "Test");
    assert!(differences.is_empty(), "{}", differences.join("\n"));
    assert_eq!(is_implemented, json!(true));
}

/// Covers TESTEXP-071: Repeat Last Run and Debug Last Run are dimmed before the first run, the rows that run tests need an open solution, and Clear All Test
/// Results needs tests.
#[test]
fn test_menu_when_nothing_has_run_should_dim_the_rows_that_cannot_act() {
    // Arrange
    let mut shell = TestExplorerShell::new().expect("the shell can be set up");
    let commands = ["test.run-all", "test.repeat-last-run", "test.debug-all", "test.debug-last-run", "test.clear-all-results", "view.test-explorer"];
    let enabled = |asked: &TestExplorerShell| commands.map(|command| is_row_enabled(&test_menu(asked).0, command));

    // Act
    let without_solution = enabled(&shell);
    shell.open_solution();
    let with_solution = enabled(&shell);
    shell.find(sample_tests());
    let with_tests = enabled(&shell);

    // Assert
    assert_eq!(without_solution, [false, false, false, false, false, true].map(Some));
    assert_eq!(with_solution, [true, false, true, false, false, true].map(Some));
    assert_eq!(with_tests, [true, false, true, false, true, true].map(Some));
}

/// Covers AGENTS.md rule 30: a row that does nothing yet says so when it is chosen, and the keys of every row can be pressed.
#[test]
fn run_when_the_command_is_not_built_should_say_that_it_is_not_implemented() {
    // Arrange
    let mut shell = TestExplorerShell::new().expect("the shell can be set up");
    shell.open_solution();
    let menus: [&[Row]; 6] = [&TEST_MENU, &RUN_MENU, &OPTIONS_MENU, &PLAYLIST_MENU, &TEST_CONTEXT_MENU, &GROUP_CONTEXT_MENU];

    for row in menus.into_iter().flat_map(command_rows) {
        let (Row::Red(id, _, shortcut, _) | Row::Runs(id, _, shortcut, _)) = row else { continue };
        assert!(shortcut.is_none_or(|text| shortcut_keystrokes(text).is_some()), "{id}: {shortcut:?} is bound to no key");
        let Row::Red(..) = row else { continue };

        // Act
        let outcome = shell.run(id, &[]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::NotImplemented { .. }), "{id}: {outcome:?}");
        assert!(shell.status_bar().contains("not available"), "{id}: {}", shell.status_bar());
    }
}

/// Covers TESTEXP-002, TESTEXP-030, TESTEXP-070 and TESTEXP-113: the commands that open the menus of the toolbar show each menu with its rows, one at a time,
/// and Close Menu closes it.
#[test]
fn open_menu_when_run_should_show_the_menu_with_its_rows_until_it_is_closed() {
    // Arrange
    let shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
    let menus: [(&'static str, &str, &[Row]); 3] = [
        ("test.open-run-menu", "run", &RUN_MENU),
        ("test.open-options-menu", "options", &OPTIONS_MENU),
        ("test.open-playlist-menu", "playlist", &PLAYLIST_MENU),
    ];
    let closed_at_first = open_kind(&shell);

    for (command, kind, expected) in menus {
        // Act
        let outcome = shell.run(command, &[]);

        // Assert
        assert_eq!((outcome, open_kind(&shell)), (CommandOutcome::Completed, json!(kind)), "{command}");
        let differences = differences(&shell, &open_rows(&shell), expected, kind);
        assert!(differences.is_empty(), "{}", differences.join("\n"));
    }
    assert_eq!(closed_at_first, Value::Null);
    assert_eq!((shell.run("test.close-menu", &[]), open_kind(&shell)), (CommandOutcome::Completed, Value::Null));
}

/// Covers TESTEXP-060: the context menu of a test and that of a group, which adds Expand and Collapse and dims the rows that need a test.
#[test]
fn open_context_menu_when_a_test_or_a_group_is_selected_should_show_the_rows_for_it() {
    // Arrange
    let shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");

    // Act
    shell.select("Starts_at_zero", "only");
    let for_a_test = (shell.run("test.open-context-menu", &[]), open_kind(&shell), open_rows(&shell));
    shell.select("ScoreTests (3)", "only");
    let for_a_group = (shell.run("test.open-context-menu", &[]), open_kind(&shell), open_rows(&shell));

    // Assert
    assert_eq!((for_a_test.0, for_a_test.1), (CommandOutcome::Completed, json!("context")));
    let test_differences = differences(&shell, &for_a_test.2, &TEST_CONTEXT_MENU, "test");
    assert!(test_differences.is_empty(), "{}", test_differences.join("\n"));
    assert_eq!(is_row_enabled(&for_a_test.2, "test.go-to-test"), Some(true));
    assert_eq!((for_a_group.0, for_a_group.1), (CommandOutcome::Completed, json!("context")));
    let group_differences = differences(&shell, &for_a_group.2, &GROUP_CONTEXT_MENU, "group");
    assert!(group_differences.is_empty(), "{}", group_differences.join("\n"));
    assert_eq!(["test.open-test-log", "test.go-to-test", "test.expand"].map(|command| is_row_enabled(&for_a_group.2, command)), [false, false, true].map(Some));
}

/// Covers TESTEXP-060 and TESTEXP-026: a right click on a row that is not selected selects it and opens its context menu, and Esc closes the menu.
#[test]
fn right_click_when_a_row_is_clicked_should_select_it_and_open_its_context_menu() {
    // Arrange
    let mut shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.select("Adds_the_price", "only");

    // Act
    press_on(&mut window, shell.row_of("Starts_at_zero"), MouseButton::Right, Modifiers::none(), 1);
    let opened = (open_kind(&shell), shell.selected());
    press(&mut window, "escape");
    let closed = open_kind(&shell);

    // Assert
    assert_eq!(opened, (json!("context"), vec!["Starts_at_zero".to_owned()]));
    assert_eq!(closed, Value::Null);
}

/// Covers TESTEXP-002 and TESTEXP-113: a menu that a command opened is drawn as a menu of the window, and a command or Esc closes it again.
#[test]
fn open_menu_when_the_window_is_shown_should_draw_the_menu_and_close_it_by_command_or_key() {
    // Arrange
    let mut shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
    let mut window = shell.open_window();

    // Act
    shell.run("test.open-run-menu", &[]);
    window.run_until_parked();
    let is_drop_down_open = shell.control("test.run").pointer("/dropDown/isOpen").cloned();
    press(&mut window, "escape");
    let after_escape = open_kind(&shell);
    shell.run("test.open-options-menu", &[]);
    window.run_until_parked();
    shell.run("test.close-menu", &[]);
    window.run_until_parked();
    let after_the_command = open_kind(&shell);
    shell.run("test.open-playlist-menu", &[]);
    shell.run("test.open-run-menu", &[]);
    window.run_until_parked();
    let replaced = open_kind(&shell);

    // Assert
    assert_eq!(is_drop_down_open, Some(json!(true)));
    assert_eq!(after_escape, Value::Null);
    assert_eq!(after_the_command, Value::Null);
    assert_eq!(replaced, json!("run"));
}

/// Covers TESTEXP-002, TESTEXP-024 and AGENTS.md rule 16: the icons of the commands, of the toolbar and of the states are drawn by us.
#[test]
fn icons_when_a_command_or_a_state_has_one_should_name_one_that_was_drawn() {
    // Arrange
    let shell = TestExplorerShell::new().expect("the shell can be set up");
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/source");
    let commands = shell.context.read(CommandDispatcher::commands);
    let of_states = ["test-passed", "test-failed", "test-skipped", "test-not-run", "test-passed-outdated", "test-failed-outdated", "test-skipped-outdated"];

    // Act
    let of_commands: Vec<(CommandId, &'static str)> = commands
        .iter()
        .filter(|command| command.id.as_str().starts_with("test.") || command.id.as_str() == "view.test-explorer")
        .filter_map(|command| Some((command.id, command.icon?)))
        .collect();

    // Assert
    assert!(of_commands.len() >= 12, "{of_commands:?}");
    for (id, icon) in of_commands {
        assert!(sources.join(format!("{icon}.pcraft")).is_file(), "{id}: {icon} was not drawn");
    }
    for icon in of_states {
        assert!(sources.join(format!("{icon}.pcraft")).is_file(), "{icon} was not drawn");
    }
}

/// Covers TESTEXP-070: Options... opens the options window at the page Test > General, and says why not while the options have no such page.
#[test]
fn run_when_options_is_chosen_should_open_the_options_window_at_the_page_of_tests() {
    // Arrange
    let shell = TestExplorerShell::with_sample_tests().expect("the shell opens");

    // Act
    let without_the_page = shell.run("test.options", &[]);
    let closed = shell.state("options.window");
    shell.announce_options_page().expect("the page can be announced");
    let with_the_page = shell.run("test.options", &[]);

    // Assert
    assert!(matches!(&without_the_page, CommandOutcome::Failed { message } if message.contains("test.general")), "without: {without_the_page:?}");
    assert_eq!(closed, Value::Null, "nothing was opened");
    assert_eq!(with_the_page, CommandOutcome::Completed);
    assert_eq!(shell.state("options.window").get("selected"), Some(&json!("test.general")));
}

/// Covers TESTEXP-060 and CTXMENU-010: Shift+F10, the menu key and the command open the context menu of the selected row, directly below that row.
#[test]
fn context_menu_when_opened_without_the_mouse_should_stand_below_the_selected_row() {
    for key in [Some("shift-f10"), Some("menu"), None] {
        // Arrange
        let mut shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
        let mut window = shell.open_window();
        let row = shell.row_of("Starts_at_zero");
        press_on(&mut window, row, MouseButton::Left, Modifiers::none(), 1);
        let row_bottom = bounds_of(&mut window, row).bottom();

        // Act
        if let Some(pressed) = key {
            press(&mut window, pressed);
        } else {
            shell.run("test.open-context-menu", &[]);
            window.run_until_parked();
        }

        // Assert
        assert_eq!((open_kind(&shell), shell.selected()), (json!("context"), vec!["Starts_at_zero".to_owned()]), "case: {key:?}");
        let menu = bounds_of(&mut window, "menu-0");
        assert!((menu.top() - row_bottom).abs() < px(2.0), "case: {key:?}: {menu:?} is not below the row, which ends at {row_bottom:?}");
    }
}
