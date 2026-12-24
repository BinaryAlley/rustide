//! Integration tests for the results of Go To Implementation while their rows are made in the background, and for reading them in parts
//! (specs/editor/go-to-definition.md: GODEF-005, GODEF-014 and GODEF-020; specs/shell/reading-long-state.md; AGENTS.md rules 24, 25 and 46).

use std::{path::PathBuf, sync::Arc};

use gpui::App;
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin};
use rustide_language::{DescriptionPart, SymbolLocation, SymbolLocations, SymbolRelation, fixtures::FakeLanguageService};
use rustide_user_interface::{AgentConnections, CommandDispatcher, SolutionService, StatePart, StateRegistry};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::editor_fixture::EditorFixture;

/// Go To Implementation.
const GO_TO_IMPLEMENTATION: &str = "edit.go-to-implementation";

/// The state of the results window.
const WINDOW_STATE: &str = "symbol-results.window";

/// The connection of the agent that works in the shell.
const CONNECTION: AgentConnectionId = AgentConnectionId::new(1);

/// The most pieces of work that a test lets happen while it waits for the rows to be made: far more than there ever are.
const MANY_STEPS: usize = 100_000;

/// The arguments of a command, each a name and a value.
type Arguments = [(&'static str, &'static str)];

/// A shell in which `Use.cs` is open and the results window shows two places of `Earlier`. The language service holds its answers from then on.
struct ResultsShell {
    /// The shell.
    fixture: EditorFixture,
    /// The language service.
    service: Arc<FakeLanguageService>,
    /// The folder of the places.
    folder: PathBuf,
}

impl ResultsShell {
    /// Creates the shell.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up or the file could not be opened.
    fn new() -> Result<Self, String> {
        let fixture = EditorFixture::new()?;
        let service = Arc::new(FakeLanguageService::default());
        fixture.classify_csharp_semantically_with(&service);
        let source = fixture.open("Use.cs", "class Use { Target target; }\n")?;
        let folder = source.parent().ok_or("the file is in no folder")?.to_path_buf();
        let shell = Self { fixture, service, folder };
        shell.service.hold_symbol_locations();
        shell.fixture.run(GO_TO_IMPLEMENTATION, &[]);
        shell.answer(0, "Earlier", 2);
        shell.fixture.settle();
        Ok(shell)
    }

    /// Gives the request numbered `call` an answer with `count` places of `symbol`. What follows from it has not happened yet.
    fn answer(&self, call: usize, symbol: &str, count: u32) {
        let locations = (1..=count).map(|line| place(self.folder.join("Target.cs"), line)).collect();
        self.service.answer_symbol_locations_with(call, Ok(SymbolLocations { symbol: symbol.to_owned(), locations }));
    }

    /// Returns the state of the results window.
    fn state(&self) -> Value {
        self.fixture.context.read(|app| StateRegistry::read(app, WINDOW_STATE)).unwrap_or(Value::Null)
    }

    /// Returns the part of the state of the results window from the place `start` on with up to `count` places.
    fn part(&self, start: usize, count: usize) -> Value {
        self.fixture.context.read(|app| StateRegistry::read_part(app, WINDOW_STATE, StatePart::new(Some(start), Some(count)))).unwrap_or(Value::Null)
    }

    /// Lets one piece of work after the other happen until the rows are being made, and returns whether they ever were.
    fn step_until_grouping(&self) -> bool {
        (0..MANY_STEPS).any(|_| self.state().get("status") == Some(&json!("grouping")) || !self.fixture.context.executor().tick())
            && self.state().get("status") == Some(&json!("grouping"))
    }
}

/// Returns the place of a name on line `line` of the file `path`.
fn place(path: PathBuf, line: u32) -> SymbolLocation {
    let code = vec![DescriptionPart { text: format!("class Name{line}"), classification: None }];
    SymbolLocation { path, start_line: line, start_column: 7, end_line: line, end_column: 13, code }
}

