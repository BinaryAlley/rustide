//! Integration tests for the shell's states, read while a solution opened by command loads.

use std::{fs, path::PathBuf};

use gpui::{AppContext as _, TestAppContext};
use rustide_commands::{CommandArguments, CommandOutcome};
use rustide_user_interface::{
    CommandDispatcher, DocumentWell, OPEN_PROJECT_SOLUTION, SolutionService, StateRegistry, register_shell_commands, register_shell_states,
};
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};

#[test]
fn read_when_a_solution_is_opened_by_command_should_show_its_projects_and_then_none() {
    // Arrange
    let context = TestAppContext::single();
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let service = context.update(|app| app.new(|_| SolutionService::new(options)));
    context
        .update(|app| {
            let documents = app.new(|_| DocumentWell::new());
            register_shell_commands(app, &service, &documents).map_err(|error| error.to_string())?;
            register_shell_states(app, &service).map_err(str::to_owned)
        })
        .expect("the commands and states are new");
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Sample.slnx");
    fs::write(&path, "<Solution><Project Path=\"A/A.csproj\" /></Solution>").expect("the solution file can be written");
    let (signal, done) = async_channel::bounded::<()>(1);
    let _subscription = context.update(|app| {
        app.observe(&service, move |observed, observer_app| {
            if observed.read(observer_app).session().is_some() && !observed.read(observer_app).is_loading() {
                signal.close();
            }
        })
    });
    let arguments = CommandArguments::default().with("path", path.display().to_string());

    // Act
    let opened = context.update(|app| CommandDispatcher::run(OPEN_PROJECT_SOLUTION, &arguments, app));
    context.executor().allow_parking();
    let _closed = context.foreground_executor().block_test(done.recv());
    let loaded = context.read(|app| StateRegistry::read(app, "workspace.solution")).unwrap_or_default();
    let closed = context.update(|app| CommandDispatcher::run(rustide_commands::CommandId::new("file.close-solution"), &CommandArguments::default(), app));
    let after_close = context.read(|app| StateRegistry::read(app, "workspace.solution"));

    // Assert
    assert_eq!(opened, CommandOutcome::Completed);
    assert_eq!(loaded.get("name"), Some(&json!("Sample")));
    assert_eq!(loaded.get("isLoading"), Some(&json!(false)));
    let project = loaded.pointer("/projects/0").cloned().unwrap_or_default();
    assert_eq!(project.get("state"), Some(&json!("failed")), "solution: {loaded}");
    assert!(project.get("message").and_then(Value::as_str).is_some_and(|message| !message.is_empty()));
    assert_eq!(closed, CommandOutcome::Completed);
    assert_eq!(after_close, Some(Value::Null));
}
