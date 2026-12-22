//! Integration tests for Set as Startup Project of the Solution Explorer (STARTBAR-013), with a stand-in for the feature that starts projects.

use std::{cell::RefCell, path::Path, rc::Rc};

use gpui::{Modifiers, MouseButton, VisualTestContext};
use rustide_commands::{Command, CommandId, CommandOutcome, CommandParameter, ParameterKind};
use rustide_user_interface::CommandDispatcher;
use serde_json::{Value, json};

use crate::search_shell::{SOLUTION_ROW, SearchShell, bounds_of, row_selector};

/// The command of a project's context menu that chooses it as the startup project.
const SET_AS_STARTUP_PROJECT: &str = "solution-explorer.set-as-startup-project";

/// The command of the feature that starts projects, which keeps the choice.
const SELECT_STARTUP_ITEM: &str = "debug.select-startup-item";

/// The command that selects a node.
const SELECT_NODE: &str = "solution-explorer.select-node";

/// The parameter of the stand-in, which is the one that the feature that starts projects gives its command.
const STARTUP_ITEM_PARAMETERS: &[CommandParameter] =
    &[CommandParameter { name: "project", description: "The project file to choose.", kind: ParameterKind::Path, is_required: false }];

/// Returns the shell with the sample solution loaded and the window.
fn open_shell() -> Result<(SearchShell, VisualTestContext), String> {
    let mut shell = SearchShell::with_solution()?;
    let window = shell.open_window();
    Ok((shell, window))
}

/// Registers a stand-in for the command that chooses the startup project, which ends as `result` says, and returns the projects it was run with.
fn register_startup_item(shell: &SearchShell, result: Result<(), String>) -> Rc<RefCell<Vec<String>>> {
    let chosen: Rc<RefCell<Vec<String>>> = Rc::default();
    let recorded = Rc::clone(&chosen);
    let command = Command::new(CommandId::new(SELECT_STARTUP_ITEM), "Startup Item").with_parameters(STARTUP_ITEM_PARAMETERS);
    let registered = shell.context.update(|app| {
        CommandDispatcher::register(
            app,
            command,
            Some(Rc::new(move |arguments, _| {
                recorded.borrow_mut().push(arguments.get("project").unwrap_or_default().to_owned());
                result.clone()
            })),
        )
    });
    assert_eq!(registered.map_err(|error| error.to_string()), Ok(()), "the stand-in registers");
    chosen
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

/// Covers STARTBAR-013: the command chooses the project of the given node or of the selected one, by the path of its project file.
#[test]
fn set_as_startup_project_when_run_should_choose_the_project_of_the_node_or_of_the_selected_one() {
    // Arrange
    let (shell, _window) = open_shell().expect("the shell can be set up");
    let chosen = register_startup_item(&shell, Ok(()));

    // Act
    let given = shell.run_on(SET_AS_STARTUP_PROJECT, "Sample.App");
    shell.run_on(SELECT_NODE, "Sample.Library");
    let selected = shell.run(SET_AS_STARTUP_PROJECT, &[]);

    // Assert
    assert_eq!((given, selected), (CommandOutcome::Completed, CommandOutcome::Completed));
    let chosen = chosen.borrow();
    let names: Vec<Option<&str>> = chosen.iter().map(|path| Path::new(path).file_name().and_then(|name| name.to_str())).collect();
    assert_eq!(names, [Some("Sample.App.csproj"), Some("Sample.Library.csproj")]);
    assert!(chosen.iter().all(|path| Path::new(path).is_absolute()), "the projects are named by their full paths: {chosen:?}");
}

/// Covers STARTBAR-013: what is no project cannot be the startup project, and the reason names the node.
#[test]
fn set_as_startup_project_when_the_node_is_no_project_should_refuse_it_and_choose_nothing() {
    // Arrange
    let (shell, _window) = open_shell().expect("the shell can be set up");
    let chosen = register_startup_item(&shell, Ok(()));

    for text in [SOLUTION_ROW, "docs"] {
        // Act
        let outcome = shell.run_on(SET_AS_STARTUP_PROJECT, text);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains(text)), "on {text}: {outcome:?}");
    }
    let unknown = shell.run(SET_AS_STARTUP_PROJECT, &[("node", "no-such-node")]);
    assert!(matches!(&unknown, CommandOutcome::Failed { message } if message.contains("no-such-node")), "{unknown:?}");
    assert_eq!(*chosen.borrow(), Vec::<String>::new());
}

/// Covers STARTBAR-013 and AGENTS.md rule 30: when the feature that keeps the choice refuses it, the command fails with that reason.
#[test]
fn set_as_startup_project_when_the_choice_is_refused_should_fail_with_the_reason() {
    // Arrange
    let (shell, _window) = open_shell().expect("the shell can be set up");
    register_startup_item(&shell, Err("A build is running.".to_owned()));

    // Act
    let outcome = shell.run_on(SET_AS_STARTUP_PROJECT, "Sample.App");

    // Assert
    assert_eq!(outcome, CommandOutcome::Failed { message: "A build is running.".to_owned() });
}

/// Covers AGENTS.md rules 30 and 60: without a feature that starts projects the command is disabled, and running it on a project says that nothing starts
/// projects.
#[test]
fn set_as_startup_project_when_nothing_starts_projects_should_be_disabled_and_say_so() {
    // Arrange
    let (shell, _window) = open_shell().expect("the shell can be set up");

    // Act
    let is_enabled = shell.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(SET_AS_STARTUP_PROJECT)));
    let outcome = shell.run_on(SET_AS_STARTUP_PROJECT, "Sample.App");

    // Assert
    assert!(!is_enabled);
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("starts projects")), "{outcome:?}");
}

/// Covers NOTDONE-001 and STARTBAR-013: with the feature there, the row in a project's context menu is enabled and not marked as not implemented.
#[test]
fn context_menu_when_opened_on_a_project_should_show_set_as_startup_project_as_working() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    register_startup_item(&shell, Ok(()));
    let index = shell.rows().iter().position(|row| row.trim() == "Sample.App").expect("the project has a row");
    let position = bounds_of(&mut window, row_selector(index)).center();

    // Act
    window.simulate_mouse_down(position, MouseButton::Right, Modifiers::none());
    window.run_until_parked();

    // Assert
    let state = shell.state();
    let menu = state.get("contextMenu").cloned().unwrap_or_default();
    let row = find_row(&menu, SET_AS_STARTUP_PROJECT).cloned().unwrap_or_default();
    assert_eq!((row.get("isImplemented"), row.get("isEnabled")), (Some(&json!(true)), Some(&json!(true))), "menu: {menu}");
}
