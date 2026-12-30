//! Hostile-input tests for the list of references that a reference hint opens (specs/editor/reference-hints.md, REFHINT-052, REFHINT-056, REFHINT-061 and
//! REFHINT-062): places that are closed to an agent, and an agent that uses the list while a person types.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::App;
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_language::{
    CompletionItemKind, DescriptionPart, FoundReferences, ReferenceCount, ReferenceDefinition, ReferenceKind, ReferencePlace, ReferenceSearchStep,
    fixtures::FakeLanguageService,
};
use rustide_text::ByteOffset;
use rustide_user_interface::{AgentFolders, CommandDispatcher, FolderPlace, StateRegistry};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    reference_hints::count_in,
    text_surface_shell::{SurfaceShell, surface_of},
};

/// The file with the hints; `Fill` on line 3 is used.
const SHELF: &str = "class Shelf\n{\n    void Fill();\n}\n";

/// The state of the open list.
const LIST: &str = "reference-list";

/// The agent.
const AGENT: AgentConnectionId = AgentConnectionId::new(7);

/// A word in every name, path and code that the agent must not learn.
const TELLING: &str = "Vault";

/// The main window with the file with the hints, and an agent that may use the folder of this file.
struct Limits {
    /// The window.
    shell: SurfaceShell,
    /// The language service.
    service: Arc<FakeLanguageService>,
    /// The file with a use that the agent may read.
    open_file: PathBuf,
    /// The folder with the files that it may not.
    outside: TempDir,
}

impl Limits {
    /// Creates the window.
    ///
    /// # Errors
    ///
    /// Returns why the window or a file could not be made.
    fn new() -> Result<Self, String> {
        let mut shell = SurfaceShell::new("Start.txt", "nothing\n")?;
        let service = count_in(&shell.fixture);
        service.count_name("Fill", ReferenceCount { count: 4, has_more: false });
        service.find_references_in(Vec::new());
        let open_file = shell.fixture.file("Uses.cs", "Fill();\n")?;
        let outside = tempfile::tempdir().map_err(|error| error.to_string())?;
        for name in ["Vault.cs", "VaultToo.cs"] {
            fs::write(outside.path().join(name), "Fill(); // Vault\nFill();\n").map_err(|error| error.to_string())?;
        }
        shell.fixture.open("Shelf.cs", SHELF)?;
        shell.fixture.wait_for_semantic_classifications();
        shell.surface = surface_of(&shell.fixture)?;
        shell.draw();
        let folder = open_file.with_file_name("");
        shell.fixture.context.update(|app| AgentFolders::give(app, AGENT, vec![FolderPlace::new(&folder).follow()]));
        Ok(Self { shell, service, open_file, outside })
    }

    /// Does `work` for `origin` and draws what came of it.
    fn work_for<R>(&mut self, origin: CommandOrigin, work: impl FnOnce(&mut App) -> R) -> R {
        let result = self.shell.fixture.context.update(|app| CommandDispatcher::run_for(app, origin, work));
        self.shell.draw();
        result
    }

    /// Runs the command `id` as the agent.
    fn run_as_the_agent(&mut self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        self.work_for(CommandOrigin::Agent(Some(AGENT)), |app| CommandDispatcher::run(CommandId::new(id), &arguments, app))
    }

    /// Returns the state `id` as the agent reads it, after what has to be looked up for that.
    fn state_for_the_agent(&mut self, id: &str) -> Value {
        self.work_for(CommandOrigin::Agent(Some(AGENT)), |app| StateRegistry::prepare(app, id).detach());
        self.shell.fixture.context.run_until_parked();
        self.work_for(CommandOrigin::Agent(Some(AGENT)), |app| StateRegistry::read(app, id)).unwrap_or_default()
    }

    /// Returns the state `id` as a person sees it.
    fn state(&self, id: &str) -> Value {
        self.shell.fixture.context.read(|app| StateRegistry::read(app, id)).unwrap_or_default()
    }

    /// Opens the list as a person, for `Fill`.
    fn open_as_a_person(&mut self) {
        assert_eq!(self.shell.fixture.run("editor.show-references", &[("line", "3")]), CommandOutcome::Completed);
        self.shell.draw();
    }

    /// Tells the search with the number `call` the places outside, and between them the one inside if `has_open` says so, and ends it.
    fn find(&mut self, call: usize, has_open: bool) {
        let [first, second] = ["Vault.cs", "VaultToo.cs"].map(|name| self.outside.path().join(name));
        let mut places = vec![place(&first, 1, "Fill(); // Vault"), place(&second, 1, "Fill(); // Vault"), place(&second, 2, "Fill();")];
        if has_open {
            places.insert(1, place(&self.open_file, 1, "Fill();"));
        }
        let code = vec![DescriptionPart { text: "void Shelf.Fill()".to_owned(), classification: None }];
        let definition = ReferenceDefinition { number: 0, code, kind: CompletionItemKind::Method, declaration: None };
        self.service.tell_references(call, Ok(ReferenceSearchStep::Found(FoundReferences { definitions: vec![definition], places })));
        self.service.tell_references(call, Ok(ReferenceSearchStep::Finished { symbol: "Fill".to_owned(), has_more: false }));
        self.shell.draw();
    }
}

/// Returns a use of `Fill` at the start of the line `line` of `path`, whose text is `code`.
fn place(path: &Path, line: u32, code: &str) -> ReferencePlace {
    ReferencePlace {
        definition: 0,
        project: Arc::from("Orchard.App"),
        path: Arc::from(path),
        start_line: line,
        start_column: 1,
        end_line: line,
        end_column: 5,
        kind: ReferenceKind::Other,
        code: vec![DescriptionPart { text: code.to_owned(), classification: None }],
        name_in_code: ByteOffset::new(0)..ByteOffset::new(4),
    }
}

