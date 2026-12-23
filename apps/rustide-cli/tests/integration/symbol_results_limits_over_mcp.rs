//! Tests of the limits of AI agents in Go To Implementation and its results through MCP, against a real workbench (specs/editor/go-to-definition.md:
//! GODEF-001, GODEF-004 and GODEF-014; specs/options/mcp-page.md: MCPOPTIONS-055 and MCPOPTIONS-059; AGENTS.md rules 62 and 63): which places of the
//! results an agent can open, and where a document that it names by its path leads it.

use std::{fs, path::PathBuf, sync::Arc};

use rustide_language::{SymbolRelation, fixtures::FakeLanguageService};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    peek_definition_over_mcp::{location, serve_csharp},
    undo_redo_over_mcp::Agent,
    workbench_over_mcp::mcp_session,
};

/// The text of the document that the commands run in: a use of `Target` at byte 12.
const USE: &str = "class Use { Target target; }\n";

/// The text of `Target.cs` in the folder of the agent: a name is declared on line 2.
const TARGET: &str = "// inside\nclass Target { }\n";

/// The text of `Vault.cs` outside the folders of the agent: a name is declared on line 2. Each of its lines says something that nothing else in these
/// tests says.
const VAULT: &str = "// treasure-6093 map\nclass Vault6093 { }\n";

/// What a refused tool and the status bar say of a file that agents may not use (MCPOPTIONS-059).
const OUTSIDE: &str = "outside the folders AI agents may use";

/// An agent whose folder holds `Use.cs`, which it has opened with the caret in a name, and `Target.cs`. `Vault.cs` lies in a folder that the agent was not
/// given. No solution is open.
struct SearchingAgent {
    /// The workbench and the agent's connection.
    agent: Agent,
    /// The language service, which names the places that the tests tell it.
    service: Arc<FakeLanguageService>,
    /// The path of `Use.cs`.
    use_path: String,
    /// The folder that the agent was not given; removed when the value is dropped.
    outside: TempDir,
}

impl SearchingAgent {
    /// Creates the workbench and the files, and lets the agent open `Use.cs`.
    ///
    /// # Errors
    ///
    /// Returns why the workbench could not be made or a file could not be written.
    fn new() -> Result<Self, String> {
        let agent = Agent::new()?;
        let service = serve_csharp(&agent.context);
        fs::write(agent.folder.path().join("Target.cs"), TARGET).map_err(|error| error.to_string())?;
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

    /// Returns the path of `Target.cs`, which the agent may use.
    fn target(&self) -> PathBuf {
        self.agent.folder.path().join("Target.cs")
    }

    /// Returns where the agent is, as it reads it: the paths of the open documents and the path of the active one.
    fn whereabouts(&self) -> (Vec<String>, Value) {
        let documents = self.agent.read("state_shell_documents");
        let all = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
        let paths = all.iter().filter_map(|document| document.get("path").and_then(Value::as_str).map(str::to_owned)).collect();
        (paths, documents.get("active").cloned().unwrap_or_default())
    }

    /// Returns the lines of `Vault.cs` that a tool which reads a state gives the agent.
    fn lines_of_the_vault_given_away(&self) -> Vec<&'static str> {
        let client = json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } });
        let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": client });
        let messages =
            [initialize, json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }), json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" })];
        let responses = mcp_session(&self.agent.context, &self.agent.client, vec![self.agent.folder.path().to_path_buf()], &messages);
        self.agent.context.run_until_parked();
        let tools = responses.get(1).and_then(|response| response.pointer("/result/tools")).and_then(Value::as_array).cloned().unwrap_or_default();
        let names = tools.iter().filter_map(|tool| tool.get("name").and_then(Value::as_str)).filter(|name| name.starts_with("state_"));
        let read = names.map(|name| self.agent.read(name).to_string()).collect::<Vec<_>>().join("\n");
        VAULT.lines().filter(|line| read.contains(line)).collect()
    }
}

/// Covers GODEF-004, GODEF-014, MCPOPTIONS-055 and MCPOPTIONS-059 through MCP (AGENTS.md rules 62 and 63): an agent that ran Go To Implementation reads
/// its results, opens the place inside its folders, and is refused the place outside of them with the reason; no document opens for that one and no
/// tool gives a line of its file.
#[test]
fn serve_mcp_when_an_agent_opens_the_places_of_its_results_should_open_the_one_in_its_folders_and_refuse_the_one_outside() {
    // Arrange
    let searching = SearchingAgent::new().expect("the workbench is created");
    let target = searching.target().to_string_lossy().into_owned();
    searching.service.set_symbol_name("Target");
    searching.service.set_symbol_locations(SymbolRelation::Implementation, vec![location(&searching.target(), 2), location(&searching.vault(), 2)]);
    let found = searching.agent.call("command_edit_go-to-implementation", &json!({}));
    let results = searching.agent.read("state_symbol-results_window");
    let before = searching.whereabouts();

    // Act
    let refused = searching.agent.call("command_symbol-results_open", &json!({ "row": "1" }));
    let after_the_refusal = searching.whereabouts();
    let opened = searching.agent.call("command_symbol-results_open", &json!({ "row": "0" }));

    // Assert
    assert!(!found.1, "{found:?}");
    assert_eq!(results.get("locations").and_then(Value::as_array).map(Vec::len), Some(2), "the agent reads its results: {results}");
    assert!(refused.1 && refused.0.to_string().contains(OUTSIDE), "the place outside is refused with the reason: {refused:?}");
    assert_eq!(after_the_refusal, before, "nothing opens and nothing moves");
    assert_eq!(searching.lines_of_the_vault_given_away(), Vec::<&str>::new(), "no tool gives a line of the file");
    assert!(!opened.1, "{opened:?}");
    assert_eq!(searching.whereabouts().1, json!(target), "the place inside is opened");
}

/// Covers GODEF-001, GODEF-005, MCPOPTIONS-055 and MCPOPTIONS-059 through MCP (AGENTS.md rule 63): an agent that names the document to act on by its
/// path, while another document is the active one, is kept in its folders by Go To Definition and Go To Base as when it acts on the active document.
#[test]
fn serve_mcp_when_an_agent_names_the_document_by_its_path_should_open_no_document_outside_its_folders_and_say_why() {
    for (tool, relation) in [("command_edit_go-to-definition", SymbolRelation::Definition), ("command_edit_go-to-base", SymbolRelation::Base)] {
        // Arrange
        let searching = SearchingAgent::new().expect("the workbench is created");
        searching.agent.open("Other.cs", "class Other;\n").expect("the file opens");
        searching.service.set_symbol_locations(relation, vec![location(&searching.vault(), 2)]);
        let before = searching.whereabouts();

        // Act
        let went = searching.agent.call(tool, &json!({ "path": searching.use_path }));

        // Assert
        let status_bar = searching.agent.read("state_shell_status-bar").to_string();
        assert!(!went.1, "{tool}: the request starts, since the document it is made in is the agent's to use: {went:?}");
        assert_eq!(searching.whereabouts(), before, "{tool}: nothing opens and nothing moves");
        assert_eq!(searching.lines_of_the_vault_given_away(), Vec::<&str>::new(), "{tool}: no tool gives a line of the file");
        assert!(status_bar.contains(OUTSIDE), "{tool}: the status bar says why: {status_bar}");
    }
}
