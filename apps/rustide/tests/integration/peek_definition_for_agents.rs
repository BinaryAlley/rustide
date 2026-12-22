//! Integration tests for the limits of AI agents in Peek Definition, at the one place of Rustide that answers agents (specs/editor/peek-definition.md:
//! PEEK-001, PEEK-011 and PEEK-016; specs/options/mcp-page.md: MCPOPTIONS-055 and MCPOPTIONS-059; ADR 0006). The agents here reach Rustide directly, not
//! through the program that serves MCP, and may use the solution's folder only.

use std::{
    collections::BTreeMap,
    error::Error,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_automation::{AgentAccessDescription, AutomationRequest, AutomationResponse, RunOutcome, answer_request};
use rustide_language::{SymbolLocation, SymbolRelation, fixtures::FakeLanguageService};
use rustide_testkit::link_folder;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    edit_shell::EditShell,
    editor_context_menu::{read_state, use_language_service},
};

/// The text of the document that is peeked from: a use of `Target` at byte 12.
const USE: &str = "class Use { Target target; }\n";

/// The text of the files in the solution's folder that hold a definition on line 2.
const INSIDE: &str = "// inside\nclass Target {\n    Deeper deeper;\n}\n";

/// The text of `Vault.cs` outside the solution's folder: a name is declared on line 2. Every line of it but the last says something that nothing else in
/// these tests says.
const VAULT: &str = "// treasure-7391 map\nclass Vault7391 {\n    Cellar7391 cellar7391;\n}\n";

/// What an agent is told about a file that it may not use (MCPOPTIONS-059).
const OUTSIDE: &str = "outside the folders AI agents may use";

/// A way to name `Vault.cs`, which the agent may not use.
#[derive(Debug, Clone, Copy)]
enum Way {
    /// By its own path.
    OwnPath,
    /// Out of the solution's folder through the parent of that folder.
    ThroughTheParentFolder,
    /// Through a link in the solution's folder, which is made for it.
    ThroughALink,
}

/// The ways to name `Vault.cs`, each with what it is.
const WAYS_TO_THE_VAULT: [(&str, Way); 3] = [
    ("by its own path", Way::OwnPath),
    ("through the parent of the solution's folder", Way::ThroughTheParentFolder),
    ("through a link in the solution's folder", Way::ThroughALink),
];

/// The workbench in which a person has `Use.cs` of the solution's folder open, with the caret in a name. `Target.cs` and `Deeper.cs` lie in that folder too,
/// and `Vault.cs` in a folder outside it.
struct OutsideShell {
    /// The workbench and its window.
    shell: EditShell,
    /// The language service, which names the place of every definition that is asked for.
    service: Arc<FakeLanguageService>,
    /// The path of `Use.cs`.
    use_path: String,
    /// The folder outside the solution's; removed when the shell is dropped.
    outside: TempDir,
}

impl OutsideShell {
    /// Creates the workbench and the files.
    ///
    /// # Errors
    ///
    /// Returns why the workbench could not be made or a file could not be written.
    fn new() -> Result<Self, Box<dyn Error>> {
        let shell = EditShell::new()?;
        let service = Arc::new(FakeLanguageService::default());
        use_language_service(&shell, &service);
        for name in ["Target.cs", "Deeper.cs"] {
            fs::write(shell.folder().join(name), INSIDE)?;
        }
        let outside = tempfile::tempdir()?;
        fs::write(outside.path().join("Vault.cs"), VAULT)?;
        let use_path = shell.open("Use.cs", USE)?;
        shell.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
        Ok(Self { shell, service, use_path, outside })
    }

    /// Returns the path of `Vault.cs`, which the agent may not use.
    fn vault(&self) -> PathBuf {
        self.outside.path().join("Vault.cs")
    }

