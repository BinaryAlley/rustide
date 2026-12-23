//! Integration tests for what Go To Definition, Go To Base and the results of Go To Implementation give an AI agent and what they keep from one
//! (specs/editor/go-to-definition.md: GODEF-001 to GODEF-003, GODEF-005 and GODEF-014; specs/options/mcp-page.md: MCPOPTIONS-055 and MCPOPTIONS-059;
//! AGENTS.md rule 63): a place in a file outside the folders of the agent, however the language service names that file.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::App;
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_language::{DescriptionPart, SymbolLocation, SymbolRelation, fixtures::FakeLanguageService};
use rustide_testkit::link_folder;
use rustide_user_interface::{AgentFolders, CommandDispatcher, FolderPlace, StateRegistry, StatusMessage};
use serde_json::Value;
use tempfile::TempDir;

use crate::editor_fixture::EditorFixture;

/// The connection of the agent that works in the shell.
const CONNECTION: AgentConnectionId = AgentConnectionId::new(1);

/// The agent that works in the shell. It was given the folder of the documents.
const AGENT: CommandOrigin = CommandOrigin::Agent(Some(CONNECTION));

/// The text of the document that the commands run in: a use of `Target` at byte 12.
const USE: &str = "class Use { Target target; }\n";

/// The text of `Target.cs` in the folder of the agent: a name is declared on line 2.
const TARGET: &str = "// inside\nclass Target { }\n";

/// The text of `Vault.cs` outside the folders of the agent: a name is declared on line 2. Each of its lines says something that nothing else in these
/// tests says.
const VAULT: &str = "// treasure-4417 map\nclass Vault4417 { }\n";

/// What a refused command and the status bar say of a file that agents may not use (MCPOPTIONS-059).
const OUTSIDE: &str = "outside the folders AI agents may use";

/// The commands that go to the first place of the answer, each with the relation it asks the language service for.
const GOING: [(&str, SymbolRelation); 2] = [("edit.go-to-definition", SymbolRelation::Definition), ("edit.go-to-base", SymbolRelation::Base)];

/// A way in which a language service can name `Vault.cs`, which the agent may not use.
#[derive(Debug, Clone, Copy)]
enum WayToTheVault {
    /// By its own path.
    OwnPath,
    /// Out of the folder of the agent through the parent of that folder.
    ThroughTheParentFolder,
    /// Through a link in the folder of the agent, which is made for it.
    ThroughALink,
}

/// Every way to `Vault.cs`, each with what it is.
const WAYS_TO_THE_VAULT: [(&str, WayToTheVault); 3] = [
    ("by its own path", WayToTheVault::OwnPath),
    ("through the parent of the folder of the agent", WayToTheVault::ThroughTheParentFolder),
    ("through a link in the folder of the agent", WayToTheVault::ThroughALink),
];

/// A shell in which a person has `Use.cs` open with the caret in the name `Target`. The agent may use the folder of that file, which holds `Target.cs` too.
/// `Vault.cs` lies in a folder that the agent may not use.
struct AgentShell {
    /// The shell.
    fixture: EditorFixture,
    /// The language service, which names the places that the tests tell it.
    service: Arc<FakeLanguageService>,
    /// The path of `Use.cs`, as the state of the documents names it.
    use_path: String,
    /// The folder that the agent may use.
    folder: PathBuf,
    /// The folder that the agent may not use; removed when the shell is dropped.
    outside: TempDir,
}

