//! Integration tests for [`rustide_containers_window::register_containers_window`]: what the Containers window reads from the engine before it was shown
//! for the first time, which is nothing, and what it reads when it is shown then (specs/containers/containers-window.md, CONTAINERS-012). Every test reads
//! from the fake client of [`ContainersShell`](crate::containers_shell::ContainersShell); none can reach a real one.

use rustide_commands::CommandOutcome;

use crate::{
    containers_shell::WINDOW_STATE,
    engine_samples::{LIST_CONTAINERS, LIST_IMAGES, calls_of, has_ended, sample_shell, status, text},
};

/// Covers CONTAINERS-012 (with CONTAINERS-120): a command that selects a list tab works before the window was ever shown, and nothing is read then. Today
/// such a command starts a read of its list at once, although the window was never shown.
#[test]
fn show_list_tab_commands_when_the_window_was_never_shown_should_select_the_tab_and_read_nothing() {
    for (command, tab) in [("containers.show-images", "images"), ("containers.show-containers", "containers")] {
        // Arrange
        let shell = sample_shell();

        // Act
        let outcome = shell.run(command, &[]);

        // Assert
        let state = shell.state(WINDOW_STATE);
        assert_eq!(outcome, CommandOutcome::Completed, "{command}");
        assert_eq!(text(&state, "/listTab"), tab, "{command}");
        assert_eq!(text(&state, "/status"), "not-read", "{command}: a read began before the window was shown");
    }
}

/// Covers CONTAINERS-012: when the window is shown for the first time, the list that is selected then is read, once, and the other list is not.
#[test]
fn view_containers_when_the_images_were_selected_before_should_read_the_images_alone() {
    // Arrange
    let shell = sample_shell();
    let selected = shell.run("containers.show-images", &[]);

    // Act
    let shown = shell.run("view.containers", &[]);

    // Assert
    assert_eq!((selected, shown), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert!(shell.wait_until(|waiting| has_ended(waiting, WINDOW_STATE)), "the selected list was neither read nor failed: {}", shell.state(WINDOW_STATE));
    assert_eq!((status(&shell, WINDOW_STATE), text(&shell.state(WINDOW_STATE), "/listTab")), ("read".to_owned(), "images".to_owned()));
    assert_eq!((calls_of(&shell, LIST_IMAGES).len(), calls_of(&shell, LIST_CONTAINERS).len()), (1, 0));
}
