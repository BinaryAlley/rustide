//! Hostile-input tests for the ways on which a text of an output that is withheld from agents could leave it after a person has put it into a search box
//! (DEBUGRUN-082, OUTPUT-063, QUICKFIND-036, FINDFILES-062): by changing it, taking a change back, copying it for an agent, going to a message, replacing, and
//! by what the commands for withheld results answer. The output is one of the tests' own, because what is withheld goes by how an output was registered.

use std::{collections::BTreeSet, error::Error};

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, OutputService, READ_PROGRAM_OUTPUT, READ_THE_CLIPBOARD, StateRegistry};
use rustide_workspace::{FilePlace, OutputEntry, OutputMessage, OutputText, Severity};
use serde_json::Value;

use crate::edit_shell::{EditShell, Place, told_by};

/// The name of the output that is withheld.
const PRIVATE: &str = "Private";

/// The name of an output that everybody may read.
const PUBLIC: &str = "Public";

/// The word of the output that the person selects. It is nowhere else.
const SECRET: &str = "token7413";

/// What the clipboard holds before an agent does something.
const COPIED_BEFORE: &str = "copied before";

/// The workbench with a document, the withheld output, whose window has the focus, and one that everybody may read.
struct PrivateShell {
    /// The workbench with its window.
    shell: EditShell,
    /// The withheld output.
    output: OutputText,
}

/// Returns the entry of an output for the line `text`.
fn line(text: &str) -> OutputEntry {
    OutputEntry { text: text.to_owned(), project_number: None, message: None }
}

impl PrivateShell {
    /// Opens a document with `document` in it and writes `lines` to the withheld output, which the window shows.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up.
    fn new(document: &str, lines: &[&str]) -> Result<Self, Box<dyn Error>> {
        let shell = EditShell::new()?;
        shell.open("Shop.txt", document)?;
        shell.dock_find_in_files();
        let public = shell.context.update(|app| OutputService::register(app, PUBLIC))?;
        public.append([line("nothing private")]);
        let output = shell.context.update(|app| OutputService::register_sensitive(app, PRIVATE, &READ_PROGRAM_OUTPUT))?;
        output.append(lines.iter().map(|text| line(text)));
        shell.settle();
        shell.run("output.select-source", &[("name", PRIVATE)]);
        shell.run("view.output", &[]);
        shell.settle();
        Ok(Self { shell, output })
    }

    /// Sets up the shell with [`SECRET`] in the first line of the output, and lets the person select it and open the search box with it.
    ///
    /// # Errors
    ///
    /// Returns the error of [`Self::new`].
    fn with_selection_in_box(document: &str) -> Result<Self, Box<dyn Error>> {
        let mut private = Self::new(document, &[SECRET, "a rope"])?;
        private.press("ctrl-home shift-end ctrl-f");
        Ok(private)
    }

    /// Presses `keys`, each to its end.
    fn press(&mut self, keys: &str) {
        for key in keys.split(' ') {
            self.shell.press(key);
            self.shell.settle();
        }
    }

