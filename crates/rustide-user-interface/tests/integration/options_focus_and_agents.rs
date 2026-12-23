//! Hostile-input tests for the options window while the user types in one of its boxes (OPTIONS-082): a command that an agent runs and that acts on the
//! control with the focus never changes a control of the window.

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::CommandDispatcher;
use serde_json::json;

use crate::options_shell::{LEVEL, OptionsShell, click, press};

/// Runs the command `id` without arguments for an agent that has no permission, as automation does, and lets what follows from it happen.
fn run_as_an_agent(shell: &OptionsShell, id: &'static str) -> CommandOutcome {
    let run = |app: &mut App| {
        CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| {
            CommandDispatcher::run(CommandId::new(id), &CommandArguments::default(), agent_app)
        })
    };
    let outcome = shell.shell.context.update(run);
    shell.shell.context.run_until_parked();
    outcome
}

/// Covers OPTIONS-082. Undo and Redo of an agent act on the number box in which the user types, and what they leave in it becomes the user's choice.
#[test]
fn run_when_an_agent_undoes_or_redoes_while_the_user_types_in_a_number_box_should_leave_the_box_alone() {
    let mut reached = Vec::new();
    for (id, keys_of_the_user) in [("edit.undo", None), ("edit.redo", Some("ctrl-z"))] {
        // Arrange
        let mut shell = OptionsShell::with_boxes().expect("the shell can be set up");
        let _main_window = shell.shell.open_window();
        let while_closed = run_as_an_agent(&shell, id);
        let mut window = shell.open_window("beta.boxes");
        click(&mut window, &format!("options-box-{}", LEVEL.name));
        press(&mut window, "ctrl-a");
        window.simulate_input("12");
        window.run_until_parked();
        let typed = shell.control_field(LEVEL.name, "value");
        if let Some(keys) = keys_of_the_user {
            press(&mut window, keys);
        }
        let (value_before, window_before) = (shell.control_field(LEVEL.name, "value"), shell.window_state());

        // Act
        let outcome = run_as_an_agent(&shell, id);
        window.run_until_parked();

        // Assert
        assert_eq!(typed, json!(12), "{id}: the user's typing reaches the box");
        if shell.window_state() != window_before || outcome != while_closed {
            let value = shell.control_field(LEVEL.name, "value");
            reached.push(format!(
                "{id}: the box holds {value} and not {value_before}; it ended as {outcome:?}, and as {while_closed:?} while the window is closed"
            ));
        }
    }
    assert_eq!(reached, Vec::<String>::new(), "commands of an agent have acted on the box of the user");
}
