//! Hostile-input tests for the text fields that hold a text which is withheld from agents (DEBUGRUN-082): what an agent that changes one, undoes in one or
//! reads about one learns, and that a person still gets what an ordinary field gives. The output is one of the tests' own.

use std::error::Error;

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, OutputService, READ_PROGRAM_OUTPUT, READ_THE_CLIPBOARD, StateRegistry};
use rustide_workspace::OutputEntry;
use serde_json::Value;

use crate::edit_shell::{EditShell, Place};

/// The name of the output that is withheld.
const PRIVATE: &str = "Private";

/// The word of the output that the person selects. It is nowhere else.
const SECRET: &str = "token7413";

/// The box that the person works in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SearchBox {
    /// The one of Quick Find.
    QuickFind,
    /// The one of the window Find in Files.
    FindInFiles,
}

/// The workbench with a search box that holds a text out of a withheld output.
struct BoxShell {
    /// The workbench with its window.
    shell: EditShell,
}

impl SearchBox {
    /// Both boxes.
    const ALL: [Self; 2] = [Self::QuickFind, Self::FindInFiles];

    /// Returns the id of the state of the box.
    const fn state(self) -> &'static str {
        match self {
            Self::QuickFind => "quick-find.boxes",
            Self::FindInFiles => "find-in-files.window",
        }
    }
}

impl BoxShell {
    /// Opens a document, writes `selected` to the withheld output, and lets the person select it and open `search_box` with it.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up.
    fn new(selected: &str, search_box: SearchBox) -> Result<Self, Box<dyn Error>> {
        let shell = EditShell::new()?;
        shell.open("Shop.txt", "a shop\n")?;
        let output = shell.context.update(|app| OutputService::register_sensitive(app, PRIVATE, &READ_PROGRAM_OUTPUT))?;
        output.append([OutputEntry { text: selected.to_owned(), project_number: None, message: None }]);
        shell.settle();
        let mut opened = Self { shell };
        if search_box == SearchBox::FindInFiles {
            // It floats in a window of its own at first, which the keys of the tests do not reach.
            opened.shell.run("edit.find-in-files", &[]);
            opened.shell.run("window.dock", &[("toolWindow", "find-in-files")]);
            opened.shell.settle();
        }
        opened.shell.run("output.select-source", &[("name", PRIVATE)]);
        opened.shell.run("view.output", &[]);
        opened.press("ctrl-home shift-end ctrl-f");
        if search_box == SearchBox::FindInFiles {
            opened.shell.run("quick-find.find-in-files", &[]);
        }
        opened.shell.settle();
        Ok(opened)
    }

    /// Presses `keys`, each to its end.
    fn press(&mut self, keys: &str) {
        for key in keys.split(' ') {
            self.shell.press(key);
            self.shell.settle();
        }
    }

    /// Runs the command `id` with the arguments `pairs` for an agent with the permissions `names_on`.
    fn run_as_agent(&self, names_on: &[&'static str], id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let outcome = self.shell.context.update(|app| {
            CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names_on.iter().copied().collect(), |agent_app| {
                CommandDispatcher::run(CommandId::new(id), &arguments, agent_app)
            })
        });
        self.shell.settle();
        outcome
    }

    /// Returns every state as an agent without a permission reads it, by its id, with a fixed name in the place of the folder of the files.
    fn read_as_agent(&self) -> Vec<(&'static str, String)> {
        let states: Vec<(&'static str, Value)> = self.shell.context.update(|app| {
            CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), [].into(), |agent_app| {
                StateRegistry::states(agent_app).into_iter().map(|(id, _)| (id, StateRegistry::read(agent_app, id).unwrap_or_default())).collect()
            })
        });
        let folder = self.shell.folder().to_string_lossy().into_owned();
        let without_folder = |text: &str| text.replace(&folder.replace('\\', "\\\\"), "the-folder").replace(&folder, "the-folder");
        states.into_iter().map(|(id, state)| (id, without_folder(&state.to_string()))).collect()
    }

    /// Returns the ids of the states that hold `text` for an agent without a permission.
    fn holding(&self, text: &str) -> Vec<&'static str> {
        self.read_as_agent().into_iter().filter(|(_, state)| state.contains(text)).map(|(id, _)| id).collect()
    }
}

/// Returns the message of `outcome`, or an empty text when it is no failure.
fn message_of(outcome: &CommandOutcome) -> &str {
    match outcome {
        CommandOutcome::Failed { message } | CommandOutcome::NotImplemented { message } => message,
        CommandOutcome::Completed | CommandOutcome::Started { .. } | CommandOutcome::Asked { .. } | CommandOutcome::Unknown => "",
    }
}

