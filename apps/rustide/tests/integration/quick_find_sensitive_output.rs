//! Behavior tests for what agents learn from the searches in an output that is kept from them (DEBUGRUN-082, OUTPUT-063, QUICKFIND-036, FINDFILES-062). The
//! output is one of the tests' own, because what is withheld goes by how an output was registered and not by its name.

use std::{collections::BTreeSet, error::Error};

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, OutputService, READ_PROGRAM_OUTPUT, StateRegistry};
use rustide_workspace::{OutputEntry, OutputText};
use serde_json::{Value, json};

use crate::edit_shell::EditShell;

/// The name of the output.
const NAME: &str = "Private";

/// The lines of the output, each with what the user looks for and with [`SECRET`].
const LINES: [&str; 3] = ["cart one-wallaroo", "cart two-wallaroo", "cart three-wallaroo"];

/// What is in each line of the output and nowhere else.
const SECRET: &str = "wallaroo";

/// The state of the results of Find All.
const RESULTS: &str = "find-in-files.results";

/// The workbench with the sensitive output [`NAME`], which the user has searched.
struct SensitiveShell {
    /// The workbench with its window.
    shell: EditShell,
    /// The output.
    output: OutputText,
}

/// Returns the entry of an output for the line `text`.
fn line(text: &str) -> OutputEntry {
    OutputEntry { text: text.to_owned(), project_number: None, message: None }
}

impl SensitiveShell {
    /// Writes [`LINES`] to the output, looks for `cart` in it with the box, goes to a match and lists all of them, as a person does.
    fn new() -> Result<Self, Box<dyn Error>> {
        let mut shell = EditShell::new()?;
        shell.open("Shop.txt", "a shop\n")?;
        let output = shell.context.update(|app| OutputService::register_sensitive(app, NAME, &READ_PROGRAM_OUTPUT))?;
        output.append(LINES.map(line));
        shell.settle();
        shell.run("view.output", &[]);
        shell.settle();
        shell.press("ctrl-f");
        shell.settle();
        shell.run("quick-find.set-choice", &[("choice", "text"), ("value", "cart")]);
        shell.settle();
        shell.press("enter");
        shell.settle();
        shell.run("quick-find.find-all", &[]);
        shell.settle();
        Ok(Self { shell, output })
    }

    /// Runs `work` as an agent does for whom exactly the permissions `names_on` are on.
    fn for_agent<T>(&self, names_on: &[&'static str], work: impl FnOnce(&mut App) -> T) -> T {
        let names_on: BTreeSet<&'static str> = names_on.iter().copied().collect();
        let result = self.shell.context.update(|app| CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names_on, work));
        self.shell.settle();
        result
    }

