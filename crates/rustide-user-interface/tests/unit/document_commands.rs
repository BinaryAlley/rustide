//! Unit tests for the paths that the document commands are given.

use std::{
    cell::RefCell,
    env,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::TestAppContext;
use rustide_commands::CommandOrigin;

use crate::{CommandDispatcher, StatusMessage, document_commands::ask_the_disk};

/// Asks the disk for the path of a file that is written with `..`, on behalf of the user, and returns the path and the origin that the action ran with and the
/// message in the status bar afterwards. The action ends with `outcome`.
fn ask(outcome: Result<(), String>) -> (Option<(PathBuf, CommandOrigin)>, String) {
    let context = TestAppContext::single();
    let seen = Rc::new(RefCell::new(None));
    let seen_by_action = Rc::clone(&seen);
    let written = env::temp_dir().join("rustide-missing").join("..").join("notes.txt");
    context.update(|app| {
        app.set_global(StatusMessage::default());
        CommandDispatcher::run_for(app, CommandOrigin::User, |origin_app| {
            ask_the_disk(written, origin_app, move |path: &Path, action_app| {
                *seen_by_action.borrow_mut() = Some((path.to_path_buf(), CommandDispatcher::origin(action_app)));
                outcome
            });
        });
    });
    context.run_until_parked();
    let message = context.read(|app| StatusMessage::text(app).to_string());
    (seen.take(), message)
}

#[test]
fn ask_the_disk_when_the_action_fails_afterwards_should_say_why_in_the_status_bar() {
    // Arrange
    let expected = Some((env::temp_dir().join("notes.txt"), CommandOrigin::User));

    // Act
    let completed = ask(Ok(()));
    let failed = ask(Err("no editor can open it".to_owned()));

    // Assert
    assert_eq!(completed, (expected.clone(), "Ready".to_owned()));
    assert_eq!(failed, (expected, "no editor can open it".to_owned()));
}
