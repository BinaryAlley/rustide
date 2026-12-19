//! The behavior tests of AGENTS.md rule 63 and ADR 0006: what an agent may not do through MCP until the user turns it on, against a real workbench.

use std::{cell::Cell, fs, path::PathBuf, rc::Rc};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::{ChannelAutomationClient, start_automation};
use rustide_workspace::{HostLaunchOptions, fixtures::SolutionFileFixture};
use serde_json::{Value, json};

use crate::workbench_over_mcp::{git_that_reads_nothing, mcp_session, open_solution_as_a_person, tool_call, tool_result};

/// A real workbench that an agent uses through MCP, with a file it has opened and changed but not saved.
struct AgentSession {
    /// The application.
    context: TestAppContext,
    /// The workbench, for what the person does in it.
    workbench: Workbench,
    /// The agent's connection.
    client: ChannelAutomationClient,
    /// The folder the agent may use, which holds the file.
    folder: tempfile::TempDir,
    /// The changed file.
    file: PathBuf,
}

impl AgentSession {
    /// Starts the workbench, and opens and changes the file through MCP.
    ///
    /// # Errors
    ///
    /// Returns why the workbench or the file could not be set up.
    fn with_changed_file() -> Result<Self, String> {
        let context = TestAppContext::single();
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        let file = folder.path().join("Notes.txt");
        fs::write(&file, "first line\n").map_err(|error| error.to_string())?;
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).map_err(|error| error.to_string())?;
        let (client, answering) = context.update(start_automation);
        answering.detach();
        let session = Self { context, workbench, client, folder, file };
        let path = session.file.display().to_string();
        session.call(&[("command_file_open-file", json!({ "path": path }))]);
        let changed =
            session.call(&[("command_editor_set-selection", json!({ "anchor": "0" })), ("command_editor_insert-text", json!({ "text": "changed " }))]);
        if changed.iter().any(|(_, is_error)| *is_error) {
            return Err(format!("the file could not be changed: {changed:?}"));
        }
        Ok(session)
    }

    /// Calls the tools `calls`, each with its arguments, one after the other in one MCP session, and returns each result and whether it is an error.
    fn call(&self, calls: &[(&str, Value)]) -> Vec<(Value, bool)> {
        self.responses(calls).iter().map(|response| tool_result(Some(response))).collect()
    }

    /// Calls the tools `calls` as [`Self::call`] does, and returns the whole responses.
    fn responses(&self, calls: &[(&str, Value)]) -> Vec<Value> {
        let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } });
        let mut messages = vec![initialize, json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })];
        messages.extend((2..).zip(calls).map(|(id, (name, arguments))| tool_call(id, name, arguments)));
        let mut responses = mcp_session(&self.context, &self.client, vec![self.folder.path().to_path_buf()], &messages);
        self.context.run_until_parked();
        responses.drain(..1.min(responses.len()));
        responses
    }
}

/// Returns whether `result` is the refusal of a command that needs the permission `name`.
fn is_refused(result: Option<&(Value, bool)>, name: &str) -> bool {
    result.is_some_and(|(value, is_error)| {
        let message = value.get("message").and_then(Value::as_str).unwrap_or_default();
        *is_error && message.contains(name) && message.contains("did not run") && message.contains("Only the user can turn")
    })
}

/// Covers ADR 0006, points 2 to 4, and EDITOR-121: an agent cannot answer Don't Save, and the question stays open for Save and Cancel.
#[test]
fn serve_mcp_when_an_agent_answers_dont_save_should_refuse_and_leave_the_prompt_open() {
    // Arrange
    let session = AgentSession::with_changed_file().expect("the session can be set up");
    let path = session.file.display().to_string();
    let asked = session.call(&[("command_window_close-document", json!({ "path": path })), ("state_shell_save-prompt", json!({}))]);

    // Act
    let results = session.call(&[
        ("command_window_answer-save-prompt", json!({ "answer": "dont-save" })),
        ("state_shell_save-prompt", json!({})),
        ("command_window_answer-save-prompt", json!({ "answer": "cancel" })),
        ("state_shell_save-prompt", json!({})),
        ("state_shell_documents", json!({})),
    ]);

    // Assert
    assert!(asked.get(1).is_some_and(|(prompt, _)| !prompt.is_null()), "{asked:?}");
    assert!(is_refused(results.first(), "Discard Unsaved Work"), "{results:?}");
    assert_eq!(results.get(1), asked.get(1), "the prompt is still open as it was");
    assert_eq!(results.get(2).map(|(_, is_error)| *is_error), Some(false), "cancel: {results:?}");
    assert_eq!(results.get(3), Some(&(Value::Null, false)));
    assert_eq!(results.get(4).and_then(|(documents, _)| documents.pointer("/documents/0/isDirty")), Some(&json!(true)), "{results:?}");
    assert_eq!(fs::read_to_string(&session.file).ok().as_deref(), Some("first line\n"));
}

