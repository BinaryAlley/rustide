//! Hostile-input tests for an agent that wants to learn from a person's searches what an output holds that is withheld from it (DEBUGRUN-082, OUTPUT-063,
//! QUICKFIND-036, FINDFILES-062). Two workbenches that differ in nothing but the text of the output have to look the same to the agent, whatever the person
//! has done in them. The output is one of the tests' own, because what is withheld goes by how an output was registered and not by its name.

use std::{collections::BTreeSet, error::Error};

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, OutputService, READ_PROGRAM_OUTPUT, StateRegistry};
use rustide_workspace::OutputEntry;
use serde_json::Value;

use crate::edit_shell::{EditShell, Place};

/// The name of the output that is withheld.
const PRIVATE: &str = "Private";

/// The name of an output that everybody may read.
const PUBLIC: &str = "Public";

/// What the person looks for.
const WANTED: &str = "cart";

/// The lines of an output in which [`WANTED`] is found three times.
const WITH_THE_WORD: [&str; 3] = ["a cart", "one cart", "two cart"];

/// The lines of an output in which [`WANTED`] is not found.
const WITHOUT_THE_WORD: [&str; 3] = ["a rope", "one rope", "two rope"];

/// The word of the output that the person selects. It is nowhere else.
const SECRET: &str = "token7413";

/// The workbench with a document, the withheld output, whose window has the focus, and one that everybody may read.
struct WithheldShell {
    /// The workbench with its window.
    shell: EditShell,
}

/// Returns the entry of an output for the line `text`.
fn line(text: &str) -> OutputEntry {
    OutputEntry { text: text.to_owned(), project_number: None, message: None }
}

impl WithheldShell {
    /// Opens the document and writes `lines` to the withheld output.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up.
    fn new(lines: &[&str]) -> Result<Self, Box<dyn Error>> {
        let shell = EditShell::new()?;
        shell.open("Shop.txt", "a shop\n")?;
        let public = shell.context.update(|app| OutputService::register(app, PUBLIC))?;
        public.append([line("nothing private")]);
        let private = shell.context.update(|app| OutputService::register_sensitive(app, PRIVATE, &READ_PROGRAM_OUTPUT))?;
        private.append(lines.iter().map(|text| line(text)));
        shell.settle();
        shell.run("output.select-source", &[("name", PRIVATE)]);
        shell.run("view.output", &[]);
        shell.settle();
        Ok(Self { shell })
    }

    /// Sets up the shell and lets the person look for [`WANTED`] in the output with the box: Enter goes to a match, when there is one.
    ///
    /// # Errors
    ///
    /// Returns the error of [`Self::new`].
    fn searched(lines: &[&str]) -> Result<Self, Box<dyn Error>> {
        let mut searched = Self::new(lines)?;
        searched.press("ctrl-home ctrl-f");
        searched.shell.run("quick-find.set-choice", &[("choice", "text"), ("value", WANTED)]);
        searched.shell.settle();
        searched.press("enter");
        Ok(searched)
    }

    /// Presses `keys`, each to its end.
    fn press(&mut self, keys: &str) {
        for key in keys.split(' ') {
            self.shell.press(key);
            self.shell.settle();
        }
    }

    /// Runs `work` as an agent does for whom exactly the permissions `names_on` are on.
    fn for_agent<T>(&self, names_on: &[&'static str], work: impl FnOnce(&mut App) -> T) -> T {
        let names_on: BTreeSet<&'static str> = names_on.iter().copied().collect();
        let result = self.shell.context.update(|app| CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names_on, work));
        self.shell.settle();
        result
    }

    /// Runs the command `id` with the arguments `pairs` for an agent without a permission.
    fn run_as_agent(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        self.for_agent(&[], |app| CommandDispatcher::run(CommandId::new(id), &arguments, app))
    }

