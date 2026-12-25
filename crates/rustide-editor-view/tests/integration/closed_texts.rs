//! Integration tests for what an agent is told of the text of a file in a folder that is closed to agents while the user has it on the screen
//! (MCPOPTIONS-054): as a document, in a peek view and among the places of a symbol.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, ClipboardItem};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_language::{
    DescriptionPart, LanguageServiceError, ReferenceSearchStep, SymbolLocation, SymbolLocations, SymbolRelation, fixtures::FakeLanguageService,
};
use rustide_user_interface::{CommandDispatcher, StateRegistry};
use serde_json::Value;
use tempfile::TempDir;

use crate::editor_fixture::EditorFixture;

/// The agent of these tests.
const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// Looks for the uses of the symbol at the caret.
const FIND_REFERENCES: &str = "edit.find-all-references";

/// Looks for the implementations of the symbol at the caret.
const GO_TO_IMPLEMENTATION: &str = "edit.go-to-implementation";

/// The text of the closed file. Its word is nowhere else.
const CLOSED_TEXT: &str = "// garden-4417\nclass Garden { }\n";

/// The word in [`CLOSED_TEXT`] that nothing else says.
const CLOSED_WORD: &str = "garden-4417";

/// The text of an ordinary document: a use of `Garden` at byte 12.
const USE: &str = "class Use { Garden garden; }\n";

/// A shell with a file in the folder of Rustide's settings, which is closed to agents.
struct ClosedTexts {
    /// The shell.
    fixture: EditorFixture,
    /// The language service, which names the places that a test tells it.
    service: Arc<FakeLanguageService>,
    /// The path of the closed file.
    closed: PathBuf,
    /// The folder of Rustide's settings.
    _settings_folder: TempDir,
}

impl ClosedTexts {
    /// Creates the shell and the file, with nothing open.
    ///
    /// # Errors
    ///
    /// Returns why the shell or the file could not be set up.
    fn new() -> Result<Self, String> {
        let settings_folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        let closed = settings_folder.path().join("Garden.cs");
        fs::write(&closed, CLOSED_TEXT).map_err(|error| error.to_string())?;
        let fixture = EditorFixture::with_settings_folder(Some(settings_folder.path()))?;
        let service = Arc::new(FakeLanguageService::default());
        fixture.classify_csharp_semantically_with(&service);
        Ok(Self { fixture, service, closed, _settings_folder: settings_folder })
    }

    /// Opens the closed file as a document, as the user does, and types a line into it.
    fn open_closed_file(&self) {
        self.fixture.run("file.open-file", &[("path", &self.closed.to_string_lossy())]);
        self.fixture.run("editor.insert-text", &[("text", "// garden-4417 too\n")]);
        self.fixture.settle();
    }

    /// Runs the command `id` for `origin`, without arguments, and lets what it started come to its end.
    fn run_for(&self, origin: CommandOrigin, id: &'static str) -> CommandOutcome {
        let run = |origin_app: &mut App| CommandDispatcher::run(CommandId::new(id), &CommandArguments::default(), origin_app);
        let outcome = self.fixture.context.update(|app| CommandDispatcher::run_for(app, origin, run));
        self.fixture.settle();
        outcome
    }

    /// Returns the value of the state `state` as `origin` reads it.
    fn state_for(&self, origin: CommandOrigin, state: &str) -> Value {
        self.fixture.context.update(|app| CommandDispatcher::run_for(app, origin, |reader_app| StateRegistry::read(reader_app, state))).unwrap_or_default()
    }

    /// Returns the names of the states in which `origin` reads [`CLOSED_WORD`].
    fn states_with_the_text(&self, origin: CommandOrigin) -> Vec<&'static str> {
        let names: Vec<&'static str> = self.fixture.context.read(|app| StateRegistry::states(app).into_iter().map(|(id, _)| id).collect());
        names.into_iter().filter(|name| self.state_for(origin, name).to_string().contains(CLOSED_WORD)).collect()
    }
}

/// Returns the place of the name in line 2 of the closed file at `path`, whose code says [`CLOSED_WORD`].
fn place_in(path: &Path) -> SymbolLocation {
    let code = vec![DescriptionPart { text: CLOSED_WORD.to_owned(), classification: None }];
    SymbolLocation { path: path.to_path_buf(), start_line: 2, start_column: 7, end_line: 2, end_column: 13, code }
}

