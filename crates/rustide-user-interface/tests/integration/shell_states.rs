//! Integration tests for the shell's states, read while a solution opened by command loads, and for what the shell lists itself.

use std::{fs, path::PathBuf};

use gpui::{AppContext as _, TestAppContext};
use rustide_commands::{CommandArguments, CommandOutcome};
use rustide_user_interface::{
    CommandDispatcher, DocumentWell, OPEN_PROJECT_SOLUTION, SolutionService, StateRegistry, StatusMessage, register_shell_commands, register_shell_states,
};
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};

use crate::{
    file_command_shell::FileCommandShell,
    shell_outline::{menu_outline, toolbar_outline},
};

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

/// Guards that what the shell lists itself stays as it is when features can contribute the rest: the rows, groups and separators of the File menu
/// (MENUBAR-020, MENUBAR-022) and the View menu (MENUBAR-024), and the toolbar's first two groups (MAINWIN-039, MAINWIN-044). The Edit menu has its own
/// tests. A solution and a document are open when the menus are read, so no row about them is left out (MENUBAR-052).
#[test]
fn read_when_no_feature_contributes_should_list_the_shells_own_rows_groups_and_separators() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let toolbar = toolbar_outline(&shell).join("|");
    let status_bar = shell.state("shell.status-bar");
    shell.open_solution().expect("the solution file can be written");
    shell.open("own-rows.txt");
    let file = [
        "New >|Open >|file.clone-repository|file.start-window",
        "Add >",
        "file.close|file.close-solution",
        "file.save|file.save-as|file.save-all",
        "file.page-setup|file.print",
        "file.account-settings",
        "Recent Files >|Recent Projects and Solutions >",
        "Move into >",
        "file.exit",
    ];
    let open = ["file.open-project-solution|file.open-folder|file.open-workspace|file.open-web-site", "file.open-file"];
    let view = [
        "view.open|view.open-with",
        "view.solution-explorer|view.git-changes|view.git-repository|view.server-explorer|view.test-explorer",
        "view.bookmark-window|view.call-hierarchy|view.class-view|view.code-definition-window|view.object-browser",
        "view.error-list|view.output|view.task-list|view.toolbox|view.notifications|view.terminal|Other Windows >",
        "Toolbars >|view.full-screen|view.all-windows",
        "view.navigate-backward|view.navigate-forward|view.next-task|view.previous-task",
        "view.properties-window|view.property-pages",
    ];
    let cases: [(&[&str], &[&str]); 4] = [(&["File"], &file), (&["File", "New"], &["file.new-project"]), (&["File", "Open"], &open), (&["View"], &view)];

    for (path, expected) in cases {
        // Act
        let rows = menu_outline(&shell, path);

        // Assert
        assert_eq!(rows.join("|"), expected.join("|-|"), "case: {path:?}");
    }
    let first_groups = "view.navigate-backward|view.navigate-forward|-|file.new-project|file.open-file|file.save|file.save-all|-";
    assert!(toolbar.starts_with(first_groups), "toolbar: {toolbar}");
    assert_eq!(status_bar, json!({ "text": StatusMessage::READY }), "the status bar holds only its message");
}
