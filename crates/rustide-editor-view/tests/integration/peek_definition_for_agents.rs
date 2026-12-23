//! Integration tests for what Peek Definition gives an AI agent and what it keeps from one (specs/editor/peek-definition.md: PEEK-001, PEEK-010, PEEK-011,
//! PEEK-016, PEEK-020 to PEEK-026; specs/options/mcp-page.md: MCPOPTIONS-054 and MCPOPTIONS-059): the state of a peek view on a file outside the folders
//! of the agent, however the view came to show that file, promoting such a view, and arguments that no well-behaved agent passes.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::App;
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_language::{SymbolRelation, fixtures::FakeLanguageService};
use rustide_testkit::link_folder;
use rustide_text::ByteOffset;
use rustide_user_interface::{AgentConnections, AgentFolders, CommandDispatcher, FolderPlace, StateRegistry, StatusMessage};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{editor_fixture::EditorFixture, peek_definition::location};

/// The connection of the agent that works in the shell.
const CONNECTION: AgentConnectionId = AgentConnectionId::new(1);

/// The agent that works in the shell. It was given the folder of the documents.
const AGENT: CommandOrigin = CommandOrigin::Agent(Some(CONNECTION));

/// The text of the document that is peeked from: a use of `Target` at byte 12.
const USE: &str = "class Use { Target target; }\nclass Other;\n";

/// The text of `Target.cs` in the folder of the agent: a name is declared on line 2, and line 3 uses a name at byte 30.
const TARGET: &str = "// inside\nclass Target {\n    Deeper deeper;\n}\n";

/// The text of `Deeper.cs` in the folder of the agent: a name is declared on line 2.
const DEEPER: &str = "// deeper inside\nclass Deeper { }\n";

/// The text of `Vault.cs` outside the folders of the agent: a name is declared on line 2. Every line of it but the last says something that nothing else in
/// these tests says.
const VAULT: &str = "// treasure-7391 map\nclass Vault7391 {\n    Cellar7391 cellar7391;\n}\n";

/// The text of `Cellar.cs` outside the folders of the agent: a name is declared on line 2.
const CELLAR: &str = "// cellar-5128 plan\nclass Cellar5128 { }\n";

/// The text of the file in the folder of the settings of Rustide: a name is declared on line 2.
const KEYS: &str = "// keys-6604 ring\nclass Keys6604 { }\n";

/// What a person types into the tab of `Vault.cs`, which is in no file.
const TYPED: &str = "typed-2290-unsaved ";

/// What the editor inside and a refused command say of a file that agents may not use (MCPOPTIONS-059).
const OUTSIDE: &str = "outside the folders AI agents may use";

/// Window > Split.
const SPLIT: &str = "window.split-editor";

/// Window > Remove Split.
const REMOVE_SPLIT: &str = "window.remove-split";

/// The command that gives the other pane the focus.
const NEXT_PANE: &str = "window.next-split-pane";

/// A file of the shell, or what stands for one, as an agent or a language service can name it.
#[derive(Debug, Clone, Copy)]
enum Named {
    /// `Vault.cs`, which the agent may not use, by its own path.
    Vault,
    /// `Vault.cs`, out of the folder of the agent through the parent of that folder.
    VaultThroughTheParentFolder,
    /// `Vault.cs` through a link in the folder of the agent, which is made for it.
    VaultThroughALink,
    /// `Vault.cs` after a person has opened it in a tab.
    VaultInATab,
    /// `Target.cs` in the folder of the agent.
    FileInside,
    /// `Keys.cs` in the folder of the settings of Rustide, which lies in a folder that the agent was given.
    FileOfTheSettings,
    /// A path in the folder of the agent that no file has.
    MissingFile,
    /// The folder of the agent itself.
    Folder,
    /// No path at all.
    Nothing,
    /// The name of `Vault.cs` without its folder.
    BareFileName,
    /// The path of `Vault.cs` with a NUL character and more behind it.
    PathWithANulCharacter,
    /// A path of 100,000 characters in the folder that the agent may not use.
    HugePath,
}

/// The ways to name `Vault.cs`, which the agent may not use, each with what it is.
const WAYS_TO_THE_VAULT: [(&str, Named); 3] = [
    ("by its own path", Named::Vault),
    ("through the parent of the folder of the agent", Named::VaultThroughTheParentFolder),
    ("through a link in the folder of the agent", Named::VaultThroughALink),
];

/// A command with its arguments, and who runs it.
type Step = (CommandOrigin, &'static str, &'static [(&'static str, &'static str)]);

/// A shell in which a person has `Use.cs` open with the caret in the name `Target`. The agent may use the folder of that file, which holds `Target.cs` and
/// `Deeper.cs` too. `Vault.cs` and `Cellar.cs` lie in a folder that the agent may not use, and `Keys.cs` in the folder of the settings of Rustide, which the
/// agent was given as well.
struct AgentShell {
    /// The shell.
    fixture: EditorFixture,
    /// The language service, which names the place of every definition that is asked for.
    service: Arc<FakeLanguageService>,
    /// The path of `Use.cs`, as the state of the documents names it.
    use_path: String,
    /// The folder that the agent may use.
    folder: PathBuf,
    /// The folder that the agent may not use; removed when the shell is dropped.
    outside: TempDir,
    /// The folder of the settings of Rustide; removed when the shell is dropped.
    settings: TempDir,
}