    /// Returns the path that leads to `Vault.cs` on the way `way`, and makes the link that must be there for it.
    ///
    /// # Errors
    ///
    /// Returns that the folder outside has no name to go by, or why the link could not be made.
    fn vault_on(&self, way: Way) -> Result<PathBuf, String> {
        Ok(match way {
            Way::OwnPath => self.vault(),
            Way::ThroughTheParentFolder => {
                let outside_name = self.outside.path().file_name().ok_or("the folder outside has no name")?;
                self.shell.folder().join("..").join(outside_name).join("Vault.cs")
            }
            Way::ThroughALink => {
                let link = self.shell.folder().join("link");
                link_folder(self.outside.path(), &link).map_err(|error| error.to_string())?;
                link.join("Vault.cs")
            }
        })
    }

    /// Makes the language service name line 2 of the file `path` as the place of every definition that is asked for from now on.
    fn define_in(&self, path: &Path) {
        let place = SymbolLocation { path: path.to_path_buf(), start_line: 2, start_column: 7, end_line: 2, end_column: 13, code: Vec::new() };
        self.service.set_symbol_locations(SymbolRelation::Definition, vec![place]);
    }

    /// Runs the command `id` with the arguments `pairs` as an agent does that is connected to Rustide itself, and lets what it started come to its end.
    fn run_as_an_agent(&self, id: &str, pairs: &[(&str, &str)]) -> AutomationResponse {
        let arguments: BTreeMap<String, String> = pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
        let response = self.shell.context.update(|app| answer_request(AutomationRequest::RunCommand { command: id.to_owned(), arguments }, app));
        self.shell.settle();
        response
    }

    /// Peeks as a person does at the definition of the name at the caret, which the language service finds in the file `path`.
    fn peek_as_a_person(&self, path: &Path) {
        self.define_in(path);
        self.shell.run("edit.peek-definition", &[]);
        self.shell.settle();
    }

    /// Returns the open documents, as an agent reads them.
    fn documents(&self) -> Vec<Value> {
        read_state(&self.shell, "shell.documents").get("documents").and_then(Value::as_array).cloned().unwrap_or_default()
    }

    /// Returns the paths of the open documents.
    fn open_documents(&self) -> Vec<String> {
        self.documents().iter().filter_map(|document| document.get("path").and_then(Value::as_str).map(str::to_owned)).collect()
    }

    /// Returns the peek view of `Use.cs`, as an agent reads it, or null without one.
    fn view(&self) -> Value {
        let document = self.documents().into_iter().find(|document| document.get("path") == Some(&json!(self.use_path)));
        document.and_then(|document| document.pointer("/state/peekDefinition").cloned()).unwrap_or(Value::Null)
    }

    /// Returns every state that automation lists, as an agent reads them.
    fn read_by_the_agent(&self) -> String {
        let listed = self.shell.context.update(|app| answer_request(AutomationRequest::ListStates, app));
        let AutomationResponse::States { states } = listed else { return String::new() };
        states.iter().map(|state| read_state(&self.shell, &state.id).to_string()).collect::<Vec<_>>().join("\n")
    }
}

/// Returns the lines of `text` that `shown` holds, without the lines of one character such as a closing brace.
fn lines_shown<'text>(shown: &str, text: &'text str) -> Vec<&'text str> {
    text.lines().map(str::trim).filter(|line| line.len() > 1 && shown.contains(line)).collect()
}

/// Returns whether `response` says that the command did not run or failed, with a message.
fn is_failure(response: &AutomationResponse) -> bool {
    match response {
        AutomationResponse::CommandRun { outcome: RunOutcome::Failed { message } } | AutomationResponse::Error { message } => !message.is_empty(),
        AutomationResponse::CommandRun { .. } | AutomationResponse::Commands { .. } | AutomationResponse::States { .. } | AutomationResponse::State { .. } => {
            false
        }
    }
}

