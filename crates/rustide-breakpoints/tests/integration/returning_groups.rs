//! Integration tests for the groups of the Breakpoints window that are closed again with a solution (specs/shell/solution-folder-state.md, SOLSTATE-043).

use rustide_user_interface::{RememberedWindows, SolutionState};

use crate::breakpoints_shell::BreakpointsShell;

/// Covers SOLSTATE-043: a group that was closed is closed again with the solution, and the others are open.
#[test]
fn open_when_a_group_was_closed_should_close_it_again() {
    // Arrange
    let kept = tempfile::tempdir().expect("a temporary folder can be created");
    let shell = BreakpointsShell::keeping_in(Some(kept.path().to_path_buf())).expect("the shell can be set up");
    shell.context.update(|app| {
        SolutionState::start(app, Some(shell.files.key_folder()));
        RememberedWindows::start(app);
    });
    shell.run("file.close-solution", &[]);
    shell.open_solution();
    for (line, group) in [(5, "Fast"), (7, "Slow")] {
        shell.run_at("debug.set-breakpoint", &shell.cart(), line);
        shell.run_at("debug.add-to-new-breakpoint-group", &shell.cart(), line);
        shell.run("breakpoints.set-dialog-text", &[("text", group)]);
        shell.run("breakpoints.confirm-dialog", &[]);
    }
    let all_open = shell.rows();
    shell.run("breakpoints.toggle-group", &[("group", "Slow")]);
    let before = shell.rows();

    // Act
    shell.run("file.close-solution", &[]);
    shell.open_solution();

    // Assert
    assert_eq!((all_open.len(), before.len()), (4, 3), "{all_open:?}, {before:?}");
    assert_eq!(shell.rows(), before);
}
