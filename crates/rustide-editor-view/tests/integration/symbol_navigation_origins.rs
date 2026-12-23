//! Integration tests for whose limits hold when Go To Definition, Go To Base and Go To Implementation finish later than the command that asked
//! (specs/editor/go-to-definition.md: GODEF-001, GODEF-004, GODEF-005 and GODEF-014; specs/options/mcp-page.md: MCPOPTIONS-055 and MCPOPTIONS-059;
//! AGENTS.md rule 63): a request of an AI agent and one of a person that meet, an agent whose connection ends before the answer, a document that the
//! agent names by its path, and results that the one asked for and the other opens.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, VisualTestContext};
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_language::{DescriptionPart, SymbolLocation, SymbolLocations, SymbolRelation, fixtures::FakeLanguageService};
use rustide_user_interface::{AgentConnections, AgentFolders, CommandDispatcher, FolderPlace, SolutionService, StateRegistry, StatusMessage};
use rustide_workspace::{SolutionFile, SolutionLoad, SolutionLoadEvent};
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
const VAULT: &str = "// treasure-8846 map\nclass Vault8846 { }\n";

/// What a refused command and the status bar say of a file that agents may not use (MCPOPTIONS-059).
const OUTSIDE: &str = "outside the folders AI agents may use";

/// The commands that go to the first place of the answer, each with the relation it asks the language service for.
const GOING: [(&str, SymbolRelation); 2] = [("edit.go-to-definition", SymbolRelation::Definition), ("edit.go-to-base", SymbolRelation::Base)];

/// Where somebody is in the shell: the paths of the open documents, the path of the active one, and the selection in it.
type Whereabouts = (Vec<String>, Option<String>, (u64, u64));

/// A shell in which a person has `Use.cs` open with the caret in the name `Target`. The agent is connected and may use the folder of that file, which holds
/// `Target.cs` too. `Vault.cs` lies in a folder that the agent may not use.
struct MeetingShell {
    /// The shell.
    fixture: EditorFixture,
    /// The language service, which answers when the tests tell it.
    service: Arc<FakeLanguageService>,
    /// The path of `Use.cs`, as the state of the documents names it.
    use_path: String,
    /// The folder that the agent may use.
    folder: PathBuf,
    /// The folder that the agent may not use; removed when the shell is dropped.
    outside: TempDir,
}

impl MeetingShell {
    /// Creates the shell and its files, and connects the agent.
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
        fixture.context.update(|app| {
            AgentConnections::connect(app, CONNECTION);
            AgentFolders::give(app, CONNECTION, places);
        });
        Ok(Self { fixture, service, use_path, folder, outside })
    }

    /// Returns the path of `Vault.cs`, which the agent may not use.
    fn vault(&self) -> PathBuf {
        self.outside.path().join("Vault.cs")
    }

    /// Returns the path of `Target.cs`, which the agent may use.
    fn target(&self) -> PathBuf {
        self.folder.join("Target.cs")
    }

    /// Runs the command `id` with the arguments `pairs` for the agent, and lets everything that it started come to its end.
    fn run_for_the_agent(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |all, (name, value)| all.with(*name, *value));
        let run = |agent_app: &mut App| CommandDispatcher::run(CommandId::new(id), &arguments, agent_app);
        let outcome = self.fixture.context.update(|app| CommandDispatcher::run_for(app, AGENT, run));
        self.fixture.settle();
        outcome
    }

    /// Gives the request numbered `call` the answer that the name is declared on line 2 of the file `path`, and lets everything that follows happen.
    fn answer(&self, call: usize, path: &Path) {
        self.service.answer_symbol_locations_with(call, Ok(SymbolLocations { symbol: "Target".to_owned(), locations: vec![place(path, "")] }));
        self.fixture.settle();
    }

    /// Returns where the person and the agent are: the open documents, the active one and the selection in it.
    fn whereabouts(&self) -> Whereabouts {
        let documents = self.fixture.context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or(Value::Null);
        let all = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
        let paths = all.iter().filter_map(|document| document.get("path").and_then(Value::as_str).map(str::to_owned)).collect();
        (paths, self.fixture.active_path(), self.fixture.selection())
    }

    /// Returns the lines of `Vault.cs` that a state or the status bar holds, as the agent reads them.
    fn lines_of_the_vault_given_away(&self) -> Vec<&'static str> {
        let read = |agent_app: &mut App| {
            let states = StateRegistry::states(agent_app);
            let mut texts: Vec<String> = states.into_iter().filter_map(|(id, _)| StateRegistry::read(agent_app, id)).map(|state| state.to_string()).collect();
            texts.push(StatusMessage::text(agent_app).as_ref().to_owned());
            texts.join("\n")
        };
        let shown = self.fixture.context.update(|app| CommandDispatcher::run_for(app, AGENT, read));
        VAULT.lines().map(str::trim).filter(|line| shown.contains(line)).collect()
    }

    /// Returns the text of the status bar.
    fn status_text(&self) -> String {
        self.fixture.context.read(|app| StatusMessage::text(app).as_ref().to_owned())
    }

    /// Opens a solution without projects whose file lies in the folder of the documents, which every agent may use from then on (MCPOPTIONS-059).
    ///
    /// # Errors
    ///
    /// Returns why the solution could not be opened.
    fn open_solution(&self) -> Result<(), String> {
        let file = SolutionFile::parse(&self.folder.join("Meeting.slnx"), "<Solution />").map_err(|error| error.to_string())?;
        let solution = self.fixture.context.read(SolutionService::main).ok_or("the shell has no solution")?;
        let (sender, events) = async_channel::unbounded();
        let load = SolutionLoad::with_events(events);
        self.fixture.context.update(|app| solution.update(app, |service, service_context| service.open_load(load, service_context)));
        sender.try_send(SolutionLoadEvent::SolutionRead(file)).map_err(|error| error.to_string())?;
        sender.try_send(SolutionLoadEvent::Finished).map_err(|error| error.to_string())?;
        self.fixture.settle();
        Ok(())
    }

    /// Returns whether the Find Symbol Results window is shown, as its state says.
    fn is_showing_results(&self) -> bool {
        let state = self.fixture.context.read(|app| StateRegistry::read(app, "symbol-results.window")).unwrap_or(Value::Null);
        state.get("isShown") == Some(&Value::Bool(true))
    }
}

