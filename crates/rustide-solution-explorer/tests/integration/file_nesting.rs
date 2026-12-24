//! Integration tests for file nesting in [`rustide_solution_explorer::SolutionExplorer`]: switching it, its sets, and its button with the drop-down
//! (specs/solution-explorer/file-nesting.md).

use rustide_commands::CommandOutcome;
use rustide_workspace::fixtures::SampleSolutionLoad;
use serde_json::{Value, json};

use crate::search_shell::{SearchShell, bounds_of, click};

/// The command of the button, which switches nesting off and on (SETOOL-009).
const FILE_NESTING: &str = "solution-explorer.file-nesting";

/// The command that opens the drop-down of the button.
const FILE_NESTING_LIST: &str = "solution-explorer.file-nesting-list";

/// The command that chooses the set named by its argument `set`.
const SELECT_SET: &str = "solution-explorer.select-file-nesting-set";

/// The files of a class library that only Web nests, in alphabetical order.
const SETTINGS: [&str; 2] = ["settings.Development.json", "settings.json"];

/// [`SETTINGS`], nested.
const NESTED_SETTINGS: [&str; 2] = ["settings.json", "  settings.Development.json"];

/// Returns the rows of `files` in `project` with everything in it expanded, two spaces per file they nest under.
fn shown_files(shell: &SearchShell, project: &str, files: &[&str]) -> Vec<String> {
    shell.run("solution-explorer.collapse-all", &[]);
    shell.run_on("solution-explorer.expand-all-descendants", project);
    // The files directly in a project are two steps below the solution.
    let own_rows = shell.rows().into_iter().filter(|row| files.contains(&row.trim_start()));
    own_rows.map(|row| row.strip_prefix("    ").map_or_else(|| row.clone(), str::to_owned)).collect()
}

/// Chooses the set `set`.
fn select_set(shell: &SearchShell, set: &str) -> CommandOutcome {
    shell.run(SELECT_SET, &[("set", set)])
}

/// Returns the button of File Nesting, as the state shows it.
fn nesting_button(shell: &SearchShell) -> Value {
    let toolbar = shell.state().get("toolbar").and_then(Value::as_array).cloned().unwrap_or_default();
    toolbar.into_iter().find(|entry| entry.get("command") == Some(&json!(FILE_NESTING))).unwrap_or_default()
}

/// Returns whether nesting is on, as the button says, and its tooltip.
fn said_by_button(shell: &SearchShell) -> (Option<bool>, String) {
    let button = nesting_button(shell);
    let tooltip = button.get("tooltip").and_then(Value::as_str).unwrap_or_default().to_owned();
    (button.get("isChecked").and_then(Value::as_bool), tooltip)
}

