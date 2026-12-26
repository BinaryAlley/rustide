//! Integration tests for Add > Existing Project in the menus of the solution and of a solution folder, with a stand-in for the feature that adds projects, and
//! for what the tree shows of a project that was added (NEWPROJ-050, NEWPROJ-065, NEWPROJ-067).

use std::{cell::RefCell, fs, path::Path, rc::Rc};

use rustide_commands::{AgentAccess, Command, CommandId, CommandOutcome, CommandParameter, ParameterKind, PermissionNeed};
use rustide_user_interface::{CommandDispatcher, OPEN_SOLUTIONS};
use rustide_workspace::{NodeKey, SolutionFile, fixtures::SampleSolutionFolder};
use serde_json::{Value, json};

use crate::search_shell::{SOLUTION_ROW, SearchShell};

/// The command of the menus.
const ADD_EXISTING_PROJECT: &str = "solution-explorer.add-existing-project";

/// The command of the feature that adds projects.
const ADD_PROJECT: &str = "file.add-existing-project";

/// The command of the menus for a new project.
const ADD_NEW_PROJECT: &str = "solution-explorer.add-new-project";

/// The command of the feature that creates projects.
const ADD_NEW: &str = "file.add-new-project";

/// The command that selects a node.
const SELECT_NODE: &str = "solution-explorer.select-node";

/// The parameter of the stand-in, which is the one that the feature gives its command.
const PARAMETERS: &[CommandParameter] =
    &[CommandParameter { name: "folder", description: "The solution folder.", kind: ParameterKind::Text, is_required: false }];

/// Registers a stand-in for the command that adds an existing project, as [`register_adding_with`] does.
fn register_adding(shell: &SearchShell, result: &Result<Option<u64>, String>, is_enabled: bool) -> Rc<RefCell<Vec<Option<String>>>> {
    register_adding_with(shell, ADD_PROJECT, result, is_enabled)
}

/// Registers a stand-in for the command `name` that adds a project, which ends as `result` says and is enabled as `is_enabled` says, and returns the solution
/// folders that it was run with.
fn register_adding_with(shell: &SearchShell, name: &'static str, result: &Result<Option<u64>, String>, is_enabled: bool) -> Rc<RefCell<Vec<Option<String>>>> {
    let folders: Rc<RefCell<Vec<Option<String>>>> = Rc::default();
    let recorded = Rc::clone(&folders);
    let id = CommandId::new(name);
    let registered = shell.context.update(|app| {
        let command = Command::new(id, "Existing Project...").with_parameters(PARAMETERS);
        let ended = result.clone();
        let handler = Rc::new(move |arguments: &rustide_commands::CommandArguments, _: &mut gpui::App| {
            recorded.borrow_mut().push(arguments.get("folder").map(str::to_owned));
            ended.clone()
        });
        CommandDispatcher::set_enablement(app, id, Rc::new(move |_| is_enabled));
        let checked = result.clone();
        CommandDispatcher::set_run_check(app, id, Rc::new(move |_| if is_enabled { Ok(()) } else { checked.clone().map(drop) }));
        CommandDispatcher::register_maybe_starting(app, command, handler)
    });
    assert_eq!(registered.map_err(|error| error.to_string()), Ok(()), "the stand-in registers");
    folders
}

/// Returns whether the command `id` of the menus is enabled while the row `text` is selected.
fn is_enabled_on(shell: &SearchShell, id: &'static str, text: &str) -> bool {
    shell.run_on(SELECT_NODE, text);
    shell.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(id)))
}

/// Covers NEWPROJ-050 and NEWPROJ-065: the menu of the solution adds to the solution, and the menu of a solution folder to that folder.
#[test]
fn add_existing_project_when_run_on_the_solution_or_a_solution_folder_should_add_there() {
    for (text, folder) in [(SOLUTION_ROW, None), ("docs", Some("docs".to_owned()))] {
        // Arrange
        let shell = SearchShell::with_solution().expect("the shell can be set up");
        let folders = register_adding(&shell, &Ok(Some(7)), true);

        // Act
        let is_enabled = is_enabled_on(&shell, ADD_EXISTING_PROJECT, text);
        let selected = shell.run(ADD_EXISTING_PROJECT, &[]);
        let given = shell.run_on(ADD_EXISTING_PROJECT, text);

        // Assert
        assert!(is_enabled, "case: {text}");
        assert_eq!((selected, given), (CommandOutcome::Started { operation: 7 }, CommandOutcome::Started { operation: 7 }), "case: {text}");
        assert_eq!(*folders.borrow(), [folder.clone(), folder], "case: {text}");
    }
}