    /// Runs the command `id` with the arguments `pairs` as a person does, to its end.
    fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let outcome = self.shell.run(id, pairs);
        self.shell.settle();
        outcome
    }

    /// Runs `work` as an agent does for whom exactly the permissions `names_on` are on.
    fn for_agent<T>(&self, names_on: &[&'static str], work: impl FnOnce(&mut App) -> T) -> T {
        let names_on: BTreeSet<&'static str> = names_on.iter().copied().collect();
        let result = self.shell.context.update(|app| CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names_on, work));
        self.shell.settle();
        result
    }

    /// Runs the command `id` with the arguments `pairs` for an agent for whom exactly the permissions `names_on` are on.
    fn run_as_agent(&self, names_on: &[&'static str], id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        self.for_agent(names_on, |app| CommandDispatcher::run(CommandId::new(id), &arguments, app))
    }

    /// Returns every state as an agent without a permission reads it, by its id. The folder of the files, which no two shells share, has a name of its own in
    /// them.
    fn read_as_agent(&self) -> Vec<(&'static str, String)> {
        let states: Vec<(&'static str, Value)> =
            self.for_agent(&[], |app| StateRegistry::states(app).into_iter().map(|(id, _)| (id, StateRegistry::read(app, id).unwrap_or_default())).collect());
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

/// Returns the states that `first` and `second` do not have in common, each as both have it for an agent without a permission.
fn differences(first: &PrivateShell, second: &PrivateShell) -> Vec<String> {
    let pairs = first.read_as_agent().into_iter().zip(second.read_as_agent());
    pairs.filter(|(one, other)| one != other).map(|((id, one), (_, other))| format!("{id}:\n  {one}\n  {other}")).collect()
}

/// Covers DEBUGRUN-082 (three characters in a row, without regard to capitals): the person changes the withheld text in the box of Quick Find or in the window
/// Find in Files, and it still has a piece of it. No state gives it to an agent.
///
/// What is wrong: only the first and the last character are compared, and with regard to capitals.
#[test]
fn states_when_a_changed_text_shares_three_characters_should_still_keep_it_from_an_agent() {
    let mut told = Vec::new();
    for command in ["quick-find.set-choice", "find-in-files.set-choice"] {
        for changed in ["xken74y", "XOKENX", "TOKEN", "say 7413 now"] {
            // Arrange
            let mut private = PrivateShell::with_selection_in_box("a shop\n").expect("the workbench opens");
            let is_in_window = command.starts_with("find-in-files");
            if is_in_window {
                private.run("quick-find.find-in-files", &[]);
            }

            // Act
            let outcome = private.run(command, &[("choice", "text"), ("value", changed)]);
            if !is_in_window {
                // The box of the output is withheld as a whole. What was searched for is shown elsewhere too.
                private.press("enter");
            }

            // Assert
            assert_eq!(outcome, CommandOutcome::Completed, "{command}, {changed}");
            let holding = private.holding(changed);
            if !holding.is_empty() {
                told.push(format!("{command}, {changed}: {holding:?}"));
            }
        }
    }
    assert!(told.is_empty(), "states that give the changed text:\n{}", told.join("\n"));
}

/// Covers DEBUGRUN-082: a text is compared with the one that is withheld, not with what the box held in between, so two changes in a row do not open it.
///
/// What is wrong: each change is compared only with the text before it.
#[test]
fn states_when_the_text_is_changed_twice_should_still_compare_it_with_the_withheld_one() {
    // Arrange
    let mut private = PrivateShell::with_selection_in_box("a shop\n").expect("the workbench opens");

    // Act
    let outcomes = ["txyz", "zoken741"].map(|changed| private.run("quick-find.set-choice", &[("choice", "text"), ("value", changed)]));
    private.press("enter");

    // Assert
    assert_eq!(outcomes, [CommandOutcome::Completed, CommandOutcome::Completed]);
    assert_eq!(private.holding("zoken741"), Vec::<&str>::new());
}

/// Covers DEBUGRUN-082: the person empties the box or types something else, and takes that back with Ctrl+Z. The withheld text is in the box again, and is
/// withheld again, also as the last search and among the earlier ones.
///
/// What is wrong: the text that comes back is compared with the one that it replaces, so it counts as typed.
#[test]
fn states_when_the_person_takes_a_change_back_should_withhold_the_selection_again() {
    let mut told = Vec::new();
    for typed in ["", "s"] {
        // Arrange
        let mut private = PrivateShell::with_selection_in_box("a shop\n").expect("the workbench opens");
        private.press("ctrl-a delete");
        private.shell.window.simulate_input(typed);
        private.shell.settle();

        // Act
        private.press(if typed.is_empty() { "ctrl-z" } else { "ctrl-z ctrl-z" });
        let boxes = private.shell.state("quick-find.boxes").to_string();
        let while_open = private.holding(SECRET);
        private.press("enter escape");
        let when_closed = private.holding(SECRET);

        // Assert
        assert!(boxes.contains(SECRET), "\"{typed}\": the text did not come back: {boxes}");
        if !(while_open.is_empty() && when_closed.is_empty()) {
            told.push(format!("\"{typed}\": while it is open {while_open:?}, closed {when_closed:?}"));
        }
    }
    assert!(told.is_empty(), "states that give the selected text:\n{}", told.join("\n"));
}

/// Covers DEBUGRUN-082 (no search or copy gives an agent any of that text): the person's focus is in a search box with the withheld text. An agent that runs
/// Copy or Cut gets nothing of it onto the clipboard, from where it could paste it into a document with the permission Read The Clipboard alone.
///
/// What is wrong: the commands act on the text field that the person works in, which does not know that its text is withheld.
#[test]
fn copy_when_a_search_box_holds_the_withheld_text_should_give_an_agent_nothing() {
    let mut told = Vec::new();
    for (way, opens_window) in [("box", false), ("window", true)] {
        for id in ["edit.copy", "edit.cut"] {
            // Arrange
            let private = PrivateShell::with_selection_in_box("a shop\n").expect("the workbench opens");
            if opens_window {
                private.run("quick-find.find-in-files", &[]);
                assert!(private.shell.is_in_find_in_files(), "{id}: the box of the window does not have the focus");
            }
            private.shell.copy_to_clipboard(COPIED_BEFORE);

            // Act
            let outcome = private.run_as_agent(&[], id, &[]);
            let copied = private.shell.clipboard();
            let path = private.shell.folder().join("Shop.txt").to_string_lossy().into_owned();
            private.run_as_agent(&[READ_THE_CLIPBOARD.name], "edit.paste", &[("path", &path)]);
            let holding = private.holding(SECRET);

            // Assert
            if copied.as_deref() != Some(COPIED_BEFORE) || !holding.is_empty() {
                told.push(format!("{way}, {id}: {outcome:?}, the clipboard holds {copied:?}, and after pasting {holding:?} hold the text"));
            }
        }
    }
    assert!(told.is_empty(), "ways that give the withheld text:\n{}", told.join("\n"));
}

/// Covers DEBUGRUN-082 for the other commands that act on the field in use: an agent that deletes the withheld text there, takes that back and does it again
/// reads it in no state.
#[test]
fn undo_when_an_agent_runs_it_in_a_search_box_should_give_it_nothing() {
    // Arrange
    let private = PrivateShell::with_selection_in_box("a shop\n").expect("the workbench opens");
    let mut told = Vec::new();

    for id in ["edit.delete", "edit.undo", "edit.redo", "edit.undo", "edit.select-all"] {
        // Act
        let outcome = private.run_as_agent(&[], id, &[]);

        // Assert
        let holding = private.holding(SECRET);
        if !holding.is_empty() {
            told.push(format!("{id}, {outcome:?}: {holding:?}"));
        }
    }
    assert!(told.is_empty(), "states that give the selected text:\n{}", told.join("\n"));
}

/// Covers DEBUGRUN-082 with OUTPUT-063: a person goes to the place that a message of the withheld output names, and the status bar shows the message. It gives
/// an agent nothing of it.
///
/// What is wrong: the message goes into the status bar like one that everybody may read.
#[test]
fn go_to_message_when_a_person_runs_it_in_a_withheld_output_should_not_show_an_agent_the_message() {
    // Arrange
    let private = PrivateShell::new("a shop\n", &["a rope"]).expect("the workbench opens");
    let place = FilePlace { path: private.shell.folder().join("Shop.txt"), line: 0, column: Some(0) };
    let message = Some(OutputMessage { severity: Severity::Error, place: Some(place) });
    let entry = OutputEntry { text: format!("Shop.txt(1,1): error X1: {SECRET}"), project_number: None, message };
    private.output.append_with_summaries([(entry, Some(format!("error X1: {SECRET}")))]);
    private.shell.settle();

    // Act
    let outcome = private.run("output.go-to-message", &[("line", "1")]);
    let of_person = private.shell.state("shell.status-bar").to_string();
    let holding = private.holding(SECRET);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(of_person.contains(SECRET), "the person does not see the message: {of_person}");
    assert_eq!(holding, Vec::<&str>::new());
}

/// Covers DEBUGRUN-082: a person replaces what matches the withheld text in a document, with the box or in files. Neither what the step is called, nor a title,
/// a message or a result gives an agent the text that was looked for. The document has it in capitals only.
#[test]
fn states_when_a_person_replaces_the_withheld_text_should_not_give_it_to_an_agent() {
    for in_files in [false, true] {
        // Arrange
        let mut private = PrivateShell::with_selection_in_box("a TOKEN7413 b\n").expect("the workbench opens");
        private.press("escape");
        private.shell.focus(Place::Document);
        private.press("ctrl-end");

        // Act
        let outcome = if in_files {
            private.run("find-in-files.replace-all", &[("newText", "sum"), ("lookIn", "all-open-documents")])
        } else {
            private.press("ctrl-h");
            private.run("quick-find.set-choice", &[("choice", "newText"), ("value", "sum")]);
            private.run("quick-find.replace-all", &[])
        };

        // Assert
        assert_eq!(private.shell.text(), "a sum b\n", "in files: {in_files}: {outcome:?}");
        assert_eq!(private.holding(SECRET), Vec::<&str>::new(), "in files: {in_files}");
    }
}

/// Covers DEBUGRUN-082 with OUTPUT-063 for the moment when something else is shown: the box over the withheld output found three matches or one. Neither right
/// after an agent has chosen another output, nor once that is searched, nor after the solution was closed does any state tell which of the two it was.
#[test]
fn states_when_the_output_changes_under_an_open_box_should_not_tell_how_many_matches_it_had() {
    // Arrange
    let [many, single] = [["a cart", "one cart", "two cart"], ["a cart", "one rope", "two rope"]].map(|lines| {
        let mut private = PrivateShell::new("a shop\n", &lines).expect("the workbench opens");
        private.press("ctrl-home ctrl-f");
        private.run("quick-find.set-choice", &[("choice", "text"), ("value", "cart")]);
        private.press("enter");
        private
    });
    // An agent's next request can come before anything that waits has happened.
    let choose_and_read = |private: &PrivateShell| {
        let arguments = CommandArguments::default().with("name", PUBLIC);
        let context = &private.shell.context;
        let as_agent = |work: &dyn Fn(&mut App) -> String| {
            context.update(|app| CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), BTreeSet::new(), |agent_app| work(agent_app)))
        };
        let outcome = as_agent(&|app| told_by(&CommandDispatcher::run(CommandId::new("output.select-source"), &arguments, app)));
        let read = ["quick-find.boxes", "shell.status-bar"].map(|id| {
            let state = as_agent(&|app| StateRegistry::read(app, id).unwrap_or_default().to_string());
            private.without_folder(&state)
        });
        private.shell.settle();
        (outcome, read)
    };

    // Act
    let at_once = (choose_and_read(&many), choose_and_read(&single));
    let later = differences(&many, &single);
    for private in [&many, &single] {
        private.run("output.select-source", &[("name", PRIVATE)]);
        private.run("file.close-solution", &[]);
    }
    let when_closed = differences(&many, &single);

    // Assert
    assert_eq!(at_once.0, at_once.1, "states that tell it at once");
    assert!(later.is_empty(), "states that tell it once the other output is shown:\n{}", later.join("\n"));
    assert!(when_closed.is_empty(), "states that tell it once the solution is closed:\n{}", when_closed.join("\n"));
}

/// Covers DEBUGRUN-082 with FINDFILES-062 (whether there are results is not told either): the results of a withheld output are three or none. Whatever an agent
/// does with their window, it gets the same answer and reads the same states.
#[test]
fn commands_for_withheld_results_when_an_agent_runs_them_should_not_tell_whether_there_are_any() {
    const COMMANDS: [(&str, &[(&str, &str)]); 17] = [
        ("find-in-files.search-results", &[("text", "cart")]),
        ("find-in-files.filter-results", &[("filter", "open-documents")]),
        ("find-in-files.sort-results", &[("column", "code"), ("direction", "up")]),
        ("find-in-files.filter-column", &[("column", "file"), ("isShown", "false")]),
        ("find-in-files.show-column-filter", &[("column", "file")]),
        ("find-in-files.group-by", &[("grouping", "none")]),
        ("find-in-files.toggle-grouping", &[("level", "file")]),
        ("find-in-files.list-view", &[]),
        ("find-in-files.clear-all-filters", &[]),
        ("find-in-files.next-result", &[]),
        ("find-in-files.previous-result", &[]),
        ("find-in-files.copy", &[]),
        ("find-in-files.stop", &[]),
        ("find-in-files.refresh", &[]),
        ("find-in-files.keep-results", &[]),
        ("find-in-files.find-all", &[("text", "shop"), ("lookIn", "all-open-documents"), ("appendResults", "true")]),
        ("find-in-files.show-results", &[("window", "1")]),
    ];
    // Arrange
    let [having, lacking] = [["a cart", "one cart", "two cart"], ["a rope", "one rope", "two rope"]].map(|lines| {
        let mut private = PrivateShell::new("a shop\n", &lines).expect("the workbench opens");
        private.press("ctrl-home ctrl-f");
        private.run("quick-find.set-choice", &[("choice", "text"), ("value", "cart")]);
        private.run("quick-find.find-all", &[]);
        private
    });
    let mut told = Vec::new();

    for (id, pairs) in COMMANDS {
        // Act
        let [one, other] = [&having, &lacking].map(|private| private.without_folder(&told_by(&private.run_as_agent(&[], id, pairs))));

        // Assert
        if one != other {
            told.push(format!("{id} answers {one} or {other}"));
        }
        told.extend(differences(&having, &lacking).into_iter().map(|difference| format!("after {id}: {difference}")));
    }
    assert!(told.is_empty(), "what tells it:\n{}", told.join("\n"));
}

/// Covers DEBUGRUN-082 (a person is never affected): a person selects something in the withheld output that is no regular expression, while those are on. Find
/// All tells the person what is wrong with it in the same words as for a text that was typed.
///
/// What is wrong: the person gets a sentence that names no reason, too.
#[test]
fn find_all_when_the_selection_is_no_expression_should_tell_the_person_why() {
    // Arrange
    let mut private = PrivateShell::new("a shop\n", &["cart(", "a rope"]).expect("the workbench opens");
    private.press("ctrl-home shift-end ctrl-f enter");
    let expressions = [("useRegularExpressions", "true"), ("lookIn", "all-open-documents")];

    // Act
    let of_selection = private.run("find-in-files.find-all", &expressions);
    let of_typed = private.run("find-in-files.find-all", &[&expressions[..], &[("text", "cart(")]].concat());

    // Assert
    assert!(matches!(&of_typed, CommandOutcome::Failed { .. }), "{of_typed:?}");
    assert_eq!(of_selection, of_typed);
}

/// Covers DEBUGRUN-082 with OUTPUT-063: a person has selected the text in the withheld output and works there. Whatever an agent runs that takes a selection,
/// it reads the text in no state and has nothing of it on the clipboard.
#[test]
fn commands_for_a_selection_when_it_is_in_a_withheld_output_should_give_an_agent_nothing() {
    const COMMANDS: [&str; 10] = [
        "edit.copy",
        "output.copy",
        "edit.cut",
        "edit.select-all",
        "edit.quick-find",
        "edit.quick-replace",
        "quick-find.find-next-selected",
        "quick-find.find-previous-selected",
        "edit.find-in-files",
        "quick-find.find-in-files",
    ];
    let mut told = Vec::new();
    for id in COMMANDS {
        // Arrange
        let mut private = PrivateShell::new("a shop\n", &[SECRET, "a rope"]).expect("the workbench opens");
        private.press("ctrl-home shift-end");
        private.shell.copy_to_clipboard(COPIED_BEFORE);

        // Act
        let outcome = private.run_as_agent(&[], id, &[]);

        // Assert
        assert_ne!(outcome, CommandOutcome::Unknown, "{id}");
        let (copied, holding) = (private.shell.clipboard(), private.holding(SECRET));
        if copied.as_deref() != Some(COPIED_BEFORE) || !holding.is_empty() || told_by(&outcome).contains(SECRET) {
            told.push(format!("{id}: {}, the clipboard holds {copied:?}, states {holding:?}", told_by(&outcome)));
        }
    }
    assert!(told.is_empty(), "ways that give the selected text:\n{}", told.join("\n"));
}

/// Covers DEBUGRUN-082 (a search for anything else is an ordinary one and is remembered): the person removes the withheld text at once or letter by letter,
/// and types a word that begins like it. An agent reads that word, and it is among the earlier searches.
#[test]
fn states_when_the_person_types_another_word_should_remember_it_and_give_it_to_an_agent() {
    for removing in ["ctrl-a delete", "end backspace backspace backspace backspace backspace backspace backspace backspace backspace"] {
        for typed in ["shop", "total", "Tomato"] {
            // Arrange
            let mut private = PrivateShell::with_selection_in_box("a shop\n").expect("the workbench opens");
            private.press(removing);

            // Act
            private.shell.window.simulate_input(typed);
            private.shell.settle();
            private.press("enter escape");

            // Assert
            let search = private.for_agent(&[], |app| StateRegistry::read(app, "find-in-files.search").unwrap_or_default());
            assert_eq!((&search["text"], &search["earlierTexts"][0]), (&Value::from(typed), &Value::from(typed)), "{removing}, {typed}: {search}");
            assert_eq!(private.holding(SECRET), Vec::<&str>::new(), "{removing}, {typed}");
        }
    }
}

/// Covers DEBUGRUN-082 (one that was withheld in a box before is withheld again): what comes back with Ctrl+Z is a changed form that has only its first letter
/// in common with the selection.
#[test]
fn states_when_a_change_back_to_a_changed_form_is_taken_should_withhold_that_again() {
    // Arrange
    let mut private = PrivateShell::with_selection_in_box("a shop\n").expect("the workbench opens");
    private.press("home right shift-end");
    private.shell.window.simulate_input("xyz");
    private.shell.settle();
    private.press("ctrl-a delete");
    private.shell.window.simulate_input("shop");
    private.shell.settle();

    // Act
    private.press("ctrl-a delete ctrl-z ctrl-z ctrl-z ctrl-z ctrl-z ctrl-z");
    let boxes = private.shell.state("quick-find.boxes").to_string();
    private.press("enter escape");

    // Assert
    assert!(boxes.contains("txyz"), "the changed form did not come back: {boxes}");
    assert_eq!(private.holding("txyz"), Vec::<&str>::new());
}

/// Covers DEBUGRUN-082 (Copying): an agent is refused with the name of the permission and changes nothing in the box, and with the permission it copies. A
/// person copies and cuts as ever.
#[test]
fn copy_and_cut_when_a_search_box_holds_the_withheld_text_should_only_refuse_an_agent() {
    for (opens_window, state) in [(false, "quick-find.boxes"), (true, "find-in-files.window")] {
        // Arrange
        let private = PrivateShell::with_selection_in_box("a shop\n").expect("the workbench opens");
        if opens_window {
            private.run("quick-find.find-in-files", &[]);
            assert!(private.shell.is_in_find_in_files(), "the box of the window does not have the focus");
        }
        private.shell.copy_to_clipboard(COPIED_BEFORE);

        // Act
        let refused = ["edit.copy", "edit.cut"].map(|id| private.run_as_agent(&[], id, &[]));
        let shown = private.shell.state(state);
        let allowed = private.run_as_agent(&[READ_PROGRAM_OUTPUT.name], "edit.copy", &[]);
        let copied_by_agent = private.shell.clipboard();
        private.shell.copy_to_clipboard(COPIED_BEFORE);
        let copied = (private.run("edit.copy", &[]), private.shell.clipboard());
        private.shell.copy_to_clipboard(COPIED_BEFORE);
        let cut = (private.run("edit.cut", &[]), private.shell.clipboard());

        // Assert
        for outcome in refused {
            assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains(READ_PROGRAM_OUTPUT.name)), "{state}: {outcome:?}");
        }
        assert!(shown.to_string().contains(SECRET), "{state}: the refused command changed the box: {shown}");
        assert_eq!((allowed, copied_by_agent.as_deref()), (CommandOutcome::Completed, Some(SECRET)), "{state}");
        assert_eq!(copied, (CommandOutcome::Completed, Some(SECRET.to_owned())), "{state}");
        assert_eq!(cut, (CommandOutcome::Completed, Some(SECRET.to_owned())), "{state}");
        assert!(!private.shell.state(state).to_string().contains(SECRET), "{state}: the text was not cut");
    }
}

