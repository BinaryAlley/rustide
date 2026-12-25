//! The behavior test of AGENTS.md rule 62 for the startup item: an agent reads the projects that can be started, chooses one, opens and closes the list and
//! reads the starts, through MCP alone, against a real workbench.

use std::{
    fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::start_automation;
use rustide_host_protocol::StartTarget;
use rustide_user_interface::fixtures::with_mcp_on;
use rustide_workspace::fixtures::FakeHostProgram;
use serde_json::{Value, json};

use crate::workbench_over_mcp::{git_that_reads_nothing, mcp_session, open_solution_as_a_person, tool_call, tool_result};

/// How long the test waits for the language host to report the projects.
const WAIT_LIMIT: Duration = Duration::from_secs(20);

/// Returns the start target of a console program called `name`.
fn program(name: &str) -> StartTarget {
    StartTarget { command: format!("{name}.exe"), arguments: Vec::new(), working_directory: format!("bin/{name}"), is_console_program: true }
}

/// Returns the entry of `command` in the toolbar state `toolbar`.
fn toolbar_entry(toolbar: &Value, command: &str) -> Value {
    toolbar.as_array().into_iter().flatten().find(|entry| entry.get("command") == Some(&json!(command))).cloned().unwrap_or_default()
}

/// Returns `path` as states tell paths: with the separators of this system.
fn path_text(path: &Path) -> Value {
    json!(path.components().collect::<PathBuf>().to_string_lossy())
}

/// Covers STARTBAR-010, STARTBAR-011, STARTBAR-013, STARTBAR-014, STARTBAR-043 and STARTBAR-044. Nothing of it needs a permission, since it starts nothing.
#[test]
fn serve_mcp_when_an_agent_works_with_the_startup_item_should_do_what_a_person_can() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let solution = folder.path().join("Shop.slnx");
    let [library, zeta, alpha] = ["Lib/Lib.csproj", "Zeta/Zeta.csproj", "Alpha/Alpha.csproj"].map(|relative| folder.path().join(relative));
    let projects = r#"<Solution><Project Path="Lib/Lib.csproj" /><Project Path="Zeta/Zeta.csproj" /><Project Path="Alpha/Alpha.csproj" /></Solution>"#;
    for (path, text) in [(&library, "<Project />"), (&zeta, "<Project />"), (&alpha, "<Project />"), (&solution, projects)] {
        fs::create_dir_all(path.parent().expect("every file is in a folder")).expect("the folder can be made");
        fs::write(path, text).expect("the file can be written");
    }
    let host = FakeHostProgram::reporting_programs(&[(&library, None), (&zeta, Some(program("Zeta"))), (&alpha, Some(program("Alpha")))])
        .expect("the program can be written");
    let context = TestAppContext::single();
    let workbench =
        context.update(|app| Workbench::create_with_git(app, host.launch_options(), git_that_reads_nothing())).expect("the workbench is created once");
    open_solution_as_a_person(&context, &workbench, &solution).expect("the solution opens");
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let call = |name: &str, arguments: Value| {
        let responses = mcp_session(&context, &client, Vec::new(), &[tool_call(1, name, &arguments)]);
        context.run_until_parked();
        tool_result(responses.first())
    };
    let deadline = Instant::now() + WAIT_LIMIT;
    while call("state_debug_startup-items", json!({})).0.get("itemCount") != Some(&json!(2)) && Instant::now() < deadline {
        thread::park_timeout(Duration::from_millis(5));
        context.executor().advance_clock(Duration::from_millis(5));
    }

    // Act
    let at_first = call("state_debug_startup-items", json!({}));
    let chosen = call("command_debug_select-startup-item", json!({ "project": alpha.to_string_lossy() }));
    let after_choice = call("state_debug_startup-items", json!({}));
    let toolbar = call("state_shell_toolbar", json!({}));
    let opened = call("command_debug_select-startup-item", json!({}));
    let while_open = call("state_debug_startup-items", json!({ "start": 1, "count": 1 }));
    let closed = call("command_debug_close-startup-item-list", json!({}));
    let after_close = call("state_debug_startup-items", json!({}));
    let no_project = call("command_debug_select-startup-item", json!({ "project": folder.path().join("Other.csproj").to_string_lossy() }));
    let starts = call("state_debug_starts", json!({}));

    // Assert
    let names = |state: &Value| -> Vec<Value> {
        state.get("items").and_then(Value::as_array).into_iter().flatten().map(|item| item.get("name").cloned().unwrap_or_default()).collect()
    };
    assert!(!at_first.1, "{at_first:?}");
    assert_eq!(names(&at_first.0), [json!("Alpha"), json!("Zeta")], "the library is no startup item");
    assert_eq!(at_first.0.get("startupProject"), Some(&path_text(&zeta)), "the first project of the solution that can be started");
    assert!(!chosen.1, "{chosen:?}");
    assert_eq!(after_choice.0.get("startupProject"), Some(&path_text(&alpha)));
    assert_eq!(toolbar_entry(&toolbar.0, "debug.select-startup-item").get("text"), Some(&json!("Alpha")));
    assert_eq!(toolbar_entry(&toolbar.0, "debug.start-without-debugging").get("isImplemented"), Some(&json!(true)));
    assert!(!opened.1 && !closed.1, "{opened:?} {closed:?}");
    assert_eq!((while_open.0.get("isListOpen"), while_open.0.get("firstItem")), (Some(&json!(true)), Some(&json!(1))));
    assert_eq!(names(&while_open.0), [json!("Zeta")]);
    assert_eq!(after_close.0.get("isListOpen"), Some(&json!(false)));
    assert!(no_project.1, "a path that is no project of the solution chooses nothing: {no_project:?}");
    assert_eq!(after_close.0.get("startupProject"), Some(&path_text(&alpha)));
    assert_eq!(starts.0, json!({ "isStarting": false, "starts": [] }));
}