/// Returns the lines of the places that `state` gives.
fn lines(state: &Value) -> Vec<u64> {
    let places = state.get("locations").and_then(Value::as_array).cloned().unwrap_or_default();
    places.iter().filter_map(|each| each.get("line").and_then(Value::as_u64)).collect()
}

/// Covers GODEF-020: while the rows are made, the state says so and the window keeps everything it showed; then all of it changes at once.
#[test]
fn go_to_implementation_when_the_rows_are_being_made_should_say_so_and_keep_the_old_results_whole() {
    // Arrange
    let shell = ResultsShell::new().expect("the shell can be set up");
    shell.fixture.run("symbol-results.select", &[("row", "1")]);
    let before = shell.state();
    shell.fixture.run(GO_TO_IMPLEMENTATION, &[]);
    shell.fixture.settle();
    let while_asking = shell.state();

    // Act
    shell.answer(1, "Later", 3);
    let was_grouping = shell.step_until_grouping();
    let mut meanwhile = shell.state();
    shell.fixture.settle();
    let after = shell.state();

    // Assert
    assert_eq!(before.get("status"), Some(&json!("ready")), "{before}");
    assert_eq!(while_asking, before, "a request without an answer is not told");
    assert!(was_grouping, "the state says that the rows are being made: {after}");
    meanwhile["status"] = json!("ready");
    assert_eq!(meanwhile, before, "nothing but the status has changed");
    assert_eq!((after.get("status"), after.get("symbol")), (Some(&json!("ready")), Some(&json!("Later"))));
    assert_eq!((lines(&after), after.get("selectedRow")), (vec![1, 2, 3], Some(&Value::Null)));
}

/// Covers GODEF-005 and GODEF-020: making the rows belongs to the request, so a change of the text and another request end it, and the results stay.
#[test]
fn go_to_implementation_when_the_request_is_cancelled_while_the_rows_are_made_should_leave_the_results_as_they_were() {
    let cases: [(&str, &str, &Arguments); 3] = [
        ("the text changes", "editor.insert-text", &[("text", "x")]),
        ("another request starts", "edit.go-to-definition", &[]),
        ("a definition is peeked at", "edit.peek-definition", &[]),
    ];
    for (case, command, arguments) in cases {
        // Arrange
        let shell = ResultsShell::new().expect("the shell can be set up");
        let before = shell.state();
        shell.fixture.run(GO_TO_IMPLEMENTATION, &[]);
        shell.answer(1, "Later", 3);
        let was_grouping = shell.step_until_grouping();

        // Act
        shell.fixture.run(command, arguments);
        shell.fixture.settle();

        // Assert
        assert!(was_grouping, "case: {case}");
        assert_eq!(shell.state(), before, "case: {case}");
    }
}

/// Covers GODEF-005 and GODEF-020: the results of an agent whose connection ends while their rows are made are dropped.
#[test]
fn go_to_implementation_when_the_connection_of_the_agent_ends_while_the_rows_are_made_should_leave_the_results_as_they_were() {
    // Arrange
    let shell = ResultsShell::new().expect("the shell can be set up");
    let before = shell.state();
    let run = |agent_app: &mut App| CommandDispatcher::run(CommandId::new(GO_TO_IMPLEMENTATION), &CommandArguments::default(), agent_app);
    shell.fixture.context.update(|app| {
        AgentConnections::connect(app, CONNECTION);
        CommandDispatcher::run_for(app, CommandOrigin::Agent(Some(CONNECTION)), run)
    });
    shell.answer(1, "Later", 3);
    let was_grouping = shell.step_until_grouping();

    // Act
    shell.fixture.context.update(|app| AgentConnections::end(app, CONNECTION));
    shell.fixture.settle();

    // Assert
    assert!(was_grouping, "the rows were being made");
    assert_eq!(shell.state(), before);
}

