//! Behavior tests of AGENTS.md rule 62 for Undo and Redo: an agent edits a file, reads its steps, takes several back and makes them again, and reads the
//! toolbar, the Edit menu and the lists, through MCP alone (UNDOREDO-060 to UNDOREDO-065).

use std::{fs, path::PathBuf};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::{ChannelAutomationClient, start_automation};
use rustide_user_interface::fixtures::with_mcp_on;
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::workbench_over_mcp::{entry_of, git_that_reads_nothing, mcp_session, tool_call, tool_result};

/// A workbench with an agent connected to it, and a folder of files the agent may open.
pub(crate) struct Agent {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The agent's connection.
    pub(crate) client: ChannelAutomationClient,
    /// The folder; removed when the value is dropped.
    pub(crate) folder: TempDir,
    /// Keeps the workbench.
    _workbench: Workbench,
}

impl Agent {
    /// Creates the workbench and connects the agent.
    ///
    /// # Errors
    ///
    /// Returns why the workbench or the folder could not be made.
    pub(crate) fn new() -> Result<Self, String> {
        let context = TestAppContext::single();
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).map_err(|error| error.to_string())?;
        let (client, answering) = context.update(with_mcp_on(start_automation));
        answering.detach();
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        Ok(Self { context, client, folder, _workbench: workbench })
    }

    /// Calls the tool `name` with `arguments`, and returns its result and whether it is an error.
    pub(crate) fn call(&self, name: &str, arguments: &Value) -> (Value, bool) {
        let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } });
        let initialized = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        let messages = [initialize, initialized, tool_call(2, name, arguments)];
        let responses = mcp_session(&self.context, &self.client, vec![self.folder.path().to_path_buf()], &messages);
        self.context.run_until_parked();
        tool_result(responses.get(1))
    }

    /// Reads the state behind the tool `name`.
    pub(crate) fn read(&self, name: &str) -> Value {
        self.call(name, &json!({})).0
    }

    /// Writes `text` to the file `name`, opens it and returns its path.
    ///
    /// # Errors
    ///
    /// Returns why the file could not be written.
    pub(crate) fn open(&self, name: &str, text: &str) -> Result<String, String> {
        let path = self.folder.path().join(name);
        fs::write(&path, text).map_err(|error| error.to_string())?;
        let path = path.to_string_lossy().into_owned();
        self.call("command_file_open-file", &json!({ "path": path }));
        Ok(path)
    }

    /// Returns the text of the open document at `path`.
    fn text(&self, path: &str) -> Option<String> {
        let documents = self.read("state_shell_documents");
        let document = documents.get("documents")?.as_array()?.iter().find(|document| document.get("path") == Some(&json!(path)))?.clone();
        document.pointer("/state/text").and_then(Value::as_str).map(str::to_owned)
    }

    /// Returns whether the toolbar buttons and the Edit menu rows of Undo and Redo are enabled, in that order.
    fn enabled(&self) -> Vec<Option<bool>> {
        let toolbar = self.read("state_shell_toolbar");
        let rows = self.read("state_shell_menus").pointer("/1/rows").cloned().unwrap_or_default();
        let is_enabled = |entries: &Value, command: &str| entry_of(entries, command).get("isEnabled").and_then(Value::as_bool);
        [&toolbar, &rows].into_iter().flat_map(|entries| ["edit.undo", "edit.redo"].map(|command| is_enabled(entries, command))).collect()
    }
}

/// Returns the names in the list of steps `state`, in order.
fn names(state: &Value) -> Vec<&str> {
    state
        .get("steps")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |steps| steps.iter().filter_map(|step| step.get("name").and_then(Value::as_str)).collect())
}

/// Covers UNDOREDO-060 to UNDOREDO-065.
#[test]
fn serve_mcp_when_an_agent_edits_a_file_should_let_it_read_undo_and_redo_its_steps() {
    // Arrange
    let agent = Agent::new().expect("the workbench is created once");
    let path = agent.open("notes.txt", "old\n").expect("the file can be written");
    let enabled_at_first = agent.enabled();

    // Act
    agent.call("command_editor_insert-text", &json!({ "text": "a" }));
    agent.call("command_editor_new-line", &json!({}));
    agent.call("command_editor_insert-text", &json!({ "text": "b" }));
    let (undo_steps, redo_steps) = (agent.read("state_shell_undo-steps"), agent.read("state_shell_redo-steps"));
    let undone = agent.call("command_edit_undo-steps", &json!({ "count": "2" }));
    let after_undo = (agent.text(&path), agent.enabled(), agent.read("state_shell_redo-steps"));
    let redone = agent.call("command_edit_redo", &json!({}));
    let after_redo = agent.text(&path);

    // Assert
    assert_eq!(enabled_at_first, vec![Some(false); 4]);
    assert_eq!((names(&undo_steps), names(&redo_steps)), (vec!["Typing", "New Line", "Typing"], vec![]), "{undo_steps}");
    assert_eq!(undo_steps.get("history"), Some(&json!({ "kind": "document", "path": path })));
    assert!(!undone.1 && !redone.1, "{undone:?} {redone:?}");
    assert_eq!((after_undo.0.as_deref(), after_undo.1), (Some("aold\n"), vec![Some(true); 4]));
    assert_eq!(names(&after_undo.2), ["New Line", "Typing"], "{:?}", after_undo.2);
    assert_eq!(after_redo.as_deref(), Some("a\nold\n"));
}

