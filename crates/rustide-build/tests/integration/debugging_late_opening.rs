//! Behavior tests for the requirement in specs/debugger/running-and-stepping.md that no other solution is opened during a debugging session (DEBUGRUN-080),
//! for a command that was run before the session began and opens the solution only then.

use std::fs;

use rustide_commands::CommandOutcome;

use crate::debugging_shell::DebuggingShell;

/// The file name of the other solution.
const OTHER_SOLUTION: &str = "Other.slnx";

/// Covers DEBUGRUN-080: the dialog of File > Open > Project/Solution... is open when the session begins, and a solution is chosen in it afterwards. It is not
/// opened, the status bar says that a program is being debugged, and the session goes on.
#[test]
fn open_project_solution_when_the_solution_is_chosen_after_the_session_began_should_open_nothing_and_say_why() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let other = debugging.shell.path_of(OTHER_SOLUTION);
    fs::write(&other, "<Solution />").expect("the other solution can be written");
    let asking = debugging.shell.run("file.open-project-solution");
    let has_asked = debugging.shell.context.did_prompt_for_paths();
    let _program = debugging.start_running().expect("the program runs");
    let before = debugging.session();

    // Act
    debugging.shell.context.simulate_path_prompt_response(|_| Some(vec![other]));
    debugging.shell.settle();

    // Assert
    assert_eq!((asking, has_asked), (CommandOutcome::Completed, true));
    assert!(!debugging.shell.state("workspace.solution").to_string().contains(OTHER_SOLUTION), "the other solution is open");
    assert!(debugging.shell.status_bar().contains("being debugged"), "the status bar says {:?}", debugging.shell.status_bar());
    assert_eq!(debugging.session(), before);
}