/// Covers PEEK-001 and ADR 0006: every command of the peek view is listed for agents as implemented and as needing no permission, with the arguments of the
/// specification: `path`, optional, for Peek Definition, and `index`, required, for Show Peeked Definition.
#[test]
fn answer_request_when_an_agent_lists_the_commands_should_describe_those_of_the_peek_view_as_harmless_with_their_arguments() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");
    let expected: [(&str, &[(&str, bool)]); 7] = [
        ("edit.peek-definition", &[("path", false)]),
        ("editor.peek-previous", &[]),
        ("editor.peek-next", &[]),
        ("editor.peek-show", &[("index", true)]),
        ("editor.peek-promote", &[]),
        ("editor.peek-close", &[]),
        ("editor.peek-switch-focus", &[]),
    ];

    // Act
    let listed = shell.context.update(|app| answer_request(AutomationRequest::ListCommands, app));

    // Assert
    let AutomationResponse::Commands { commands } = listed else {
        panic!("automation lists the commands");
    };
    for (id, parameters) in expected {
        let command = commands.iter().find(|command| command.id == id).expect("the command is registered");
        let listed_parameters: Vec<(&str, bool)> = command.parameters.iter().map(|parameter| (parameter.name.as_str(), parameter.is_required)).collect();
        assert!(command.is_implemented, "{id}: registered as available with a handler");
        assert_eq!(command.agent_access, AgentAccessDescription::Harmless, "{id}: needs no permission");
        assert_eq!(listed_parameters, parameters, "{id}");
    }
}

/// Covers PEEK-016, MCPOPTIONS-055 and MCPOPTIONS-059: an agent that reaches Rustide directly and peeks at a definition in a file outside the solution's
/// folder, however the language service names the file, gets a failed editor inside with the reason, and no state shows a line of the file.
#[test]
fn answer_request_when_an_agent_peeks_at_a_file_outside_the_solution_folder_should_fail_the_editor_inside_and_show_no_text() {
    for (case, way) in WAYS_TO_THE_VAULT {
        // Arrange
        let shell = OutsideShell::new().expect("the workbench opens");
        let path = shell.vault_on(way).expect("the file can be named");
        shell.define_in(&path);

        // Act
        let response = shell.run_as_an_agent("edit.peek-definition", &[]);

        // Assert
        let (view, read) = (shell.view(), shell.read_by_the_agent());
        assert_eq!(view.pointer("/editor/status"), Some(&json!("failed")), "{case}: {response:?}, {view}");
        assert!(view["editor"].to_string().contains(OUTSIDE), "{case}: the editor inside says why: {view}");
        assert!(read.contains("class Use { Target target; }"), "{case}: the agent reads the states, with the text of the document");
        assert_eq!(lines_shown(&read, VAULT), Vec::<&str>::new(), "{case}: no state shows a line of the file");
    }
}

/// Covers PEEK-016: a peek view that a person opened on a file outside the solution's folder is read by an agent as the person sees it.
#[test]
fn answer_request_when_a_person_peeked_at_a_file_outside_the_solution_folder_should_let_an_agent_read_the_view() {
    // Arrange
    let shell = OutsideShell::new().expect("the workbench opens");

    // Act
    shell.peek_as_a_person(&shell.vault());

    // Assert
    let view = shell.view();
    assert_eq!(view.pointer("/editor/status"), Some(&json!("ready")), "{view}");
    assert!(view["editor"]["visibleText"].as_str().is_some_and(|text| text.contains("class Vault7391 {")), "{view}");
    assert_eq!(Some(&view), shell.shell.editor().get("peekDefinition"), "the agent reads what the state of the document says");
}

