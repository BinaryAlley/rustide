//! Behavior tests for the Git Changes window among the other parts of Rustide (specs/git/git-changes.md).

use gpui::TestAppContext;
use rustide::{Workbench, main_window_bounds, open_main_window};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, StateRegistry};
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};

use crate::workbench::git_that_reads_nothing;

/// Sets up the workbench as both apps do, without a solution.
///
/// # Errors
///
/// Returns why something could not be registered.
fn workbench(context: &TestAppContext) -> anyhow::Result<Workbench> {
    let options = HostLaunchOptions::new("this-program-does-not-exist-anywhere".into(), "Rustide.Host.dll".into());
    context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing()))
}

/// Returns the state `shell.docking`.
fn docking(context: &TestAppContext) -> Value {
    context.read(|app| StateRegistry::read(app, "shell.docking")).unwrap_or_default()
}

/// Returns the group with the tool window `id` somewhere in `layout`.
fn group_with<'state>(layout: &'state Value, id: &str) -> Option<&'state Value> {
    let is_group = layout.get("windows").and_then(Value::as_array).is_some_and(|windows| windows.contains(&json!(id)));
    if is_group {
        return Some(layout);
    }
    match layout {
        Value::Array(items) => items.iter().find_map(|item| group_with(item, id)),
        Value::Object(fields) => fields.values().find_map(|item| group_with(item, id)),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => None,
    }
}

/// Covers GITCHANGES-002: at first it is a tab of Solution Explorer's pane, after Solution Explorer, which stays in front. Resetting the layout brings it back
/// there.
#[test]
fn create_when_called_should_put_git_changes_behind_the_solution_explorer() {
    // Arrange
    let context = TestAppContext::single();
    let run = |id: &'static str, arguments: &CommandArguments| context.update(|app| CommandDispatcher::run(CommandId::new(id), arguments, app));
    let place = || {
        let state = docking(&context);
        let group = group_with(&state, "git-changes").cloned().unwrap_or_default();
        ["windows", "openWindows", "shownWindow"].map(|field| group.get(field).cloned().unwrap_or_default())
    };
    let together = json!(["solution-explorer", "git-changes"]);

    // Act
    let _workbench = workbench(&context).expect("the workbench is created once");
    let at_first = place();
    let shown = run("view.git-changes", &CommandArguments::default());
    let after_showing = place();
    run("window.close-tool-window", &CommandArguments::default().with("toolWindow", "git-changes"));
    run("window.reset-window-layout", &CommandArguments::default());

    // Assert
    assert_eq!(at_first, [together.clone(), together.clone(), json!("solution-explorer")]);
    assert_eq!((shown, after_showing), (CommandOutcome::Completed, [together.clone(), together, json!("git-changes")]));
    assert_eq!(place(), at_first);
}

/// Covers GITCHANGES-002, GITCHANGES-010 and NOTDONE-005: the row of the View menu and the keys show the window, also before a solution is open.
#[test]
fn open_main_window_when_the_keys_are_pressed_should_show_git_changes() {
    // Arrange
    let mut context = TestAppContext::single();
    let workbench = workbench(&context).expect("the workbench is created once");
    context.update(|app| {
        let bounds = main_window_bounds(app, false);
        open_main_window(app, &workbench, bounds);
    });
    context.run_until_parked();
    let window = context.windows().first().copied().expect("the main window is open");

    // Act
    context.simulate_keystrokes(window, "ctrl-0 ctrl-g");
    context.run_until_parked();

    // Assert
    let is_implemented = context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new("view.git-changes")));
    let changes = context.read(|app| StateRegistry::read(app, "git.changes")).unwrap_or_default();
    assert!(is_implemented, "the row of the View menu works");
    assert_eq!(docking(&context).get("active"), Some(&json!("git-changes")));
    assert_eq!(changes.get("text"), Some(&json!("Open a solution to see its changes.")));
}
