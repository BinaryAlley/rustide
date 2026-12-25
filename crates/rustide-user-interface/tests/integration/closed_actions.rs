//! Integration tests for what AI agents are told of an action that changed several files, one of them in a folder that is closed to agents: its name can repeat
//! some of the text (specs/options/mcp-page.md, MCPOPTIONS-054; specs/shell/undo-redo.md, UNDOREDO-063).

use gpui::App;
use rustide_commands::{CommandId, CommandOrigin};
use rustide_user_interface::{CommandDispatcher, StateRegistry, StatusMessage};
use serde_json::Value;

use crate::global_shell::GlobalShell;

/// The agent of these tests.
const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// A file in a folder that is closed to agents.
const CLOSED: &str = ".rt/c.txt";

/// The files of the tests: two ordinary ones, and [`CLOSED`].
const NAMES: [&str; 3] = ["a.txt", "b.txt", CLOSED];

/// What the action is called.
const NAME: &str = "Replace \"garden4417\"";

/// The word in [`NAME`] that nothing else says.
const CLOSED_WORD: &str = "garden4417";

/// The states of the steps that can be undone and redone.
const STATES: [&str; 2] = ["shell.undo-steps", "shell.redo-steps"];

/// The commands that go through the last global action, with the labels that they have without one.
const COMMANDS: [(&str, &str); 2] = [("edit.undo-last-global-action", "Undo Last Global Action"), ("edit.redo-last-global-action", "Redo Last Global Action")];

/// Returns the shell with [`NAMES`], of which the ordinary ones are open, after one action that changed `changed` of them.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn replaced(changed: &[&str]) -> Result<GlobalShell, String> {
    let shell = GlobalShell::new(&NAMES.map(|name| (name, "old text")))?;
    shell.open("a.txt");
    shell.open("b.txt");
    shell.replace(changed, ("old", "new"), NAME)?;
    Ok(shell)
}

/// Returns what `read` gives for `origin`.
fn as_origin<T>(shell: &GlobalShell, origin: CommandOrigin, read: impl FnOnce(&mut App) -> T) -> T {
    shell.context.update(|app| CommandDispatcher::run_for(app, origin, read))
}

/// Returns the value of the state `state` as `origin` reads it.
fn state_for(shell: &GlobalShell, origin: CommandOrigin, state: &str) -> Value {
    as_origin(shell, origin, |app| StateRegistry::read(app, state)).unwrap_or_default()
}

/// Returns the names of the states in which `origin` reads [`CLOSED_WORD`].
fn states_with_the_word(shell: &GlobalShell, origin: CommandOrigin) -> Vec<&'static str> {
    let names: Vec<&'static str> = shell.context.read(|app| StateRegistry::states(app).into_iter().map(|(id, _)| id).collect());
    names.into_iter().filter(|name| state_for(shell, origin, name).to_string().contains(CLOSED_WORD)).collect()
}

/// Returns the label of the command `id` as `origin` gets it.
fn label_for(shell: &GlobalShell, origin: CommandOrigin, id: &'static str) -> String {
    as_origin(shell, origin, |app| CommandDispatcher::label(app, CommandId::new(id)).to_string())
}

/// Covers MCPOPTIONS-054 and UNDOREDO-063: the name of an action that changed a closed file is withheld from agents as the global action, on the command and
/// among the steps of an ordinary document. The number of steps is told, and a person reads the name.
#[test]
fn states_when_a_global_action_changed_a_closed_file_should_keep_its_name_from_agents() {
    // Arrange
    let shell = replaced(&NAMES).expect("the shell can be set up");

    for ((state, other_state), (command, plain_label)) in STATES.into_iter().zip(STATES.into_iter().rev()).zip(COMMANDS) {
        // Act
        let (told, seen) = (state_for(&shell, AGENT, state), state_for(&shell, CommandOrigin::User, state));

        // Assert
        assert_eq!(states_with_the_word(&shell, AGENT), Vec::<&str>::new());
        assert_eq!(seen["globalAction"], NAME, "{state}");
        assert!(told["globalAction"].as_str().is_some_and(|words| words.contains("closed to AI agents")), "{told}");
        assert!(state_for(&shell, AGENT, other_state)["globalAction"].is_null());
        assert_eq!((&told["stepCount"], &seen["stepCount"]), (&Value::from(1), &Value::from(1)), "{state}");
        assert_eq!(told.pointer("/steps/0/name"), Some(&told["globalAction"]), "{state}");
        assert_ne!(seen.pointer("/steps/0/name"), told.pointer("/steps/0/name"), "{state}");
        assert_eq!(label_for(&shell, AGENT, command), plain_label);
        assert!(label_for(&shell, CommandOrigin::User, command).contains(CLOSED_WORD));
        shell.run(COMMANDS[0].0, &[]);
    }
}

/// Covers MCPOPTIONS-054: an action that changed ordinary files only is told by its name.
#[test]
fn states_when_a_global_action_changed_ordinary_files_should_tell_agents_its_name() {
    // Arrange
    let shell = replaced(&["a.txt", "b.txt"]).expect("the shell can be set up");

    // Act
    let (told, seen) = (state_for(&shell, AGENT, STATES[0]), state_for(&shell, CommandOrigin::User, STATES[0]));

    // Assert
    assert_eq!(told["globalAction"], NAME);
    assert_eq!(told["steps"], seen["steps"]);
    assert_eq!(label_for(&shell, AGENT, COMMANDS[0].0), label_for(&shell, CommandOrigin::User, COMMANDS[0].0));
}

/// Covers MCPOPTIONS-054: what the status bar says of such an action when a person undoes and redoes it is for people only.
#[test]
fn status_when_a_person_undoes_an_action_with_a_closed_file_should_not_name_it_to_agents() {
    // Arrange
    let shell = replaced(&NAMES).expect("the shell can be set up");

    for (command, _) in COMMANDS {
        // Act
        shell.start_for(CommandOrigin::User, command, &[]);
        let while_it_runs = (shell.status(), as_origin(&shell, AGENT, |app| StatusMessage::text_for_reader(app).to_string()));
        shell.context.run_until_parked();
        let afterwards = (shell.status(), as_origin(&shell, AGENT, |app| StatusMessage::text_for_reader(app).to_string()));

        // Assert
        for (seen, told) in [while_it_runs, afterwards] {
            assert!(seen.contains(CLOSED_WORD), "{command}: {seen}");
            assert!(!told.contains(CLOSED_WORD), "{command}: {told}");
        }
    }
}

/// Covers MCPOPTIONS-054 with UNDOREDO-050: the question about such an action is told to agents without its text, which names the action. The rest is told.
#[test]
fn question_when_an_action_with_a_closed_file_is_in_the_way_should_keep_its_text_from_agents() {
    // Arrange
    let shell = replaced(&NAMES).expect("the shell can be set up");
    shell.type_at_start("a.txt", "more ");

    // Act
    shell.run(COMMANDS[0].0, &[]);

    // Assert
    let (told, seen) = (state_for(&shell, AGENT, "shell.question"), state_for(&shell, CommandOrigin::User, "shell.question"));
    assert!(seen["question"].as_str().is_some_and(|text| text.contains(CLOSED_WORD)), "{seen}");
    assert!(told["question"].as_str().is_some_and(|text| text.contains("closed to AI agents")), "{told}");
    assert_eq!((&told["id"], &told["title"], &told["answers"]), (&seen["id"], &seen["title"], &seen["answers"]));
    assert_eq!(states_with_the_word(&shell, AGENT), Vec::<&str>::new());
}
