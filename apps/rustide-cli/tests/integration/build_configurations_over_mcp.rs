//! The behavior test of saving the build configurations through MCP alone, against a real workbench, for a solution with a project outside the folders that
//! the agent may use (BUILDCONFIG-054, MCPOPTIONS-054, MCPOPTIONS-059; AGENTS.md rules 62 and 63).

use std::{
    fs,
    path::Path,
    thread,
    time::{Duration, Instant},
};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::start_automation;
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, fixtures::with_mcp_on};
use rustide_workspace::fixtures::FakeHostProgram;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::workbench_over_mcp::{git_that_reads_nothing, mcp_session, open_solution_as_a_person, tool_call, tool_result};

/// What an agent is told about a file in none of the folders it may use (MCPOPTIONS-059).
const OUTSIDE_REFUSAL: &str = "This did not run. The file is outside the folders AI agents may use.";

/// A project file that names its configurations.
const PROJECT: &str =
    "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <PropertyGroup>\n    <Configurations>Debug;Release</Configurations>\n  </PropertyGroup>\n</Project>\n";

/// How long a test waits for what other threads write before it gives up.
const WAIT_LIMIT: Duration = Duration::from_secs(60);

/// Returns the text of the file at `path`, or an empty one when it cannot be read.
fn text_of(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

/// Adds the configuration Staging to the project at `project`, and to nothing else, as a person does.
fn add_staging_as_a_person(context: &TestAppContext, project: &Path) -> CommandOutcome {
    let arguments = CommandArguments::default().with("name", "Staging").with("project", project.to_string_lossy()).with("createInProjects", "false");
    let outcome = context.update(|app| CommandDispatcher::run(CommandId::new("build.create-configuration"), &arguments, app));
    context.run_until_parked();
    outcome
}

/// Lets what waits happen and time pass until `is_done` holds, which depends on the thread that writes the files, and returns whether it ever does.
fn wait_until(context: &TestAppContext, is_done: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + WAIT_LIMIT;
    context.executor().allow_parking();
    loop {
        context.run_until_parked();
        if is_done() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::park_timeout(Duration::from_millis(5));
        context.executor().advance_clock(Duration::from_millis(5));
    }
}

/// Covers BUILDCONFIG-054, MCPOPTIONS-054 and MCPOPTIONS-059 through MCP (AGENTS.md rules 62 and 63): a person changed the configurations of a project in the
/// solution's folder and of one outside. The Save All of an agent writes the project file in its folders and leaves the other one unwritten, its result names
/// that file and says why, and the agent reads that changes are still unsaved.
#[test]
fn serve_mcp_when_an_agent_saves_all_with_a_changed_project_file_outside_its_folders_should_leave_it_unwritten_and_name_it() {
    // Arrange
    let root = TempDir::new().expect("a temporary folder can be created");
    let solution = root.path().join("solution").join("Shop.slnx");
    let inside = root.path().join("solution").join("Inside").join("Inside.csproj");
    let outside = root.path().join("outside").join("Outside.csproj");
    let projects = r#"<Solution><Project Path="Inside/Inside.csproj" /><Project Path="../outside/Outside.csproj" /></Solution>"#;
    for (path, text) in [(&inside, PROJECT), (&outside, PROJECT), (&solution, projects)] {
        fs::create_dir_all(path.parent().expect("every file is in a folder")).expect("the folder can be made");
        fs::write(path, text).expect("the file can be written");
    }
    let host = FakeHostProgram::reporting(&[(&inside, Vec::new()), (&outside, Vec::new())]).expect("the program can be written");
    let context = TestAppContext::single();
    let workbench =
        context.update(|app| Workbench::create_with_git(app, host.launch_options(), git_that_reads_nothing())).expect("the workbench is created once");
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    open_solution_as_a_person(&context, &workbench, &solution).expect("the solution opens");
    context.run_until_parked();
    let created = [&inside, &outside].map(|project| add_staging_as_a_person(&context, project));

    // Act
    let responses = mcp_session(&context, &client, Vec::new(), &[tool_call(1, "command_file_save-all", &json!({}))]);

    // Assert
    let is_inside_written = wait_until(&context, || text_of(&inside).contains("Staging"));
    let saved = responses.first().and_then(|response| response.pointer("/result/content/0/text")).and_then(Value::as_str).unwrap_or_default();
    let read = mcp_session(&context, &client, Vec::new(), &[tool_call(2, "state_build_configurations", &json!({}))]);
    assert_eq!(created, [CommandOutcome::Completed, CommandOutcome::Completed]);
    assert!(tool_result(responses.first()).1, "the result is no error: {responses:?}");
    assert!(saved.contains("Outside.csproj") && saved.contains(OUTSIDE_REFUSAL), "the result does not name the file and say why: {saved}");
    assert!(!saved.contains("Inside.csproj"), "the result names a file in the agent's folders: {saved}");
    assert!(is_inside_written, "the project file in the agent's folders was not written: {}", text_of(&inside));
    assert_eq!(text_of(&outside), PROJECT, "the project file outside the agent's folders was written");
    assert_eq!(tool_result(read.first()).0.get("hasUnsavedChanges"), Some(&json!(true)), "the change of the person still has to be saved: {read:?}");
}