/// Returns the place of the name that line 2 of the file `path` declares, with `code` as its label.
fn place(path: &Path, code: &str) -> SymbolLocation {
    let code = vec![DescriptionPart { text: code.to_owned(), classification: None }];
    SymbolLocation { path: path.to_path_buf(), start_line: 2, start_column: 7, end_line: 2, end_column: 13, code }
}

/// Presses and releases the left mouse button in the middle of the row of the results that is drawn under the name `row`, as the click numbered
/// `click_count` of a row of clicks.
///
/// # Panics
///
/// Panics when the row is not drawn, which makes the test fail.
#[expect(clippy::expect_used, reason = "a row that is not drawn must fail the test that clicks it")]
fn click_row(window: &mut VisualTestContext, row: &'static str, click_count: usize) {
    let drawn = window.debug_bounds(row).expect("the row is drawn");
    let (position, modifiers) = (drawn.center(), Modifiers::none());
    window.simulate_event(MouseDownEvent { button: MouseButton::Left, position, modifiers, click_count, first_mouse: false });
    window.simulate_event(MouseUpEvent { button: MouseButton::Left, position, modifiers, click_count });
    window.run_until_parked();
}

/// Covers GODEF-005, MCPOPTIONS-055 and MCPOPTIONS-059: a person who asks while the request of an agent is under way takes its place, and is taken to the
/// place of the answer wherever its file lies; the limits of the agent do not pass to the person.
#[test]
fn symbol_navigation_when_a_person_asks_while_the_request_of_an_agent_is_under_way_should_take_the_person_out_of_the_folders_of_the_agent() {
    for (command, _) in GOING {
        // Arrange
        let shell = MeetingShell::new().expect("the shell can be set up");
        let vault = shell.vault();
        shell.service.hold_symbol_locations();
        shell.run_for_the_agent(command, &[]);

        // Act
        let outcome = shell.fixture.run(command, &[]);
        shell.answer(1, &vault);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{command}");
        assert!(shell.service.is_symbol_locations_cancelled(0), "{command}: the request of the person takes the place of the one of the agent");
        assert_eq!(shell.fixture.active_path(), Some(vault.to_string_lossy().into_owned()), "{command}: {}", shell.status_text());
        assert_eq!(shell.fixture.text(), VAULT, "{command}");
    }
}