/// Returns the length of the list `field` of `state`.
fn length_of(state: &Value, field: &str) -> Option<usize> {
    state.get(field).and_then(Value::as_array).map(Vec::len)
}

/// Covers REFHINT-062: of the list that a person has open, an agent is told only of the places in files that it may read, and every number counts only these,
/// also when there are none.
#[test]
fn state_when_places_are_closed_to_an_agent_should_leave_them_out_of_every_number() {
    for (has_open, expected) in [(true, 1), (false, 0)] {
        // Arrange
        let mut limits = Limits::new().expect("the window opens");
        limits.open_as_a_person();
        limits.find(0, has_open);

        // Act
        let told = limits.state_for_the_agent(LIST);

        // Assert
        assert_eq!(limits.state(LIST).get("locationCount"), Some(&json!(expected + 3)), "a person is told all");
        assert_eq!(told.get("locationCount"), Some(&json!(expected)), "{told}");
        assert_eq!((length_of(&told, "groups"), length_of(&told, "locations")), (Some(expected), Some(expected)), "{told}");
        assert!(told.get("groups").and_then(Value::as_array).is_some_and(|groups| groups.iter().all(|group| group.get("count") == Some(&json!(1)))), "{told}");
        assert!(!told.to_string().contains(TELLING), "{told}");
    }
}

/// Covers REFHINT-061 and REFHINT-062: no command takes an agent to a place that is closed to it, or acts on the group of one, and none says that it is there.
#[test]
fn commands_when_an_agent_names_what_is_closed_to_it_should_be_refused() {
    // Arrange
    let mut limits = Limits::new().expect("the window opens");
    limits.open_as_a_person();
    limits.find(0, true);
    let closed_file = limits.outside.path().join("Vault.cs").to_string_lossy().into_owned();
    let (before, active) = (limits.state(LIST), limits.shell.fixture.active_path());
    let rows = ["1", "2", "3", "4", "-1", "99999999999999999999", "Vault"];
    let of_rows = rows.iter().flat_map(|row| [("symbol-results.open", ("row", *row)), ("symbol-results.select", ("row", *row))]);
    let of_groups = [("symbol-results.toggle-group", ("project", closed_file.as_str())), ("symbol-results.select", ("project", closed_file.as_str()))];

    for (command, argument) in of_rows.chain(of_groups) {
        // Act
        let outcome = limits.run_as_the_agent(command, &[argument]);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { .. }), "{command} {argument:?}: {outcome:?}");
        assert_eq!(limits.state(LIST), before, "{command} {argument:?}");
        assert_eq!(limits.shell.fixture.active_path(), active, "{command} {argument:?}");
    }
}

/// Covers REFHINT-061 and REFHINT-062: the steps to the next and the previous location pass by the places that are closed to an agent.
#[test]
fn next_location_when_an_agent_steps_should_not_open_a_closed_file() {
    for command in ["symbol-results.next-location", "symbol-results.previous-location"] {
        // Arrange
        let mut limits = Limits::new().expect("the window opens");
        limits.open_as_a_person();
        limits.find(0, true);

        for _ in 0..4 {
            // Act
            let outcome = limits.run_as_the_agent(command, &[]);

            // Assert
            let active = limits.shell.fixture.active_path().unwrap_or_default();
            assert!(!active.contains(TELLING), "{command}: {active}, {outcome:?}");
            assert!(!format!("{:?}", limits.state_for_the_agent("shell.documents")).contains(TELLING), "{command}");
        }
    }
}

/// Covers REFHINT-052 and REFHINT-062: what an agent moves into a window tells it no more there.
#[test]
fn move_to_window_when_places_are_closed_to_the_agent_should_still_leave_them_out() {
    // Arrange
    let mut limits = Limits::new().expect("the window opens");
    limits.open_as_a_person();
    limits.find(0, true);

    // Act
    let outcome = limits.run_as_the_agent("reference-list.move-to-window", &[]);
    let told = limits.state_for_the_agent("symbol-results.window");

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(limits.state("symbol-results.window").get("locationCount"), Some(&json!(4)), "a person is told all");
    assert_eq!(told.get("locationCount"), Some(&json!(1)), "{told}");
    assert!(!told.to_string().contains(TELLING), "{told}");
}

/// Covers REFHINT-056 with REFHINT-061: whatever an agent does with the list that it has opened, the keyboard stays with the person who types in the text.
#[test]
fn commands_when_an_agent_uses_its_list_should_leave_the_keyboard_in_the_text() {
    // Arrange
    let mut limits = Limits::new().expect("the window opens");
    limits.shell.fixture.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
    let opened = limits.run_as_the_agent("editor.show-references", &[("line", "3")]);
    limits.find(0, true);
    let file = limits.open_file.to_string_lossy().into_owned();
    let commands: [(&'static str, Vec<(&str, &str)>); 5] = [
        ("symbol-results.select", vec![("row", "0")]),
        ("symbol-results.toggle-group", vec![("project", &file)]),
        ("symbol-results.collapse-all", Vec::new()),
        ("symbol-results.refresh", Vec::new()),
        ("reference-list.close", Vec::new()),
    ];
    let mut typed = String::new();

    for (command, arguments) in commands {
        // Act
        let outcome = limits.run_as_the_agent(command, &arguments);
        limits.shell.window.simulate_keystrokes("x");
        limits.shell.draw();
        typed.push('x');

        // Assert
        assert_eq!(limits.shell.fixture.text(), format!("{typed}{SHELF}"), "{command}: {outcome:?}");
    }
    assert_eq!(opened, CommandOutcome::Completed);
}