/// Covers MCPOPTIONS-054: an agent sees that the document is open, with its path and that the rest is withheld, and no state has its text. The user reads it.
#[test]
fn states_when_the_user_has_a_closed_file_open_should_keep_its_text_from_an_agent() {
    // Arrange
    let shell = ClosedTexts::new().expect("the shell can be set up");

    // Act
    shell.open_closed_file();

    // Assert
    assert_eq!(shell.states_with_the_text(AGENT), Vec::<&str>::new());
    assert!(shell.states_with_the_text(CommandOrigin::User).contains(&"shell.documents"));
    let documents = shell.state_for(AGENT, "shell.documents");
    let state = documents.pointer("/documents/0/state").and_then(Value::as_object).expect("the document is told");
    let names: Vec<&str> = state.keys().map(String::as_str).collect();
    assert_eq!(names, ["path", "withheld"]);
    assert_eq!(state["path"], shell.closed.to_string_lossy().as_ref());
}

/// Covers MCPOPTIONS-054 for the navigation history and the steps: the document is named, without its line and the character in it, and the steps are withheld.
#[test]
fn states_when_the_user_worked_in_a_closed_file_should_withhold_its_line_and_its_steps_from_an_agent() {
    // Arrange
    let shell = ClosedTexts::new().expect("the shell can be set up");

    // Act
    shell.open_closed_file();

    // Assert
    let [for_the_agent, for_the_user] = [AGENT, CommandOrigin::User].map(|origin| {
        let (history, steps) = (shell.state_for(origin, "shell.navigation-history"), shell.state_for(origin, "shell.undo-steps"));
        let row = history.pointer("/rows/0").cloned().unwrap_or_default();
        let is_withheld = |value: &Value| value.get("withheld").is_some_and(Value::is_string);
        assert_eq!(row["path"], shell.closed.to_string_lossy().as_ref(), "{origin:?}");
        (is_withheld(&row), row["character"].is_null(), is_withheld(&steps), steps.get("steps").is_some())
    });
    assert_eq!(for_the_agent, (true, true, true, false));
    assert_eq!(for_the_user, (false, false, false, true));
}

/// Covers MCPOPTIONS-054: an agent cannot take the text of a closed document along by copying it, whoever selected it. The user can.
#[test]
fn copy_when_the_document_is_closed_should_refuse_an_agent_and_leave_the_clipboard() {
    // Arrange
    let shell = ClosedTexts::new().expect("the shell can be set up");
    shell.open_closed_file();
    shell.fixture.run("edit.select-all", &[]);
    shell.fixture.context.update(|app| app.write_to_clipboard(ClipboardItem::new_string("before".to_owned())));
    let clipboard = || shell.fixture.context.read(|app| app.read_from_clipboard().and_then(|item| item.text())).unwrap_or_default();

    // Act
    let refused = shell.run_for(AGENT, "edit.copy");
    let after_the_agent = clipboard();
    let copied = shell.run_for(CommandOrigin::User, "edit.copy");

    // Assert
    assert!(matches!(&refused, CommandOutcome::Failed { message } if message.starts_with("This did not run.")), "{refused:?}");
    assert_eq!(after_the_agent, "before");
    assert_eq!(copied, CommandOutcome::Completed);
    assert!(clipboard().contains(CLOSED_WORD));
}

/// Covers PEEK-016 with MCPOPTIONS-054: a peek view of the user on a closed file tells an agent only the path and that the rest is withheld.
#[test]
fn peek_definition_when_the_user_peeks_at_a_closed_file_should_keep_its_text_from_an_agent() {
    // Arrange
    let shell = ClosedTexts::new().expect("the shell can be set up");
    shell.fixture.open("Use.cs", USE).expect("the file can be written");
    shell.fixture.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    shell.service.set_symbol_locations(SymbolRelation::Definition, vec![place_in(&shell.closed)]);

    // Act
    let outcome = shell.run_for(CommandOrigin::User, "edit.peek-definition");

    // Assert
    let inside = |origin| shell.state_for(origin, "shell.documents").pointer("/documents/0/state/peekDefinition/editor").cloned().unwrap_or_default();
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shell.states_with_the_text(AGENT), Vec::<&str>::new());
    assert!(inside(AGENT).get("withheld").is_some_and(Value::is_string), "{}", inside(AGENT));
    assert!(inside(CommandOrigin::User).to_string().contains(CLOSED_WORD), "{}", inside(CommandOrigin::User));
}

