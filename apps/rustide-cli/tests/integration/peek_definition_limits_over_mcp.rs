//! Tests of the limits of AI agents in Peek Definition through MCP, against a real workbench (specs/editor/peek-definition.md: PEEK-001, PEEK-011 and
//! PEEK-016; specs/options/mcp-page.md: MCPOPTIONS-059; AGENTS.md rules 62 and 63): the tools of its commands, what an agent reads of a file outside the
//! folders that it was given, and arguments that no well-behaved agent sends.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_language::{SymbolRelation, fixtures::FakeLanguageService};
use rustide_user_interface::CommandDispatcher;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    peek_definition_over_mcp::{location, peek_view, serve_csharp},
    undo_redo_over_mcp::Agent,
    workbench_over_mcp::mcp_session,
};

/// The text of the document that is peeked from: a use of `Target` at byte 12.
const USE: &str = "class Use { Target target; }\n";

/// The text of the files in the folder of the agent that hold a definition on line 2.
const INSIDE: &str = "// inside\nclass Target {\n    Deeper deeper;\n}\n";

/// The text of `Vault.cs` outside the folders of the agent: a name is declared on line 2. Every line of it but the last says something that nothing else in
/// these tests says.
const VAULT: &str = "// treasure-7391 map\nclass Vault7391 {\n    Cellar7391 cellar7391;\n}\n";

/// What an agent is told about a file that it may not use (MCPOPTIONS-059).
const OUTSIDE: &str = "outside the folders AI agents may use";

/// An agent whose folder holds `Use.cs`, which it has opened with the caret in a name, `Target.cs` and `Deeper.cs`. `Vault.cs` lies in a folder that the
/// agent was not given. No solution is open.
struct LimitedAgent {
    /// The workbench and the agent's connection.
    agent: Agent,
    /// The language service, which names the place of every definition that is asked for.
    service: Arc<FakeLanguageService>,
    /// The path of `Use.cs`.
    use_path: String,
    /// The folder that the agent was not given; removed when the value is dropped.
    outside: TempDir,
}

impl LimitedAgent {
    /// Creates the workbench and the files, and lets the agent open `Use.cs`.
    ///
    /// # Errors
    ///
    /// Returns why the workbench could not be made or a file could not be written.
    fn new() -> Result<Self, String> {
        let agent = Agent::new()?;
        let service = serve_csharp(&agent.context);
        for name in ["Target.cs", "Deeper.cs"] {
            fs::write(agent.folder.path().join(name), INSIDE).map_err(|error| error.to_string())?;
        }
        let outside = tempfile::tempdir().map_err(|error| error.to_string())?;
        fs::write(outside.path().join("Vault.cs"), VAULT).map_err(|error| error.to_string())?;
        let use_path = agent.open("Use.cs", USE)?;
        agent.call("command_editor_set-selection", &json!({ "anchor": "12" }));
        Ok(Self { agent, service, use_path, outside })
    }

    /// Returns the path of `Vault.cs`, which the agent may not use.
    fn vault(&self) -> PathBuf {
        self.outside.path().join("Vault.cs")
    }

    /// Returns the path of the file `name` in the folder of the agent.
    fn inside(&self, name: &str) -> PathBuf {
        self.agent.folder.path().join(name)
    }

    /// Makes the language service name line 2 of the file `path` as the place of every definition that is asked for from now on.
    fn define_in(&self, path: &Path) {
        self.service.set_symbol_locations(SymbolRelation::Definition, vec![location(path, 2)]);
    }

    /// Runs the command `id` with the arguments `pairs` as a person does, and lets what it started come to its end.
    fn run_as_a_person(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |all, (name, value)| all.with(*name, *value));
        let outcome = self.agent.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app));
        self.agent.context.run_until_parked();
        outcome
    }

    /// Returns the peek view of `Use.cs`, as the agent reads it, or null without one.
    fn view(&self) -> Value {
        peek_view(&self.agent, &self.use_path)
    }

    /// Returns the paths of the open documents, as the agent reads them.
    fn open_documents(&self) -> Vec<String> {
        let documents = self.agent.read("state_shell_documents");
        let all = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
        all.iter().filter_map(|document| document.get("path").and_then(Value::as_str).map(str::to_owned)).collect()
    }

    /// Returns the tools that the agent is offered.
    fn tools(&self) -> Vec<Value> {
        let client = json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } });
        let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": client });
        let messages =
            [initialize, json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }), json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" })];
        let responses = mcp_session(&self.agent.context, &self.agent.client, vec![self.agent.folder.path().to_path_buf()], &messages);
        self.agent.context.run_until_parked();
        responses.get(1).and_then(|response| response.pointer("/result/tools")).and_then(Value::as_array).cloned().unwrap_or_default()
    }

    /// Returns what every tool that reads a state gives the agent.
    fn read_every_state(&self) -> String {
        let tools = self.tools();
        let names = tools.iter().filter_map(|tool| tool.get("name").and_then(Value::as_str)).filter(|name| name.starts_with("state_"));
        names.map(|name| self.agent.read(name).to_string()).collect::<Vec<_>>().join("\n")
    }
}

