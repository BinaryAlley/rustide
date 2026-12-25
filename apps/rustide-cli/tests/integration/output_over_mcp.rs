//! The behavior test of AGENTS.md rule 62 for the Output window: an agent chooses an output, reads its lines in parts with their kinds, goes to a message and
//! reads where that led, through MCP alone, against a real workbench (OUTPUT-060 to OUTPUT-063, OUTCOLOR-090).

use std::{fs, path::PathBuf, time::Duration};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::{ChannelAutomationClient, start_automation};
use rustide_user_interface::{OutputService, fixtures::with_mcp_on};
use rustide_workspace::{FilePlace, HostLaunchOptions, OutputEntry, OutputMessage, OutputText, Severity};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::workbench_over_mcp::{entry_of, git_that_reads_nothing, mcp_session, tool_call, tool_result};

/// The tool that reads the Output window.
const READ_OUTPUT: &str = "state_output_text";

/// A workbench with two outputs, and an agent connected to it.
struct Agent {
    /// The application.
    context: TestAppContext,
    /// The agent's connection.
    client: ChannelAutomationClient,
    /// The folder the agent may use; removed when the value is dropped.
    folder: TempDir,
    /// The output "Tests".
    tests: OutputText,
    /// Keeps the workbench.
    _workbench: Workbench,
}

impl Agent {
    /// Creates the workbench, writes to the outputs "Build" and "Tests", of which the first is chosen, and connects the agent.
    ///
    /// # Errors
    ///
    /// Returns why the workbench or the folder could not be made.
    fn new() -> Result<Self, String> {
        let context = TestAppContext::single();
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).map_err(|error| error.to_string())?;
        let (client, answering) = context.update(with_mcp_on(start_automation));
        answering.detach();
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        let (builds, tests) = context.update(|app| Ok::<_, String>((OutputService::register(app, "Example")?, OutputService::register(app, "Tests")?)))?;
        builds.append([plain("built")]);
        context.run_until_parked();
        let agent = Self { context, client, folder, tests, _workbench: workbench };
        agent.settle();
        Ok(agent)
    }

    /// Lets everything that waits for a moment happen, such as taking over what was written.
    fn settle(&self) {
        self.context.run_until_parked();
        self.context.executor().advance_clock(Duration::from_secs(1));
        self.context.run_until_parked();
    }

    /// Calls the tool `name` with `arguments`, and returns its result and whether it is an error.
    fn call(&self, name: &str, arguments: &Value) -> (Value, bool) {
        let parameters = json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } });
        let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": parameters });
        let initialized = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        let messages = [initialize, initialized, tool_call(2, name, arguments)];
        let response = mcp_session(&self.context, &self.client, vec![self.folder.path().to_path_buf()], &messages);
        self.settle();
        tool_result(response.get(1))
    }
}

/// Returns the entry that a tool's plain `text` is written as.
fn plain(text: &str) -> OutputEntry {
    OutputEntry { text: text.to_owned(), project_number: None, message: None }
}

/// Returns the entry of an error at line 2 of the file at `path`.
fn error(path: PathBuf) -> OutputEntry {
    let place = FilePlace { path, line: 2, column: Some(3) };
    OutputEntry { message: Some(OutputMessage { severity: Severity::Error, place: Some(place) }), ..plain("broken") }
}

