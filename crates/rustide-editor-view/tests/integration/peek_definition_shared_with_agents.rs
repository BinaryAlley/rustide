//! Integration tests for what an AI agent reads of a file outside its folders that an editor of a person already shows (specs/editor/peek-definition.md,
//! PEEK-006, PEEK-013 and PEEK-016; specs/options/mcp-page.md, MCPOPTIONS-055 and MCPOPTIONS-059), from the sweep of the finished feature and written
//! from the specs: the agent peeks at a file whose text an entry or a peek view of a person holds, and the agent goes to a definition in such a file.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::App;
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_language::{SymbolRelation, fixtures::FakeLanguageService};
use rustide_user_interface::{AgentFolders, CommandDispatcher, FolderPlace, StateRegistry, StatusMessage};
use serde_json::Value;
use tempfile::TempDir;

use crate::{editor_fixture::EditorFixture, peek_definition::location};

/// The connection of the agent that works in the shell.
const CONNECTION: AgentConnectionId = AgentConnectionId::new(1);

/// The agent that works in the shell. It was given the folder of the documents.
const AGENT: CommandOrigin = CommandOrigin::Agent(Some(CONNECTION));

/// The person at the keyboard.
const USER: CommandOrigin = CommandOrigin::User;

/// The text of the two documents that are peeked from: a use of `Target` at byte 12.
const USE: &str = "class Use { Target target; }\nclass Other;\n";

/// The text of `Target.cs` in the folder of the agent: a name is declared on line 2, and line 3 uses a name at byte 30.
const TARGET: &str = "// inside\nclass Target {\n    Deeper deeper;\n}\n";

/// The text of `Vault.cs` outside the folders of the agent: a name is declared on line 2 and used at byte 43 of line 3. Every line of it but the last says
/// something that nothing else in these tests says.
const VAULT: &str = "// treasure-4417 map\nclass Vault4417 {\n    Vault4417 next4417;\n}\n";

/// What the editor inside and a refused command say of a file that agents may not use (MCPOPTIONS-059).
const OUTSIDE: &str = "outside the folders AI agents may use";

/// A shell in which a person has `Second.cs` and, in front of it, `Use.cs` open, each with the caret in the name `Target`. The agent may use the folder of
/// those files, which holds `Target.cs` too. `Vault.cs` lies in a folder that the agent may not use.
struct VaultShell {
    /// The shell.
    fixture: EditorFixture,
    /// The language service, which names the place of every definition that is asked for.
    service: Arc<FakeLanguageService>,
    /// The path of `Use.cs`, as the state of the documents names it.
    use_path: String,
    /// The path of `Second.cs`, as the state of the documents names it.
    second_path: String,
    /// The path of `Target.cs`, which the agent may use.
    target: PathBuf,
    /// The folder that the agent may not use; removed when the shell is dropped.
    outside: TempDir,
}

impl VaultShell {
    /// Creates the shell and its files.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up or a file could not be written or opened.
    fn new() -> Result<Self, String> {
        let outside = tempfile::tempdir().map_err(|error| error.to_string())?;
        fs::write(outside.path().join("Vault.cs"), VAULT).map_err(|error| error.to_string())?;
        let fixture = EditorFixture::new()?;
        let service = Arc::new(FakeLanguageService::default());
        fixture.classify_csharp_semantically_with(&service);
        let target = fixture.file("Target.cs", TARGET)?;
        let second_path = open_with_caret_in_the_name(&fixture, "Second.cs")?;
        let use_path = open_with_caret_in_the_name(&fixture, "Use.cs")?;
        let folder = target.parent().ok_or("the file is in no folder")?.to_path_buf();
        fixture.context.update(|app| AgentFolders::give(app, CONNECTION, vec![FolderPlace::new(folder).follow()]));
        Ok(Self { fixture, service, use_path, second_path, target, outside })
    }

    /// Returns the path of `Vault.cs`, which the agent may not use.
    fn vault(&self) -> PathBuf {
        self.outside.path().join("Vault.cs")
    }

    /// Runs the command `id` with the arguments `pairs` for `origin`, and lets everything that it started come to its end.
    fn run_for(&self, origin: CommandOrigin, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |all, (name, value)| all.with(*name, *value));
        let run = |origin_app: &mut App| CommandDispatcher::run(CommandId::new(id), &arguments, origin_app);
        let outcome = self.fixture.context.update(|app| CommandDispatcher::run_for(app, origin, run));
        self.fixture.settle();
        outcome
    }

    /// Peeks for `origin` at the definition of the name at the caret, which the language service finds on line 2 of the file `path`.
    fn peek_for(&self, origin: CommandOrigin, path: &Path) -> CommandOutcome {
        self.service.set_symbol_locations(SymbolRelation::Definition, vec![location(path, 2, 7, 13)]);
        self.run_for(origin, "edit.peek-definition", &[])
    }

    /// Returns the state of the peek view of the active document, read for the agent, or null without one.
    fn view_read_by_the_agent(&self) -> Value {
        let read = |agent_app: &mut App| StateRegistry::read(agent_app, "shell.documents");
        let documents = self.fixture.context.update(|app| CommandDispatcher::run_for(app, AGENT, read)).unwrap_or(Value::Null);
        let active = documents.get("active").cloned().unwrap_or(Value::Null);
        let all = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
        let document = all.into_iter().find(|document| document.get("path") == Some(&active)).unwrap_or(Value::Null);
        document.pointer("/state/peekDefinition").cloned().unwrap_or(Value::Null)
    }

    /// Returns everything that the agent can read: every registered state and the text of the status bar, read on its behalf.
    fn read_by_the_agent(&self) -> String {
        let read = |agent_app: &mut App| {
            let states = StateRegistry::states(agent_app);
            let mut texts: Vec<String> = states.into_iter().filter_map(|(id, _)| StateRegistry::read(agent_app, id)).map(|state| state.to_string()).collect();
            texts.push(StatusMessage::text(agent_app).as_ref().to_owned());
            texts.join("\n")
        };
        self.fixture.context.update(|app| CommandDispatcher::run_for(app, AGENT, read))
    }
}

