//! The behavior test of AGENTS.md rule 62 for the pages with the properties of projects: an agent opens one, changes properties and reads all of it through
//! MCP alone, against a real workbench, once the user has turned on what the commands of a build need.

use std::{
    fs, thread,
    time::{Duration, Instant},
};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::start_automation;
use rustide_commands::CommandOutcome;
use rustide_user_interface::{
    RUN_PROGRAMS,
    fixtures::{switch_agent_permissions_on, with_mcp_on},
};
use rustide_workspace::{NodeKey, fixtures::FakeHostProgram};
use serde_json::{Value, json};

use crate::{
    real_host_shell::RealHostShell,
    workbench_over_mcp::{git_that_reads_nothing, mcp_session, open_solution_as_a_person, tool_call, tool_result},
};

/// How long the test waits for something to happen.
const WAIT_LIMIT: Duration = Duration::from_secs(20);

/// Covers PROJPROP-001, PROJPROP-032, PROJPROP-043 and PROJPROP-050.
#[test]
fn serve_mcp_when_an_agent_changes_properties_should_do_what_a_person_can() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let (solution, project) = (folder.path().join("River.slnx"), folder.path().join("River.Gate.csproj"));
    fs::write(&project, "<Project>\n  <PropertyGroup>\n    <Nullable>enable</Nullable>\n  </PropertyGroup>\n</Project>\n").expect("the file can be written");
    fs::write(&solution, r#"<Solution><Project Path="River.Gate.csproj" /></Solution>"#).expect("the file can be written");
    let host = FakeHostProgram::reporting(&[(&project, Vec::new())]).expect("the program can be written");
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
    let wait_until = |is_met: &dyn Fn() -> bool| {
        let deadline = Instant::now() + WAIT_LIMIT;
        while !is_met() {
            if Instant::now() >= deadline {
                return false;
            }
            thread::park_timeout(Duration::from_millis(5));
            context.executor().advance_clock(Duration::from_millis(5));
        }
        true
    };
    let holds = |text: &str| fs::read_to_string(&project).unwrap_or_default().contains(text);

    // Act
    let node = NodeKey::of_project(&project).to_string();
    let is_selected = wait_until(&|| !call("command_solution-explorer_select-node", json!({ "node": node })).1);
    let opened = call("command_solution-explorer_properties", json!({}));
    // The file is read in the background after the page opened.
    let is_set = wait_until(&|| !call("command_project-properties_set", json!({ "property": "nullable", "value": "disable" })).1);
    let added = call("command_project-properties_add-using", json!({ "using": "River.Water", "alias": "Water" }));
    let is_written = wait_until(&|| holds("<Nullable>disable</Nullable>") && holds("<Using Include=\"River.Water\" Alias=\"Water\" />"));
    let state = call("state_project-properties_pages", json!({})).0;
    let event = json!({ "property": "pre-build-event", "value": "echo before" });
    let refused = call("command_project-properties_set", event.clone());
    context.update(|app| switch_agent_permissions_on(app, &[RUN_PROGRAMS.name]));
    let allowed = call("command_project-properties_set", event);

    // Assert
    assert!(is_selected && !opened.1 && is_set && is_written, "{opened:?}");
    assert_eq!(state["pages"][0]["title"], "River.Gate", "{state}");
    assert!(!added.1 && state["pages"][0]["globalUsings"]["showsImported"] == true, "{added:?} {state}");
    assert!(refused.1 && refused.0.to_string().contains(RUN_PROGRAMS.name), "{refused:?}");
    assert!(!allowed.1 && wait_until(&|| holds("echo before")), "{allowed:?}");
}

/// Returns the property `id` of the page that an agent reads in `shell`, or null.
fn property(shell: &RealHostShell, id: &str) -> Value {
    let state = shell.agent_call("state_project-properties_pages", &json!({})).0;
    let shown = state.pointer("/pages/0/properties").and_then(Value::as_array).cloned().unwrap_or_default();
    shown.into_iter().find(|property| property.get("property") == Some(&json!(id))).unwrap_or_default()
}