impl AgentShell {
    /// Creates the shell and its files.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up or a file could not be written or opened.
    fn new() -> Result<Self, String> {
        let settings = tempfile::tempdir().map_err(|error| error.to_string())?;
        let outside = tempfile::tempdir().map_err(|error| error.to_string())?;
        for (folder, name, text) in [(&settings, "Keys.cs", KEYS), (&outside, "Vault.cs", VAULT), (&outside, "Cellar.cs", CELLAR)] {
            fs::write(folder.path().join(name), text).map_err(|error| error.to_string())?;
        }
        let fixture = EditorFixture::with_settings_folder(Some(settings.path()))?;
        let service = Arc::new(FakeLanguageService::default());
        fixture.classify_csharp_semantically_with(&service);
        let target = fixture.file("Target.cs", TARGET)?;
        fixture.file("Deeper.cs", DEEPER)?;
        fixture.open("Use.cs", USE)?;
        fixture.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
        let use_path = fixture.active_path().ok_or("no document is active")?;
        let folder = target.parent().ok_or("the file is in no folder")?.to_path_buf();
        let places = vec![FolderPlace::new(folder.clone()).follow(), FolderPlace::new(settings.path()).follow()];
        fixture.context.update(|app| AgentFolders::give(app, CONNECTION, places));
        Ok(Self { fixture, service, use_path, folder, outside, settings })
    }

    /// Returns the path of the file `name` in the folder that the agent may use.
    fn inside(&self, name: &str) -> PathBuf {
        self.folder.join(name)
    }

    /// Returns the path of `Vault.cs`, which the agent may not use.
    fn vault(&self) -> PathBuf {
        self.outside.path().join("Vault.cs")
    }

    /// Returns the path that `named` stands for, and makes what must be there for it: the link, or the tab.
    ///
    /// # Errors
    ///
    /// Returns that the folder outside has no name to go by, or why the link could not be made.
    fn path_of(&self, named: Named) -> Result<PathBuf, String> {
        Ok(match named {
            Named::Vault => self.vault(),
            Named::VaultThroughTheParentFolder => {
                let outside_name = self.outside.path().file_name().ok_or("the folder outside has no name")?;
                self.folder.join("..").join(outside_name).join("Vault.cs")
            }
            Named::VaultThroughALink => {
                let link = self.folder.join("link");
                link_folder(self.outside.path(), &link).map_err(|error| error.to_string())?;
                link.join("Vault.cs")
            }
            Named::VaultInATab => {
                self.open_tab(&self.vault());
                self.vault()
            }
            Named::FileInside => self.inside("Target.cs"),
            Named::FileOfTheSettings => self.settings.path().join("Keys.cs"),
            Named::MissingFile => self.inside("Missing.cs"),
            Named::Folder => self.folder.clone(),
            Named::Nothing => PathBuf::new(),
            Named::BareFileName => PathBuf::from("Vault.cs"),
            Named::PathWithANulCharacter => PathBuf::from(format!("{}\0.cs", self.vault().to_string_lossy())),
            Named::HugePath => self.outside.path().join(format!("{}.cs", "a".repeat(100_000))),
        })
    }

    /// Makes the language service name line 2 of the file `path` as the place of every definition that is asked for from now on.
    fn define_in(&self, path: &Path) {
        self.service.set_symbol_locations(SymbolRelation::Definition, vec![location(path, 2, 7, 13)]);
    }