/// Covers OUTPUT-056 and OUTPUT-060 to OUTPUT-062, OUTCOLOR-090 and AGENTS.md rules 61 to 63.
#[test]
fn serve_mcp_when_an_agent_uses_the_output_window_should_let_it_choose_read_and_go_to_a_message() {
    // Arrange
    let agent = Agent::new().expect("the workbench can be created");
    let file = agent.folder.path().join("Notes.txt");
    fs::write(&file, "one\ntwo\nthree\n").expect("the file can be written");
    agent.tests.append((0..2_000).map(|_| plain("tested")));
    agent.tests.append([error(file)]);
    agent.settle();

    // Act
    let (at_first, _) = agent.call(READ_OUTPUT, &json!({}));
    let choosing = agent.call("command_output_select-source", &json!({ "name": "Tests" }));
    let (part, _) = agent.call(READ_OUTPUT, &json!({ "start": 1999, "count": 5 }));
    let going = agent.call("command_output_go-to-message", &json!({ "line": "2000" }));
    let (documents, _) = agent.call("state_shell_documents", &json!({}));
    let (afterwards, _) = agent.call(READ_OUTPUT, &json!({ "count": 0 }));

    // Assert
    assert_eq!((at_first.get("selected"), at_first.get("outputs")), (Some(&json!("Example")), Some(&json!(["Example", "Tests"]))));
    assert!(!choosing.1 && !going.1, "choosing: {choosing:?}, going: {going:?}");
    let kinds: Vec<(&Value, &Value)> = part["lines"].as_array().into_iter().flatten().map(|line| (&line["kind"], &line["kindSource"])).collect();
    assert_eq!(kinds, [(&json!("buildText"), &Value::Null), (&json!("error"), &json!("data"))], "part: {part}");
    assert_eq!((&part["isFollowing"], &part["isWrapping"], &part["openedLine"]), (&json!(true), &json!(false), &Value::Null), "part: {part}");
    assert!(part["firstVisibleLine"].is_u64(), "part: {part}");
    assert_eq!(documents.pointer("/documents/0/state/caret"), Some(&json!({ "line": 2, "character": 3 })), "documents: {documents}");
    assert_eq!(afterwards["openedLine"], json!(2000), "afterwards: {afterwards}");
    let toolbar = &afterwards["toolbar"];
    for (command, is_implemented) in [("output.select-source", true), ("output.clear", false), ("output.toggle-word-wrap", false)] {
        assert_eq!(entry_of(toolbar, command)["isImplemented"], json!(is_implemented), "{command}: {toolbar}");
    }
}

/// Covers OUTPUT-063, BUILDBASE-055 and ADR 0006: clearing cannot be undone, so an agent needs a permission for it that is off, and the text stays.
#[test]
fn serve_mcp_when_an_agent_clears_the_output_should_refuse_and_name_the_permission() {
    // Arrange
    let agent = Agent::new().expect("the workbench can be created");

    // Act
    let (result, is_error) = agent.call("command_output_clear", &json!({}));

    // Assert
    assert!(is_error && result.to_string().contains("Discard Unsaved Work"), "result: {result}");
    assert_eq!(agent.call(READ_OUTPUT, &json!({})).0["lineCount"], json!(1));
}

/// Covers BUILDBASE-053 and AGENTS.md rule 63: a message can be read whatever it names, but an agent cannot open a file outside its folders through it.
#[test]
fn serve_mcp_when_a_message_names_a_file_outside_the_allowed_folders_should_refuse_to_go_there() {
    // Arrange
    let agent = Agent::new().expect("the workbench can be created");
    let elsewhere = tempfile::tempdir().expect("a folder can be made");
    let file = elsewhere.path().join("Other.txt");
    fs::write(&file, "one\ntwo\n").expect("the file can be written");
    agent.tests.append([error(file.clone())]);
    agent.settle();
    agent.call("command_output_select-source", &json!({ "name": "Tests" }));

    // Act
    let (result, is_error) = agent.call("command_output_go-to-message", &json!({ "line": "0" }));

    // Assert
    let (state, _) = agent.call(READ_OUTPUT, &json!({}));
    assert_eq!(state.pointer("/lines/0/message/file"), Some(&json!(file.display().to_string())), "state: {state}");
    assert!(is_error, "the file was opened: {result}");
    assert_eq!(agent.call("state_shell_documents", &json!({})).0["documents"], json!([]));
    assert_eq!(state["openedLine"], Value::Null);
}