/// Covers NEWPROJ-002: Add > New Project... in the menu of the solution and of a solution folder adds a new project there, and never begins a new solution.
#[test]
fn add_new_project_when_run_on_the_solution_or_a_solution_folder_should_add_there() {
    for (text, folder) in [(SOLUTION_ROW, None), ("docs", Some("docs".to_owned()))] {
        // Arrange
        let shell = SearchShell::with_solution().expect("the shell can be set up");
        let existing = register_adding(&shell, &Ok(None), true);
        let folders = register_adding_with(&shell, ADD_NEW, &Ok(None), true);

        // Act
        let is_enabled = is_enabled_on(&shell, ADD_NEW_PROJECT, text);
        let selected = shell.run(ADD_NEW_PROJECT, &[]);
        let given = shell.run_on(ADD_NEW_PROJECT, text);

        // Assert
        assert!(is_enabled, "case: {text}");
        assert_eq!((selected, given), (CommandOutcome::Completed, CommandOutcome::Completed), "case: {text}");
        assert_eq!(*folders.borrow(), [folder.clone(), folder], "case: {text}");
        assert!(existing.borrow().is_empty(), "case: {text}");
    }
}

/// Covers NEWPROJ-002 and AGENTS.md rules 30, 60 and 63: no new project is added to a project, while none can be, or without the feature, and an agent needs
/// what the command of the feature needs.
#[test]
fn add_new_project_when_nothing_can_be_added_should_be_disabled_and_fail() {
    // Arrange
    let without = SearchShell::with_solution().expect("the shell can be set up");
    let busy = SearchShell::with_solution().expect("the shell can be set up");
    register_adding_with(&busy, ADD_NEW, &Err("A build runs.".to_owned()), false);
    let ready = SearchShell::with_solution().expect("the shell can be set up");
    let folders = register_adding_with(&ready, ADD_NEW, &Ok(None), true);

    for (shell, text, expected) in [(&without, SOLUTION_ROW, "adds projects"), (&busy, SOLUTION_ROW, "A build runs."), (&ready, "Sample.App", "Sample.App")] {
        // Act
        let is_enabled = is_enabled_on(shell, ADD_NEW_PROJECT, text);
        let outcome = shell.run_on(ADD_NEW_PROJECT, text);

        // Assert
        assert!(!is_enabled, "case: {expected}");
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains(expected)), "case: {expected}, {outcome:?}");
    }
    assert!(folders.borrow().is_empty());
    let command = ready.context.read(|app| CommandDispatcher::command(app, CommandId::new(ADD_NEW_PROJECT)));
    assert_eq!(command.map(|known| known.agent_access), Some(AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&OPEN_SOLUTIONS)])));
}

/// Covers NEWPROJ-065: a solution folder in another one is named by the names from the top.
#[test]
fn add_existing_project_when_run_on_a_folder_in_a_folder_should_name_both() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    let folders = register_adding(&shell, &Ok(None), true);
    take_solution(&shell, "<Solution><Folder Name=\"/docs/\" /><Folder Name=\"/docs/Inner parts/\" /></Solution>");
    let docs = shell.key("docs");
    shell.run("solution-explorer.expand-node", &[("node", &docs)]);

    // Act
    let outcome = shell.run_on(ADD_EXISTING_PROJECT, "Inner parts");

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(*folders.borrow(), [Some("docs/Inner parts".to_owned())]);
}