impl AgentShell {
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
        fixture.open("Use.cs", USE)?;
        fixture.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
        let use_path = fixture.active_path().ok_or("no document is active")?;
        let folder = target.parent().ok_or("the file is in no folder")?.to_path_buf();
        let places = vec![FolderPlace::new(folder.clone()).follow()];
        fixture.context.update(|app| AgentFolders::give(app, CONNECTION, places));
        Ok(Self { fixture, service, use_path, folder, outside })
    }

    /// Returns the path of `Vault.cs`, which the agent may not use.
    fn vault(&self) -> PathBuf {
        self.outside.path().join("Vault.cs")
    }

    /// Returns the path that leads to `Vault.cs` in the way `way`, and makes the link when it leads through one.
    ///
    /// # Errors
    ///
    /// Returns that the folder outside has no name to go by, or why the link could not be made.
    fn path_to_the_vault(&self, way: WayToTheVault) -> Result<PathBuf, String> {
        Ok(match way {
            WayToTheVault::OwnPath => self.vault(),
            WayToTheVault::ThroughTheParentFolder => {
                let outside_name = self.outside.path().file_name().ok_or("the folder outside has no name")?;
                self.folder.join("..").join(outside_name).join("Vault.cs")
            }
            WayToTheVault::ThroughALink => {
                let link = self.folder.join("link");
                link_folder(self.outside.path(), &link).map_err(|error| error.to_string())?;
                link.join("Vault.cs")
            }
        })
    }

    /// Runs the command `id` with the arguments `pairs` for `origin`, and lets everything that it started come to its end.
    fn run_for(&self, origin: CommandOrigin, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |all, (name, value)| all.with(*name, *value));
        let run = |origin_app: &mut App| CommandDispatcher::run(CommandId::new(id), &arguments, origin_app);
        let outcome = self.fixture.context.update(|app| CommandDispatcher::run_for(app, origin, run));
        self.fixture.settle();
        outcome
    }

    /// Returns the paths of the open documents, in the order of the state.
    fn open_documents(&self) -> Vec<String> {
        let documents = self.fixture.context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or(Value::Null);
        let all = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
        all.iter().filter_map(|document| document.get("path").and_then(Value::as_str).map(str::to_owned)).collect()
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

    /// Returns the lines of `Vault.cs` that a state or the status bar holds, as the agent reads them.
    fn lines_of_the_vault_given_away(&self) -> Vec<&'static str> {
        let shown = self.read_by_the_agent();
        VAULT.lines().map(str::trim).filter(|line| shown.contains(line)).collect()
    }

    /// Returns the text of the status bar.
    fn status_text(&self) -> String {
        self.fixture.context.read(|app| StatusMessage::text(app).as_ref().to_owned())
    }
}

/// Returns the place of the name that line 2 of the file `path` declares, with `code` as its label.
fn place(path: &Path, code: &str) -> SymbolLocation {
    let code = vec![DescriptionPart { text: code.to_owned(), classification: None }];
    SymbolLocation { path: path.to_path_buf(), start_line: 2, start_column: 7, end_line: 2, end_column: 13, code }
}

