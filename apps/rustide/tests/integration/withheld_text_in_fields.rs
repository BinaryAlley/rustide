//! Hostile-input tests for the text fields that hold a text which is withheld from agents (DEBUGRUN-082): what an agent that changes one, undoes in one or
//! reads about one learns, and that a person still gets what an ordinary field gives. The output is one of the tests' own.

use std::error::Error;

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, OutputService, READ_PROGRAM_OUTPUT, READ_THE_CLIPBOARD, StateRegistry};
use rustide_workspace::OutputEntry;
use serde_json::Value;

use crate::edit_shell::{EditShell, Place, message_of, told_by};

/// The name of the output that is withheld.
const PRIVATE: &str = "Private";

/// The word of the output that the person selects. It is nowhere else.
const SECRET: &str = "token7413";

/// What an agent does in a box with the word "shop", while "pasted" is on the clipboard: the keys that a person has pressed before, the command, and the text
/// that it makes.
const CHANGES_OF_AGENT: [(&str, &str, &str); 2] = [("ctrl-a", "edit.paste", "pasted"), ("home", "edit.delete", "hop")];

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
        shell.dock_find_in_files();
        let mut opened = Self { shell };
        opened.open(search_box);
        if search_box == SearchBox::FindInFiles && !opened.shell.is_in_find_in_files() {
            return Err("the box of the window Find in Files does not have the focus".into());
        }
        Ok(opened)
    }

    /// Opens `search_box` with the withheld text and lets the person type another word over it, which everybody may read.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up.
    fn with_other_word(search_box: SearchBox) -> Result<Self, Box<dyn Error>> {
        let mut opened = Self::new(SECRET, search_box)?;
        opened.press("ctrl-a");
        opened.shell.window.simulate_input("shop");
        opened.shell.settle();
        Ok(opened)
    }

    /// Lets the person select the text of the withheld output and open `search_box` with it.
    fn open(&mut self, search_box: SearchBox) {
        self.shell.run("output.select-source", &[("name", PRIVATE)]);
        self.shell.run("view.output", &[]);
        self.press("ctrl-home shift-end ctrl-f");
        if search_box == SearchBox::FindInFiles {
            self.shell.run("quick-find.find-in-files", &[]);
        }
        self.shell.settle();
    }

    /// Returns whether `search_box` shows `text`, and nothing else, as a person sees it.
    fn shows(&self, search_box: SearchBox, text: &str) -> bool {
        let state = self.shell.state(search_box.state());
        match search_box {
            SearchBox::QuickFind => state.as_array().is_some_and(|boxes| boxes.iter().any(|one| one["isOpen"] == true && one["text"] == text)),
            SearchBox::FindInFiles => state.get("text").is_some_and(|shown| shown == text),
        }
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
        let outcome = self.start_as_agent(names_on, id, pairs);
        self.shell.settle();
        outcome
    }

    /// Runs a command as [`Self::run_as_agent`] does, and lets happen what follows at once, but not what waits for a moment.
    fn start_as_agent(&self, names_on: &[&'static str], id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let outcome = self.shell.context.update(|app| {
            CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names_on.iter().copied().collect(), |agent_app| {
                CommandDispatcher::run(CommandId::new(id), &arguments, agent_app)
            })
        });
        self.shell.context.run_until_parked();
        outcome
    }

    /// Returns every state as an agent without a permission reads it, by its id, with a fixed name in the place of the folder of the files.
    fn read_as_agent(&self) -> Vec<(&'static str, String)> {
        self.read_some_as_agent(|_| true)
    }

    /// Returns the states whose id `is_read` accepts, as [`Self::read_as_agent`] does.
    fn read_some_as_agent(&self, is_read: impl Fn(&str) -> bool) -> Vec<(&'static str, String)> {
        let states: Vec<(&'static str, Value)> = self.shell.context.update(|app| {
            CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), [].into(), |agent_app| {
                let ids = StateRegistry::states(agent_app).into_iter().map(|(id, _)| id).filter(|id| is_read(id));
                ids.map(|id| (id, StateRegistry::read(agent_app, id).unwrap_or_default())).collect()
            })
        });
        states.into_iter().map(|(id, state)| (id, self.without_folder(&state.to_string()))).collect()
    }

    /// Returns `text` with a fixed name in the place of the folder of the files, as it is and as JSON writes it.
    fn without_folder(&self, text: &str) -> String {
        let folder = self.shell.folder().to_string_lossy().into_owned();
        text.replace(&folder.replace('\\', "\\\\"), "the-folder").replace(&folder, "the-folder")
    }

    /// Returns the ids of the states that hold `text` for an agent without a permission.
    fn holding(&self, text: &str) -> Vec<&'static str> {
        self.read_as_agent().into_iter().filter(|(_, state)| state.contains(text)).map(|(id, _)| id).collect()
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
        // The state of Quick Find tells what the search looks for, so the person takes the text out of the field itself.
        untouched.press("ctrl-a ctrl-c");
        assert_eq!(untouched.shell.clipboard().as_deref(), Some(SECRET), "{search_box:?}: a refused command changed the field");
    }
}

