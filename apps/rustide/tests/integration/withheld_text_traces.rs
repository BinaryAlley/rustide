//! Hostile-input tests for the traces that a text of an output leaves which is withheld from agents, after a person has put it into a search box
//! (DEBUGRUN-082): what the controls beside it tell, what goes into the log, what comes back after an agent has changed the box, and what a person searches for
//! in another box. The output is one of the tests' own, because what is withheld goes by how an output was registered.

use std::{
    collections::BTreeSet,
    error::Error,
    fmt::{Debug, Write as _},
    sync::mpsc::{Sender, channel},
};

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome, Guarded};
use rustide_user_interface::{CommandDispatcher, OutputService, READ_PROGRAM_OUTPUT, READ_THE_CLIPBOARD, SharedSearch, StateRegistry};
use rustide_workspace::OutputEntry;
use serde_json::Value;
use tracing::{
    Event, Metadata, Subscriber,
    field::{Field, Visit},
    span::{Attributes, Id, Record},
    subscriber::set_default,
};

use crate::edit_shell::{EditShell, Place, told_by};

/// The name of the output that is withheld.
const PRIVATE: &str = "Private";

/// The word of the output that the person selects. It is nowhere else.
const SECRET: &str = "token7413";

/// The workbench with a document, and a withheld output with a word that the person has selected and opened the search box with.
struct SelectionShell {
    /// The workbench with its window.
    shell: EditShell,
}

/// Sends every event that is logged as a line, whatever its level.
struct Recorder {
    /// Takes the lines.
    lines: Sender<String>,
}

/// The message and the fields of an event, one after the other.
#[derive(Default)]
struct Line(String);

impl SelectionShell {
    /// Opens a document, writes `selected` and another line to the withheld output, and lets the person select the first line and open the box with it.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up.
    fn new(selected: &str) -> Result<Self, Box<dyn Error>> {
        let shell = EditShell::new()?;
        shell.open("Shop.txt", "a shop\n")?;
        shell.dock_find_in_files();
        let output = shell.context.update(|app| OutputService::register_sensitive(app, PRIVATE, &READ_PROGRAM_OUTPUT))?;
        output.append([selected, "a rope"].map(|text| OutputEntry { text: text.to_owned(), project_number: None, message: None }));
        shell.settle();
        let mut selection = Self { shell };
        selection.run("output.select-source", &[("name", PRIVATE)]);
        selection.run("view.output", &[]);
        selection.press("ctrl-home shift-end ctrl-f");
        Ok(selection)
    }

    /// Presses `keys`, each to its end.
    fn press(&mut self, keys: &str) {
        for key in keys.split(' ') {
            self.shell.press(key);
            self.shell.settle();
        }
    }

    /// Types `text` as a person does, to its end.
    fn type_text(&mut self, text: &str) {
        self.shell.window.simulate_input(text);
        self.shell.settle();
    }

    /// Runs the command `id` with the arguments `pairs` as a person does, to its end.
    fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let outcome = self.shell.run(id, pairs);
        self.shell.settle();
        outcome
    }

    /// Runs the command `id` with the arguments `pairs` for an agent without a permission.
    fn run_as_agent(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let outcome = self.shell.context.update(|app| {
            CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), BTreeSet::new(), |agent_app| {
                CommandDispatcher::run(CommandId::new(id), &arguments, agent_app)
            })
        });
        self.shell.settle();
        outcome
    }

    /// Returns every state as an agent without a permission reads it, by its id, with a fixed name in the place of the folder of the files.
    fn read_as_agent(&self) -> Vec<(&'static str, String)> {
        let states: Vec<(&'static str, Value)> = self.shell.context.update(|app| {
            CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), BTreeSet::new(), |agent_app| {
                StateRegistry::states(agent_app).into_iter().map(|(id, _)| (id, StateRegistry::read(agent_app, id).unwrap_or_default())).collect()
            })
        });
        states.into_iter().map(|(id, state)| (id, self.without_folder(&state.to_string()))).collect()
    }

    /// Returns `text` with a fixed name in the place of the folder of the files.
    fn without_folder(&self, text: &str) -> String {
        let folder = self.shell.folder().to_string_lossy().into_owned();
        text.replace(&folder.replace('\\', "\\\\"), "the-folder").replace(&folder, "the-folder")
    }

    /// Returns the ids of the states that hold `text` for an agent without a permission.
    fn holding(&self, text: &str) -> Vec<&'static str> {
        self.read_as_agent().into_iter().filter(|(_, state)| state.contains(text)).map(|(id, _)| id).collect()
    }
}