/// Covers GODEF-001 and MCPOPTIONS-059: an agent runs the commands without a permission and is taken to a place in a file of its folders.
#[test]
fn symbol_navigation_when_an_agent_is_led_to_a_file_in_its_folders_should_open_it() {
    for (command, relation) in GOING {
        // Arrange
        let shell = AgentShell::new().expect("the shell can be set up");
        let target = shell.folder.join("Target.cs");
        shell.service.set_symbol_locations(relation, vec![place(&target, "class Target")]);

        // Act
        let outcome = shell.run_for(AGENT, command, &[]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{command}");
        assert_eq!(shell.fixture.active_path(), Some(target.to_string_lossy().into_owned()), "{command}");
        assert_eq!(shell.fixture.text(), TARGET, "{command}");
    }
}

/// Covers GODEF-002, GODEF-003, MCPOPTIONS-055 and MCPOPTIONS-059: Go To Definition and Go To Base that an agent ran open the file of the place as Rustide
/// itself, which may open every file, because the answer of the language service is taken after the command of the agent has returned; so the agent reads
/// the text of a file outside its folders in the state of the documents.
#[test]
fn symbol_navigation_when_an_agent_is_led_to_a_file_outside_its_folders_should_show_it_no_text_of_the_file() {
    for (command, relation) in GOING {
        for (case, way) in WAYS_TO_THE_VAULT {
            // Arrange
            let shell = AgentShell::new().expect("the shell can be set up");
            let path = shell.path_to_the_vault(way).expect("the file can be named");
            shell.service.set_symbol_locations(relation, vec![place(&path, "")]);

            // Act
            shell.run_for(AGENT, command, &[]);

            // Assert
            assert!(shell.read_by_the_agent().contains(USE.trim()), "{command}, {case}: the agent reads the states, with the text of the document");
            assert_eq!(shell.lines_of_the_vault_given_away(), Vec::<&str>::new(), "{command}, {case}: nothing shows a line of the file");
        }
    }
}

/// Covers GODEF-005, MCPOPTIONS-055 and MCPOPTIONS-059: a place in a file outside the folders of the agent that ran the command opens no document and the
/// status bar says why; today the file opens as for a person, because what the command left for later is not checked like the command itself.
#[test]
fn symbol_navigation_when_an_agent_is_led_to_a_file_outside_its_folders_should_open_no_document_and_say_why() {
    for (command, relation) in GOING {
        // Arrange
        let shell = AgentShell::new().expect("the shell can be set up");
        shell.service.set_symbol_locations(relation, vec![place(&shell.vault(), "")]);
        let before = (shell.open_documents(), shell.fixture.active_path(), shell.fixture.selection());

        // Act
        let outcome = shell.run_for(AGENT, command, &[]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{command}: the request starts, since the document it is made in is the agent's to use");
        assert_eq!((shell.open_documents(), shell.fixture.active_path(), shell.fixture.selection()), before, "{command}: nothing opens and nothing moves");
        assert!(shell.status_text().contains(OUTSIDE), "{command}: the status bar says why: {}", shell.status_text());
    }
}

/// Covers GODEF-002 and MCPOPTIONS-059: a document that a person has open is no secret from agents, so an agent is taken to a place in it wherever its
/// file lies.
#[test]
fn go_to_definition_when_a_person_has_the_file_outside_the_folders_open_should_take_the_agent_to_it() {
    // Arrange
    let shell = AgentShell::new().expect("the shell can be set up");
    let vault = shell.vault();
    shell.run_for(CommandOrigin::User, "file.open-file", &[("path", &vault.to_string_lossy())]);
    shell.run_for(CommandOrigin::User, "file.open-file", &[("path", &shell.use_path)]);
    shell.service.set_symbol_locations(SymbolRelation::Definition, vec![place(&vault, "")]);
    let open_before = shell.open_documents();

    // Act
    let outcome = shell.run_for(AGENT, "edit.go-to-definition", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shell.fixture.active_path(), Some(vault.to_string_lossy().into_owned()));
    assert_eq!(shell.open_documents(), open_before, "no second copy opens");
}

/// Covers GODEF-014 and MCPOPTIONS-059: a place of the results that lies outside the folders of the agent does not open for it, however the language
/// service named the file, and the agent reads no line of the file.
#[test]
fn symbol_results_open_when_an_agent_opens_a_place_outside_its_folders_should_show_it_no_text_of_the_file() {
    for (case, way) in WAYS_TO_THE_VAULT {
        // Arrange
        let shell = AgentShell::new().expect("the shell can be set up");
        let path = shell.path_to_the_vault(way).expect("the file can be named");
        shell.service.set_symbol_name("Hidden");
        shell.service.set_symbol_locations(SymbolRelation::Implementation, vec![place(&path, "class Hidden"), place(&path, "class Hidden")]);
        shell.run_for(CommandOrigin::User, "edit.go-to-implementation", &[]);

        // Act
        shell.run_for(AGENT, "symbol-results.open", &[("row", "0")]);

        // Assert
        assert!(shell.read_by_the_agent().contains(USE.trim()), "{case}: the agent reads the states, with the text of the document");
        assert_eq!(shell.lines_of_the_vault_given_away(), Vec::<&str>::new(), "{case}: nothing shows a line of the file");
    }
}

/// Covers GODEF-014 and MCPOPTIONS-059: opening a place outside the folders of the agent fails with the reason and moves nothing.
#[test]
fn symbol_results_open_when_an_agent_opens_a_place_outside_its_folders_should_fail_with_the_reason_and_move_nothing() {
    // Arrange
    let shell = AgentShell::new().expect("the shell can be set up");
    shell.service.set_symbol_name("Hidden");
    shell.service.set_symbol_locations(SymbolRelation::Implementation, vec![place(&shell.vault(), "class Hidden"), place(&shell.vault(), "class Hidden")]);
    shell.run_for(CommandOrigin::User, "edit.go-to-implementation", &[]);
    let before = (shell.open_documents(), shell.fixture.active_path(), shell.fixture.selection());

    // Act
    let outcome = shell.run_for(AGENT, "symbol-results.open", &[("row", "0")]);

    // Assert
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains(OUTSIDE)), "{outcome:?}");
    assert_eq!((shell.open_documents(), shell.fixture.active_path(), shell.fixture.selection()), before);
}