/// Runs every command as an agent without a permission would, in two workbenches whose `search_box` holds a withheld text. The texts differ in their length
/// and in whether they are an expression. Returns what tells the agent something of them, and what changed the box of the person.
#[expect(clippy::expect_used, reason = "a workbench that does not open must fail the test")]
#[track_caller]
fn told_by_every_command(search_box: SearchBox) -> Vec<String> {
    const TEXTS: [&str; 2] = [SECRET, "token7413 and more("];
    // It ends the program, and with it the test.
    const LEFT_OUT: &str = "file.exit";
    // Reading every state takes long, so after most commands only those are read that tell of the boxes and of what was searched.
    const ALL_STATES_AFTER: usize = 40;
    let tells_of_search = |id: &str| id.starts_with("quick-find.") || id.starts_with("find-in-files.") || id == "shell.status-bar";
    let mut shells = TEXTS.map(|text| BoxShell::new(text, search_box).expect("the workbench opens"));
    let commands = shells[0].shell.context.update(|app| CommandDispatcher::commands(app));
    assert!(commands.len() > 100, "{} commands", commands.len());
    let mut told = Vec::new();
    for (index, id) in commands.iter().map(|command| command.id.as_str()).filter(|id| *id != LEFT_OUT).enumerate() {
        let [answer, other_answer] = shells.each_ref().map(|shell| shell.without_folder(&told_by(&shell.start_as_agent(&[], id, &[]))));
        if answer != other_answer {
            told.push(format!("{id} answers {answer} or {other_answer}"));
        }
        let reads_all = index % ALL_STATES_AFTER == 0;
        if reads_all {
            for shell in &shells {
                shell.shell.settle();
            }
        }
        let [one, other] = shells.each_ref().map(|shell| shell.read_some_as_agent(|state| reads_all || tells_of_search(state)));
        let differing = one.iter().zip(&other).filter(|(left, right)| left != right);
        told.extend(differing.map(|((state, left), (_, right))| format!("after {id}, {state}:\n  {left}\n  {right}")));
        let holding = one.iter().chain(&other).filter(|(_, state)| state.contains(SECRET));
        told.extend(holding.map(|(state, _)| format!("after {id}, {state} holds the text")));
        for (shell, text) in shells.iter_mut().zip(TEXTS) {
            let is_shown = shell.shows(search_box, text);
            let is_there = search_box == SearchBox::FindInFiles || shell.shell.state(search_box.state()).to_string().contains("\"isOpen\":true");
            if is_there && !is_shown {
                told.push(format!("{id} changed the box with \"{text}\""));
            }
            // The next command finds the person in the box again.
            if !is_shown || (search_box == SearchBox::FindInFiles && !shell.shell.is_in_find_in_files()) {
                shell.open(search_box);
                assert!(shell.shows(search_box, text), "{search_box:?}: the box does not open again after {id}");
            }
        }
    }
    told
}