/// Covers PEEK-011 and MCPOPTIONS-059: an agent that promotes a peek view on a file outside the solution's folder is refused with the reason, whoever
/// opened the view; no document opens and the peek view stays as it is.
#[test]
fn answer_request_when_an_agent_promotes_a_view_on_a_file_outside_the_solution_folder_should_refuse_and_open_nothing() {
    for is_peeked_by_the_agent in [true, false] {
        // Arrange
        let shell = OutsideShell::new().expect("the workbench opens");
        if is_peeked_by_the_agent {
            shell.define_in(&shell.vault());
            shell.run_as_an_agent("edit.peek-definition", &[]);
        } else {
            shell.peek_as_a_person(&shell.vault());
        }
        let (view_before, documents_before) = (shell.view(), shell.open_documents());

        // Act
        let response = shell.run_as_an_agent("editor.peek-promote", &[]);

        // Assert
        let case = if is_peeked_by_the_agent { "the agent peeked" } else { "a person peeked" };
        let is_refused = matches!(&response, AutomationResponse::CommandRun { outcome: RunOutcome::Failed { message } } if message.contains(OUTSIDE));
        assert!(is_refused, "{case}: {response:?}");
        assert!(view_before.is_object(), "{case}: a peek view was open");
        assert_eq!(shell.open_documents(), documents_before, "{case}: no document opened");
        assert_eq!(shell.view(), view_before, "{case}: PEEK-011: the peek view stays as it is");
    }
}

/// Covers PEEK-001 and the edge case of `editor.peek-show` with an index that no entry has or that is no number, for an agent that reaches Rustide
/// directly: the command fails with a message, and nothing changes.
#[test]
fn answer_request_when_an_agent_shows_an_entry_that_is_not_there_should_fail_and_change_nothing() {
    let cases: [(&str, &[(&str, &str)]); 6] = [
        ("no index", &[]),
        ("an empty index", &[("index", "")]),
        ("zero, where entries are counted from 1", &[("index", "0")]),
        ("the number after the last entry", &[("index", "3")]),
        ("a negative number", &[("index", "-1")]),
        ("a word", &[("index", "one")]),
    ];
    for (case, pairs) in cases {
        // Arrange
        let shell = OutsideShell::new().expect("the workbench opens");
        shell.define_in(&shell.shell.folder().join("Target.cs"));
        shell.run_as_an_agent("edit.peek-definition", &[]);
        shell.define_in(&shell.shell.folder().join("Deeper.cs"));
        shell.run_as_an_agent("edit.peek-definition", &[]);
        let (view_before, documents_before) = (shell.view(), shell.open_documents());

        // Act
        let response = shell.run_as_an_agent("editor.peek-show", pairs);

        // Assert
        assert!(is_failure(&response), "{case}: {response:?}");
        assert_eq!((&view_before["current"], view_before["entries"].as_array().map(Vec::len)), (&json!(2), Some(2)), "{case}: two entries: {view_before}");
        assert_eq!(shell.view(), view_before, "{case}: the peek view is as it was");
        assert_eq!(shell.open_documents(), documents_before, "{case}: the documents are as they were");
    }
}

/// Covers PEEK-001, PEEK-002 and MCPOPTIONS-059: with `path`, Peek Definition acts on an open document's own text. An agent that names a file outside the
/// solution's folder which is not open gets no document opened and no line of the file in any state.
#[test]
fn answer_request_when_an_agent_peeks_from_a_path_outside_the_solution_folder_should_open_no_document_and_show_no_text() {
    for (case, way) in WAYS_TO_THE_VAULT {
        // Arrange
        let shell = OutsideShell::new().expect("the workbench opens");
        let path = shell.vault_on(way).expect("the file can be named");
        shell.define_in(&shell.vault());
        let documents_before = shell.open_documents();

        // Act
        let response = shell.run_as_an_agent("edit.peek-definition", &[("path", &path.to_string_lossy())]);

        // Assert
        let read = shell.read_by_the_agent();
        assert_eq!(shell.open_documents(), documents_before, "{case}: no document opened: {response:?}");
        assert!(read.contains("class Use { Target target; }"), "{case}: the agent reads the states, with the text of the document");
        assert_eq!(lines_shown(&read, VAULT), Vec::<&str>::new(), "{case}: no state shows a line of the file: {response:?}");
    }
}
