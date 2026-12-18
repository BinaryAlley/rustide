//! Integration tests for [`Workbench`]: start-up, key bindings in the main window, and opening a solution by command.

use std::{env, path::PathBuf};

use gpui::{TestAppContext, VisualTestContext};
use rustide::{Workbench, assets_folder, main_window_bounds, open_main_window, start_desktop};
use rustide_automation::{AutomationEndpoint, AutomationRequest, AutomationResponse, RunOutcome, answer_request};
use rustide_testkit::Override;
use rustide_user_interface::{SolutionService, StateRegistry, StatusMessage};
use rustide_workspace::{
    HostLaunchOptions,
    fixtures::{SolutionFileFixture, SolutionFileOverrides},
};

/// Returns launch options whose language host cannot start, so loading a solution needs no .NET.
fn host_that_cannot_start() -> HostLaunchOptions {
    HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"))
}

/// Returns the value of a state response, or `None` for any other response.
fn state_value(response: AutomationResponse) -> Option<serde_json::Value> {
    match response {
        AutomationResponse::State { value, .. } => Some(value),
        AutomationResponse::Commands { .. } | AutomationResponse::CommandRun { .. } | AutomationResponse::States { .. } | AutomationResponse::Error { .. } => {
            None
        }
    }
}

/// Waits until the solution of `workbench` has loaded: its tree exists and nothing is loading.
fn wait_until_loaded(context: &TestAppContext, workbench: &Workbench) {
    let (signal, done) = async_channel::bounded::<()>(1);
    let is_loaded = |service: &SolutionService| service.tree().is_some() && !service.is_loading();
    if context.read(|app| is_loaded(workbench.solution.read(app))) {
        return;
    }
    let _subscription = context.update(|app| {
        app.observe(&workbench.solution, move |service, observer_app| {
            if is_loaded(service.read(observer_app)) {
                signal.close();
            }
        })
    });
    context.executor().allow_parking();
    let _closed = context.foreground_executor().block_test(done.recv());
}

#[test]
fn create_when_called_should_register_the_built_in_features_once() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let first = context.update(|app| Workbench::create(app, host_that_cannot_start()).map(|_| ()));
    let second = context.update(|app| Workbench::create(app, host_that_cannot_start()).map(|_| ()));

    // Assert
    assert!(first.is_ok(), "first: {first:?}");
    assert!(second.is_err());
    let states: Vec<&str> = context.read(StateRegistry::states).into_iter().map(|(id, _)| id).collect();
    assert_eq!(
        states,
        ["shell.docking", "shell.documents", "shell.menus", "shell.save-prompt", "shell.status-bar", "solution-explorer.tree", "workspace.solution"]
    );
    assert_eq!(context.read(StatusMessage::text).as_ref(), StatusMessage::READY);
}

#[test]
fn open_main_window_when_shortcuts_are_pressed_should_run_their_commands_where_they_apply() {
    // Arrange
    let context = TestAppContext::single();
    let workbench = context.update(|app| Workbench::create(app, host_that_cannot_start())).expect("the workbench is created once");
    context.update(|app| {
        let bounds = main_window_bounds(app, false);
        open_main_window(app, &workbench, bounds);
    });
    context.run_until_parked();
    let window_handle = context.windows().into_iter().next().expect("the main window is open");
    let mut window = VisualTestContext::from_window(window_handle, &context);
    window.run_until_parked();

    // Act
    window.simulate_keystrokes("ctrl-[ s");
    let global = window.update(|_, app| StatusMessage::text(app));
    window.simulate_keystrokes("f2");
    let in_explorer = window.update(|_, app| StatusMessage::text(app));
    window.update(|window, app| {
        window.blur(app);
        StatusMessage::set(app, StatusMessage::READY);
    });
    window.simulate_keystrokes("f2");
    let outside_explorer = window.update(|_, app| StatusMessage::text(app));

    // Assert
    assert_eq!(global.as_ref(), "Sync with Active Document is not available in Rustide yet.");
    assert_eq!(in_explorer.as_ref(), "Rename is not available in Rustide yet.");
    assert_eq!(outside_explorer.as_ref(), StatusMessage::READY);
}