impl Subscriber for Recorder {
    fn enabled(&self, _metadata: &Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, _span: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }

    fn record(&self, _span: &Id, _values: &Record<'_>) {}

    fn record_follows_from(&self, _span: &Id, _follows: &Id) {}

    fn event(&self, event: &Event<'_>) {
        let mut line = Line::default();
        event.record(&mut line);
        // Nobody listens any more once the test is over.
        let _sent = self.lines.send(format!("{}: {}", event.metadata().target(), line.0));
    }

    fn enter(&self, _span: &Id) {}

    fn exit(&self, _span: &Id) {}
}

impl Visit for Line {
    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        // Writing to a text cannot fail.
        let _written = write!(self.0, "{field}={value:?} ");
    }
}

/// Returns the states that `first` and `second` do not have in common, each as both have it for an agent without a permission.
fn differences(first: &SelectionShell, second: &SelectionShell) -> Vec<String> {
    let pairs = first.read_as_agent().into_iter().zip(second.read_as_agent());
    pairs.filter(|(one, other)| one != other).map(|((id, one), (_, other))| format!("{id}:\n  {one}\n  {other}")).collect()
}

/// Covers DEBUGRUN-082 (Why a command failed) for the box of Quick Find: one selection is an expression and the other is none. No state tells an agent which of
/// the two it is.
///
/// What is wrong: `standingText` of the status bar says that the number of matches is withheld when there is one, and is null when the text is no expression.
#[test]
fn states_when_the_withheld_text_in_the_box_is_no_expression_should_not_tell_an_agent() {
    // Arrange
    let [valid, invalid] = ["carts", "cart("].map(|selected| SelectionShell::new(selected).expect("the workbench opens"));

    // Act
    let outcomes = [&valid, &invalid].map(|selection| selection.run("quick-find.set-choice", &[("choice", "useRegularExpressions"), ("value", "true")]));
    let told = differences(&valid, &invalid);

    // Assert
    assert_eq!(outcomes, [CommandOutcome::Completed, CommandOutcome::Completed]);
    assert!(told.is_empty(), "states that tell it:\n{}", told.join("\n"));
}

/// Covers DEBUGRUN-082 (Why a command failed) for the controls of the window Find in Files: one selection is an expression and the other is none. The window
/// does not tell an agent which of the two it is.
///
/// What is wrong: `isEnabled` of the buttons that search is false in `find-in-files.window` when the withheld text is no expression.
#[test]
fn states_when_the_withheld_text_in_the_window_is_no_expression_should_not_tell_an_agent() {
    // Arrange
    let [valid, invalid] = ["carts", "cart("].map(|selected| {
        let selection = SelectionShell::new(selected).expect("the workbench opens");
        selection.run("quick-find.set-choice", &[("choice", "useRegularExpressions"), ("value", "true")]);
        selection
    });

    // Act
    let outcomes = [&valid, &invalid].map(|selection| selection.run("quick-find.find-in-files", &[]));
    let mut told = differences(&valid, &invalid);
    // The box over the output is still open, and the status bar is for the test of the box.
    told.retain(|difference| !difference.starts_with("shell.status-bar"));

    // Assert
    assert_eq!(outcomes, [CommandOutcome::Completed, CommandOutcome::Completed]);
    assert!(told.is_empty(), "states that tell it:\n{}", told.join("\n"));
}
/// Covers DEBUGRUN-082 (nothing of the text or its length): two selections differ in their length and in whether they are an expression. Whatever an agent runs
/// while one is in the box or in the window, it gets the same answer.
#[test]
fn commands_when_a_search_box_holds_the_withheld_text_should_answer_an_agent_alike() {
    const COMMANDS: [(&str, &[(&str, &str)]); 17] = [
        ("edit.copy", &[]),
        ("edit.cut", &[]),
        ("edit.undo", &[]),
        ("edit.redo", &[]),
        ("edit.quick-find", &[]),
        ("edit.quick-replace", &[]),
        ("edit.find-in-files", &[]),
        ("quick-find.find-next", &[]),
        ("quick-find.find-previous", &[]),
        ("quick-find.find-next-selected", &[]),
        ("quick-find.find-all", &[]),
        ("quick-find.replace-all", &[("newText", "sum")]),
        ("find-in-files.find-all", &[]),
        ("find-in-files.find-next", &[]),
        ("find-in-files.replace-all", &[("newText", "sum")]),
        ("edit.select-all", &[]),
        ("edit.delete", &[]),
    ];
    let mut told = Vec::new();
    for opens_window in [false, true] {
        // Arrange
        let [short, long] = ["cart", "carts and ropes("].map(|selected| {
            let selection = SelectionShell::new(selected).expect("the workbench opens");
            selection.run("quick-find.set-choice", &[("choice", "useRegularExpressions"), ("value", "true")]);
            if opens_window {
                selection.run("quick-find.find-in-files", &[]);
                assert!(selection.shell.is_in_find_in_files(), "the box of the window does not have the focus");
            }
            selection
        });

        for (id, pairs) in COMMANDS {
            // Act
            let [one, other] = [&short, &long].map(|selection| selection.without_folder(&told_by(&selection.run_as_agent(id, pairs))));

            // Assert
            if one != other {
                told.push(format!("window {opens_window}, {id}:\n  {one}\n  {other}"));
            }
        }
    }
    assert!(told.is_empty(), "commands that tell it:\n{}", told.join("\n"));
}

