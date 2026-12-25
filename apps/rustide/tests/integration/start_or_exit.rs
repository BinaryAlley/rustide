//! Integration tests for [`start_desktop_or_exit`]: a start that works leaves Rustide running with its window, and one that fails ends it.

use std::{
    env, fs, process, thread,
    time::{Duration, Instant},
};

use gpui::TestAppContext;
use rustide::{main_window_bounds, start_desktop_or_exit};
use rustide_user_interface::{ExitProgress, exit_progress};

use crate::workbench::git_that_reads_nothing;

/// How long Rustide gets to delete what a crash has left. It only guards against a test hanging.
const WAIT_LIMIT: Duration = Duration::from_secs(20);

/// Covers MEMPROF-100: Rustide with a window deletes at its start what a crash has left of a heap snapshot. The folder has the name that a Rustide with the
/// number of this test's own process would give, so it is nobody else's.
#[test]
fn start_desktop_or_exit_when_a_crash_has_left_a_heap_snapshot_should_delete_it() {
    // Arrange
    let context = TestAppContext::single();
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let left = env::temp_dir().join(format!("rustide-heap-snapshot-{}-999999", process::id()));
    fs::create_dir_all(&left).expect("a folder can be created");

    // Act
    context.update(|app| {
        let bounds = main_window_bounds(app, false);
        start_desktop_or_exit(app, None, &folder.path().join("endpoint.json"), bounds, git_that_reads_nothing());
    });
    let deadline = Instant::now() + WAIT_LIMIT;
    while Instant::now() < deadline && left.exists() {
        thread::park_timeout(Duration::from_millis(20));
    }

    // Assert
    let was_deleted = !left.exists();
    if !was_deleted {
        fs::remove_dir(&left).expect("the test can delete its own folder");
    }
    assert!(was_deleted, "nothing has deleted what the crash had left");
}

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