/// Covers UNDOREDO-063, LONGSTATE-010 and LONGSTATE-013: an agent reads a long list of steps in parts, like the rows of any other long state.
#[test]
fn serve_mcp_when_an_agent_gives_a_start_and_a_count_should_return_that_part_of_the_undo_steps() {
    // Arrange
    let agent = Agent::new().expect("the workbench is created once");
    agent.open("notes.txt", "old\n").expect("the file can be written");
    agent.call("command_editor_insert-text", &json!({ "text": "a" }));
    agent.call("command_editor_new-line", &json!({}));
    agent.call("command_editor_insert-text", &json!({ "text": "b" }));
    agent.call("command_editor_delete-backward", &json!({}));
    let cases = [
        (json!({}), 0, vec!["Delete", "Typing", "New Line", "Typing"]),
        (json!({ "start": 1, "count": 2 }), 1, vec!["Typing", "New Line"]),
        (json!({ "start": "1", "count": "2" }), 1, vec!["Typing", "New Line"]),
        (json!({ "start": 2 }), 2, vec!["New Line", "Typing"]),
        (json!({ "count": 1 }), 0, vec!["Delete"]),
        (json!({ "count": 0 }), 0, vec![]),
        (json!({ "start": 4 }), 4, vec![]),
    ];

    for (arguments, first_step, expected) in cases {
        // Act
        let (state, is_error) = agent.call("state_shell_undo-steps", &arguments);

        // Assert
        assert!(!is_error, "case: {arguments}: {state}");
        assert_eq!(names(&state), expected, "case: {arguments}");
        assert_eq!((state.get("stepCount"), state.get("firstStep")), (Some(&json!(4)), Some(&json!(first_step))), "case: {arguments}");
    }
}

/// Covers UNDOREDO-014, UNDOREDO-062 and UNDOREDO-071: an agent is told about every command that did not run, and why.
#[test]
fn serve_mcp_when_an_agent_undoes_what_cannot_be_undone_should_tell_it_so() {
    // Arrange
    let agent = Agent::new().expect("the workbench is created once");
    let path = agent.open("notes.txt", "old\n").expect("the file can be written");
    let nothing_yet = agent.call("command_edit_undo", &json!({}));
    agent.call("command_editor_new-line", &json!({}));
    // A call without a required argument is refused before the command runs, so it has no outcome to report.
    let cases = [
        ("nothing to redo", "command_edit_redo", json!({}), json!("failed")),
        ("more steps than there are", "command_edit_undo-steps", json!({ "count": "2" }), json!("failed")),
        ("no count", "command_edit_undo-steps", json!({}), Value::Null),
        ("a count of nothing", "command_edit_undo-steps", json!({ "count": "0" }), json!("failed")),
        ("a global action", "command_edit_undo-last-global-action", json!({}), json!("failed")),
        ("a global action to redo", "command_edit_redo-last-global-action", json!({}), json!("failed")),
    ];

    for (case, tool, arguments, kind) in cases {
        // Act
        let (result, is_error) = agent.call(tool, &arguments);

        // Assert
        assert!(is_error, "case: {case}: {result}");
        assert_eq!(result.get("kind").cloned().unwrap_or_default(), kind, "case: {case}: {result}");
        assert_eq!(agent.text(&path).as_deref(), Some("\nold\n"), "case: {case}");
    }
    assert!(nothing_yet.1, "{nothing_yet:?}");
}

/// Covers UNDOREDO-060 and UNDOREDO-063: an agent opens a list, reads what a human sees in it, and closes it.
#[test]
fn serve_mcp_when_an_agent_opens_the_undo_list_should_let_it_read_and_close_it() {
    // Arrange
    let agent = Agent::new().expect("the workbench is created once");
    let path = agent.open("notes.txt", "old\n").expect("the file can be written");
    agent.call("command_editor_new-line", &json!({}));

    // Act
    let opened = agent.call("command_edit_undo-list", &json!({}));
    let while_open = agent.read("state_shell_undo-steps");
    let closing = agent.call("command_edit_close-undo-list", &json!({}));
    let after = agent.read("state_shell_undo-steps");

    // Assert
    assert!(!opened.1 && !closing.1, "{opened:?} {closing:?}");
    let list = |state: &Value| ["isListOpen", "selectedCount", "countLine"].map(|name| state.get(name).cloned().unwrap_or_default());
    assert_eq!(list(&while_open), [json!(true), json!(1), json!("Undo 1 Action")], "{while_open}");
    assert_eq!(list(&after), [json!(false), json!(0), Value::Null], "{after}");
    assert_eq!(agent.text(&path).as_deref(), Some("\nold\n"));
}