/// Covers ADR 0006, points 2 and 3: other spellings of the dangerous answer do not get through either.
#[test]
fn serve_mcp_when_an_agent_writes_dont_save_differently_should_not_discard_anything() {
    // Arrange
    let session = AgentSession::with_changed_file().expect("the session can be set up");
    let path = session.file.display().to_string();
    session.call(&[("command_window_close-document", json!({ "path": path }))]);

    for answer in ["DONT-SAVE", "Dont-Save", " dont-save", "dont-save ", "dont_save", "don't save", ""] {
        // Act
        let results = session.call(&[("command_window_answer-save-prompt", json!({ "answer": answer })), ("state_shell_documents", json!({}))]);

        // Assert
        assert_eq!(results.first().map(|(_, is_error)| *is_error), Some(true), "answer: {answer:?}");
        assert_eq!(results.get(1).and_then(|(documents, _)| documents.pointer("/documents/0/isDirty")), Some(&json!(true)), "answer: {answer:?}");
    }
}

/// Covers ADR 0006, points 2 and 3: an agent cannot close the program, and the user is not asked anything.
#[test]
fn serve_mcp_when_an_agent_exits_rustide_should_refuse_and_ask_nothing() {
    // Arrange
    let mut session = AgentSession::with_changed_file().expect("the session can be set up");
    let has_quit = Rc::new(Cell::new(false));
    let quit = Rc::clone(&has_quit);
    session.context.on_quit(move || quit.set(true));

    // Act
    let results = session.call(&[("command_file_exit", json!({})), ("state_shell_save-prompt", json!({}))]);

    // Assert
    assert!(is_refused(results.first(), "Exit Rustide"), "{results:?}");
    assert_eq!(results.get(1), Some(&(Value::Null, false)), "no question opened");
    assert!(!has_quit.get());
}

/// Covers ADR 0006, points 1 to 3, and MCPOPTIONS-022 (operator, 2026-12-18): an agent cannot open a solution, not even one in a folder it may use. Nothing
/// opens, and the solution the person has open stays open.
#[test]
fn serve_mcp_when_an_agent_opens_a_solution_should_refuse_and_keep_the_open_one() {
    // Arrange
    let session = AgentSession::with_changed_file().expect("the session can be set up");
    let mut solution_fixture = SolutionFileFixture::default();
    let person_solution = solution_fixture.create();
    let agent_solution = session.folder.path().join("Agent.slnx");
    fs::write(&agent_solution, "<Solution />\n").expect("the solution file can be written");
    let opening = [
        ("command_file_open-project-solution", json!({ "path": agent_solution.display().to_string() })),
        ("command_file_open-project-solution", json!({})),
        ("state_workspace_solution", json!({})),
    ];

    // Act
    let without_solution = session.call(&opening);
    let opened = open_solution_as_a_person(&session.context, &session.workbench, person_solution.path());
    let before = session.call(&[("state_workspace_solution", json!({}))]);
    let beside_open_one = session.call(&opening);
    let after = session.call(&[("state_workspace_solution", json!({}))]);

    // Assert
    for results in [&without_solution, &beside_open_one] {
        assert!(is_refused(results.first(), "Open Solutions"), "{results:?}");
        assert!(is_refused(results.get(1), "Open Solutions"), "without a path: {results:?}");
    }
    assert_eq!(without_solution.get(2), Some(&(Value::Null, false)), "nothing opened");
    assert_eq!(opened, Ok(()));
    let person_path = json!(person_solution.path().display().to_string());
    assert_eq!(before.first().and_then(|(solution, _)| solution.get("path")), Some(&person_path), "{before:?}");
    assert_eq!(beside_open_one.get(2), before.first(), "the open solution stays");
    assert_eq!(after, before);
    assert!(!session.context.did_prompt_for_paths(), "the person is not asked for a file");
}

/// Covers ADR 0006, point 6: the list of tools an agent reads says what it may not do.
#[test]
fn serve_mcp_when_an_agent_lists_the_tools_should_say_which_are_off() {
    // Arrange
    let session = AgentSession::with_changed_file().expect("the session can be set up");
    let messages = [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } }),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
    ];

    // Act
    let responses = mcp_session(&session.context, &session.client, Vec::new(), &messages);

    // Assert
    let tools = responses.get(1).and_then(|response| response.pointer("/result/tools")).and_then(Value::as_array).cloned().unwrap_or_default();
    let description = |name: &str| {
        let tool = tools.iter().find(|tool| tool.get("name") == Some(&json!(name)));
        tool.and_then(|tool| tool.get("description")).and_then(Value::as_str).unwrap_or_default().to_owned()
    };
    let open = description("command_file_open-project-solution");
    let (exit, answer, save) = (description("command_file_exit"), description("command_window_answer-save-prompt"), description("command_file_save"));
    assert!(exit.contains("Exit Rustide") && exit.contains("is off"), "exit: {exit}");
    assert!(open.contains("Open Solutions") && open.contains("is off"), "open: {open}");
    assert!(answer.contains("Discard Unsaved Work") && answer.contains("dont-save") && answer.contains("is off"), "answer: {answer}");
    assert!(!save.is_empty() && !save.contains("permission"), "save: {save}");
}