/// Returns the lines of `text` that `shown` holds, without the lines of one character such as a closing brace.
fn lines_shown<'text>(shown: &str, text: &'text str) -> Vec<&'text str> {
    text.lines().map(str::trim).filter(|line| line.len() > 1 && shown.contains(line)).collect()
}

/// Returns the names that the object or the array at `pointer` in the tool `tool` holds, in order.
fn names_at<'tool>(tool: &'tool Value, pointer: &str) -> Vec<&'tool str> {
    match tool.pointer(pointer) {
        Some(Value::Object(properties)) => properties.keys().map(String::as_str).collect(),
        Some(Value::Array(names)) => names.iter().filter_map(Value::as_str).collect(),
        Some(Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_)) | None => Vec::new(),
    }
}

/// Covers PEEK-001 and AGENTS.md rule 62: every command of the peek view is a tool, with the arguments of the specification: `path`, optional, for Peek
/// Definition, and `index`, required, for Show Peeked Definition.
#[test]
fn serve_mcp_when_an_agent_lists_the_tools_should_offer_every_peek_command_with_the_arguments_of_the_specification() {
    // Arrange
    let limited = LimitedAgent::new().expect("the workbench is created");
    let expected: [(&str, &[&str], &[&str]); 7] = [
        ("command_edit_peek-definition", &["path"], &[]),
        ("command_editor_peek-previous", &[], &[]),
        ("command_editor_peek-next", &[], &[]),
        ("command_editor_peek-show", &["index"], &["index"]),
        ("command_editor_peek-promote", &[], &[]),
        ("command_editor_peek-close", &[], &[]),
        ("command_editor_peek-switch-focus", &[], &[]),
    ];

    // Act
    let tools = limited.tools();

    // Assert
    for (name, properties, required) in expected {
        let tool = tools.iter().find(|tool| tool.get("name") == Some(&json!(name))).expect("the command is a tool");
        assert_eq!(names_at(tool, "/inputSchema/properties"), properties, "{name}: {tool}");
        assert_eq!(names_at(tool, "/inputSchema/required"), required, "{name}: {tool}");
    }
}

/// Covers PEEK-016, PEEK-011 and MCPOPTIONS-059 through MCP (AGENTS.md rule 63): an agent that peeks at a definition in a file outside its folders reads a
/// failed editor inside with the reason, no tool gives it a line of the file, and promoting the view is refused and opens nothing.
#[test]
fn serve_mcp_when_an_agent_peeks_at_a_file_outside_its_folders_should_read_no_text_of_it_and_not_promote_the_view() {
    // Arrange
    let limited = LimitedAgent::new().expect("the workbench is created");
    limited.define_in(&limited.vault());

    // Act
    let peeked = limited.agent.call("command_edit_peek-definition", &json!({}));
    let (view, read) = (limited.view(), limited.read_every_state());
    let promoted = limited.agent.call("command_editor_peek-promote", &json!({}));

    // Assert
    assert_eq!(view.pointer("/editor/status"), Some(&json!("failed")), "{peeked:?}: {view}");
    assert!(view["editor"].to_string().contains(OUTSIDE), "the editor inside says why: {view}");
    assert!(read.contains("class Use { Target target; }"), "the agent reads the states, with the text of its document");
    assert_eq!(lines_shown(&read, VAULT), Vec::<&str>::new(), "no tool gives a line of the file");
    assert!(promoted.1 && promoted.0.to_string().contains(OUTSIDE), "PEEK-011: promoting is refused with the reason: {promoted:?}");
    assert_eq!(limited.open_documents(), vec![limited.use_path.clone()], "no document opened");
    assert_eq!(limited.view(), view, "PEEK-011: the peek view stays as it is");
}