/// Covers DEBUGRUN-082 (Changing, Copying): two texts differ in their length, in what the person did to them and in where the caret is. Every command that
/// changes a field or takes its text or steps is refused to an agent with the same words, which name the permission. The agent may read the clipboard, which
/// Paste needs besides.
#[test]
fn commands_when_an_agent_runs_them_in_a_field_with_the_text_should_be_refused_alike() {
    const COMMANDS: [(&str, &[(&str, &str)]); 10] = [
        ("edit.delete", &[]),
        ("edit.paste", &[]),
        ("edit.cut", &[]),
        ("edit.copy", &[]),
        ("edit.undo", &[]),
        ("edit.redo", &[]),
        ("edit.undo-steps", &[("count", "9")]),
        ("edit.redo-steps", &[("count", "9")]),
        ("edit.undo-list", &[]),
        ("edit.redo-list", &[]),
    ];
    for search_box in SearchBox::ALL {
        // Arrange
        let mut untouched = BoxShell::new(SECRET, search_box).expect("the workbench opens");
        let mut changed = BoxShell::new("token7413 and more", search_box).expect("the workbench opens");
        for shell in [&mut untouched, &mut changed] {
            shell.shell.copy_to_clipboard("pasted");
        }
        changed.press("end x y ctrl-z");

        for (id, pairs) in COMMANDS {
            // Act
            let [one, other] = [&untouched, &changed].map(|shell| shell.run_as_agent(&[READ_THE_CLIPBOARD.name], id, pairs));

            // Assert
            assert!(message_of(&one).contains(READ_PROGRAM_OUTPUT.name), "{search_box:?}, {id}: {}", message_of(&one));
            assert!(one == other, "{search_box:?}, {id}: {} / {}", message_of(&one), message_of(&other));
        }
    }
}

/// Covers DEBUGRUN-082 (Copying): how often a person changed the withheld text, whether something was taken back and where the caret is changes no state that
/// an agent reads.
#[test]
fn states_when_the_person_has_changed_the_withheld_text_should_not_tell_an_agent() {
    for search_box in SearchBox::ALL {
        // Arrange
        let untouched = BoxShell::new(SECRET, search_box).expect("the workbench opens");
        let mut changed = BoxShell::new(SECRET, search_box).expect("the workbench opens");

        // Act
        changed.press("end x y ctrl-z");

        // Assert
        let pairs = untouched.read_as_agent().into_iter().zip(changed.read_as_agent());
        let told: Vec<String> = pairs.filter(|(one, other)| one != other).map(|((id, one), (_, other))| format!("{id}:\n  {one}\n  {other}")).collect();
        assert!(told.is_empty(), "{search_box:?}, states that tell it:\n{}", told.join("\n"));
    }
}

/// Covers DEBUGRUN-082 (Changing): an agent with the permission deletes a letter. Once the permission is off and the person has typed something else and taken
/// it back, what the agent left is withheld.
#[test]
fn states_when_the_permission_was_on_for_the_change_should_withhold_what_undo_brings_back() {
    for search_box in SearchBox::ALL {
        // Arrange
        let mut opened = BoxShell::new(SECRET, search_box).expect("the workbench opens");
        opened.press("home");

        // Act
        let outcome = opened.run_as_agent(&[READ_PROGRAM_OUTPUT.name], "edit.delete", &[]);
        opened.press("ctrl-a s ctrl-z");
        let state = opened.shell.state(search_box.state()).to_string();
        let while_open = opened.holding("oken7413");

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{search_box:?}: {}", message_of(&outcome));
        assert!(state.contains("oken7413") && !state.contains(SECRET), "{search_box:?}: {state}");
        assert_eq!(while_open, Vec::<&str>::new(), "{search_box:?}");
    }
}

/// A command does not say that it is done when there is nothing to delete behind the caret (AGENTS.md rule 30), and a person is refused nothing else.
#[test]
fn delete_when_a_person_has_the_caret_at_the_end_should_not_say_that_it_is_done() {
    // Arrange
    let mut opened = BoxShell::new(SECRET, SearchBox::QuickFind).expect("the workbench opens");

    // Act
    opened.press("end");
    let at_end = opened.shell.run("edit.delete", &[]);
    opened.press("home");
    let at_start = opened.shell.run("edit.delete", &[]);

    // Assert
    assert_ne!(at_end, CommandOutcome::Completed);
    assert_eq!(at_start, CommandOutcome::Completed);
    assert!(opened.shell.state("quick-find.boxes").to_string().contains("\"oken7413\""));
}

/// Covers DEBUGRUN-082 (Searches): while an incremental search looks for the withheld text, its state tells an agent only that it is withheld, and not whether
/// the text is found. The last text of such a search stays withheld when the next one takes it up again.
#[test]
fn incremental_state_when_the_text_is_withheld_should_tell_an_agent_only_that() {
    // Arrange
    let mut opened = BoxShell::new(SECRET, SearchBox::QuickFind).expect("the workbench opens");
    opened.press("escape");
    opened.shell.focus(Place::Document);
    opened.shell.run("edit.incremental-search", &[]);
    opened.shell.window.simulate_input(SECRET);
    opened.shell.settle();
    let state = |shell: &BoxShell| {
        let read = |app: &mut gpui::App| {
            CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), [].into(), |agent_app| {
                StateRegistry::read(agent_app, "quick-find.incremental-search").unwrap_or_default()
            })
        };
        shell.shell.context.update(read)
    };

    // Act
    let of_agent = state(&opened);
    let of_person = opened.shell.state("quick-find.incremental-search");
    opened.press("enter");
    opened.shell.run("edit.incremental-search", &[]);
    opened.shell.run("edit.incremental-search", &[]);
    let taken_up = (opened.shell.state("quick-find.incremental-search"), opened.holding(SECRET));

    // Assert
    assert_eq!((&of_person["text"], &of_person["isFound"]), (&SECRET.into(), &false.into()));
    assert!(of_agent["withheld"].as_str().is_some_and(|words| words.contains(READ_PROGRAM_OUTPUT.name)), "{of_agent}");
    assert_eq!((&of_agent["text"], &of_agent["isFound"]), (&Value::Null, &Value::Null));
    assert_eq!((&taken_up.0["text"], taken_up.1), (&SECRET.into(), Vec::new()));
}