/// Opens the file `name` with the text [`USE`] in front of the other documents, puts the caret in the name `Target`, and returns the path of the document
/// as the state of the documents names it.
///
/// # Errors
///
/// Returns why the file could not be written or opened.
fn open_with_caret_in_the_name(fixture: &EditorFixture, name: &str) -> Result<String, String> {
    fixture.open(name, USE)?;
    fixture.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    fixture.active_path().ok_or_else(|| "no document is active".to_owned())
}

/// Returns the lines of `Vault.cs` that `shown` holds, without the lines of one character such as a closing brace.
fn lines_of_the_vault(shown: &str) -> Vec<&'static str> {
    VAULT.lines().map(str::trim).filter(|line| line.len() > 1 && shown.contains(line)).collect()
}

/// Covers PEEK-006 and PEEK-016: entries of a peek view on the same file share the text of the entry that read the file first, but the entry that an agent
/// adds on a file outside its folders is failed with the reason and shows no text of the file, also when the first entry is a person's and holds the text.
#[test]
fn peek_definition_when_an_agent_peeks_inside_the_view_of_a_person_at_the_file_that_the_view_shows_should_show_the_agent_no_text_of_it() {
    // Arrange
    let shell = VaultShell::new().expect("the shell can be set up");
    shell.peek_for(USER, &shell.vault());
    let seen_by_the_person = shell.view_read_by_the_agent();
    shell.run_for(USER, "editor.set-selection", &[("anchor", "43"), ("head", "43")]);

    // Act
    let outcome = shell.peek_for(AGENT, &shell.vault());

    // Assert
    let view = shell.view_read_by_the_agent();
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(seen_by_the_person.pointer("/editor/status"), Some(&Value::from("ready")), "the entry of the person read the file: {seen_by_the_person}");
    assert_eq!(view["entries"].as_array().map(Vec::len), Some(2), "PEEK-010: the peek from inside adds an entry: {view}");
    assert_eq!((view["current"].as_u64(), view.pointer("/editor/status")), (Some(2), Some(&Value::from("failed"))), "{view}");
    assert!(view["editor"].to_string().contains(OUTSIDE), "the editor inside says why: {view}");
    assert_eq!(lines_of_the_vault(&shell.read_by_the_agent()), Vec::<&str>::new(), "nothing shows a line of the file while the entry of the agent is shown");
}

/// Covers PEEK-006 and PEEK-016: the peek view of an agent on a file outside its folders is failed with the reason and shows no text of the file, also
/// while the peek view of a person in another document holds the text of that file.
#[test]
fn peek_definition_when_the_view_of_a_person_in_another_document_holds_the_file_should_show_the_agent_no_text_of_it() {
    // Arrange
    let shell = VaultShell::new().expect("the shell can be set up");
    shell.run_for(USER, "file.open-file", &[("path", &shell.second_path)]);
    shell.peek_for(USER, &shell.vault());
    let seen_by_the_person = shell.view_read_by_the_agent();
    shell.run_for(USER, "file.open-file", &[("path", &shell.use_path)]);

    // Act
    let outcome = shell.peek_for(AGENT, &shell.vault());

    // Assert
    let view = shell.view_read_by_the_agent();
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(seen_by_the_person.pointer("/editor/status"), Some(&Value::from("ready")), "the view of the person read the file: {seen_by_the_person}");
    assert_eq!(shell.fixture.active_path().as_deref(), Some(shell.use_path.as_str()), "the document that the agent peeked from is in front");
    assert_eq!(view.pointer("/editor/status"), Some(&Value::from("failed")), "{view}");
    assert!(view["editor"].to_string().contains(OUTSIDE), "the editor inside says why: {view}");
    assert_eq!(lines_of_the_vault(&view.to_string()), Vec::<&str>::new(), "the peek view of the agent shows no line of the file");
}

/// Covers MCPOPTIONS-059 and MCPOPTIONS-055 for the Go To Definition that PEEK-003 and PEEK-013 share with Peek Definition. Defect: Go To Definition
/// opens the file once the answer has arrived, when nothing knows any more that an agent asked, so a file outside the folders of the agent opens as a
/// document whose text the agent reads.
#[test]
fn go_to_definition_when_an_agent_runs_it_on_a_definition_outside_its_folders_should_show_the_agent_no_text_of_the_file() {
    for (case, is_from_peek_view) in [("from the document", false), ("from the editor inside the peek view of a person", true)] {
        // Arrange
        let shell = VaultShell::new().expect("the shell can be set up");
        if is_from_peek_view {
            shell.peek_for(USER, &shell.target);
            shell.run_for(USER, "editor.set-selection", &[("anchor", "30"), ("head", "30")]);
        }
        shell.service.set_symbol_locations(SymbolRelation::Definition, vec![location(&shell.vault(), 2, 7, 16)]);
        let asked_before = shell.service.symbol_location_calls().len();

        // Act
        let outcome = shell.run_for(AGENT, "edit.go-to-definition", &[]);

        // Assert
        assert_eq!(shell.service.symbol_location_calls().len(), asked_before + 1, "{case}: the command asked the language service: {outcome:?}");
        assert_eq!(lines_of_the_vault(&shell.read_by_the_agent()), Vec::<&str>::new(), "{case}: nothing shows the agent a line of the file");
    }
}