/// Covers PEEK-016 and PEEK-011 through MCP: the peek view that a person opened on a file outside the folders of the agent is read by the agent as the
/// person sees it, but the agent cannot promote it to a document.
#[test]
fn serve_mcp_when_a_person_peeked_at_a_file_outside_the_folders_of_the_agent_should_let_the_agent_read_the_view_and_not_promote_it() {
    // Arrange
    let limited = LimitedAgent::new().expect("the workbench is created");
    limited.define_in(&limited.vault());
    limited.run_as_a_person("edit.peek-definition", &[]);

    // Act
    let view = limited.view();
    let promoted = limited.agent.call("command_editor_peek-promote", &json!({}));

    // Assert
    assert_eq!(view.pointer("/editor/status"), Some(&json!("ready")), "{view}");
    assert!(view["editor"]["visibleText"].as_str().is_some_and(|text| text.contains("class Vault7391 {")), "the agent reads what the person sees: {view}");
    assert!(promoted.1 && promoted.0.to_string().contains(OUTSIDE), "PEEK-011: promoting is refused with the reason: {promoted:?}");
    assert_eq!(limited.open_documents(), vec![limited.use_path.clone()], "no document opened");
    assert_eq!(limited.view(), view, "PEEK-011: the peek view stays as it is");
}

/// Covers PEEK-001 and the edge case of `editor.peek-show` with an index that no entry has or that is no number, through MCP: the tool answers with an
/// error, and nothing changes.
#[test]
fn serve_mcp_when_an_agent_shows_an_entry_that_is_not_there_should_answer_with_an_error_and_change_nothing() {
    // Arrange
    let limited = LimitedAgent::new().expect("the workbench is created");
    limited.define_in(&limited.inside("Target.cs"));
    limited.agent.call("command_edit_peek-definition", &json!({}));
    limited.define_in(&limited.inside("Deeper.cs"));
    limited.agent.call("command_edit_peek-definition", &json!({}));
    let view_before = limited.view();
    let cases = [
        ("no index", json!({})),
        ("an empty index", json!({ "index": "" })),
        ("zero, where entries are counted from 1", json!({ "index": "0" })),
        ("the number after the last entry", json!({ "index": "3" })),
        ("a negative number", json!({ "index": "-1" })),
        ("a word", json!({ "index": "one" })),
        ("a number beyond 64 bits", json!({ "index": "18446744073709551617" })),
        ("100,000 digits", json!({ "index": "9".repeat(100_000) })),
    ];

    for (case, arguments) in cases {
        // Act
        let shown = limited.agent.call("command_editor_peek-show", &arguments);

        // Assert
        assert!(shown.1, "{case}: {shown:?}");
        assert_eq!(limited.view(), view_before, "{case}: the peek view is as it was");
    }
    assert_eq!((&view_before["current"], view_before["entries"].as_array().map(Vec::len)), (&json!(2), Some(2)), "the view had two entries: {view_before}");
}

/// Covers PEEK-001, PEEK-002 and MCPOPTIONS-059 through MCP: with `path`, Peek Definition acts on an open document's own text. An agent that passes a path
/// of no open document, outside its folders or malformed, gets no document opened and no line of a file outside its folders from any tool.
#[test]
fn serve_mcp_when_an_agent_peeks_from_a_path_of_no_open_document_should_open_no_document_and_read_no_text_outside_its_folders() {
    // Arrange
    let limited = LimitedAgent::new().expect("the workbench is created");
    limited.define_in(&limited.vault());
    let vault = limited.vault().to_string_lossy().into_owned();
    let through_the_parent = limited.inside("..").join(limited.outside.path().file_name().unwrap_or_default()).join("Vault.cs");
    let cases = [
        ("a file outside the folders of the agent", vault.clone()),
        ("that file through the parent of the folder of the agent", through_the_parent.to_string_lossy().into_owned()),
        ("a file in the folder of the agent that is not open", limited.inside("Target.cs").to_string_lossy().into_owned()),
        ("an empty path", String::new()),
        ("a file name without a folder", "Vault.cs".to_owned()),
        ("a path of 100,000 characters", format!("{vault}{}", "a".repeat(100_000))),
    ];

    for (case, path) in cases {
        // Act
        let peeked = limited.agent.call("command_edit_peek-definition", &json!({ "path": path }));

        // Assert
        let read = limited.agent.read("state_shell_documents").to_string();
        assert_eq!(limited.open_documents(), vec![limited.use_path.clone()], "{case}: no document opened: {peeked:?}");
        assert!(read.contains("class Use { Target target; }"), "{case}: the agent reads its document");
        assert_eq!(lines_shown(&read, VAULT), Vec::<&str>::new(), "{case}: the documents show no line of the file: {peeked:?}");
    }
}
