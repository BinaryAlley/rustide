//! The behavior tests of references between projects through MCP alone, against a real workbench without a window (specs/solution-explorer/references.md): what
//! an agent can do (AGENTS.md rules 61 and 62), and what it cannot without the user (REFS-051, REFS-052).

use std::{fs, path::PathBuf};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::{ChannelAutomationClient, start_automation};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, fixtures::with_mcp_on};
use rustide_workspace::{HostLaunchOptions, fixtures::SampleSolutionFolder};
use serde_json::{Value, json};

use crate::workbench_over_mcp::{git_that_reads_nothing, mcp_session, tool_call, tool_result};

/// The tool that adds references or opens the dialog for them.
const ADD_PROJECT_REFERENCE: &str = "command_solution-explorer_add-project-reference";

/// The tool that turns a check of the dialog over.
const TOGGLE_REFERENCE: &str = "command_solution-explorer_toggle-reference";

/// The tool of the dialog's OK.
const CONFIRM_REFERENCES: &str = "command_solution-explorer_confirm-references";

/// The tool that removes a reference.
const REMOVE: &str = "command_solution-explorer_remove";

/// The tool that reads the dialog.
const REFERENCES_STATE: &str = "state_solution-explorer_references";

/// A real workbench with a solution on disk, used by an agent through MCP.
struct ReferencesSession {
    /// The files of the solution.
    files: SampleSolutionFolder,
    /// The application.
    context: TestAppContext,
    /// The agent's connection.
    client: ChannelAutomationClient,
    /// The workbench. Dropping it would end its services.
    _workbench: Workbench,
}

impl ReferencesSession {
    /// Starts the workbench with a loaded solution and without a language host.
    ///
    /// # Errors
    ///
    /// Returns why it could not be created.
    fn new() -> Result<Self, String> {
        let files = SampleSolutionFolder::new(0).map_err(|error| error.to_string())?;
        let context = TestAppContext::single();
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).map_err(|error| error.to_string())?;
        let (client, answering) = context.update(with_mcp_on(start_automation));
        answering.detach();
        let load = files.load();
        context.update(|app| workbench.solution.update(app, |service, service_context| service.open_load(load, service_context)));
        files.finish_everything();
        context.run_until_parked();
        Ok(Self { files, context, client, _workbench: workbench })
    }

    /// Calls the tool `name` with `arguments` as the agent, lets what it started finish, and returns its result and whether it is an error.
    fn call(&self, name: &str, arguments: &Value) -> (Value, bool) {
        let responses = mcp_session(&self.context, &self.client, Vec::new(), &[tool_call(1, name, arguments)]);
        self.context.run_until_parked();
        tool_result(responses.first())
    }

    /// Returns the dialog as the agent reads it.
    fn dialog(&self) -> Value {
        self.call(REFERENCES_STATE, &json!({})).0
    }

    /// Returns the key of the project "Sample.Library" in the tree, with `below` behind it.
    fn library(&self, below: &str) -> String {
        format!("project|{}{below}", self.files.project_path("Sample.Library").to_string_lossy())
    }

    /// Returns the text of the project file of "Sample.Library".
    fn text(&self) -> String {
        fs::read_to_string(self.files.project_path("Sample.Library")).unwrap_or_default()
    }

    /// Switches MCP and Delete Files on in the options window, as only the user can, and returns whether that worked.
    fn allow_deleting(&self) -> bool {
        let steps: [(&'static str, &[(&str, &str)]); 6] = [
            ("tools.options", &[("page", "mcp.general")]),
            ("options.set-value", &[("setting", "mcp.enabled"), ("value", "true")]),
            ("options.accept", &[]),
            ("tools.options", &[("page", "mcp.dangerous-actions")]),
            ("options.set-value", &[("setting", "mcp.allow-delete-files-and-snapshots"), ("value", "true")]),
            ("options.accept", &[]),
        ];
        steps.iter().all(|(command, pairs)| {
            let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
            let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(command), &arguments, app));
            self.context.run_until_parked();
            outcome == CommandOutcome::Completed
        })
    }
}

/// Covers REFS-003, REFS-006, REFS-013, REFS-050 and REFS-051: an agent reads the dialog, checks a project and confirms, without a window and without any
/// permission.
#[test]
fn serve_mcp_when_an_agent_uses_the_dialog_for_references_should_change_the_project() {
    // Arrange
    let session = ReferencesSession::new().expect("the session can be set up");
    let standard = session.files.project_path("Sample.Standard").to_string_lossy().into_owned();

    // Act
    let opened = session.call(ADD_PROJECT_REFERENCE, &json!({ "node": session.library("") }));
    let at_first = session.dialog();
    let toggled = session.call(TOGGLE_REFERENCE, &json!({ "project": standard }));
    let checked = session.dialog();
    let confirmed = session.call(CONFIRM_REFERENCES, &json!({}));

    // Assert
    assert!([&opened, &toggled, &confirmed].iter().all(|(_, is_error)| !is_error), "{opened:?} {toggled:?} {confirmed:?}");
    let names = |dialog: &Value| dialog["rows"].as_array().into_iter().flatten().map(|row| row["name"].clone()).collect::<Vec<Value>>();
    assert_eq!(names(&at_first), [json!("Sample.Listing"), json!("Sample.Standard")]);
    assert_eq!((&at_first["rows"][1]["isChecked"], &checked["rows"][1]["isChecked"]), (&json!(false), &json!(true)));
    assert_eq!(session.dialog(), Value::Null, "the dialog closed");
    assert!(session.text().contains("Sample.Standard.csproj"), "{}", session.text());
    let operations = session.call("state_solution-explorer_file-operations", &json!({})).0;
    let last = operations["operations"].as_array().and_then(|all| all.last()).cloned().unwrap_or_default();
    assert_eq!((&last["kind"], &last["result"]), (&json!("change-project-references"), &json!("succeeded")), "{last}");
}

/// Covers REFS-020, REFS-050 and REFS-051: adding needs no permission; removing, in the tree and with OK, needs Delete Files, which only the user switches on.
#[test]
fn serve_mcp_when_an_agent_removes_a_reference_should_need_delete_files() {
    // Arrange
    let session = ReferencesSession::new().expect("the session can be set up");
    let reference = session.library("/|dependencies/Projects/Sample.Standard");
    let standard = session.files.project_path("Sample.Standard").to_string_lossy().into_owned();

    // Act
    let added = session.call(ADD_PROJECT_REFERENCE, &json!({ "node": session.library(""), "projects": "Sample.Standard" }));
    let refused = session.call(REMOVE, &json!({ "node": reference }));
    session.call(ADD_PROJECT_REFERENCE, &json!({ "node": session.library("") }));
    session.call(TOGGLE_REFERENCE, &json!({ "project": standard }));
    let refused_in_the_dialog = session.call(CONFIRM_REFERENCES, &json!({}));
    session.call("command_solution-explorer_cancel-references", &json!({}));
    let after_the_refusals = session.text();
    let is_allowed = session.allow_deleting();
    let removed = session.call(REMOVE, &json!({ "node": reference }));

    // Assert
    assert!(!added.1, "{added:?}");
    for (result, is_error) in [refused, refused_in_the_dialog] {
        assert!(is_error && result.to_string().contains("Delete Files"), "{result}");
    }
    assert!(after_the_refusals.contains("Sample.Standard.csproj"), "{after_the_refusals}");
    assert!(is_allowed && !removed.1, "{removed:?}");
    assert!(!session.text().contains("Sample.Standard.csproj"), "{}", session.text());
}