/// Covers DEBUGRUN-082 for every command that there is: whichever one an agent without a permission runs while the withheld text is in the box of Quick Find,
/// it learns nothing of it and does not change the box.
#[test]
fn commands_when_an_agent_runs_every_one_beside_quick_find_should_neither_tell_nor_change_the_text() {
    // Act
    let told = told_by_every_command(SearchBox::QuickFind);

    // Assert
    assert!(told.is_empty(), "{}", told.join("\n"));
}

/// Covers DEBUGRUN-082 for every command that there is, as for Quick Find, while the withheld text is in the window Find in Files.
#[test]
fn commands_when_an_agent_runs_every_one_beside_find_in_files_should_neither_tell_nor_change_the_text() {
    // Act
    let told = told_by_every_command(SearchBox::FindInFiles);

    // Assert
    assert!(told.is_empty(), "{}", told.join("\n"));
}
/// Covers DEBUGRUN-082 (Changing, Searches): a person has typed another word over the withheld text, so an agent may paste into the box of Find in Files, and
/// is refused in that of Quick Find for another reason (QUICKFIND-044). It tries the withheld text and two others. The answers and the states are the same but
/// for the guess itself, so the agent does not learn that it has guessed right.
#[test]
fn paste_when_an_agent_guesses_the_withheld_text_should_not_tell_that_it_is_right() {
    for search_box in SearchBox::ALL {
        // Act
        let [right, near, wrong] = [SECRET, "token7499", "zqxzqx413"].map(|guess| {
            let mut opened = BoxShell::with_other_word(search_box).expect("the workbench opens");
            opened.shell.copy_to_clipboard(guess);
            let answers = ["edit.select-all", "edit.paste"].map(|id| told_by(&opened.run_as_agent(&[READ_THE_CLIPBOARD.name], id, &[])));
            opened.press("end");
            let states = opened.read_as_agent().into_iter().map(|(id, state)| (id, state.replace(guess, "the-guess"))).collect::<Vec<_>>();
            (answers, states)
        });

        // Assert
        assert!(right == near, "{search_box:?}:\n{right:?}\n{near:?}");
        assert!(right == wrong, "{search_box:?}:\n{right:?}\n{wrong:?}");
    }
}

/// Covers DEBUGRUN-082 (Changing) and AGENTS.md rule 30: a person has typed another word over the withheld text in the box. When an agent's Paste answers
/// that it is done, the box looks for what was pasted. When it is refused, as in the box of Quick Find (QUICKFIND-044), the box looks for the word of the
/// person.
#[test]
fn paste_when_an_agent_is_told_that_it_is_done_should_have_changed_what_the_box_looks_for() {
    for search_box in [SearchBox::FindInFiles, SearchBox::QuickFind] {
        // Arrange
        let mut opened = BoxShell::with_other_word(search_box).expect("the workbench opens");
        opened.shell.copy_to_clipboard("pasted");
        opened.press("ctrl-a");

        // Act
        let pasted = opened.run_as_agent(&[READ_THE_CLIPBOARD.name], "edit.paste", &[]);

        // Assert
        let expected = if pasted == CommandOutcome::Completed { "pasted" } else { "shop" };
        assert!(opened.shows(search_box, expected), "{search_box:?} does not look for \"{expected}\" after {}", told_by(&pasted));
    }
}

/// Lets an agent run `id` in the box of Find in Files, which holds the word "shop" of a person who has pressed `keys` there. Returns the workbench and the text
/// that the box has to have from then on: `changed` when the agent was told that it is done, and otherwise the word of the person.
///
/// # Errors
///
/// Returns what could not be set up, or that the box does not show that text at once.
fn changed_by_agent(keys: &str, id: &'static str, changed: &'static str) -> Result<(BoxShell, &'static str), Box<dyn Error>> {
    let mut opened = BoxShell::with_other_word(SearchBox::FindInFiles)?;
    opened.shell.copy_to_clipboard("pasted");
    opened.press(keys);
    let outcome = opened.run_as_agent(&[READ_THE_CLIPBOARD.name], id, &[]);
    let expected = if outcome == CommandOutcome::Completed { changed } else { "shop" };
    if !opened.shows(SearchBox::FindInFiles, expected) {
        return Err(format!("the box does not show \"{expected}\" after {id}: {}", told_by(&outcome)).into());
    }
    Ok((opened, expected))
}