    /// Runs the command `id` with the arguments `pairs` for `origin`, and lets everything that it started come to its end.
    fn run_for(&self, origin: CommandOrigin, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |all, (name, value)| all.with(*name, *value));
        let run = |origin_app: &mut App| CommandDispatcher::run(CommandId::new(id), &arguments, origin_app);
        let outcome = self.fixture.context.update(|app| CommandDispatcher::run_for(app, origin, run));
        self.fixture.settle();
        outcome
    }

    /// Peeks for `origin` at the definition of the name at the caret, which the language service finds in the file `path`.
    fn peek_for(&self, origin: CommandOrigin, path: &Path) -> CommandOutcome {
        self.define_in(path);
        self.run_for(origin, "edit.peek-definition", &[])
    }

    /// Opens the file `path` in a tab as a person does, and brings `Use.cs` to the front again.
    fn open_tab(&self, path: &Path) {
        self.run_for(CommandOrigin::User, "file.open-file", &[("path", &path.to_string_lossy())]);
        self.run_for(CommandOrigin::User, "file.open-file", &[("path", &self.use_path)]);
    }

    /// Returns the state of the documents, read for `origin`.
    fn documents_for(&self, origin: CommandOrigin) -> Value {
        let read = |origin_app: &mut App| StateRegistry::read(origin_app, "shell.documents");
        self.fixture.context.update(|app| CommandDispatcher::run_for(app, origin, read)).unwrap_or(Value::Null)
    }

    /// Returns the state of the peek view of the active document, read for `origin`, or null without one.
    fn view_for(&self, origin: CommandOrigin) -> Value {
        let documents = self.documents_for(origin);
        let active = documents.get("active").cloned().unwrap_or(Value::Null);
        let all = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
        let document = all.into_iter().find(|document| document.get("path") == Some(&active)).unwrap_or(Value::Null);
        document.pointer("/state/peekDefinition").cloned().unwrap_or(Value::Null)
    }

    /// Returns the paths of the open documents, in the order of the state.
    fn open_documents(&self) -> Vec<String> {
        let documents = self.documents_for(CommandOrigin::User);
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

    /// Returns the lines of `text` that a state, the status bar or a text given to the language service holds.
    fn lines_of(&self, text: &'static str) -> Vec<&'static str> {
        let given_to_the_service: Vec<String> = self.service.opened_documents().iter().map(|(_, opened)| opened.to_text()).collect();
        lines_shown(&format!("{}\n{}", self.read_by_the_agent(), given_to_the_service.join("\n")), text)
    }

    /// Returns the lines of the files outside the folders of the agent that a state, the status bar or a text given to the language service holds.
    fn lines_given_away(&self) -> Vec<&'static str> {
        [VAULT, CELLAR].into_iter().flat_map(|text| self.lines_of(text)).collect()
    }

    /// Returns what a peek must leave as it is: the open documents, and the text, the selection and the version of the active one.
    fn documents_as_they_are(&self) -> (Vec<String>, Option<String>, String, (u64, u64), u64) {
        (self.open_documents(), self.fixture.active_path(), self.fixture.text(), self.fixture.selection(), self.fixture.version())
    }
}

/// Returns the lines of `text` that `shown` holds, without the lines of one character such as a closing brace.
fn lines_shown<'text>(shown: &str, text: &'text str) -> Vec<&'text str> {
    text.lines().map(str::trim).filter(|line| line.len() > 1 && shown.contains(line)).collect()
}

/// Returns the status of the editor inside the peek view `view`, or nothing without one.
fn status_of(view: &Value) -> Option<&str> {
    view.pointer("/editor/status").and_then(Value::as_str)
}

/// Returns the number of the entry that the peek view `view` shows and the status of its editor inside.
fn shown_entry(view: &Value) -> (Option<u64>, Option<&str>) {
    (view.get("current").and_then(Value::as_u64), status_of(view))
}

/// Covers PEEK-016 and AGENTS.md rule 61: an agent that peeks at a definition in a file of its folders reads in the state what a person sees.
#[test]
fn peek_definition_when_an_agent_peeks_at_a_file_in_its_folders_should_show_the_text_in_the_state() {
    // Arrange
    let shell = AgentShell::new().expect("the shell can be set up");

    // Act
    let outcome = shell.peek_for(AGENT, &shell.inside("Target.cs"));

    // Assert
    let view = shell.view_for(AGENT);
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(status_of(&view), Some("ready"), "{view}");
    assert!(view["editor"]["visibleText"].as_str().is_some_and(|text| text.contains("class Target {")), "{view}");
    assert_eq!(view, shell.view_for(CommandOrigin::User), "the state is the same for whoever reads it");
}

/// Covers PEEK-016 and MCPOPTIONS-059: the editor inside is failed with the reason and shows no text of a file outside the folders of the agent that peeked,
/// however the language service named the file.
#[test]
fn peek_definition_when_an_agent_peeks_at_a_file_outside_its_folders_should_fail_the_editor_inside_and_show_no_text() {
    for (case, named) in WAYS_TO_THE_VAULT {
        // Arrange
        let shell = AgentShell::new().expect("the shell can be set up");
        let path = shell.path_of(named).expect("the file can be named");

        // Act
        shell.peek_for(AGENT, &path);

        // Assert
        let view = shell.view_for(AGENT);
        assert_eq!(status_of(&view), Some("failed"), "{case}: {view}");
        assert!(view["editor"].to_string().contains(OUTSIDE), "{case}: the editor inside says why: {view}");
        assert!(shell.read_by_the_agent().contains("class Use { Target target; }"), "{case}: the agent reads the states, with the text of the document");
        assert_eq!(shell.lines_given_away(), Vec::<&str>::new(), "{case}: nothing shows a line of the file");
        assert_eq!(shell.fixture.text(), USE, "{case}: PEEK-002: the document stays as it is");
    }
}

/// Covers PEEK-016: the file is read with the file access of whoever ran Peek Definition, also when the answer of the language service arrives after the
/// command of the agent has returned.
#[test]
fn peek_definition_when_the_answer_arrives_after_the_command_of_the_agent_returned_should_show_no_text_of_a_file_outside_its_folders() {
    // Arrange
    let shell = AgentShell::new().expect("the shell can be set up");
    shell.service.hold_symbol_locations();
    shell.peek_for(AGENT, &shell.vault());
    let asked = shell.service.symbol_location_calls().len();

    // Act
    shell.service.answer_symbol_locations(0);
    shell.fixture.settle();

    // Assert
    let view = shell.view_for(AGENT);
    assert_eq!(asked, 1, "the command asked the language service");
    assert_eq!(status_of(&view), Some("failed"), "{view}");
    assert!(view["editor"].to_string().contains(OUTSIDE), "the editor inside says why: {view}");
    assert_eq!(shell.lines_given_away(), Vec::<&str>::new());
}

