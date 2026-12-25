//! Integration tests for when a project can be added, and for where the menu offers it (NEWPROJ-050, NEWPROJ-066).

use std::{collections::BTreeMap, sync::Arc};

use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_debug_adapter::{DebugAdapterError, LaunchRequest};
use rustide_user_interface::{CommandDispatcher, DebugService, DebugStart, SolutionBuildEvent, SolutionBuilds};
use serde_json::{Value, json};

use crate::new_project_shell::{ADD_EXISTING, NewProjectShell, SOLUTION, failure};

/// Runs the command that must not work now, and returns why it does not.
fn refusal(shell: &NewProjectShell) -> String {
    failure(&shell.run(ADD_EXISTING, &[("path", "Library/Library.csproj")])).to_owned()
}

/// Covers NEWPROJ-066: without a solution there is nothing to add to.
#[test]
fn add_existing_project_when_no_solution_is_open_should_be_disabled() {
    // Arrange
    let shell = NewProjectShell::with_nothing_open().expect("the shell can be set up");

    // Act
    let reason = refusal(&shell);

    // Assert
    assert!(!shell.can_add());
    assert!(reason.contains("No solution is open"), "{reason}");
}

/// Covers NEWPROJ-066: a build and an addition keep each other away.
#[test]
fn add_existing_project_when_a_build_runs_should_wait_for_its_end_and_keep_the_next_one_away() {
    // Arrange
    let shell = NewProjectShell::new().expect("the shell can be set up");
    shell.context.update(|app| SolutionBuilds::report(app, SolutionBuildEvent::Started { number: 1 }));

    // Act
    let (can_add, reason) = (shell.can_add(), refusal(&shell));
    let ended = SolutionBuildEvent::Ended { number: 1, has_succeeded: true, rebuilt_project_paths: Arc::default() };
    shell.context.update(|app| SolutionBuilds::report(app, ended));
    let can_add_afterwards = shell.can_add();
    let started = shell.start(ADD_EXISTING, &[("path", "Library/Library.csproj")]);
    let held = shell.context.read(SolutionBuilds::held_for);
    let while_adding = (shell.can_add(), refusal(&shell));
    let held_at_the_end = shell.context.read(SolutionBuilds::held_for);

    // Assert
    assert!(!can_add && reason.contains("build"), "{reason}");
    assert!(can_add_afterwards);
    assert!(matches!(started, CommandOutcome::Started { .. }), "{started:?}");
    assert!(held.is_some_and(|sentence| sentence.contains("added")), "{held:?}");
    assert!(!while_adding.0 && while_adding.1.contains("being added"), "{}", while_adding.1);
    assert_eq!(held_at_the_end, None);
    assert!(shell.solution_text().contains("Library"));
}

/// Covers NEWPROJ-066: the projects stay as they are while a program of them is being debugged.
#[test]
fn add_existing_project_when_a_program_is_being_debugged_should_be_disabled() {
    // Arrange
    let shell = NewProjectShell::new().expect("the shell can be set up");
    let launch = LaunchRequest {
        program: "App.exe".to_owned(),
        arguments: Vec::new(),
        working_directory: "bin".to_owned(),
        environment: BTreeMap::new(),
        should_stop_at_entry: false,
        is_limited_to_user_code: true,
        should_step_over_properties: true,
    };
    let start = DebugStart {
        number: 1,
        project: shell.files.path("Shop/App/App.csproj"),
        name: "App".to_owned(),
        launch,
        connect: Box::new(|| Err(DebugAdapterError::StartFailed { reason: "this debugger is never started".to_owned() })),
    };

    // Act
    // All in one update, since the session ends as soon as the application hears that its debugger did not start.
    let (begun, can_add, outcome) = shell.context.update(|app| {
        let begun = DebugService::global(app).update(app, |service, context| service.begin(start, context));
        let arguments = CommandArguments::default().with("path", "Library/Library.csproj");
        let can_add = CommandDispatcher::is_enabled(app, CommandId::new(ADD_EXISTING));
        (begun, can_add, CommandDispatcher::run(CommandId::new(ADD_EXISTING), &arguments, app))
    });

    // Assert
    assert!(begun.is_ok(), "{begun:?}");
    assert!(!can_add);
    assert!(failure(&outcome).contains("is being debugged"), "{}", failure(&outcome));
    assert_eq!(shell.solution_text(), SOLUTION);
}

/// Covers NEWPROJ-050 and FILEOP question 4: File > Add has the rows for projects, and the one that works is not drawn as missing.
#[test]
fn register_new_project_when_a_solution_is_open_should_give_the_add_menu_its_rows() {
    // Arrange
    let shell = NewProjectShell::new().expect("the shell can be set up");

    // Act
    let menus = shell.state("shell.menus");

    // Assert
    let rows = menus.pointer("/0/rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let add = rows.iter().find(|row| row.get("label") == Some(&json!("Add"))).cloned().unwrap_or_default();
    let added = add.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let commands: Vec<&str> = added.iter().filter_map(|row| row.get("command")?.as_str()).collect();
    assert_eq!(commands, ["file.add-new-project", ADD_EXISTING, "solution-explorer.add-existing-web-site"], "{add}");
    let existing = added.iter().find(|row| row.get("command") == Some(&json!(ADD_EXISTING))).cloned().unwrap_or_default();
    assert_eq!((&existing["label"], &existing["isImplemented"], &existing["isEnabled"]), (&json!("Existing Project..."), &json!(true), &json!(true)));
}
