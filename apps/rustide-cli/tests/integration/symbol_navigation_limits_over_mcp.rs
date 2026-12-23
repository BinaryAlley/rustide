//! Tests of the limits of AI agents in Go To Definition and Go To Base through MCP, against a real workbench (specs/editor/go-to-definition.md: GODEF-002,
//! GODEF-003 and GODEF-005; specs/options/mcp-page.md: MCPOPTIONS-055 and MCPOPTIONS-059; AGENTS.md rules 62 and 63): where an agent is taken when the
//! language service names a place in a file inside or outside the folders that it was given.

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
const VAULT: &str = "// treasure-5528 map\nclass Vault5528 { }\n";

/// What the status bar says of a file that agents may not use (MCPOPTIONS-059).
const OUTSIDE: &str = "outside the folders AI agents may use";

/// The tools that go to the first place of the answer, each with the relation it asks the language service for.
const GOING: [(&str, SymbolRelation); 2] = [("command_edit_go-to-definition", SymbolRelation::Definition), ("command_edit_go-to-base", SymbolRelation::Base)];

/// An agent whose folder holds `Use.cs`, which it has opened with the caret in a name, and `Target.cs`. `Vault.cs` lies in a folder that the agent was not
/// given. No solution is open.
struct LedAgent {
    /// The workbench and the agent's connection.
    agent: Agent,
    /// The language service, which names the places that the tests tell it.
    service: Arc<FakeLanguageService>,
    /// The folder that the agent was not given; removed when the value is dropped.
    outside: TempDir,
}

impl LedAgent {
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
        agent.open("Use.cs", USE)?;
        agent.call("command_editor_set-selection", &json!({ "anchor": "12" }));
        Ok(Self { agent, service, outside })
    }

    /// Returns the path of `Vault.cs`, which the agent may not use.
    fn vault(&self) -> PathBuf {
        self.outside.path().join("Vault.cs")
    }

    /// Returns the path of `Target.cs`, which the agent may use.
    fn target(&self) -> PathBuf {
        self.agent.folder.path().join("Target.cs")
    }

    /// Returns where the agent is, as it reads it: the paths of the open documents, the path of the active one, and the selection in that one.
    fn whereabouts(&self) -> (Vec<String>, Value, Value) {
        let documents = self.agent.read("state_shell_documents");
        let all = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
        let active = documents.get("active").cloned().unwrap_or_default();
        let selection = all.iter().find(|document| document.get("path") == Some(&active)).and_then(|document| document.pointer("/state/selection")).cloned();
        let paths = all.iter().filter_map(|document| document.get("path").and_then(Value::as_str).map(str::to_owned)).collect();
        (paths, active, selection.unwrap_or_default())
    }

    /// Returns what the status bar shows, as the agent reads it.
    fn status_bar(&self) -> String {
        self.agent.read("state_shell_status-bar").to_string()
    }

    /// Returns what every tool that reads a state gives the agent.
    fn read_every_state(&self) -> String {
        let client = json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } });
        let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": client });
        let messages =
            [initialize, json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }), json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" })];
        let responses = mcp_session(&self.agent.context, &self.agent.client, vec![self.agent.folder.path().to_path_buf()], &messages);
        self.agent.context.run_until_parked();
        let tools = responses.get(1).and_then(|response| response.pointer("/result/tools")).and_then(Value::as_array).cloned().unwrap_or_default();
        let names = tools.iter().filter_map(|tool| tool.get("name").and_then(Value::as_str)).filter(|name| name.starts_with("state_"));
        names.map(|name| self.agent.read(name).to_string()).collect::<Vec<_>>().join("\n")
    }
}

/// Covers GODEF-002, GODEF-003, GODEF-005, MCPOPTIONS-055 and MCPOPTIONS-059 through MCP (AGENTS.md rule 63): an agent that goes to a definition or a base
/// which the language service places in a file outside its folders opens no document and is taken nowhere, no tool gives it a line of the file, and the
/// status bar says why.
#[test]
fn serve_mcp_when_an_agent_is_led_to_a_file_outside_its_folders_should_open_no_document_read_no_line_of_it_and_say_why() {
    for (tool, relation) in GOING {
        // Arrange
        let led = LedAgent::new().expect("the workbench is created");
        led.service.set_symbol_locations(relation, vec![location(&led.vault(), 2)]);
        let before = led.whereabouts();

        // Act
        let went = led.agent.call(tool, &json!({}));

        // Assert
        let (read, status_bar) = (led.read_every_state(), led.status_bar());
        assert!(!went.1, "{tool}: the request starts, since the document it is made in is the agent's to use: {went:?}");
        assert_eq!(led.whereabouts(), before, "{tool}: nothing opens and nothing moves");
        assert!(read.contains(USE.trim()), "{tool}: the agent reads the states, with the text of its document");
        assert_eq!(VAULT.lines().filter(|line| read.contains(line)).collect::<Vec<_>>(), Vec::<&str>::new(), "{tool}: no tool gives a line of the file");
        assert!(status_bar.contains(OUTSIDE), "{tool}: the status bar says why: {status_bar}");
    }
}

/// Covers GODEF-001 to GODEF-003 and MCPOPTIONS-059 through MCP (AGENTS.md rules 61 and 62): the limits take nothing from what an agent may do. It is taken
/// to a place in a file of its folders, and reads the text there.
#[test]
fn serve_mcp_when_an_agent_is_led_to_a_file_in_its_folders_should_take_it_there() {
    for (tool, relation) in GOING {
        // Arrange
        let led = LedAgent::new().expect("the workbench is created");
        let target = led.target().to_string_lossy().into_owned();
        led.service.set_symbol_locations(relation, vec![location(&led.target(), 2)]);

        // Act
        let went = led.agent.call(tool, &json!({}));

        // Assert
        let (open, active, _) = led.whereabouts();
        assert!(!went.1, "{tool}: {went:?}");
        assert_eq!(active, json!(target), "{tool}: the document of the place is the active one");
        assert!(open.contains(&target), "{tool}: {open:?}");
        assert!(led.read_every_state().contains("class Target { }"), "{tool}: the agent reads the text of the file");
    }
}
