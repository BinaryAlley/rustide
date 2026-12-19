//! Integration tests for stopping a file operation (specs/solution-explorer/file-operations.md, FILEOP-004 and FILEOP-213): by command, with Esc in the tree,
//! and with Cancel in the dialog "Add New Item".

use std::{rc::Rc, time::Duration};

use rustide_commands::{CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, ExitProgress, StatusMessage, exit_progress, exit_rustide, exit_works};
use serde_json::Value;

use crate::file_shell::{ADD_NEW_ITEM, CANCEL_NEW_ITEM, CONFIRM_NEW_ITEM, FileShell, STOP_FILE_OPERATION};

/// Three folders to add.
const THREE: &str = "First/, Second/, Third/";

/// So many items that making them takes more than one turn on every disk.
const MANY: usize = 5_000;

/// Starts adding `names` to the project `Sample.Library`, lets nothing happen yet, and returns the number of the operation.
fn start_adding(files: &FileShell, names: &str) -> Option<u64> {
    let outcome = files.shell.start(ADD_NEW_ITEM, &[("node", &files.key("Sample.Library")), ("name", names)]);
    if let CommandOutcome::Started { operation } = outcome { Some(operation) } else { None }
}

/// Returns the value `name` of the last operation as a number.
fn last_number(files: &FileShell, name: &str) -> Option<usize> {
    files.operations().last()?.get(name)?.as_u64().and_then(|number| usize::try_from(number).ok())
}

/// Returns whether `outcome` says in a sentence why the command did not run.
fn is_refused(outcome: &CommandOutcome) -> bool {
    matches!(outcome, CommandOutcome::Failed { message } if message.len() > 1 && message.ends_with('.'))
}

/// Keeps the command that stops an operation from running, so that only what goes around it could stop one.
fn block_stopping(files: &FileShell) {
    files.shell.context.update(|app| CommandDispatcher::set_run_check(app, CommandId::new(STOP_FILE_OPERATION), Rc::new(|_| Err("Not now.".to_owned()))));
}

/// Covers FILEOP-213: without a number the running operation stops, and with its number as well. Afterwards the next one can start.
#[test]
fn stop_file_operation_when_one_runs_should_stop_it() {
    for names_the_operation in [false, true] {
        // Arrange
        let files = FileShell::new().expect("the shell can be set up");
        let before = files.everything_on_disk();
        let number = start_adding(&files, THREE).expect("the operation starts").to_string();
        let arguments: &[(&str, &str)] = if names_the_operation { &[("number", &number)] } else { &[] };

        // Act
        let outcome = files.shell.run(STOP_FILE_OPERATION, arguments);

        // Assert
        let results = files.results();
        let on_disk = files.everything_on_disk();
        files.add("Sample.Library", "Next/");
        assert_eq!(outcome, CommandOutcome::Completed, "with its number: {names_the_operation}");
        assert_eq!(results, ["stopped"], "with its number: {names_the_operation}");
        assert_eq!(on_disk, before, "nothing had been made yet");
        assert_eq!(files.results(), ["stopped", "succeeded"], "with its number: {names_the_operation}");
    }
}

/// Covers FILEOP-004, FILEOP-213 and FILEOP-216: what is done stays done and is in the tree, but is neither opened nor selected, and the state and the status
/// bar say how far it came.
#[test]
fn stop_file_operation_when_some_items_are_done_should_keep_them_and_say_how_far_it_came() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    files.shell.run("solution-explorer.select-node", &[("node", &files.key("Sample.Library/Models"))]);
    let before = files.everything_on_disk().len();
    let names: Vec<String> = (0..MANY).map(|index| format!("New{index:04}/a/b/c/Order.cs")).collect();
    start_adding(&files, &names.join(",")).expect("the operation starts");
    while last_number(&files, "done") == Some(0) && files.shell.context.executor().tick() {}

    // Act
    let outcome = files.shell.run(STOP_FILE_OPERATION, &[]);

    // Assert
    let done = last_number(&files, "done").unwrap_or_default();
    let status = files.shell.status();
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(files.results(), ["stopped"]);
    assert!(done > 0 && done < MANY, "{done} items are done");
    assert_eq!(last_number(&files, "total"), Some(MANY));
    assert_eq!(files.everything_on_disk().len() - before, 5 * done, "each item is a file in four folders, and none is left half made");
    assert!(files.shell.row("New0000").is_some(), "what was made is in the tree");
    assert_eq!((files.shell.selected().as_deref(), files.shell.opened()), (Some("Models"), Vec::new()));
    assert!(status.contains(&done.to_string()) && status.contains(&MANY.to_string()), "{status}");
}