/// Covers DEBUGRUN-082 (such a text is never in a log): a person searches for a selection that is no expression, with the keys, in the box and in the window,
/// and is told what is wrong with it. No line of the log has a piece of it.
///
/// What is wrong: the outcome of a command holds the person's reason, and whoever runs a command logs the outcome in its form for debugging.
#[test]
fn log_when_a_command_fails_on_the_withheld_text_should_not_have_it() {
    const NO_EXPRESSION: &str = r"\p{token7413}";
    // Arrange
    let (sender, lines) = channel();
    let guard = set_default(Recorder { lines: sender });
    let mut selection = SelectionShell::new(NO_EXPRESSION).expect("the workbench opens");
    selection.run("quick-find.set-choice", &[("choice", "useRegularExpressions"), ("value", "true")]);

    // Act
    selection.press("f3");
    let of_person = selection.shell.state("shell.status-bar").to_string();
    selection.press("enter");
    selection.run("quick-find.find-in-files", &[]);
    let is_in_window = selection.shell.is_in_find_in_files();
    selection.press("enter f3 end x ctrl-z");
    drop(guard);
    let logged: Vec<String> = lines.try_iter().collect();

    // Assert
    assert!(is_in_window, "the keys do not reach the box of the window");
    assert!(of_person.contains(SECRET), "the reason does not repeat the text: {of_person}");
    assert!(logged.iter().any(|line| line.contains("outcome=")), "no outcome was logged: {} lines", logged.len());
    let telling: BTreeSet<&String> = logged.iter().filter(|line| line.contains(SECRET)).collect();
    assert!(telling.is_empty(), "lines with the text: {telling:#?}");
}

/// Covers DEBUGRUN-082 (one that was withheld is withheld again, so that Undo opens nothing): an agent deletes one letter of the withheld text in the box that
/// the person works in. The person types something else over it and takes that back. What is there again is most of the withheld text.
///
/// What is wrong: only what a person makes of the text is remembered, and the agent's change is not.
#[test]
fn states_when_an_agent_has_changed_the_box_should_withhold_what_undo_brings_back() {
    let mut told = Vec::new();
    for opens_window in [false, true] {
        // Arrange
        let mut selection = SelectionShell::new(SECRET).expect("the workbench opens");
        if opens_window {
            selection.run("quick-find.find-in-files", &[]);
            assert!(selection.shell.is_in_find_in_files(), "the box of the window does not have the focus");
        }
        selection.press("home");

        // Act
        let outcome = selection.run_as_agent("edit.delete", &[]);
        let after_agent = selection.holding("oken7413");
        selection.press("ctrl-a");
        selection.type_text("s");
        selection.press("ctrl-z");
        let state = selection.shell.state(if opens_window { "find-in-files.window" } else { "quick-find.boxes" }).to_string();
        let while_open = selection.holding("oken7413");
        selection.press("enter escape");
        let when_searched = selection.holding("oken7413");

        // Assert
        // Where the agent's change is refused or undone, the whole text is back, which has this part too.
        assert!(state.contains("oken7413"), "window {opens_window}: nothing came back after {outcome:?}: {state}");
        if !(after_agent.is_empty() && while_open.is_empty() && when_searched.is_empty()) {
            told.push(format!("window {opens_window}: {outcome:?}: at once {after_agent:?}, after Undo {while_open:?}, once searched {when_searched:?}"));
        }
    }
    assert!(told.is_empty(), "states that give the text:\n{}", told.join("\n"));
}