/// Covers FINDFILES-061 and AGENTS.md rule 30: after an agent has changed the text in the box of Find in Files, Find All of a person, who presses Enter there,
/// looks for the text that the box shows.
#[test]
fn find_all_when_an_agent_has_changed_the_box_should_look_for_the_text_that_it_shows() {
    for (keys, id, changed) in CHANGES_OF_AGENT {
        // Arrange
        let (mut opened, expected) = changed_by_agent(keys, id, changed).expect("the box shows what the agent was told");

        // Act
        opened.press("enter");

        // Assert
        assert_eq!(opened.shell.state("find-in-files.results")["search"]["text"], expected, "{id}");
        assert!(opened.shows(SearchBox::FindInFiles, expected), "{id}: {}", opened.shell.state("find-in-files.window")["text"]);
    }
}

/// Covers FINDFILES-061 and AGENTS.md rule 30: what an agent was told that it has done in the box of Find in Files stays there when a person then checks Match
/// case, or closes the window. An agent shows it again, which leaves the text as it is (FINDFILES-064); a person would get the word at the caret instead.
#[test]
fn box_when_an_agent_has_changed_it_should_keep_the_text_until_somebody_changes_it() {
    type Steps = &'static [(CommandOrigin, &'static str, &'static [(&'static str, &'static str)])];
    const WAYS: [(&str, Steps); 2] = [
        ("Match case", &[(CommandOrigin::User, "find-in-files.set-choice", &[("choice", "matchCase"), ("value", "true")])]),
        (
            "closed and shown",
            &[(CommandOrigin::User, "window.close-tool-window", &[("toolWindow", "find-in-files")]), (CommandOrigin::Agent(None), "edit.find-in-files", &[])],
        ),
    ];
    let mut lost = Vec::new();
    for (keys, id, changed) in CHANGES_OF_AGENT {
        for (way, steps) in WAYS {
            // Arrange
            let (opened, expected) = changed_by_agent(keys, id, changed).expect("the box shows what the agent was told");

            // Act
            let outcomes: Vec<CommandOutcome> = steps
                .iter()
                .map(|(origin, step, pairs)| if *origin == CommandOrigin::User { opened.shell.run(step, pairs) } else { opened.run_as_agent(&[], step, pairs) })
                .collect();
            opened.shell.settle();

            // Assert
            assert!(outcomes.iter().all(|outcome| *outcome == CommandOutcome::Completed), "{id}, {way}: {outcomes:?}");
            if !opened.shows(SearchBox::FindInFiles, expected) {
                lost.push(format!("{id}, {way}: {} instead of \"{expected}\"", opened.shell.state("find-in-files.window")["text"]));
            }
        }
    }
    assert!(lost.is_empty(), "{}", lost.join("\n"));
}

/// Covers MENUBAR-030: the window Find in Files is docked and closed while its box has the focus. When it is shown again, with the focus in the box, Delete
/// of the menu Edit acts on the box, as it did the first time.
///
/// What is wrong: a field reports that it is in use only when it gets the focus between two drawings. A closed window is not drawn, so its field still counts
/// as focused when the window is shown again, reports nothing, and the commands of the menu Edit find the tool window in use instead: "Delete is disabled
/// right now." Showing the window once more while its box has the focus does the same.
#[test]
fn delete_when_find_in_files_is_shown_again_should_act_on_its_box() {
    // Arrange
    let mut opened = BoxShell::new(SECRET, SearchBox::FindInFiles).expect("the workbench opens");
    opened.press("home");
    let first = opened.shell.run("edit.delete", &[]);

    // Act
    opened.shell.run("window.close-tool-window", &[("toolWindow", "find-in-files")]);
    opened.shell.settle();
    opened.shell.run("edit.find-in-files", &[]);
    opened.shell.settle();
    let has_focus = opened.shell.is_in_find_in_files();
    opened.press("home");
    let again = opened.shell.run("edit.delete", &[]);

    // Assert
    assert_eq!((first, has_focus), (CommandOutcome::Completed, true));
    assert_eq!(again, CommandOutcome::Completed, "{}", message_of(&again));
}