/// Covers NEWPROJ-065, NEWPROJ-066 and AGENTS.md rules 30 and 60: nothing is added to a project, while nothing can be added, or without the feature.
#[test]
fn add_existing_project_when_nothing_can_be_added_should_be_disabled_and_fail() {
    // Arrange
    let without = SearchShell::with_solution().expect("the shell can be set up");
    let busy = SearchShell::with_solution().expect("the shell can be set up");
    register_adding(&busy, &Err("A build runs.".to_owned()), false);
    let ready = SearchShell::with_solution().expect("the shell can be set up");
    let folders = register_adding(&ready, &Ok(None), true);

    for (shell, text, expected) in [(&without, SOLUTION_ROW, "adds projects"), (&busy, SOLUTION_ROW, "A build runs."), (&ready, "Sample.App", "Sample.App")] {
        // Act
        let is_enabled = is_enabled_on(shell, ADD_EXISTING_PROJECT, text);
        let outcome = shell.run_on(ADD_EXISTING_PROJECT, text);

        // Assert
        assert!(!is_enabled, "case: {expected}");
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains(expected)), "case: {expected}, {outcome:?}");
    }
    assert_eq!(*folders.borrow(), Vec::<Option<String>>::new());
}

/// Covers AGENTS.md rule 63: the command of the menus needs what the command that it runs needs.
#[test]
fn add_existing_project_when_agents_ask_what_they_need_should_name_open_solutions() {
    // Arrange
    let shell = SearchShell::new().expect("the shell can be set up");

    // Act
    let command = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(ADD_EXISTING_PROJECT)));

    // Assert
    assert_eq!(command.map(|known| known.agent_access), Some(AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&OPEN_SOLUTIONS)])));
}

/// Covers NEWPROJ-050 and NEWPROJ-067: the project that was added is selected as soon as the tree has it, inside its solution folder too.
#[test]
fn show_tree_when_a_project_was_added_should_select_it() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.run_on(SELECT_NODE, "Sample.App");

    // Act
    take_solution(
        &shell,
        "<Solution><Folder Name=\"/docs/\"><Project Path=\"Added/Added.csproj\" /></Folder><Project Path=\"Sample.App/Sample.App.csproj\" /></Solution>",
    );

    // Assert
    let rows = shell.state().get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let selected = rows.iter().find(|row| row.get("isSelected") == Some(&json!(true))).cloned().unwrap_or_default();
    let key = selected.get("key").and_then(Value::as_str).unwrap_or_default();
    assert!(key.contains("Added.csproj"), "{selected}");
    assert_eq!(selected.get("expansion"), Some(&json!("expanded")), "{selected}");
}

/// Takes a changed solution file with the text `text` into the open sample solution, as the feature that adds projects does.
fn take_solution(shell: &SearchShell, text: &str) {
    shell.context.update(|app| {
        shell.solution.update(app, |service, context| {
            let path = service.session().map(|session| session.solution().path().to_path_buf());
            if let Ok(solution) = SolutionFile::parse(path.as_deref().unwrap_or_else(|| Path::new("")), text) {
                service.take_changed_solution(solution, context);
            }
        });
    });
    shell.context.run_until_parked();
}

/// Covers OUTSIDE-062 and OUTSIDE-073: a project that something else added to the solution file, such as a checkout, is there, and the selection stays.
#[test]
fn show_tree_when_something_else_added_a_project_should_keep_the_selection() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    shell.context.update(|app| shell.solution.update(app, |service, context| service.open_load(files.load(), context)));
    files.finish_everything();
    shell.context.run_until_parked();
    shell.run_on(SELECT_NODE, "Sample.Library");
    let selected = || {
        let rows = shell.state().get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
        rows.into_iter().find(|row| row.get("isSelected") == Some(&json!(true)))
    };
    let before = selected();
    let path = files.path("SampleSolution.slnx");
    let text = fs::read_to_string(&path).expect("the solution file can be read");
    fs::write(&path, text.replace("</Solution>", "<Project Path=\"Added/Added.csproj\" /></Solution>")).expect("the solution file can be written");

    // Act
    shell.context.update(|app| shell.solution.update(app, |service, context| service.follow_files(vec![path].into(), context)));
    shell.context.run_until_parked();

    // Assert
    let tree = shell.context.read(|app| shell.solution.read(app).tree());
    assert!(tree.is_some_and(|shown| shown.find(&NodeKey::of_project(&files.project_path("Added"))).is_some()), "the tree has the project");
    assert!(before.is_some());
    assert_eq!(selected(), before);
}