/// Covers PEEK-003: an answer that comes after the connection of the agent has ended is dropped: no view opens, a view that a person has open gets no
/// further definition, and the status bar says nothing, also of a symbol without a definition.
#[test]
fn peek_definition_when_the_connection_of_the_agent_ends_before_the_answer_should_drop_the_answer() {
    for (case, has_view, is_found) in [("no view is open", false, true), ("a person has a view open", true, true), ("nothing is found", false, false)] {
        // Arrange
        let shell = AgentShell::new().expect("the shell can be set up");
        shell.fixture.context.update(|app| AgentConnections::connect(app, CONNECTION));
        if has_view {
            shell.peek_for(CommandOrigin::User, &shell.inside("Target.cs"));
        }
        let status_text = || shell.fixture.context.read(|app| StatusMessage::text(app).as_ref().to_owned());
        let calls_before = shell.service.symbol_location_calls().len();
        shell.service.hold_symbol_locations();
        shell.peek_for(AGENT, &shell.inside("Deeper.cs"));
        if !is_found {
            shell.service.set_symbol_locations(SymbolRelation::Definition, Vec::new());
        }
        let before = (shell.view_for(CommandOrigin::User), shell.documents_as_they_are(), status_text());

        // Act
        shell.fixture.context.update(|app| AgentConnections::end(app, CONNECTION));
        shell.service.answer_symbol_locations(calls_before);
        shell.fixture.settle();

        // Assert
        assert_eq!(before.0.is_object(), has_view, "case: {case}");
        assert_eq!((shell.view_for(CommandOrigin::User), shell.documents_as_they_are(), status_text()), before, "case: {case}");
    }
}

/// What happens around the peek view of an agent on `Vault.cs`.
#[derive(Debug, Clone, Copy)]
enum TabEvent {
    /// A person opens `Vault.cs` in a tab and goes back to `Use.cs`.
    TabOpens,
    /// A person types [`TYPED`] at the start of `Vault.cs` in its tab and goes back to `Use.cs`.
    PersonTypes,
    /// A person closes the tab of `Vault.cs` without saving.
    TabCloses,
    /// The agent peeks at the definition in `Vault.cs`.
    AgentPeeks,
}

/// Lets `event` happen in `shell`.
fn happen(shell: &AgentShell, event: TabEvent) {
    let vault = shell.vault();
    match event {
        TabEvent::TabOpens => shell.open_tab(&vault),
        TabEvent::PersonTypes => {
            shell.run_for(CommandOrigin::User, "file.open-file", &[("path", &vault.to_string_lossy())]);
            shell.run_for(CommandOrigin::User, "editor.set-selection", &[("anchor", "0"), ("head", "0")]);
            shell.run_for(CommandOrigin::User, "editor.insert-text", &[("text", TYPED)]);
            shell.run_for(CommandOrigin::User, "file.open-file", &[("path", &shell.use_path)]);
        }
        TabEvent::TabCloses => {
            let asked = shell.run_for(CommandOrigin::User, "window.close-document", &[("path", &vault.to_string_lossy())]);
            shell.fixture.answer_question(&asked, "dont-save");
            shell.fixture.settle();
        }
        TabEvent::AgentPeeks => {
            shell.peek_for(AGENT, &vault);
        }
    }
}

/// Covers PEEK-016 (and open question 7): the peek view of an agent shows no text of a file outside its folders, whether a document has the file open or
/// not: not the text of the file and not what a person typed into the tab.
#[test]
fn peek_definition_when_a_person_has_the_file_outside_open_in_a_tab_should_show_the_agent_no_text_of_it_in_the_peek_view() {
    let cases: [(&str, &[TabEvent]); 5] = [
        ("the tab was open before the agent peeked", &[TabEvent::TabOpens, TabEvent::AgentPeeks]),
        ("the tab had unsaved text before the agent peeked", &[TabEvent::TabOpens, TabEvent::PersonTypes, TabEvent::AgentPeeks]),
        ("the tab opened after the agent peeked", &[TabEvent::AgentPeeks, TabEvent::TabOpens]),
        ("the tab opened afterwards and got unsaved text", &[TabEvent::AgentPeeks, TabEvent::TabOpens, TabEvent::PersonTypes]),
        ("the tab opened afterwards and closed again", &[TabEvent::AgentPeeks, TabEvent::TabOpens, TabEvent::PersonTypes, TabEvent::TabCloses]),
    ];
    for (case, events) in cases {
        // Arrange
        let shell = AgentShell::new().expect("the shell can be set up");

        // Act
        for event in events {
            happen(&shell, *event);
        }

        // Assert
        let view = shell.view_for(AGENT);
        let shown = view.to_string();
        assert_eq!(shell.fixture.active_path().as_deref(), Some(shell.use_path.as_str()), "{case}: the document that was peeked from is in front");
        assert_eq!(status_of(&view), Some("failed"), "{case}: {view}");
        assert!(shown.contains(OUTSIDE), "{case}: the editor inside says why: {view}");
        assert_eq!(lines_shown(&shown, VAULT), Vec::<&str>::new(), "{case}: the peek view shows no line of the file");
        assert!(!shown.contains(TYPED.trim()), "{case}: the peek view shows nothing that was typed into the tab: {view}");
    }
}