/// Covers DEBUGRUN-082 (How much is known): an agent searches for more texts than Rustide remembers. That pushes no withheld text out, so what the person
/// brings back with Undo is withheld.
#[test]
fn states_when_an_agent_has_searched_for_many_texts_should_withhold_what_undo_brings_back() {
    // Arrange
    let mut selection = SelectionShell::new(SECRET).expect("the workbench opens");
    selection.press("ctrl-a");
    selection.type_text("s");

    // Act
    selection.shell.context.update(|app| {
        CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), BTreeSet::new(), |agent_app| {
            for number in 0..1_100 {
                let arguments = CommandArguments::default().with("text", format!("t-{number}"));
                CommandDispatcher::run(CommandId::new("quick-find.find-next"), &arguments, agent_app);
            }
        });
    });
    selection.shell.settle();
    selection.press("ctrl-z");
    let boxes = selection.shell.state("quick-find.boxes").to_string();
    selection.press("enter escape");

    // Assert
    assert!(boxes.contains(SECRET), "the text did not come back: {boxes}");
    assert_eq!(selection.holding(SECRET), Vec::<&str>::new());
}

/// Covers DEBUGRUN-082 (a search for anything else is an ordinary one and is remembered): the person has searched for the withheld text, types another word
/// into the box over a document and goes on with it in the window Find in Files. An agent reads that word, and it is among the earlier searches.
///
/// What is wrong: the word that comes from the box is taken for a change of the last search, which the window would show, so one with the same first letter is
/// withheld.
#[test]
fn find_in_files_when_the_word_was_typed_into_the_box_should_not_compare_it_with_the_window() {
    // Arrange
    let mut selection = SelectionShell::new(SECRET).expect("the workbench opens");
    selection.press("enter escape");
    selection.shell.focus(Place::Document);
    selection.press("ctrl-end ctrl-f ctrl-a");
    selection.type_text("tomato");
    let in_box = selection.holding("tomato");

    // Act
    let outcome = selection.run("quick-find.find-in-files", &[]);
    let in_window = selection.holding("tomato");
    assert!(selection.shell.is_in_find_in_files(), "the box of the window does not have the focus");
    selection.press("enter");
    let searched = selection.shell.state("find-in-files.search");

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(in_box.contains(&"quick-find.boxes"), "the word is withheld in the box already: {in_box:?}");
    assert!(in_window.contains(&"find-in-files.window"), "the word is withheld in the window: {in_window:?}");
    assert_eq!(searched["earlierTexts"][0], "tomato", "{searched}");
}

/// Covers DEBUGRUN-082 (a text is withheld again when it was withheld in a box before): the person types the withheld text into the small box of an incremental
/// search. It is withheld as in the other boxes, and is not among the earlier searches.
///
/// What is wrong: what is typed there is never compared.
#[test]
fn incremental_search_when_the_withheld_text_is_typed_should_withhold_it_again() {
    // Arrange
    let mut selection = SelectionShell::new(SECRET).expect("the workbench opens");
    selection.press("escape");
    selection.shell.focus(Place::Document);

    // Act
    let outcome = selection.run("edit.incremental-search", &[]);
    selection.type_text(SECRET);
    let of_person = selection.shell.state("quick-find.boxes").to_string() + &selection.shell.state("quick-find.incremental").to_string();
    let while_typing = selection.holding(SECRET);
    selection.press("enter");
    let when_ended = selection.holding(SECRET);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!((while_typing, when_ended), (Vec::new(), Vec::new()), "states that give the text; the person sees {of_person}");
}

/// Covers DEBUGRUN-082 (a text that is withheld again) for two outputs that need different permissions: a person makes of a text of the second one exactly the
/// text of the first. An agent then needs the permission for the first one, too.
///
/// What is wrong: a text that is like the second one is not looked for among the known ones.
#[test]
fn take_typed_text_when_a_change_is_the_text_of_another_output_should_need_its_permission() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");
    let first = Guarded::new(SECRET.to_owned(), Some(&READ_PROGRAM_OUTPUT));
    let second = Guarded::new("token9".to_owned(), Some(&READ_THE_CLIPBOARD));

    // Act
    let typed = shell.context.update(|app| {
        SharedSearch::note_withheld(app, &first);
        SharedSearch::note_withheld(app, &second);
        SharedSearch::take_typed_text(app, &second, SECRET.to_owned())
    });

    // Assert
    let names: Vec<&str> = typed.needs().permissions().map(|permission| permission.name).collect();
    assert!(names.contains(&READ_PROGRAM_OUTPUT.name), "{names:?}");
}