/// Covers FILEOP-213: with nothing running, or a number that does not run, the command is refused and nothing else changes.
#[test]
fn stop_file_operation_when_what_is_named_does_not_run_should_refuse_with_a_sentence() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    let without_any = files.shell.run(STOP_FILE_OPERATION, &[]);
    files.add("Sample.Library", "Ended/");
    let ended = last_number(&files, "number").expect("the operation has a number").to_string();

    // Act
    let after_it_ended = [files.shell.run(STOP_FILE_OPERATION, &[]), files.shell.run(STOP_FILE_OPERATION, &[("number", &ended)])];
    start_adding(&files, THREE).expect("the operation starts");
    let while_another_runs = [ended.as_str(), "999", "0", "-1", "first"].map(|number| files.shell.start(STOP_FILE_OPERATION, &[("number", number)]));
    files.shell.context.run_until_parked();

    // Assert
    assert!(is_refused(&without_any), "{without_any:?}");
    assert!(after_it_ended.iter().all(is_refused), "{after_it_ended:?}");
    assert!(while_another_runs.iter().all(is_refused), "{while_another_runs:?}");
    assert_eq!(files.results(), ["succeeded", "succeeded"], "the running one goes on to its end");
}

/// Covers FILEOP-004 and FILEOP-213: Esc in the tree runs the command, so nothing but the command stops an operation.
#[test]
fn simulate_keystrokes_when_escape_is_pressed_in_the_tree_should_run_the_command_that_stops() {
    for (is_blocked, expected) in [(false, "stopped"), (true, "succeeded")] {
        // Arrange
        let mut files = FileShell::new().expect("the shell can be set up");
        let mut window = files.shell.open_window();
        if is_blocked {
            block_stopping(&files);
        }
        start_adding(&files, THREE).expect("the operation starts");

        // Act
        window.simulate_keystrokes("escape");
        window.run_until_parked();

        // Assert
        assert_eq!(files.results(), [expected], "the command cannot run: {is_blocked}");
    }
}

/// Covers FILEOP-213: Cancel in the dialog stops what its Add button started, with the same command, and the dialog closes.
#[test]
fn cancel_new_item_when_its_operation_runs_should_run_the_command_that_stops() {
    for (is_blocked, expected) in [(false, "stopped"), (true, "succeeded")] {
        // Arrange
        let files = FileShell::new().expect("the shell can be set up");
        if is_blocked {
            block_stopping(&files);
        }
        files.open_dialog("Sample.Library");
        files.type_name(THREE);
        let confirmed = files.shell.start(CONFIRM_NEW_ITEM, &[]);

        // Act
        files.shell.run(CANCEL_NEW_ITEM, &[]);

        // Assert
        assert!(matches!(confirmed, CommandOutcome::Started { .. }), "{confirmed:?}");
        assert_eq!(files.results(), [expected], "the command cannot run: {is_blocked}");
        assert_eq!(files.dialog(), Value::Null, "the command cannot run: {is_blocked}");
    }
}

/// Covers FILEOP-213: while nothing runs, Esc in the tree and Cancel in the dialog do what they always do, and nobody is told that nothing could be stopped.
#[test]
fn simulate_keystrokes_when_nothing_runs_should_say_nothing_about_stopping() {
    // Arrange
    let mut files = FileShell::new().expect("the shell can be set up");
    let mut window = files.shell.open_window();
    files.shell.context.update(|app| StatusMessage::set(app, "What was said before."));

    // Act
    window.simulate_keystrokes("escape");
    window.run_until_parked();
    let after_escape = files.shell.status();
    files.open_dialog("Sample.Library");
    let cancelled = files.shell.run(CANCEL_NEW_ITEM, &[]);

    // Assert
    assert_eq!(after_escape, "What was said before.");
    assert_eq!(cancelled, CommandOutcome::Completed);
    assert_eq!((files.shell.status(), files.dialog()), (after_escape, Value::Null));
}

/// Covers EXITING-004, EXITING-010 and FILEOP-004: when Rustide exits, the running operation stops after the current item, and nothing is left half made.
#[test]
fn exit_rustide_when_an_operation_runs_should_stop_it_after_the_current_item() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    let before = files.everything_on_disk().len();
    let names: Vec<String> = (0..MANY).map(|index| format!("New{index:04}/Order.cs")).collect();
    start_adding(&files, &names.join(",")).expect("the operation starts");
    while last_number(&files, "done") == Some(0) && files.shell.context.executor().tick() {}

    // Act
    files.shell.context.update(exit_rustide);
    files.shell.context.run_until_parked();

    // Assert
    let made = files.everything_on_disk().len() - before;
    let works = files.shell.context.read(exit_works);
    assert_eq!(files.shell.context.read(exit_progress), ExitProgress::Ended);
    assert!(works.contains(&("Solution Explorer", Duration::from_secs(10))), "{works:?}");
    assert!(made > 0 && made < 2 * MANY, "{made} files and folders were made");
    assert_eq!(made % 2, 0, "each item is a file in its folder, and none is left half made");
    assert_eq!(files.shell.opened(), Vec::<String>::new());
}

/// Covers EXITING-004: without an operation there is nothing to wait for.
#[test]
fn exit_rustide_when_no_operation_runs_should_end_without_a_pause() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    files.add("Sample.Library", "Order.cs");

    // Act
    files.shell.context.update(exit_rustide);
    files.shell.context.run_until_parked();

    // Assert
    assert_eq!(files.shell.context.read(exit_progress), ExitProgress::Ended);
    assert_eq!(files.results(), ["succeeded"]);
}