    /// Returns every state as an agent with the permissions `names_on` reads it, by its id. The folder of the files, which no two shells share, has a name of
    /// its own in them.
    fn read_as_agent(&self, names_on: &[&'static str]) -> Vec<(&'static str, String)> {
        let states: Vec<(&'static str, Value)> = self
            .for_agent(names_on, |app| StateRegistry::states(app).into_iter().map(|(id, _)| (id, StateRegistry::read(app, id).unwrap_or_default())).collect());
        let folder = self.shell.folder().to_string_lossy().replace('\\', "\\\\");
        states.into_iter().map(|(id, state)| (id, state.to_string().replace(&folder, "the-folder"))).collect()
    }

    /// Returns the ids of the states that hold `text` for an agent with the permissions `names_on`.
    fn holding(&self, text: &str, names_on: &[&'static str]) -> Vec<&'static str> {
        self.read_as_agent(names_on).into_iter().filter(|(_, state)| state.contains(text)).map(|(id, _)| id).collect()
    }

    /// Returns the commands that are enabled for an agent without a permission.
    fn enabled_for_agent(&self) -> BTreeSet<String> {
        self.for_agent(&[], |app| {
            let commands = CommandDispatcher::commands(app).into_iter();
            commands.filter(|command| CommandDispatcher::is_enabled(app, command.id)).map(|command| format!("{:?}", command.id)).collect()
        })
    }
}

/// Returns the states that `first` and `second` do not have in common, each as both have it.
fn differences(first: &WithheldShell, second: &WithheldShell) -> Vec<String> {
    let pairs = first.read_as_agent(&[]).into_iter().zip(second.read_as_agent(&[]));
    pairs.filter(|(one, other)| one != other).map(|((id, one), (_, other))| format!("{id}:\n  {one}\n  {other}")).collect()
}

/// Covers DEBUGRUN-082 with QUICKFIND-036: a person looks for a word in a withheld output, which has it or not. No state tells an agent which of the two it
/// was, and neither does the status bar.
///
/// What is wrong: the status bar gives an agent the sentence that the word was not found.
#[test]
fn states_when_a_person_looked_for_a_word_should_not_tell_an_agent_whether_the_output_has_it() {
    // Arrange
    let having = WithheldShell::searched(&WITH_THE_WORD).expect("the workbench opens");
    let lacking = WithheldShell::searched(&WITHOUT_THE_WORD).expect("the workbench opens");

    // Act
    let told = differences(&having, &lacking);

    // Assert
    assert!(told.is_empty(), "states that tell it:\n{}", told.join("\n"));
}

/// Covers DEBUGRUN-082 with QUICKFIND-036: a person steps on from the only match of a withheld output, or from one of three. No state tells an agent how many
/// there are, and the status bar does not say that the search began again at the start.
///
/// What is wrong: the status bar gives an agent the sentence that the search began again.
#[test]
fn states_when_a_person_steps_past_the_last_match_should_not_tell_an_agent_that_it_was_the_last() {
    // Arrange
    let mut many = WithheldShell::searched(&WITH_THE_WORD).expect("the workbench opens");
    let mut single = WithheldShell::searched(&["a cart", "one rope", "two rope"]).expect("the workbench opens");

    // Act
    many.press("enter");
    single.press("enter");
    let told = differences(&many, &single);

    // Assert
    assert!(told.is_empty(), "states that tell it:\n{}", told.join("\n"));
}

/// Covers DEBUGRUN-082 with OUTPUT-063 and QUICKFIND-036: choosing the output is harmless, so an agent may do it. When it shows another output after a person
/// has searched the withheld one, what was found there stays withheld.
///
/// What is wrong: the state of the box asks for the permission of the output that is shown now, and gives what the last step found in the one before.
#[test]
fn states_when_an_agent_shows_another_output_after_a_search_should_not_tell_what_was_found() {
    // Arrange
    let having = WithheldShell::searched(&WITH_THE_WORD).expect("the workbench opens");
    let lacking = WithheldShell::searched(&WITHOUT_THE_WORD).expect("the workbench opens");

    // Act
    let choosing = [&having, &lacking].map(|searched| searched.run_as_agent("output.select-source", &[("name", PUBLIC)]));
    // What the status bar tells is tested by itself.
    let is_of_the_box = |difference: &String| !difference.starts_with("shell.status-bar");
    let told: Vec<String> = differences(&having, &lacking).into_iter().filter(is_of_the_box).collect();

    // Assert
    assert_eq!(choosing, [CommandOutcome::Completed, CommandOutcome::Completed]);
    assert!(told.is_empty(), "states that tell it:\n{}", told.join("\n"));
}

/// Covers DEBUGRUN-082 with FINDFILES-062: a person lists all matches in a withheld output, and there are three or none. An agent sees it neither in a state
/// nor by which commands are enabled for it.
///
/// What is wrong: commands for the results are enabled for the agent only when there are results.
#[test]
fn commands_when_a_person_listed_all_matches_should_not_tell_an_agent_whether_there_are_any() {
    // Arrange
    let [having, lacking] = [WITH_THE_WORD, WITHOUT_THE_WORD].map(|lines| WithheldShell::searched(&lines).expect("the workbench opens"));

    // Act
    for searched in [&having, &lacking] {
        searched.shell.run("quick-find.find-all", &[]);
        searched.shell.settle();
    }
    let (one, other) = (having.enabled_for_agent(), lacking.enabled_for_agent());

    // Assert
    let told: Vec<&String> = one.symmetric_difference(&other).collect();
    assert!(told.is_empty(), "commands that are enabled in one of the two only: {told:?}");
}

/// Covers DEBUGRUN-082 with FINDFILES-062: an agent that goes to a result of a withheld output by its id gets the same answer for an id that is there and for
/// one that is not. Otherwise it counts the results by asking for one id after another.
///
/// What is wrong: only an id that is there is refused with the permission; for every other one the agent is told that there is no such result.
#[test]
fn go_to_result_when_the_results_are_withheld_should_not_tell_an_agent_which_ids_there_are() {
    // Arrange
    let searched = WithheldShell::searched(&WITH_THE_WORD).expect("the workbench opens");
    searched.shell.run("quick-find.find-all", &[]);
    searched.shell.settle();
    let results = searched.shell.state("find-in-files.results");
    let there = results.pointer("/results/0/id").map(|id| id.as_str().map_or_else(|| id.to_string(), str::to_owned)).expect("there is a result");
    let missing = "987654";

    // Act
    let answers = [there.as_str(), missing].map(|id| {
        let outcome = searched.run_as_agent("find-in-files.go-to-result", &[("result", id), ("onlySelect", "true")]);
        if let CommandOutcome::Failed { message } = &outcome { message.replace(id, "the id") } else { format!("{outcome:?}") }
    });

    // Assert
    let [for_one_there, for_a_missing_one] = answers;
    assert!(for_one_there.contains(READ_PROGRAM_OUTPUT.name), "{for_one_there}");
    assert_eq!(for_a_missing_one, for_one_there);
}

/// Covers DEBUGRUN-082 (decision, 2026-12-24): a person selects a word of a withheld output, and a key puts it into a search box. No state gives it to an
/// agent, neither while that box is open, nor as the last search once it is closed, nor in the box of a document that is opened next, nor when another output
/// is shown. With the permission the agent reads it.
///
/// What is wrong: the text of the selection is given to an agent like a text that was typed.
#[test]
fn states_when_a_selection_of_the_output_is_in_a_search_box_should_not_give_it_to_an_agent() {
    let mut told = Vec::new();
    let ways = [("ctrl-f", None), ("ctrl-h", None), ("ctrl-f3", None), ("ctrl-f", Some("quick-find.find-all")), ("ctrl-f", Some("quick-find.find-in-files"))];
    for (keys, command) in ways {
        // Arrange
        let mut searched = WithheldShell::new(&[SECRET, "a rope", SECRET]).expect("the workbench opens");
        searched.press("ctrl-home shift-end");

        // Act
        searched.press(keys);
        if let Some(id) = command {
            searched.shell.run(id, &[]);
            searched.shell.settle();
        }
        let while_open = searched.holding(SECRET, &[]);
        let allowed = searched.holding(SECRET, &[READ_PROGRAM_OUTPUT.name]);
        searched.press("escape");
        let when_closed = searched.holding(SECRET, &[]);
        searched.run_as_agent("output.select-source", &[("name", PUBLIC)]);
        let with_another_output = searched.holding(SECRET, &[]);
        searched.shell.focus(Place::Document);
        searched.press("ctrl-f");
        let in_the_document = searched.holding(SECRET, &[]);

        // Assert
        assert!(allowed.len() > 1, "{keys}, {command:?}: with the permission only {allowed:?} hold the text, so it is in no search box");
        let moments =
            [("while it is open", while_open), ("closed", when_closed), ("with another output", with_another_output), ("in the document", in_the_document)];
        told.extend(moments.into_iter().filter(|(_, ids)| !ids.is_empty()).map(|(moment, ids)| format!("{keys}, {command:?}, {moment}: {ids:?}")));
    }
    assert!(told.is_empty(), "states that give the selected text:\n{}", told.join("\n"));
}

/// Covers DEBUGRUN-082 (decision, 2026-12-24): only what the selection put there is withheld. Once the person has typed something else, an agent reads the text
/// of the box of a document and nothing of the selection.
///
/// What is wrong: the text of the selection is given to an agent like a text that was typed, and stays among the earlier searches.
#[test]
fn states_when_the_person_types_something_else_should_give_an_agent_that_text_and_not_the_selection() {
    // Arrange
    let mut searched = WithheldShell::new(&[SECRET, "a rope"]).expect("the workbench opens");
    searched.press("ctrl-home shift-end ctrl-f enter escape");
    searched.shell.focus(Place::Document);
    searched.press("ctrl-f");

    // Act
    searched.press("ctrl-a");
    searched.shell.window.simulate_input("shop");
    searched.press("enter");
    let (typed, selected) = (searched.holding("\"text\":\"shop\"", &[]), searched.holding(SECRET, &[]));

    // Assert
    assert!(typed.contains(&"quick-find.boxes"), "the agent does not read what was typed: {typed:?}");
    assert_eq!(selected, Vec::<&str>::new());
}