/// Covers DEBUGRUN-082 (Copying): the person has typed something else into the box. An agent that takes this back would have the withheld text there again,
/// where it could copy it, so it is refused, and the person can do it.
#[test]
fn undo_when_a_step_brings_the_withheld_text_back_should_only_refuse_an_agent() {
    // Arrange
    let mut private = PrivateShell::with_selection_in_box("a shop\n").expect("the workbench opens");
    private.press("ctrl-a");
    private.shell.window.simulate_input("s");
    private.shell.settle();

    // Act
    let refused = private.run_as_agent(&[], "edit.undo", &[]);
    private.shell.copy_to_clipboard(COPIED_BEFORE);
    private.run_as_agent(&[], "edit.select-all", &[]);
    private.run_as_agent(&[], "edit.copy", &[]);
    let (copied, holding) = (private.shell.clipboard(), private.holding(SECRET));
    let of_person = private.run("edit.undo", &[]);

    // Assert
    assert!(matches!(&refused, CommandOutcome::Failed { message } if message.contains(READ_PROGRAM_OUTPUT.name)), "{refused:?}");
    assert_eq!((copied.as_deref(), holding), (Some("s"), Vec::new()));
    assert_eq!(of_person, CommandOutcome::Completed);
    let boxes = private.shell.state("quick-find.boxes").to_string();
    assert!(boxes.contains(SECRET), "the text did not come back: {boxes}");
}

