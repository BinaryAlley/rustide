//! Integration tests for [`start_desktop_or_exit`]: a start that works leaves Rustide running with its window, and one that fails ends it.

use gpui::TestAppContext;
use rustide::{main_window_bounds, start_desktop_or_exit};
use rustide_user_interface::{ExitProgress, exit_progress};

use crate::workbench::git_that_reads_nothing;

/// Covers EXITING-001 for a start that failed: registering everything a second time fails, and then no process is left that nobody sees.
#[test]
fn start_desktop_or_exit_when_the_start_works_or_fails_should_go_on_or_exit() {
    // Arrange
    let context = TestAppContext::single();
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let start = || {
        context.update(|app| {
            let bounds = main_window_bounds(app, false);
            start_desktop_or_exit(app, None, &folder.path().join("endpoint.json"), bounds, git_that_reads_nothing());
        });
        context.run_until_parked();
        (context.read(exit_progress) == ExitProgress::Running, context.windows().len())
    };

    // Act
    let first = start();
    let second = start();

    // Assert
    assert_eq!((first, second), ((true, 1), (false, 0)));
}