#[test]
fn answer_request_when_a_solution_is_opened_by_path_should_show_it_in_the_states() {
    // Arrange
    let context = TestAppContext::single();
    let mut solution_fixture = SolutionFileFixture::default();
    let solution_file = solution_fixture.create_with(SolutionFileOverrides {
        name: Override::Fixed("Sample".to_owned()),
        solution_folders: Override::Fixed(vec![("docs".to_owned(), vec!["readme.md".to_owned()])]),
    });
    let workbench = context.update(|app| Workbench::create(app, host_that_cannot_start())).expect("the workbench is created once");
    let path = solution_file.path().display().to_string();
    let request = AutomationRequest::RunCommand {
        command: "file.open-project-solution".to_owned(),
        arguments: [("path".to_owned(), path.clone())].into_iter().collect(),
    };

    // Act
    let response = context.update(|app| answer_request(request, app));
    wait_until_loaded(&context, &workbench);
    let solution = context.update(|app| answer_request(AutomationRequest::ReadState { state: "workspace.solution".to_owned() }, app));
    let tree = context.update(|app| answer_request(AutomationRequest::ReadState { state: "solution-explorer.tree".to_owned() }, app));

    // Assert
    assert!(matches!(response, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { .. } }), "response: {response:?}");
    let solution_value = state_value(solution).expect("the solution state is registered");
    assert_eq!(solution_value.get("name").and_then(serde_json::Value::as_str), Some("Sample"));
    assert_eq!(solution_value.get("path").and_then(serde_json::Value::as_str), Some(path.as_str()));
    let tree_value = state_value(tree).expect("the tree state is registered");
    let texts: Vec<&str> = tree_value
        .get("rows")
        .and_then(serde_json::Value::as_array)
        .map_or_else(Vec::new, |rows| rows.iter().filter_map(|row| row.get("text").and_then(serde_json::Value::as_str)).collect());
    assert_eq!(texts.get(1), Some(&"docs"));
}

#[test]
fn assets_folder_when_called_should_name_an_assets_folder() {
    // Act
    let folder = assets_folder();

    // Assert
    assert!(folder.ends_with("assets") || env::var_os("RUSTIDE_ASSETS_PATH").is_some());
}

#[test]
fn start_desktop_when_called_should_open_the_window_the_solution_and_the_automation_endpoint() {
    // Arrange
    let context = TestAppContext::single();
    let mut solution_fixture = SolutionFileFixture::default();
    let solution_file = solution_fixture.create();
    let endpoint_folder = tempfile::tempdir().expect("a temporary folder can be created");
    let endpoint_file = endpoint_folder.path().join("endpoint.json");

    // Act
    let started = context.update(|app| {
        let bounds = main_window_bounds(app, false);
        start_desktop(app, Some(solution_file.path().to_path_buf()), &endpoint_file, bounds)
    });
    let workbench = started.expect("the desktop starts");
    wait_until_loaded(&context, &workbench);
    let unwritable = context.update(|app| {
        let bounds = main_window_bounds(app, false);
        start_desktop(app, None, &endpoint_folder.path().join("missing").join("endpoint.json"), bounds).map(|_| ())
    });

    // Assert
    assert_eq!(context.windows().len(), 1);
    assert_eq!(AutomationEndpoint::read(&endpoint_file).map(|endpoint| endpoint.token.len()), Ok(32));
    assert_eq!(
        context.read(|app| workbench.solution.read(app).session().map(|session| session.solution().path().to_path_buf())).as_deref(),
        Some(solution_file.path())
    );
    assert!(unwritable.is_err(), "a second start registers everything twice");
}

/// Covers NOTDONE-006: an agent reads through automation which rows a person sees in red.
#[test]
fn answer_request_when_the_solution_node_is_selected_should_show_build_solution_as_not_implemented() {
    // Arrange
    let context = TestAppContext::single();
    let workbench = context.update(|app| Workbench::create(app, host_that_cannot_start())).expect("the workbench is created once");
    let mut solution_fixture = SolutionFileFixture::default();
    let solution_file = solution_fixture.create();
    let open = AutomationRequest::RunCommand {
        command: "file.open-project-solution".to_owned(),
        arguments: [("path".to_owned(), solution_file.path().display().to_string())].into_iter().collect(),
    };
    let opened = context.update(|app| answer_request(open, app));
    wait_until_loaded(&context, &workbench);
    let before =
        state_value(context.update(|app| answer_request(AutomationRequest::ReadState { state: "solution-explorer.tree".to_owned() }, app))).unwrap_or_default();
    let solution_key = before
        .get("rows")
        .and_then(serde_json::Value::as_array)
        .and_then(|rows| rows.iter().find(|row| row.get("kind") == Some(&serde_json::json!("Solution"))))
        .and_then(|row| row.get("key"))
        .and_then(serde_json::Value::as_str)
        .map_or_else(String::new, str::to_owned);
    let select = AutomationRequest::RunCommand {
        command: "solution-explorer.select-node".to_owned(),
        arguments: [("node".to_owned(), solution_key)].into_iter().collect(),
    };
    let selected = context.update(|app| answer_request(select, app));

    // Act
    let tree = context.update(|app| answer_request(AutomationRequest::ReadState { state: "solution-explorer.tree".to_owned() }, app));

    // Assert
    assert!(matches!(opened, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { .. } }), "opened: {opened:?}");
    assert!(matches!(selected, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { .. } }), "selected: {selected:?}");
    let tree_value = state_value(tree).unwrap_or_default();
    let build_solution = tree_value
        .get("contextMenu")
        .and_then(serde_json::Value::as_array)
        .and_then(|rows| rows.iter().find(|row| row.get("command") == Some(&serde_json::json!("solution-explorer.build-solution"))))
        .cloned()
        .unwrap_or_default();
    assert_eq!(build_solution.get("isImplemented"), Some(&serde_json::json!(false)), "tree: {tree_value}");
}