/// Covers GODEF-005, MCPOPTIONS-055 and MCPOPTIONS-059: an agent that asks while the request of a person is under way takes its place and has no more
/// rights for it: the answer that still comes to the request of the person moves nothing, and the answer to its own opens no file outside its folders.
#[test]
fn symbol_navigation_when_an_agent_asks_while_the_request_of_a_person_is_under_way_should_keep_the_agent_in_its_folders() {
    for (command, _) in GOING {
        // Arrange
        let shell = MeetingShell::new().expect("the shell can be set up");
        let vault = shell.vault();
        shell.service.hold_symbol_locations();
        shell.fixture.run(command, &[]);
        let before = shell.whereabouts();

        // Act
        let outcome = shell.run_for_the_agent(command, &[]);
        shell.answer(0, &vault);
        let after_the_late_answer = shell.whereabouts();
        shell.answer(1, &vault);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{command}");
        assert!(shell.service.is_symbol_locations_cancelled(0), "{command}: the request of the agent takes the place of the one of the person");
        assert_eq!(after_the_late_answer, before, "{command}: an answer to the request that was replaced moves nothing");
        assert_eq!(shell.whereabouts(), before, "{command}: nothing opens and nothing moves for the agent");
        assert_eq!(shell.lines_of_the_vault_given_away(), Vec::<&str>::new(), "{command}: nothing shows a line of the file");
        assert!(shell.status_text().contains(OUTSIDE), "{command}: the status bar says why: {}", shell.status_text());
    }
}

/// Covers GODEF-005 and MCPOPTIONS-059: the folders of an agent belong to its connection, so an answer that comes after the connection has ended opens
/// no file for it: neither one outside the folders that it had, nor one in the folder that it was given while it was connected.
#[test]
fn symbol_navigation_when_the_connection_of_the_agent_ends_before_the_answer_should_open_no_file() {
    for (command, _) in GOING {
        for is_outside in [true, false] {
            // Arrange
            let shell = MeetingShell::new().expect("the shell can be set up");
            let path = if is_outside { shell.vault() } else { shell.target() };
            shell.service.hold_symbol_locations();
            shell.run_for_the_agent(command, &[]);
            let before = shell.whereabouts();

            // Act
            shell.fixture.context.update(|app| AgentConnections::end(app, CONNECTION));
            shell.answer(0, &path);

            // Assert
            assert_eq!(shell.whereabouts(), before, "{command}, outside {is_outside}: nothing opens and nothing moves");
            assert_eq!(shell.lines_of_the_vault_given_away(), Vec::<&str>::new(), "{command}, outside {is_outside}: nothing shows a line of the file");
        }
    }
}

/// Covers the edge case of GODEF-005 for an agent whose connection has ended: the answer that comes after the connection has ended is dropped, also when
/// its place lies in the folder of the open solution, which the agent could still be taken to: nothing opens, nothing moves, no results are shown and
/// the status bar says nothing of it.
#[test]
fn symbol_navigation_when_the_connection_of_the_agent_ends_before_an_answer_in_the_folder_of_the_solution_should_drop_the_answer() {
    for command in ["edit.go-to-definition", "edit.go-to-base", "edit.go-to-implementation"] {
        // Arrange
        let shell = MeetingShell::new().expect("the shell can be set up");
        shell.open_solution().expect("the solution opens");
        let target = shell.target();
        shell.service.hold_symbol_locations();
        let asked = shell.run_for_the_agent(command, &[]);
        let before = (shell.whereabouts(), shell.is_showing_results(), shell.status_text());

        // Act
        shell.fixture.context.update(|app| AgentConnections::end(app, CONNECTION));
        shell.answer(0, &target);
        let after = (shell.whereabouts(), shell.is_showing_results(), shell.status_text());
        let opened_anew = shell.run_for_the_agent("file.open-file", &[("path", &target.to_string_lossy())]);

        // Assert
        assert_eq!(asked, CommandOutcome::Completed, "{command}");
        assert_eq!(opened_anew, CommandOutcome::Completed, "{command}: the folder of the solution is one that an agent is taken into");
        assert_eq!(after, before, "{command}: nothing opens, nothing moves, no results are shown and the status bar says nothing");
    }
}