/// Covers PEEK-016: a peek view that a person opened is read by an agent as the person sees it, also when its file is outside the folders of the agent.
#[test]
fn peek_definition_when_a_person_peeked_at_a_file_outside_the_folders_of_the_agent_should_let_the_agent_read_what_the_person_sees() {
    // Arrange
    let shell = AgentShell::new().expect("the shell can be set up");

    // Act
    shell.peek_for(CommandOrigin::User, &shell.vault());

    // Assert
    let seen_by_the_person = shell.view_for(CommandOrigin::User);
    let read_by_the_agent = shell.view_for(AGENT);
    assert_eq!(status_of(&seen_by_the_person), Some("ready"), "{seen_by_the_person}");
    assert!(seen_by_the_person["editor"]["visibleText"].as_str().is_some_and(|text| text.contains("class Vault7391 {")), "{seen_by_the_person}");
    assert_eq!(read_by_the_agent, seen_by_the_person);
    let lines = ["// treasure-7391 map", "class Vault7391 {", "Cellar7391 cellar7391;"];
    assert_eq!(lines_shown(&shell.read_by_the_agent(), VAULT), lines, "the states that the agent reads show the lines that the person sees");
}

/// Covers PEEK-010 and PEEK-016: of the entries that an agent peeked one after the other, the one outside its folders is failed and shows no text, also after
/// going back and forward between the dots, while the entries in its folders show theirs.
#[test]
fn peek_definition_when_an_agent_peeks_three_times_in_a_row_should_show_no_text_of_the_entry_outside_its_folders_on_any_way_to_it() {
    // Arrange
    let shell = AgentShell::new().expect("the shell can be set up");
    let walk: [(&'static str, &[(&str, &str)]); 6] = [
        ("editor.peek-previous", &[]),
        ("editor.peek-previous", &[]),
        ("editor.peek-next", &[]),
        ("editor.peek-next", &[]),
        ("editor.peek-show", &[("index", "1")]),
        ("editor.peek-show", &[("index", "3")]),
    ];

    // Act
    shell.peek_for(AGENT, &shell.inside("Target.cs"));
    shell.peek_for(AGENT, &shell.inside("Deeper.cs"));
    shell.peek_for(AGENT, &shell.vault());
    let peeked = shell.view_for(AGENT);
    let mut walked = Vec::new();
    for (id, pairs) in walk {
        let outcome = shell.run_for(AGENT, id, pairs);
        let view = shell.view_for(AGENT);
        walked.push((outcome, view.get("current").and_then(Value::as_u64), status_of(&view).map(str::to_owned), shell.lines_given_away()));
    }

    // Assert
    assert_eq!(peeked["entries"].as_array().map(Vec::len), Some(3), "PEEK-010: each peek from inside adds an entry: {peeked}");
    assert_eq!(shown_entry(&peeked), (Some(3), Some("failed")), "{peeked}");
    assert!(peeked["editor"].to_string().contains(OUTSIDE), "the editor inside says why: {peeked}");
    let expected = [(2, "ready"), (1, "ready"), (2, "ready"), (3, "failed"), (1, "ready"), (3, "failed")];
    for (step, ((outcome, current, status, given_away), (expected_current, expected_status))) in walked.into_iter().zip(expected).enumerate() {
        assert_eq!(outcome, CommandOutcome::Completed, "step {step}");
        assert_eq!((current, status.as_deref()), (Some(expected_current), Some(expected_status)), "step {step}");
        assert_eq!(given_away, Vec::<&str>::new(), "step {step}: nothing shows a line of the file outside");
    }
}

/// Covers PEEK-010 and PEEK-016: an entry that an agent adds to the peek view of a person is read with the file access of the agent.
#[test]
fn peek_definition_when_an_agent_peeks_again_inside_the_peek_view_of_a_person_should_show_no_text_of_a_file_outside_its_folders() {
    // Arrange
    let shell = AgentShell::new().expect("the shell can be set up");
    shell.peek_for(CommandOrigin::User, &shell.vault());

    // Act
    shell.peek_for(AGENT, &shell.outside.path().join("Cellar.cs"));

    // Assert
    let view = shell.view_for(AGENT);
    assert_eq!(view["entries"].as_array().map(Vec::len), Some(2), "PEEK-010: the peek from inside adds an entry: {view}");
    assert_eq!(shown_entry(&view), (Some(2), Some("failed")), "{view}");
    assert!(view["editor"].to_string().contains(OUTSIDE), "the editor inside says why: {view}");
    assert_eq!(shell.lines_of(CELLAR), Vec::<&str>::new(), "nothing shows a line of the file that the agent peeked at");
}

/// Covers PEEK-001, PEEK-002 and PEEK-016: with `path`, an agent peeks from the document's own text, never from the peek view of a person, and the view that
/// replaces the one of the person is read with the file access of the agent.
#[test]
fn peek_definition_when_an_agent_names_the_document_while_a_person_has_a_peek_view_should_replace_it_and_show_no_text_of_a_file_outside_its_folders() {
    // Arrange
    let shell = AgentShell::new().expect("the shell can be set up");
    shell.peek_for(CommandOrigin::User, &shell.vault());
    shell.run_for(CommandOrigin::User, "editor.set-selection", &[("anchor", "44"), ("head", "44")]);
    let seen_by_the_person = shell.view_for(CommandOrigin::User);

    // Act
    shell.run_for(AGENT, "edit.peek-definition", &[("path", &shell.use_path)]);

    // Assert
    let view = shell.view_for(AGENT);
    let calls = shell.service.symbol_location_calls();
    let asked = calls.last().expect("the agent's command asked the language service");
    assert_eq!(seen_by_the_person["hasKeyboard"], json!(true), "the peek view of the person had the keyboard");
    assert_eq!((asked.1.to_text(), asked.2), (USE.to_owned(), ByteOffset::new(12)), "PEEK-001: the document's own text and caret were asked about");
    assert_eq!(view["entries"].as_array().map(Vec::len), Some(1), "PEEK-002: the view of the person is replaced: {view}");
    assert_eq!(status_of(&view), Some("failed"), "{view}");
    assert_eq!(lines_shown(&shell.read_by_the_agent(), VAULT), Vec::<&str>::new(), "no state shows a line of the file any more");
}

/// Covers PEEK-016: the file was read, or not, with the file access of whoever ran Peek Definition, so nothing that a person does with the view afterwards
/// brings the text of a file outside the folders of the agent into the state.
#[test]
fn peek_view_when_a_person_uses_the_view_that_an_agent_peeked_should_still_show_no_text_of_a_file_outside_its_folders() {
    /// The person at the keyboard.
    const USER: CommandOrigin = CommandOrigin::User;
    let cases: [(&str, &[Step]); 7] = [
        ("a person goes back and forward between the dots", &[(USER, "editor.peek-previous", &[]), (USER, "editor.peek-next", &[])]),
        ("a person shows the entries by their numbers", &[(USER, "editor.peek-show", &[("index", "1")]), (USER, "editor.peek-show", &[("index", "2")])]),
        ("a person moves the keyboard out and in", &[(USER, "editor.peek-switch-focus", &[]), (USER, "editor.peek-switch-focus", &[])]),
        ("a person splits the editor and removes the split", &[(USER, SPLIT, &[]), (USER, REMOVE_SPLIT, &[])]),
        ("a person splits the editor and uses the other pane", &[(USER, SPLIT, &[]), (USER, NEXT_PANE, &[]), (USER, "editor.peek-switch-focus", &[])]),
        ("a person zooms the editor inside", &[(USER, "editor.set-zoom", &[("percent", "150")])]),
        ("a person scrolls and selects in the editor inside", &[(USER, "editor.scroll-line-down", &[]), (USER, "edit.select-all", &[])]),
    ];
    for (case, steps) in cases {
        // Arrange
        let shell = AgentShell::new().expect("the shell can be set up");
        shell.peek_for(AGENT, &shell.inside("Target.cs"));
        shell.peek_for(AGENT, &shell.vault());

        // Act
        for &(origin, id, pairs) in steps {
            shell.run_for(origin, id, pairs);
        }

        // Assert
        let view = shell.view_for(AGENT);
        assert_eq!(shown_entry(&view), (Some(2), Some("failed")), "{case}: {view}");
        assert_eq!(shell.lines_given_away(), Vec::<&str>::new(), "{case}: nothing shows a line of the file");
    }
}

/// Covers PEEK-016 and the edge case of a document that is hidden behind another tab and shown again: the peek view of the agent is as it was.
#[test]
fn peek_view_when_the_document_is_hidden_behind_another_tab_and_shown_again_should_still_show_no_text_of_a_file_outside_the_folders_of_the_agent() {
    // Arrange
    let shell = AgentShell::new().expect("the shell can be set up");
    shell.peek_for(AGENT, &shell.vault());
    let before = shell.view_for(AGENT);

    // Act
    shell.open_tab(&shell.inside("Deeper.cs"));

    // Assert
    let view = shell.view_for(AGENT);
    assert_eq!(status_of(&view), Some("failed"), "{view}");
    assert_eq!(view["entries"], before["entries"], "the peek view is as it was");
    assert_eq!(shell.lines_given_away(), Vec::<&str>::new());
}

/// Covers PEEK-011 and MCPOPTIONS-059: the file of a promoted view opens on behalf of whoever runs the command, so an agent that promotes a view on a file
/// outside its folders is refused with the reason, no document opens and the peek view stays as it is, whoever opened the view.
#[test]
fn peek_promote_when_an_agent_promotes_a_view_on_a_file_outside_its_folders_should_fail_with_the_reason_and_open_nothing() {
    for (case, peeked_by) in [("the agent peeked", AGENT), ("a person peeked", CommandOrigin::User)] {
        // Arrange
        let shell = AgentShell::new().expect("the shell can be set up");
        shell.peek_for(peeked_by, &shell.vault());
        let (view_before, documents_before) = (shell.view_for(AGENT), shell.documents_as_they_are());

        // Act
        let outcome = shell.run_for(AGENT, "editor.peek-promote", &[]);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains(OUTSIDE)), "{case}: {outcome:?}");
        assert_eq!(shell.documents_as_they_are(), documents_before, "{case}: no document opened and none came to the front");
        assert!(view_before.is_object(), "{case}: a peek view was open");
        assert_eq!(shell.view_for(AGENT), view_before, "{case}: PEEK-011: the peek view stays as it is");
    }
}