/// Covers GODEF-014, LONGSTATE-001 and LONGSTATE-020: the places are read in parts, each with how many there are in all and where it begins, and everything
/// else is given in full with every part; positions are those among all places.
#[test]
fn read_part_when_there_are_more_places_than_a_part_should_give_that_part_and_the_whole_count() {
    // Arrange
    let shell = ResultsShell::new().expect("the shell can be set up");
    shell.fixture.run(GO_TO_IMPLEMENTATION, &[]);
    shell.answer(1, "Later", 1_500);
    shell.fixture.settle();
    shell.fixture.run("symbol-results.select", &[("row", "1200")]);
    let cases = [
        ("without a part", shell.state(), 0, (1, 200)),
        ("a part in the middle", shell.part(1_199, 3), 1_199, (1_200, 3)),
        ("a part over the end", shell.part(1_498, 10), 1_498, (1_499, 2)),
        ("the most of a part", shell.part(0, 5_000), 0, (1, 1_000)),
        ("a part of nothing", shell.part(3, 0), 3, (4, 0)),
        ("a part past the end", shell.part(usize::MAX, 10), usize::MAX, (1, 0)),
    ];

    for (case, state, first, (first_line, count)) in cases {
        // Act
        let given = lines(&state);

        // Assert
        assert_eq!(given, (first_line..first_line + count).collect::<Vec<u64>>(), "case: {case}");
        assert_eq!((state.get("locationCount"), state.get("firstLocation")), (Some(&json!(1_500)), Some(&json!(first))), "case: {case}");
        assert_eq!((state.get("selectedRow"), state.pointer("/groups/0/count")), (Some(&json!(1_200)), Some(&json!(1_500))), "case: {case}");
    }
    assert_eq!(shell.part(1_199, 3).pointer("/locations/1/isSelected"), Some(&json!(true)));
}

/// Covers GODEF-004 and GODEF-020: each place stands under the project of the open solution that its file belongs to, a file of several projects under the
/// first of them by name, a project file under its own project, and a file of none under Miscellaneous Files.
#[test]
fn go_to_implementation_when_a_solution_is_open_should_group_the_places_by_their_projects() {
    // Arrange
    let shell = ResultsShell::new().expect("the shell can be set up");
    let mut files = SolutionOnDisk::new();
    files.add_project("Zebra", &["Shop/Shared/Both.cs", "Shop/Zebra/Own.cs"]);
    files.add_project("alpha", &["Shop/Shared/Both.cs", "Shop/Zebra/Zebra.csproj"]);
    let solution = shell.fixture.context.read(SolutionService::main).expect("the shell has a solution");
    let load = files.load();
    shell.fixture.context.update(|app| solution.update(app, |service, context| service.open_load(load, context)));
    shell.fixture.settle();
    let paths = ["Shop/Zebra/Own.cs", "Outside/None.cs", "Shop/Shared/Both.cs", "Shop/Zebra/Zebra.csproj"];
    let locations = paths.iter().zip(1..).map(|(path, line)| place(files.path(path), line)).collect();

    // Act
    shell.fixture.run(GO_TO_IMPLEMENTATION, &[]);
    shell.service.answer_symbol_locations_with(1, Ok(SymbolLocations { symbol: "Later".to_owned(), locations }));
    shell.fixture.settle();

    // Assert
    let state = shell.state();
    let groups = state.get("groups").and_then(Value::as_array).cloned().unwrap_or_default();
    let groups: Vec<(&Value, &Value)> = groups.iter().map(|group| (&group["project"], &group["count"])).collect();
    assert_eq!(groups, [(&json!("alpha"), &json!(1)), (&json!("Zebra"), &json!(2)), (&json!("Miscellaneous Files"), &json!(1))]);
    assert_eq!(lines(&state), [3, 1, 4, 2]);
    assert_eq!(shell.service.symbol_location_calls().last().map(|(_, _, _, relation)| *relation), Some(SymbolRelation::Implementation));
}