/// Covers DEBUGRUN-082 (a person is never affected) for the field itself: a person types into the withheld text, deletes from it with both keys, cuts, pastes,
/// takes everything back and makes it again, as in any other field.
#[test]
fn keys_when_a_person_works_in_a_field_with_the_text_should_do_what_they_do_elsewhere() {
    for search_box in SearchBox::ALL {
        // Arrange
        let mut opened = BoxShell::new(SECRET, search_box).expect("the workbench opens");
        let steps = [
            ("end x", "token7413x"),
            ("backspace", "token7413"),
            ("home delete", "oken7413"),
            ("end delete", "oken7413"),
            ("ctrl-a ctrl-x", ""),
            ("ctrl-v", "oken7413"),
            ("ctrl-z", ""),
            ("ctrl-y", "oken7413"),
        ];

        for (keys, expected) in steps {
            // Act
            opened.press(keys);

            // Assert
            assert!(opened.shows(search_box, expected), "{search_box:?}, {keys}, {expected}: {}", opened.shell.state(search_box.state()));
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

/// Covers DEBUGRUN-082 (Changing): an agent with the permission deletes a letter in the box of Find in Files. Once the permission is off and the person has
/// typed something else and taken it back, what the agent left is withheld.
#[test]
fn states_when_the_permission_was_on_for_the_change_should_withhold_what_undo_brings_back() {
    // Arrange
    let mut opened = BoxShell::new(SECRET, SearchBox::FindInFiles).expect("the workbench opens");
    opened.press("home");

    // Act
    let outcome = opened.run_as_agent(&[READ_PROGRAM_OUTPUT.name], "edit.delete", &[]);
    opened.press("ctrl-a s ctrl-z");
    let state = opened.shell.state(SearchBox::FindInFiles.state()).to_string();
    let while_open = opened.holding("oken7413");

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed, "{}", message_of(&outcome));
    assert!(state.contains("oken7413") && !state.contains(SECRET), "{state}");
    assert_eq!(while_open, Vec::<&str>::new());
}

/// Covers DEBUGRUN-082 (Changing) and QUICKFIND-044: in the box of Quick Find, Delete is refused even to an agent with the permission. The reason is that the
/// box is the user's, in the same words for another text. What the person then changes there and takes back is still withheld without the permission.
#[test]
fn delete_when_the_permission_is_on_should_be_refused_in_quick_find_and_leave_the_text_withheld() {
    // Arrange
    let mut opened = BoxShell::new(SECRET, SearchBox::QuickFind).expect("the workbench opens");
    let mut other = BoxShell::new("another text", SearchBox::QuickFind).expect("the workbench opens");
    for shell in [&mut opened, &mut other] {
        shell.press("home");
    }

    // Act
    let [refused, refused_for_other] = [&opened, &other].map(|shell| shell.run_as_agent(&[READ_PROGRAM_OUTPUT.name], "edit.delete", &[]));
    let is_unchanged = opened.shows(SearchBox::QuickFind, SECRET);
    opened.press("home delete ctrl-a s ctrl-z");
    let is_taken_back = opened.shows(SearchBox::QuickFind, "oken7413");
    let holding = opened.holding("oken7413");

    // Assert
    assert!(matches!(refused, CommandOutcome::Failed { .. }), "{}", told_by(&refused));
    assert!(message_of(&refused).contains("the user has in the box"), "{}", message_of(&refused));
    assert!(refused == refused_for_other, "{} / {}", message_of(&refused), message_of(&refused_for_other));
    assert!(is_unchanged, "the refused command changed the box");
    assert!(is_taken_back, "{}", opened.shell.state(SearchBox::QuickFind.state()));
    assert_eq!(holding, Vec::<&str>::new());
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