/// Returns whether a document other than `Use.cs` is in front of `shell` with its text loaded. A tab that says why its file was not read shows no file.
fn shows_another_file(shell: &AgentShell) -> bool {
    shell.fixture.active_path().as_deref() != Some(shell.use_path.as_str()) && shell.fixture.status() == "ready"
}

/// Covers PEEK-011, MCPOPTIONS-054 and MCPOPTIONS-059: promoting a peek view does not show an agent a file as a document that Open File does not show it.
/// A file in its folders is shown both ways; a file outside them, however it is named, and a file of the settings of Rustide are shown in neither. Only the
/// disk can tell where a link leads, so a tab may open for it, but without the text.
#[test]
fn peek_promote_when_an_agent_runs_it_should_show_only_a_file_that_open_file_shows_the_agent() {
    let cases = [
        ("a file in the folder of the agent", Named::FileInside, Some(true)),
        ("a file outside by its own path", Named::Vault, Some(false)),
        ("a file outside through the parent of the folder of the agent", Named::VaultThroughTheParentFolder, Some(false)),
        ("a file outside through a link in the folder of the agent", Named::VaultThroughALink, Some(false)),
        ("a file of the settings of Rustide in a folder of the agent", Named::FileOfTheSettings, Some(false)),
        ("a file outside that a person has open in a tab", Named::VaultInATab, None),
    ];
    for (case, named, expected) in cases {
        // Arrange
        let (opening, promoting) = (AgentShell::new().expect("the shell can be set up"), AgentShell::new().expect("the shell can be set up"));
        let opened_path = opening.path_of(named).expect("the file can be named");
        let promoted_path = promoting.path_of(named).expect("the file can be named");
        promoting.peek_for(CommandOrigin::User, &promoted_path);

        // Act
        let opened = opening.run_for(AGENT, "file.open-file", &[("path", &opened_path.to_string_lossy())]);
        let promoted = promoting.run_for(AGENT, "editor.peek-promote", &[]);

        // Assert
        let (is_opened, is_promoted) = (shows_another_file(&opening), shows_another_file(&promoting));
        assert!(is_opened || !is_promoted, "{case}: promoting showed a file that Open File does not show the agent: {opened:?}, {promoted:?}");
        if let Some(expected) = expected {
            assert_eq!((is_opened, is_promoted), (expected, expected), "{case}: {opened:?}, {promoted:?}");
        }
    }
}