/// Covers GODEF-001, MCPOPTIONS-055 and MCPOPTIONS-059: an agent that names the document to act on by its path, while another document is the active
/// one, is asked for at the caret of the named document and is kept in its folders like one that acts on the active document.
#[test]
fn symbol_navigation_when_an_agent_names_the_document_by_its_path_should_ask_in_that_document_and_keep_the_agent_in_its_folders() {
    for (command, relation) in GOING {
        // Arrange
        let shell = MeetingShell::new().expect("the shell can be set up");
        shell.fixture.open("Other.cs", "class Other;\n").expect("the file opens");
        shell.service.set_symbol_locations(relation, vec![place(&shell.vault(), "")]);
        let before = shell.whereabouts();

        // Act
        let outcome = shell.run_for_the_agent(command, &[("path", &shell.use_path)]);

        // Assert
        let asked: Vec<(String, usize, SymbolRelation)> =
            shell.service.symbol_location_calls().into_iter().map(|(_, text, position, asked)| (text.to_text(), position.get(), asked)).collect();
        assert_eq!(outcome, CommandOutcome::Completed, "{command}");
        assert_eq!(asked, [(USE.to_owned(), 12, relation)], "{command}: the request is made in the named document, at its caret");
        assert_eq!(shell.whereabouts(), before, "{command}: nothing opens and nothing moves");
        assert_eq!(shell.lines_of_the_vault_given_away(), Vec::<&str>::new(), "{command}: nothing shows a line of the file");
        assert!(shell.status_text().contains(OUTSIDE), "{command}: the status bar says why: {}", shell.status_text());
    }
}

/// Covers GODEF-004, GODEF-014 and MCPOPTIONS-059: an agent that ran Go To Implementation itself opens a place of its results inside its folders, and
/// a place outside of them neither by its row nor as the selected place; the command fails with the reason and moves nothing.
#[test]
fn symbol_results_open_when_an_agent_opens_a_place_of_its_own_results_should_open_only_a_place_in_its_folders() {
    // Arrange
    let shell = MeetingShell::new().expect("the shell can be set up");
    let (target, vault) = (shell.target(), shell.vault());
    shell.service.set_symbol_name("Target");
    shell.service.set_symbol_locations(SymbolRelation::Implementation, vec![place(&target, "class Target"), place(&vault, "class Hidden")]);
    let shown = shell.run_for_the_agent("edit.go-to-implementation", &[]);
    let selected = shell.run_for_the_agent("symbol-results.select", &[("row", "1")]);
    let before = shell.whereabouts();

    // Act
    let by_selection = shell.run_for_the_agent("symbol-results.open", &[]);
    let by_row = shell.run_for_the_agent("symbol-results.open", &[("row", "1")]);
    let after_the_place_outside = shell.whereabouts();
    let inside = shell.run_for_the_agent("symbol-results.open", &[("row", "0")]);

    // Assert
    assert_eq!((shown, selected), (CommandOutcome::Completed, CommandOutcome::Completed));
    for (way, outcome) in [("as the selected place", by_selection), ("by its row", by_row)] {
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains(OUTSIDE)), "{way}: {outcome:?}");
    }
    assert_eq!(after_the_place_outside, before, "nothing opens and nothing moves");
    assert_eq!(shell.lines_of_the_vault_given_away(), Vec::<&str>::new(), "nothing shows a line of the file");
    assert_eq!(inside, CommandOutcome::Completed);
    assert_eq!((shell.fixture.active_path(), shell.fixture.text()), (Some(target.to_string_lossy().into_owned()), TARGET.to_owned()));
}

/// Covers GODEF-004 and MCPOPTIONS-059: a person who opens a place of results that an agent asked for, with Enter or with a double click, is taken
/// there wherever its file lies; the limits of the agent do not stay with the results.
#[test]
fn simulate_keystrokes_when_a_person_opens_a_place_of_results_that_an_agent_asked_for_should_open_it_out_of_the_folders_of_the_agent() {
    for way in ["Enter", "a double click"] {
        // Arrange
        let mut shell = MeetingShell::new().expect("the shell can be set up");
        let vault = shell.vault();
        shell.service.set_symbol_name("Hidden");
        shell.service.set_symbol_locations(SymbolRelation::Implementation, vec![place(&vault, "class Hidden"), place(&vault, "class Hidden")]);
        shell.run_for_the_agent("edit.go-to-implementation", &[]);
        let mut window = shell.fixture.open_dock_window();

        // Act
        click_row(&mut window, "symbol-results-row-1", 1);
        if way == "Enter" {
            window.simulate_keystrokes("enter");
        } else {
            click_row(&mut window, "symbol-results-row-1", 2);
        }
        window.run_until_parked();
        shell.fixture.settle();

        // Assert
        assert_eq!(shell.fixture.active_path(), Some(vault.to_string_lossy().into_owned()), "{way}: {}", shell.status_text());
        assert_eq!(shell.fixture.text(), VAULT, "{way}");
    }
}