/// Covers PROJPROP-036 and PROJPROP-037: the page shows what the real language host makes of the project, and after a change the editor follows the project
/// that was loaded anew. A person makes the change, because one of an agent is loaded only once a person goes on (MCPOPTIONS-065).
#[test]
fn serve_mcp_when_nullable_is_switched_off_with_the_real_host_should_take_its_warnings_out_of_the_editor() {
    // Arrange
    let shell = RealHostShell::new("namespace Shop;\n\npublic class Shelf\n{\n    public string Name = null;\n}\n").expect("the solution opens");
    let file = shell.path("Shelf.cs").to_string_lossy().into_owned();
    shell.person_runs("file.open-file", &[("path", &file)]);
    let has_warning = |is_expected: bool| {
        let documents = shell.agent_call("state_shell_documents", &json!({})).0;
        let all = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
        let shown = all.iter().find(|document| document.get("path") == Some(&json!(file))).and_then(|document| document.pointer("/state/diagnostics"));
        shown.is_some_and(|found| found["isSyntaxOnly"] == false && found["isCurrent"] == true && found.to_string().contains("CS8625") == is_expected)
    };
    shell.wait_until("the warning is there", || has_warning(true));

    // Act
    let opened = shell.person_runs("project-properties.open", &[("project", "Shop")]);
    shell.wait_until("the page shows what the host says", || property(&shell, "assembly-name").pointer("/values/0/result") == Some(&json!("Shop")));
    let changed = shell.person_runs("project-properties.set", &[("property", "nullable"), ("value", "disable")]);

    // Assert
    assert!(opened == CommandOutcome::Completed && matches!(changed, CommandOutcome::Started { .. }), "{opened:?}, {changed:?}");
    shell.wait_until("the warning has gone", || has_warning(false));
}

/// Covers PROJPROP-043: the table has the usings that the real language host finds, with those of .NET as ones that cannot be changed.
#[test]
fn set_when_the_implicit_usings_are_switched_on_with_the_real_host_should_show_those_of_the_sdk() {
    // Arrange
    let shell = RealHostShell::new("namespace Shop;\n\npublic class Shelf\n{\n}\n").expect("the solution opens");
    let is_restored = || fs::read_to_string(shell.path("obj/project.assets.json")).is_ok_and(|text| text.contains("net11.0"));
    shell.wait_until("the packages are restored when the solution opens", is_restored);
    shell.person_runs("project-properties.open", &[("project", "Shop")]);
    shell.wait_until("the page shows what the host says", || property(&shell, "assembly-name").pointer("/values/0/result") == Some(&json!("Shop")));
    // For a moment after the solution opened, another process has the project file open, and then it cannot be written.
    shell.wait_until("the project file can be written", || fs::OpenOptions::new().append(true).open(shell.path("Shop.csproj")).is_ok());
    let of_sdk = || {
        let state = shell.agent_call("state_project-properties_pages", &json!({})).0;
        let usings = state.pointer("/pages/0/globalUsings/usings").and_then(Value::as_array).cloned().unwrap_or_default();
        usings.into_iter().find(|using| using.get("using") == Some(&json!("System.Linq")))
    };

    // Act
    let outcome = shell.person_runs("project-properties.set", &[("property", "implicit-usings"), ("value", "true")]);

    // Assert
    assert!(!matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    let change = || shell.agent_call("state_project-properties_pages", &json!({})).0.pointer("/pages/0/changes/0").cloned().unwrap_or_default();
    shell.wait_until("the project file is written or not", || change().get("state").is_some_and(|state| state != "running"));
    assert_eq!(change().get("state"), Some(&json!("succeeded")), "{}", change());
    shell.wait_until("the usings of the SDK show", || of_sdk().is_some());
    assert_eq!(of_sdk().and_then(|using| using.get("canChange").cloned()), Some(json!(false)));
}

/// Covers PROJPROP-041: after a change of the framework the packages are restored for the new one.
#[test]
fn set_when_the_framework_changes_with_the_real_host_should_restore_the_packages() {
    // Arrange
    let shell = RealHostShell::new("namespace Shop;\n\npublic class Shelf\n{\n}\n").expect("the solution opens");
    let restored = || fs::read_to_string(shell.path("obj/project.assets.json")).unwrap_or_default();
    shell.wait_until("the packages are restored when the solution opens", || restored().contains("net11.0"));
    shell.person_runs("project-properties.open", &[("project", "Shop")]);
    shell.wait_until("the page shows its rows", || property(&shell, "target-system") != Value::Null);
    let before = restored();

    // Act
    let outcome = shell.person_runs("project-properties.set", &[("property", "target-system"), ("value", "Windows")]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    shell.wait_until("the packages are restored for Windows", || restored().contains("net11.0-windows"));
    assert!(!before.contains("net11.0-windows"), "it was not so before");
}