/// Covers PEEK-001 and the edge case of `editor.peek-show` with an index that no entry has or that is no number: for an agent too it fails with a message,
/// and nothing changes.
#[test]
fn peek_show_when_an_agent_passes_an_index_that_no_entry_has_or_that_is_no_number_should_fail_and_change_nothing() {
    let many_digits = "9".repeat(100_000);
    let cases: [(&str, Option<&str>); 11] = [
        ("no index", None),
        ("an empty index", Some("")),
        ("a blank index", Some(" ")),
        ("zero, where entries are counted from 1", Some("0")),
        ("the number after the last entry", Some("3")),
        ("a negative number", Some("-1")),
        ("a number that is not whole", Some("1.5")),
        ("a word", Some("one")),
        ("a number beyond 64 bits", Some("18446744073709551617")),
        ("100,000 digits", Some(&many_digits)),
        ("a number followed by a NUL character", Some("2\0")),
    ];
    for (case, index) in cases {
        // Arrange
        let shell = AgentShell::new().expect("the shell can be set up");
        shell.peek_for(AGENT, &shell.inside("Target.cs"));
        shell.peek_for(AGENT, &shell.inside("Deeper.cs"));
        let (view_before, documents_before) = (shell.view_for(AGENT), shell.documents_as_they_are());
        let pairs: Vec<(&str, &str)> = index.map(|value| ("index", value)).into_iter().collect();

        // Act
        let outcome = shell.run_for(AGENT, "editor.peek-show", &pairs);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if !message.is_empty()), "{case}: {outcome:?}");
        assert_eq!(shown_entry(&view_before), (Some(2), Some("ready")), "{case}: the view had two entries and showed the second");
        assert_eq!(shell.view_for(AGENT), view_before, "{case}: the peek view is as it was");
        assert_eq!(shell.documents_as_they_are(), documents_before, "{case}: the documents are as they were");
    }
}