/// Covers MCPOPTIONS-054 for the places of a symbol: a place in a closed file is listed for an agent without its code, and a place elsewhere with it.
#[test]
fn symbol_results_when_a_place_is_in_a_closed_file_should_keep_its_code_from_an_agent() {
    // Arrange
    let shell = ClosedTexts::new().expect("the shell can be set up");
    let open = shell.fixture.open("Use.cs", USE).expect("the file can be written");
    shell.fixture.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    let ordinary = SymbolLocation { code: vec![DescriptionPart { text: "class Use".to_owned(), classification: None }], ..place_in(&open) };
    shell.service.set_symbol_locations(SymbolRelation::Implementation, vec![place_in(&shell.closed), ordinary]);

    // Act
    shell.run_for(CommandOrigin::User, "edit.go-to-implementation");

    // Assert
    let places = |origin| {
        let state = shell.state_for(origin, "symbol-results.window");
        let mut told: Vec<(bool, bool, bool)> = state["locations"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|place| (place["code"].is_string(), place["codeParts"].is_array(), place.get("withheld").is_some()))
            .collect();
        told.sort_unstable();
        told
    };
    assert_eq!(shell.states_with_the_text(AGENT), Vec::<&str>::new());
    assert_eq!(places(AGENT), [(false, false, true), (true, true, false)]);
    assert_eq!(places(CommandOrigin::User), [(true, true, false); 2]);
}

/// Covers MCPOPTIONS-054 with GODEF-014 and FINDREF-022: when the user asked for the uses or the implementations of a symbol in a closed file, no state tells
/// an agent its name: the titles are those of the window, and the name and the message say that it is withheld. Asked for elsewhere it is told.
#[test]
fn symbol_results_when_asked_for_in_a_closed_file_should_keep_the_name_of_the_symbol_from_an_agent() {
    for (command, is_closed) in [(FIND_REFERENCES, true), (GO_TO_IMPLEMENTATION, true), (FIND_REFERENCES, false), (GO_TO_IMPLEMENTATION, false)] {
        // Arrange
        let shell = ClosedTexts::new().expect("the shell can be set up");
        let ordinary = shell.fixture.open("Use.cs", USE).expect("the file can be written");
        if is_closed {
            shell.open_closed_file();
        }
        let place = SymbolLocation { code: Vec::new(), ..place_in(&ordinary) };
        shell.service.set_symbol_name(CLOSED_WORD);
        shell.service.set_symbol_locations(SymbolRelation::Implementation, vec![place.clone(), SymbolLocation { start_line: 1, ..place }]);
        shell.service.find_references_in(vec![Ok(ReferenceSearchStep::Finished { symbol: CLOSED_WORD.to_owned(), has_more: false })]);

        // Act
        shell.run_for(CommandOrigin::User, command);

        // Assert
        let [told, seen] = [AGENT, CommandOrigin::User].map(|origin| shell.state_for(origin, "symbol-results.window"));
        assert_eq!(seen["symbol"], CLOSED_WORD, "{command}, closed: {is_closed}");
        assert_eq!(shell.states_with_the_text(AGENT).is_empty(), is_closed, "{command}: {:?}", shell.states_with_the_text(AGENT));
        let is_registered_name = |field: &str| told[field] == "Find Symbol Results";
        assert_eq!((is_registered_name("title"), is_registered_name("tabTitle")), (is_closed, is_closed), "{command}: {told}");
        let is_withheld = |field: &str| told[field].as_str().is_some_and(|words| words.contains("closed to AI agents"));
        assert_eq!((is_withheld("symbol"), is_withheld("message")), (is_closed, is_closed && command == FIND_REFERENCES), "{command}: {told}");
        assert_eq!(told["locationCount"], seen["locationCount"]);
    }
}

/// Covers MCPOPTIONS-054 with FINDREF-022: a search that the user asked for in a closed file fails, and the reason names the symbol and the file. No state
/// tells an agent the name or the path in what it says of the failure, neither the window nor the status bar, but that the search failed. The user reads the
/// reason. Asked for elsewhere, the agent reads it too.
#[test]
fn find_all_references_when_a_search_in_a_closed_file_fails_should_keep_the_reason_from_an_agent() {
    for is_closed in [true, false] {
        // Arrange
        let shell = ClosedTexts::new().expect("the shell can be set up");
        shell.fixture.open("Use.cs", USE).expect("the file can be written");
        if is_closed {
            shell.fixture.run("file.open-file", &[("path", &shell.closed.to_string_lossy())]);
        }
        shell.service.set_symbol_name(CLOSED_WORD);
        let message = format!("the symbol {CLOSED_WORD} of {} is not guarded", shell.closed.display());
        shell.service.find_references_in(vec![Err(LanguageServiceError::Failed { message: message.clone() })]);

        // Act
        shell.run_for(CommandOrigin::User, FIND_REFERENCES);

        // Assert
        let [told, seen] = [AGENT, CommandOrigin::User].map(|origin| shell.state_for(origin, "symbol-results.window"));
        let closed_path = Value::from(shell.closed.to_string_lossy().as_ref()).to_string();
        let states_with_the_path: Vec<&str> = ["symbol-results.window", "shell.status-bar"]
            .into_iter()
            .filter(|state| shell.state_for(AGENT, state).to_string().contains(closed_path.trim_matches('"')))
            .collect();
        assert_eq!(seen["problem"], format!("Finding references failed: {message}"), "closed: {is_closed}");
        assert_eq!(shell.states_with_the_text(AGENT).is_empty(), is_closed, "closed: {is_closed}: {:?}", shell.states_with_the_text(AGENT));
        assert_eq!(states_with_the_path.is_empty(), is_closed, "closed: {is_closed}: {states_with_the_path:?}");
        assert!(told["problem"].is_string(), "closed: {is_closed}: the agent is told that the search failed: {told}");
    }
}