/// Covers DEBUGRUN-082 (Why a command failed): the person reads in the status bar what is wrong with the selected text as an expression, and an agent neither
/// that nor that there is such a reason.
#[test]
fn status_bar_when_the_selection_is_no_expression_should_tell_only_the_person_why() {
    // Arrange
    let mut private = PrivateShell::new("a shop\n", &["cart(", "a rope"]).expect("the workbench opens");
    private.press("ctrl-home shift-end ctrl-f enter");
    let before = private.for_agent(&[], |app| StateRegistry::read(app, "shell.status-bar").unwrap_or_default());

    // Act
    let outcome = private.run("find-in-files.find-all", &[("useRegularExpressions", "true"), ("lookIn", "all-open-documents")]);
    let of_person = private.shell.state("shell.status-bar").to_string();
    let of_agent = private.for_agent(&[], |app| StateRegistry::read(app, "shell.status-bar").unwrap_or_default());

    // Assert
    let CommandOutcome::Failed { message } = outcome else { panic!("the search began: {outcome:?}") };
    let sentence = Value::from(message).to_string();
    assert!(of_person.contains(sentence.trim_matches('"')), "{sentence}: {of_person}");
    assert_eq!(of_agent, before);
}

/// Covers DEBUGRUN-082 (Why a command failed) with OUTPUT-063: a person runs a command on the withheld output that has nothing to act on there. The person
/// reads why, and for an agent the status bar is as before.
#[test]
fn status_bar_when_a_command_finds_nothing_in_a_withheld_output_should_tell_only_the_person() {
    const COMMANDS: [(&str, &[(&str, &str)]); 2] = [("output.go-to-message", &[("line", "0")]), ("quick-find.find-next-selected", &[])];
    for (id, pairs) in COMMANDS {
        // Arrange
        let mut private = PrivateShell::new("a shop\n", &["", "a rope"]).expect("the workbench opens");
        private.press("ctrl-home");
        let before = private.for_agent(&[], |app| StateRegistry::read(app, "shell.status-bar").unwrap_or_default());

        // Act
        let outcome = private.run(id, pairs);
        let of_person = private.shell.state("shell.status-bar").to_string();
        let of_agent = private.for_agent(&[], |app| StateRegistry::read(app, "shell.status-bar").unwrap_or_default());

        // Assert
        let CommandOutcome::Failed { message } = outcome else { panic!("{id} did something: {outcome:?}") };
        assert!(of_person.contains(Value::from(message.as_str()).to_string().trim_matches('"')), "{id}: {message}: {of_person}");
        assert_eq!(of_agent, before, "{id}");
    }
}