/// Returns the rows for the sets in the submenu of the button's drop-down: the label, whether the row has the check mark and whether it is enabled.
fn set_rows(shell: &SearchShell) -> Vec<(String, bool, bool)> {
    let button = nesting_button(shell);
    let rows = button.pointer("/dropDown/rows/2/rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let is_true = |row: &Value, field: &str| row.get(field) == Some(&json!(true));
    let label = |row: &Value| row.get("label").and_then(Value::as_str).unwrap_or_default().to_owned();
    rows.iter().map(|row| (label(row), is_true(row, "isChecked"), is_true(row, "isEnabled"))).collect()
}

/// Opens the solution of `load` in place of the one that is open, and lets it load. The class library holds [`SETTINGS`].
fn open_with_settings(shell: &mut SearchShell, load: SampleSolutionLoad) {
    shell.load = load;
    shell.open_solution();
    shell.load.finish_everything();
    shell.load.evaluate_project_with("Sample.Library", &SETTINGS);
    shell.context.run_until_parked();
}

/// Covers SENEST-005, SENEST-004, SETOOL-009 and SETOOL-005: off gives every file its own row in alphabetical order and keeps the set for when it is switched
/// on again. While it is off, no other set can be chosen.
#[test]
fn file_nesting_when_used_twice_should_switch_nesting_off_and_on_again_with_its_set() {
    // Arrange
    let mut shell = SearchShell::new().expect("the shell can be set up");
    open_with_settings(&mut shell, SampleSolutionLoad::new());
    let chosen = select_set(&shell, "web");
    let before = (shown_files(&shell, "Sample.Library", &SETTINGS), said_by_button(&shell));

    // Act
    let switched_off = shell.run(FILE_NESTING, &[]);
    let refused = select_set(&shell, "default");
    let off_files = shown_files(&shell, "Sample.Library", &SETTINGS);
    let (off_is_checked, off_tooltip) = said_by_button(&shell);
    let off_rows = set_rows(&shell);
    let switched_on = shell.run(FILE_NESTING, &[]);
    let after = (shown_files(&shell, "Sample.Library", &SETTINGS), said_by_button(&shell));

    // Assert
    assert_eq!([chosen, switched_off, switched_on], [const { CommandOutcome::Completed }; 3]);
    assert!(matches!(refused, CommandOutcome::Failed { .. }), "no set can be chosen while nesting is off: {refused:?}");
    assert_eq!(before, (NESTED_SETTINGS.map(str::to_owned).to_vec(), (Some(true), "File nesting: on. Settings: Web".to_owned())));
    assert_eq!((off_files, off_is_checked), (SETTINGS.map(str::to_owned).to_vec(), Some(false)));
    assert!(off_tooltip.to_lowercase().contains("off"), "the tooltip says that nesting is off: {off_tooltip}");
    assert_eq!(off_rows, [("Default".to_owned(), false, false), ("Web".to_owned(), true, false)], "the set stays chosen, and neither can be chosen");
    assert_eq!(after, before, "nesting is on again with the set it had");
}

/// Covers SENEST-003, SENEST-004 and SENEST-005: Default nests by the kind of the project, Web the same in every project.
#[test]
fn select_file_nesting_set_when_projects_differ_should_nest_what_the_set_nests_in_each() {
    // Arrange
    let files = ["lamps.local.yml", "lamps.yml", "settings.Development.json", "settings.json", "site.js", "site.ts"];
    let flat = files.to_vec();
    let web = vec!["lamps.local.yml", "lamps.yml", "settings.json", "  settings.Development.json", "site.ts", "  site.js"];
    let yaml_files = &files[..2];
    let nested_yaml = vec!["lamps.yml", "  lamps.local.yml"];
    let container = SampleSolutionLoad::CONTAINER_PROJECT;
    let mut shell = SearchShell::new().expect("the shell can be set up");
    shell.load = SampleSolutionLoad::with_container_project();
    shell.open_solution();
    shell.load.finish_everything();
    for (project, project_files) in [("Sample.App", &files[..]), ("Sample.Library", &files), (container, yaml_files)] {
        shell.load.evaluate_project_with(project, project_files);
    }
    shell.context.run_until_parked();
    let cases = [
        ("default", "Sample.App", web.clone()),
        ("default", "Sample.Library", flat),
        ("default", container, nested_yaml),
        ("web", "Sample.App", web.clone()),
        ("web", "Sample.Library", web),
        ("web", container, yaml_files.to_vec()),
    ];

    for (set, project, expected) in cases {
        // Act
        let outcome = select_set(&shell, set);

        // Assert
        assert_eq!(
            (outcome, shown_files(&shell, project, &files)),
            (CommandOutcome::Completed, expected.into_iter().map(str::to_owned).collect()),
            "{set}, {project}"
        );
    }
}

/// Covers SENEST-005: whichever way the nesting changes, the selected file stays selected, and what is open or closed stays so.
#[test]
fn file_nesting_when_a_nested_file_is_selected_should_keep_it_selected_and_the_folders_as_they_are() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.run_on("solution-explorer.expand-node", "Sample.App");
    shell.run_on("solution-explorer.expand-node", "Models");
    shell.run_on("solution-explorer.expand-node", "appsettings.json");
    shell.run_on("solution-explorer.select-node", "appsettings.Development.json");
    let look = || {
        let expansions = ["Sample.App", "Models", "Properties", "Sample.Library"].map(|row| shell.expansion(row));
        (shell.selected(), expansions, shell.state().get("selectedRow").is_some_and(Value::is_u64))
    };
    let before = (look(), shell.rows());
    let steps: [(&'static str, &[(&str, &str)]); 3] = [(FILE_NESTING, &[]), (FILE_NESTING, &[]), (SELECT_SET, &[("set", "web")])];

    for (command, arguments) in steps {
        // Act
        let outcome = shell.run(command, arguments);

        // Assert
        assert_eq!((outcome, look()), (CommandOutcome::Completed, before.0.clone()), "{command}, {arguments:?}");
    }
    assert_eq!(before.0.0.as_deref(), Some("appsettings.Development.json"));
    assert_eq!(shell.rows(), before.1, "the file that the selected one nests under is open again");
}

/// Covers SENEST-005: a selected file that had a row and comes to nest under a collapsed file still has one, but a file that was hidden before stays hidden.
#[test]
fn file_nesting_when_the_selected_file_comes_to_nest_should_expand_its_parent_only_if_the_file_had_a_row() {
    for (is_hidden_before, expected) in [(false, "expanded"), (true, "collapsed")] {
        // Arrange
        let shell = SearchShell::with_solution().expect("the shell can be set up");
        shell.run(FILE_NESTING, &[]);
        shell.run_on("solution-explorer.expand-node", "Sample.App");
        shell.run_on("solution-explorer.select-node", "appsettings.Development.json");
        if is_hidden_before {
            shell.run_on("solution-explorer.collapse-node", "Sample.App");
        }

        // Act
        let outcome = shell.run(FILE_NESTING, &[]);

        // Assert
        let selected_row = shell.state().get("selectedRow").cloned();
        assert_eq!(outcome, CommandOutcome::Completed);
        assert_eq!(selected_row.is_some_and(|row| row.is_u64()), !is_hidden_before, "hidden before: {is_hidden_before}");
        shell.run_on("solution-explorer.expand-node", "Sample.App");
        assert_eq!(shell.expansion("appsettings.json").as_deref(), Some(expected), "hidden before: {is_hidden_before}");
    }
}

/// Covers SENEST-005 and SENEST-006: a set that does not exist is refused by name, nothing works without a solution, and the refused commands change nothing.
#[test]
fn select_file_nesting_set_when_it_cannot_be_done_should_fail_and_change_nothing() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    let before = shell.state();
    let empty = SearchShell::new().expect("the shell can be set up");

    // Act
    let unknown = select_set(&shell, "everything");
    let without_solution = [select_set(&empty, "web"), empty.run(FILE_NESTING, &[]), empty.run(FILE_NESTING_LIST, &[])];

    // Assert
    assert!(matches!(&unknown, CommandOutcome::Failed { message } if message.contains("everything")), "{unknown:?}");
    assert_eq!(shell.state(), before);
    assert!(without_solution.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "{without_solution:?}");
}

/// Covers SENEST-006 and SETOOL-009: the first row of the open list does nothing, a set is chosen in its submenu, and the list closes then. Escape closes it
/// too.
#[test]
fn file_nesting_list_when_it_is_open_should_choose_a_set_with_the_keys_and_close() {
    // Arrange
    let mut shell = SearchShell::with_solution().expect("the shell can be set up");
    let mut window = shell.open_window();
    let is_open = || nesting_button(&shell).pointer("/dropDown/isOpen").cloned();
    shell.run(FILE_NESTING_LIST, &[]);
    let drawn = window.debug_bounds("menu-0").is_some();

    // Act
    click(&mut window, "menu-0-row-0");
    let after_first_row = is_open();
    window.simulate_keystrokes("down enter down down enter");
    window.run_until_parked();
    let chosen = (is_open(), said_by_button(&shell).1, window.debug_bounds("menu-0"));
    shell.run(FILE_NESTING_LIST, &[]);
    window.simulate_keystrokes("escape");
    window.run_until_parked();

    // Assert
    assert!(drawn, "the list is drawn");
    assert_eq!(after_first_row, Some(json!(true)), "the first row only informs");
    assert_eq!(chosen, (Some(json!(false)), "File nesting: on. Settings: Web".to_owned(), None));
    assert_eq!((is_open(), window.debug_bounds("menu-0")), (Some(json!(false)), None), "Escape closed it");
}

/// Covers SENEST-009: what the project says about a file's parent counts with every set, in a project that nests nothing by itself, but not with nesting off.
#[test]
fn file_nesting_when_the_project_names_the_parent_of_a_file_should_nest_it_with_every_set_and_not_when_off() {
    // Arrange
    let files = ["Form.cs", "Form.Designer.cs"];
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.load.evaluate_changed_project("Sample.Library", &files, |project| {
        for item in project.items.iter_mut().filter(|item| item.path.ends_with("Form.Designer.cs")) {
            item.dependent_upon = Some("Form.cs".to_owned());
        }
    });
    shell.context.run_until_parked();
    let nested = ["Form.cs", "  Form.Designer.cs"];
    let steps: [(&'static str, &[(&str, &str)], _); 3] =
        [(SELECT_SET, &[("set", "default")], nested), (SELECT_SET, &[("set", "web")], nested), (FILE_NESTING, &[], files)];

    for (command, arguments, expected) in steps {
        // Act
        let outcome = shell.run(command, arguments);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{command}, {arguments:?}");
        assert_eq!(shown_files(&shell, "Sample.Library", &files), expected, "{command}, {arguments:?}");
    }
}

/// Covers SENEST-010: another solution starts with nesting on and Default, and the first one has its own choice again when it is opened again.
#[test]
fn open_when_another_solution_was_open_should_give_each_solution_its_own_nesting() {
    // Arrange
    let mut shell = SearchShell::new().expect("the shell can be set up");
    open_with_settings(&mut shell, SampleSolutionLoad::new());
    let outcomes = [select_set(&shell, "web"), shell.run(FILE_NESTING, &[])];

    // Act
    open_with_settings(&mut shell, SampleSolutionLoad::with_container_project());
    let other = (said_by_button(&shell), set_rows(&shell));
    open_with_settings(&mut shell, SampleSolutionLoad::new());
    let (first_is_on, _) = said_by_button(&shell);
    let first_files = shown_files(&shell, "Sample.Library", &SETTINGS);
    let switched_on = shell.run(FILE_NESTING, &[]);
    let first_again = shown_files(&shell, "Sample.Library", &SETTINGS);

    // Assert
    assert_eq!(outcomes, [const { CommandOutcome::Completed }; 2]);
    let default_is_chosen = vec![("Default".to_owned(), true, true), ("Web".to_owned(), false, true)];
    assert_eq!(other, ((Some(true), "File nesting: on. Settings: Default".to_owned()), default_is_chosen));
    assert_eq!((first_is_on, first_files), (Some(false), SETTINGS.map(str::to_owned).to_vec()), "nesting is still off in the first solution");
    assert_eq!((switched_on, first_again), (CommandOutcome::Completed, NESTED_SETTINGS.map(str::to_owned).to_vec()), "and Web is still chosen");
}

/// Covers SENEST-006 and AGENTS.md rule 30: the entries of the drop-down. The first only informs, so it is no command, and the last is not implemented.
#[test]
fn state_when_a_solution_is_open_should_list_the_entries_of_the_file_nesting_drop_down() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");

    for (set, label) in [("default", "Default"), ("web", "Web")] {
        // Act
        let outcome = select_set(&shell, set);

        // Assert
        let button = nesting_button(&shell);
        let rows = button.pointer("/dropDown/rows").and_then(Value::as_array).cloned().unwrap_or_default();
        let labels: Vec<Value> = rows.iter().map(|row| row.get("label").cloned().unwrap_or_else(|| row.get("kind").cloned().unwrap_or_default())).collect();
        let active = format!("Active Settings: {label}");
        assert_eq!(outcome, CommandOutcome::Completed);
        assert_eq!(labels, [active.as_str(), "separator", "Standard Settings", "separator", "Add Custom Settings..."], "button: {button}");
        assert_eq!(rows.first().and_then(|row| row.get("command")), None, "the first entry only informs: {button}");
        assert_ne!(rows.first().and_then(|row| row.get("isImplemented")), Some(&json!(false)), "nothing about it remains to be done: {button}");
        assert_eq!(rows.last().and_then(|row| row.get("isImplemented")), Some(&json!(false)), "button: {button}");
        assert_eq!(set_rows(&shell), [("Default".to_owned(), set == "default", true), ("Web".to_owned(), set == "web", true)]);
    }
}

/// Covers SENEST-006 and SETOOL-009: the arrow opens the drop-down and leaves nesting as it is; the icon switches nesting, and its checked box goes away.
#[test]
fn render_when_the_file_nesting_button_is_clicked_should_open_the_list_at_the_arrow_and_switch_nesting_at_the_icon() {
    // Arrange
    let mut shell = SearchShell::with_solution().expect("the shell can be set up");
    let mut window = shell.open_window();
    let icon = bounds_of(&mut window, "solution-explorer.file-nesting-checked-box").center();
    let is_open = || nesting_button(&shell).pointer("/dropDown/isOpen").cloned();

    // Act
    click(&mut window, "solution-explorer.file-nesting-list-drop-down");
    let opened = (is_open(), said_by_button(&shell).0);
    let closed = (shell.run("solution-explorer.close-file-nesting-list", &[]), is_open());
    window.simulate_click(icon, gpui::Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!(opened, (Some(json!(true)), Some(true)), "the list is open and nesting is still on");
    assert_eq!(closed, (CommandOutcome::Completed, Some(json!(false))));
    assert_eq!(said_by_button(&shell).0, Some(false), "nesting is off");
    assert_eq!(window.debug_bounds("solution-explorer.file-nesting-checked-box"), None, "the button is not drawn checked");
    assert_eq!(nesting_button(&shell).pointer("/dropDown/command"), Some(&json!(FILE_NESTING_LIST)));
}