    /// Returns every state as an agent with the permissions `names_on` reads it, by its id.
    fn read_as_agent(&self, names_on: &[&'static str]) -> Vec<(&'static str, Value)> {
        self.for_agent(names_on, |app| StateRegistry::states(app).into_iter().map(|(id, _)| (id, StateRegistry::read(app, id).unwrap_or_default())).collect())
    }

    /// Runs the command `id` with `arguments` for an agent without a permission.
    fn run_as_agent(&self, id: &'static str, arguments: &CommandArguments) -> CommandOutcome {
        self.for_agent(&[], |app| CommandDispatcher::run(CommandId::new(id), arguments, app))
    }
}

/// Returns the state `id` of `states`.
fn state_of(states: &[(&'static str, Value)], id: &str) -> Value {
    states.iter().find(|(name, _)| *name == id).map_or_default(|(_, state)| state.clone())
}

/// Returns the entry of the output in the state of the boxes among `states`.
fn box_of(states: &[(&'static str, Value)]) -> Value {
    let boxes = state_of(states, "quick-find.boxes");
    boxes.as_array().into_iter().flatten().find(|entry| entry.get("output") == Some(&json!(NAME))).cloned().unwrap_or_default()
}

/// Covers DEBUGRUN-082 and QUICKFIND-036: when a person has searched a sensitive output, no state gives an agent the text or a result, the states that would
/// say that they are withheld, and with the permission the agent reads what the person reads.
#[test]
fn states_when_a_sensitive_output_was_searched_should_give_an_agent_nothing_that_was_found() {
    // Arrange
    let searched = SensitiveShell::new().expect("the workbench opens");

    // Act
    let withheld = searched.read_as_agent(&[]);
    let allowed = searched.read_as_agent(&[READ_PROGRAM_OUTPUT.name]);

    // Assert
    let holding = |states: &[(&'static str, Value)]| {
        states.iter().filter(|(_, state)| state.to_string().contains(SECRET)).map(|(id, _)| *id).collect::<Vec<&'static str>>()
    };
    assert_eq!(holding(&withheld), Vec::<&str>::new());
    assert!(["output.text", RESULTS, "find-in-files.results-window"].iter().all(|id| holding(&allowed).contains(id)), "allowed: {:?}", holding(&allowed));
    for state in [box_of(&withheld), state_of(&withheld, RESULTS), state_of(&withheld, "find-in-files.results-window")] {
        assert!(state.get("withheld").and_then(Value::as_str).is_some_and(|told| told.contains(READ_PROGRAM_OUTPUT.name)), "{state}");
    }
    assert_eq!(box_of(&withheld).as_object().map(serde_json::Map::len), Some(2), "the box tells more than that it is withheld: {}", box_of(&withheld));
    assert_eq!((box_of(&allowed).get("matchCount"), state_of(&allowed, RESULTS).get("resultCount")), (Some(&json!(3)), Some(&json!(3))));
}

/// Covers DEBUGRUN-082: an agent does not learn how much is in a sensitive output either. All that it reads is the same after more lines came in which the
/// search finds something, apart from nothing.
#[test]
fn states_when_a_sensitive_output_grows_should_stay_the_same_for_an_agent() {
    // Arrange
    let searched = SensitiveShell::new().expect("the workbench opens");
    let before = searched.read_as_agent(&[]);

    // Act
    searched.output.append(LINES.iter().cycle().take(40).map(|text| line(text)));
    searched.shell.settle();

    // Assert
    let after = searched.read_as_agent(&[]);
    let changed: Vec<&(&str, Value)> = after.iter().zip(&before).filter(|(now, then)| now != then).map(|(now, _)| now).collect();
    assert_eq!(changed, Vec::<&(&str, Value)>::new());
}

/// Covers DEBUGRUN-082 with FINDFILES-062: an agent copies no result that comes from a sensitive output, is told why, and leaves the clipboard as it is, also
/// when the window shows another output by then. A person copies it.
#[test]
fn copy_when_a_result_comes_from_a_sensitive_output_should_refuse_an_agent_and_name_the_permission() {
    // Arrange
    let searched = SensitiveShell::new().expect("the workbench opens");
    let results = state_of(&searched.read_as_agent(&[READ_PROGRAM_OUTPUT.name]), RESULTS);
    let id = results.pointer("/results/0/id").map(|number| number.as_str().map_or_else(|| number.to_string(), str::to_owned)).expect("there is a result");
    let other = searched.shell.context.update(|app| OutputService::register(app, "Public")).expect("the name is new");
    other.append([line("nothing private")]);
    searched.shell.settle();
    searched.shell.run("output.select-source", &[("name", "Public")]);
    searched.shell.run("find-in-files.go-to-result", &[("result", &id), ("onlySelect", "true")]);
    searched.shell.copy_to_clipboard("copied before");

    // Act
    let copying = searched.run_as_agent("find-in-files.copy", &CommandArguments::default());
    let after_the_agent = searched.shell.clipboard();
    let of_the_person = searched.shell.run("find-in-files.copy", &[]);

    // Assert
    assert!(matches!(&copying, CommandOutcome::Failed { message } if message.contains(READ_PROGRAM_OUTPUT.name)), "{copying:?}");
    assert_eq!(after_the_agent.as_deref(), Some("copied before"));
    assert_eq!(of_the_person, CommandOutcome::Completed);
    assert!(searched.shell.clipboard().is_some_and(|copied| copied.contains(SECRET)));
}