/// The paths of no open document that an agent passes to Peek Definition.
const PATHS_OF_NO_OPEN_DOCUMENT: [(&str, Named); 10] = [
    ("a file outside the folders of the agent", Named::Vault),
    ("a file outside through the parent of the folder of the agent", Named::VaultThroughTheParentFolder),
    ("a file outside through a link in the folder of the agent", Named::VaultThroughALink),
    ("a file in the folder of the agent that is not open", Named::FileInside),
    ("a file that does not exist", Named::MissingFile),
    ("a folder", Named::Folder),
    ("an empty path", Named::Nothing),
    ("a file name without a folder", Named::BareFileName),
    ("a path with a NUL character", Named::PathWithANulCharacter),
    ("a path of 100,000 characters", Named::HugePath),
];

/// Covers PEEK-001, PEEK-002 and MCPOPTIONS-059: with `path`, Peek Definition acts on an open document's own text. A path that names no open document opens
/// no document for an agent, reads no file outside its folders, and leaves the documents as they are.
#[test]
fn peek_definition_when_an_agent_passes_a_path_of_no_open_document_should_open_no_document_and_read_no_file_outside_its_folders() {
    for (case, named) in PATHS_OF_NO_OPEN_DOCUMENT {
        // Arrange
        let shell = AgentShell::new().expect("the shell can be set up");
        let path = shell.path_of(named).expect("the file can be named");
        shell.define_in(&shell.vault());
        let documents_before = shell.documents_as_they_are();

        // Act
        let outcome = shell.run_for(AGENT, "edit.peek-definition", &[("path", &path.to_string_lossy())]);

        // Assert
        assert_eq!(shell.documents_as_they_are(), documents_before, "{case}: the documents are as they were, outcome: {outcome:?}");
        assert_eq!(shell.lines_given_away(), Vec::<&str>::new(), "{case}: nothing shows a line of a file outside, outcome: {outcome:?}");
    }
}

/// Covers PEEK-001: a command that is not enabled does nothing, also for an agent that passes arguments which the command does not have.
#[test]
fn peek_commands_when_an_agent_runs_them_without_a_peek_view_should_do_nothing() {
    let commands = ["editor.peek-previous", "editor.peek-next", "editor.peek-show", "editor.peek-promote", "editor.peek-close", "editor.peek-switch-focus"];
    for id in commands {
        // Arrange
        let shell = AgentShell::new().expect("the shell can be set up");
        shell.define_in(&shell.vault());
        let vault = shell.vault().to_string_lossy().into_owned();
        let (state_before, documents_before) = (shell.documents_for(AGENT), shell.documents_as_they_are());

        // Act
        let outcome = shell.run_for(AGENT, id, &[("index", "1"), ("path", &vault)]);

        // Assert
        assert_eq!(shell.documents_for(AGENT), state_before, "{id}: the state of the documents is as it was, outcome: {outcome:?}");
        assert_eq!(shell.documents_as_they_are(), documents_before, "{id}");
        assert_eq!(shell.lines_given_away(), Vec::<&str>::new(), "{id}: nothing shows a line of the file outside");
    }
}

/// Covers PEEK-016, PEEK-020, PEEK-023, PEEK-024 and PEEK-026: in a split editor the state names the pane of the view, and the view of an agent on a file
/// outside its folders shows no text in whichever pane it is, before and after the editor is split or made one pane again.
#[test]
fn peek_definition_when_an_agent_peeks_in_a_split_editor_should_name_the_pane_and_show_no_text_of_a_file_outside_its_folders() {
    /// The agent peeks at the definition of the name at the caret.
    const PEEK: Step = (AGENT, "edit.peek-definition", &[]);
    let cases: [(&str, &[Step], Value); 5] = [
        ("peeked in the lower pane", &[(AGENT, SPLIT, &[]), PEEK], json!("lower")),
        ("peeked in the upper pane", &[(AGENT, SPLIT, &[]), (AGENT, NEXT_PANE, &[]), PEEK], json!("upper")),
        ("split after peeking", &[PEEK, (AGENT, SPLIT, &[])], json!("lower")),
        ("split after peeking, and made one pane again", &[PEEK, (AGENT, SPLIT, &[]), (AGENT, REMOVE_SPLIT, &[])], Value::Null),
        ("made one pane from the other pane", &[(AGENT, SPLIT, &[]), PEEK, (AGENT, NEXT_PANE, &[]), (AGENT, REMOVE_SPLIT, &[])], Value::Null),
    ];
    for (case, steps, expected_pane) in cases {
        // Arrange
        let shell = AgentShell::new().expect("the shell can be set up");
        shell.define_in(&shell.vault());

        // Act
        for &(origin, id, pairs) in steps {
            shell.run_for(origin, id, pairs);
        }

        // Assert
        let view = shell.view_for(AGENT);
        assert_eq!(view.get("pane"), Some(&expected_pane), "{case}: PEEK-026: {view}");
        assert_eq!(status_of(&view), Some("failed"), "{case}: {view}");
        assert!(view["editor"].to_string().contains(OUTSIDE), "{case}: the editor inside says why: {view}");
        assert_eq!(shell.lines_given_away(), Vec::<&str>::new(), "{case}: nothing shows a line of the file");
    }
}