/// Covers MCPOPTIONS-054 with GODEF-005 and PEEK-015: the user asks in a closed file where a symbol leads, and the status bar says that it failed or that there
/// is no such place, which can name the symbol. An agent reads the message before it. Asked elsewhere, the agent reads it too.
#[test]
fn symbol_questions_when_asked_in_a_closed_file_should_keep_from_an_agent_what_came_of_them() {
    let failed = || Err(LanguageServiceError::Failed { message: format!("{CLOSED_WORD} is not compiled") });
    let not_in_source = || Ok(SymbolLocations { symbol: CLOSED_WORD.to_owned(), locations: Vec::new() });
    let cases = [
        (GO_TO_IMPLEMENTATION, failed(), "Go To Implementation failed"),
        ("edit.go-to-definition", failed(), "Go To Definition failed"),
        ("edit.go-to-definition", not_in_source(), "No definition found"),
        ("edit.peek-definition", failed(), "Peek Definition failed"),
        ("edit.peek-definition", not_in_source(), "is not in source"),
    ];
    for (command, answer, expected) in cases {
        for is_closed in [true, false] {
            // Arrange
            let shell = ClosedTexts::new().expect("the shell can be set up");
            shell.fixture.open("Use.cs", USE).expect("the file can be written");
            if is_closed {
                shell.fixture.run("file.open-file", &[("path", &shell.closed.to_string_lossy())]);
            }
            shell.service.hold_symbol_locations();
            shell.run_for(CommandOrigin::User, command);

            // Act
            shell.service.answer_symbol_locations_with(0, answer.clone());
            shell.fixture.settle();

            // Assert
            let [told, seen] = [AGENT, CommandOrigin::User].map(|origin| shell.state_for(origin, "shell.status-bar").to_string());
            assert!(seen.contains(expected), "{command}, closed: {is_closed}: {seen}");
            assert_eq!(told.contains(expected), !is_closed, "{command}, closed: {is_closed}: {told}");
            assert!(!is_closed || shell.states_with_the_text(AGENT).is_empty(), "{command}: {:?}", shell.states_with_the_text(AGENT));
        }
    }
}

/// Covers MCPOPTIONS-054 for copying a place of a symbol that is in a closed file: an agent is refused and the clipboard stays, and the user copies it.
#[test]
fn copy_when_the_selected_place_is_in_a_closed_file_should_refuse_an_agent_and_leave_the_clipboard() {
    // Arrange
    let shell = ClosedTexts::new().expect("the shell can be set up");
    shell.fixture.open("Use.cs", USE).expect("the file can be written");
    shell.fixture.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    shell
        .service
        .set_symbol_locations(SymbolRelation::Implementation, vec![place_in(&shell.closed), SymbolLocation { start_line: 1, ..place_in(&shell.closed) }]);
    shell.run_for(CommandOrigin::User, "edit.go-to-implementation");
    shell.fixture.run("symbol-results.select", &[("row", "0")]);
    shell.fixture.context.update(|app| app.write_to_clipboard(ClipboardItem::new_string("before".to_owned())));
    let clipboard = || shell.fixture.context.read(|app| app.read_from_clipboard().and_then(|item| item.text())).unwrap_or_default();

    // Act
    let refused = shell.run_for(AGENT, "symbol-results.copy");
    let after_the_agent = clipboard();
    let copied = shell.run_for(CommandOrigin::User, "symbol-results.copy");

    // Assert
    assert!(matches!(refused, CommandOutcome::Failed { .. }), "{refused:?}");
    assert_eq!((after_the_agent.as_str(), copied), ("before", CommandOutcome::Completed));
    assert!(clipboard().contains(CLOSED_WORD));
}
