//! Integration tests for [`GlobalActions`](rustide_user_interface::GlobalActions): actions that changed several files at once, and how they are undone and
//! redone (specs/shell/undo-redo.md, UNDOREDO-045 to UNDOREDO-057).

use std::fs;

use rustide_commands::{AgentConnectionId, CommandOrigin, CommandOutcome};
use rustide_platform::PathDestination;
use rustide_user_interface::{
    AgentFolders, CHANGE_CLOSED_FILES, FilesInChange, FolderPlace, Setting, SettingsRegistry,
    fixtures::{switch_agent_permissions_on, switch_mcp},
};
use serde_json::{Value, json};

use crate::{agent_loss::AgentLoss, docking::refusal, global_shell::GlobalShell};

/// Takes the last global action back.
const UNDO_GLOBAL: &str = "edit.undo-last-global-action";

/// Makes the global action again that was taken back last.
const REDO_GLOBAL: &str = "edit.redo-last-global-action";

/// The state that says what can be undone.
const UNDO_STATE: &str = "shell.undo-steps";

/// Whether Rustide asks before later steps are undone too.
const ASKS: Setting<bool> = Setting { name: "edit.ask-before-global-undo-in-edited-files", default: true, description: "" };

/// The files of the tests.
const NAMES: [&str; 3] = ["a.txt", "b.txt", "c.txt"];

/// The text of each file at first.
const BEFORE: &str = "old text";

/// The text of each file after the action.
const AFTER: &str = "new text";

/// Returns the shell with the files [`NAMES`], of which `open` are open, after one action that changed all of them.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn replaced(open: &[&str]) -> Result<GlobalShell, String> {
    let shell = GlobalShell::new(&NAMES.map(|name| (name, BEFORE)))?;
    for name in open {
        shell.open(name);
    }
    shell.replace(&NAMES, ("old", "new"), "Replace")?;
    Ok(shell)
}

/// Covers UNDOREDO-045 and UNDOREDO-048: what is open changes in its editor and what is not changes on disk, again and again.
#[test]
fn undo_last_global_action_when_some_files_are_open_should_change_all_of_them_back_and_forth() {
    for open in [&[][..], &["a.txt"], &["a.txt", "c.txt"], &NAMES] {
        // Arrange
        let shell = replaced(open).expect("the shell can be set up");

        for _ in 0..2 {
            // Act
            shell.run(UNDO_GLOBAL, &[]);
            let undone = (shell.texts(NAMES), shell.global_enabled());
            shell.run(REDO_GLOBAL, &[]);

            // Assert
            assert_eq!(undone, ([BEFORE; 3].map(str::to_owned), (false, true)), "open: {open:?}");
            assert_eq!((shell.texts(NAMES), shell.global_enabled()), ([AFTER; 3].map(str::to_owned), (true, false)), "open: {open:?}");
        }
        assert!(open.iter().all(|name| shell.on_disk(name) == BEFORE), "open: {open:?}: an open file was written");
    }
}

/// Covers UNDOREDO-045 and FINDFILES-057: no file is no action, and one open document has an ordinary step, but one closed file is an action.
#[test]
fn record_when_fewer_than_two_files_changed_should_keep_an_action_only_for_a_closed_one() {
    for (names, is_open, expected) in [(&[][..], false, false), (&["a.txt"], true, false), (&["a.txt"], false, true)] {
        // Arrange
        let shell = GlobalShell::new(&[("a.txt", BEFORE)]).expect("the shell can be set up");
        if is_open {
            shell.open("a.txt");
        }

        // Act
        shell.replace(names, ("old", "new"), "Replace").expect("the files can be changed");

        // Assert
        assert_eq!(shell.global_enabled(), (expected, false), "{names:?}, open: {is_open}");
    }
}

/// Covers UNDOREDO-052 and FINDFILES-057: nothing is taken back anywhere when a file has changed since, and it is named. The operation says so to agents.
#[test]
fn undo_last_global_action_when_another_program_wrote_a_file_should_change_nothing() {
    // Arrange
    let shell = replaced(&["a.txt"]).expect("the shell can be set up");
    fs::write(shell.path("c.txt"), "new words of somebody else").expect("the file can be written");

    // Act
    let outcome = shell.run(UNDO_GLOBAL, &[]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(shell.texts(NAMES), [AFTER, AFTER, "new words of somebody else"]);
    assert!(shell.status().contains("c.txt"), "{}", shell.status());
    assert_eq!(shell.state_at(UNDO_STATE, "/lastGlobalOperation/status"), "stopped");
    assert!(shell.state_at(UNDO_STATE, "/lastGlobalOperation/reason").as_str().is_some_and(|reason| reason.contains("c.txt")));
    assert_eq!(shell.global_enabled(), (true, false));
}

/// Covers UNDOREDO-057: when the last file cannot be written, those before it are put back.
#[test]
fn undo_last_global_action_when_a_file_cannot_be_written_should_put_the_others_back() {
    // Arrange
    let shell = replaced(&[]).expect("the shell can be set up");
    let path = shell.path("c.txt");
    let permissions = fs::metadata(&path).expect("the file is there").permissions();
    let mut protected = permissions.clone();
    protected.set_readonly(true);
    fs::set_permissions(&path, protected).expect("the file can be protected");

    // Act
    shell.run(UNDO_GLOBAL, &[]);
    fs::set_permissions(&path, permissions).expect("the protection can be taken away");

    // Assert
    assert_eq!(shell.texts(NAMES), [AFTER; 3]);
    assert!(shell.status().contains("c.txt"), "{}", shell.status());
    shell.run(UNDO_GLOBAL, &[]);
    assert_eq!(shell.texts(NAMES), [BEFORE; 3]);
}

/// Covers UNDOREDO-051: a file that was opened after the action changes in its editor and stays unsaved.
#[test]
fn undo_last_global_action_when_a_file_was_opened_since_should_change_it_in_the_editor() {
    // Arrange
    let shell = replaced(&[]).expect("the shell can be set up");
    shell.open("b.txt");

    // Act
    shell.run(UNDO_GLOBAL, &[]);
    let undone = (shell.texts(NAMES), shell.on_disk("b.txt"));
    shell.run(REDO_GLOBAL, &[]);

    // Assert
    assert_eq!(undone, ([BEFORE; 3].map(str::to_owned), AFTER.to_owned()));
    assert_eq!(shell.texts(NAMES), [AFTER; 3]);
    let entry = shell.entry("b.txt").expect("the file is open");
    assert!(!shell.context.read(|app| entry.is_dirty(app)), "the text is that of the file again");
}

/// Covers UNDOREDO-052: one that was opened and edited since prevents it, because its edits would be lost.
#[test]
fn undo_last_global_action_when_a_file_was_opened_and_edited_since_should_change_nothing() {
    // Arrange
    let shell = replaced(&[]).expect("the shell can be set up");
    shell.open("b.txt");
    shell.type_at_start("b.txt", "my ");

    // Act
    shell.run(UNDO_GLOBAL, &[]);

    // Assert
    assert_eq!(shell.texts(NAMES), [AFTER, "my new text", AFTER]);
    assert!(shell.status().contains("b.txt"), "{}", shell.status());
}

/// Covers UNDOREDO-051: a document that is closed stands for what its file has. One that was saved is taken back on disk, and one whose change was thrown away
/// has nothing to take back.
#[test]
fn undo_last_global_action_when_a_document_was_closed_should_go_by_what_its_file_has() {
    for (answer, after_closing) in [("save", AFTER), ("dont-save", BEFORE)] {
        // Arrange
        let shell = replaced(&["a.txt"]).expect("the shell can be set up");
        shell.close("a.txt", answer);
        let closed = shell.on_disk("a.txt");

        // Act
        shell.run(UNDO_GLOBAL, &[]);

        // Assert
        assert_eq!(closed, after_closing, "{answer}");
        assert_eq!(shell.texts(NAMES), [BEFORE; 3], "{answer}");
        shell.run(REDO_GLOBAL, &[]);
        assert_eq!(shell.texts(NAMES), [after_closing, AFTER, AFTER], "{answer}");
    }
}

/// Covers UNDOREDO-050: the question before later steps are undone too, with each of its answers. The one for this file changes no other file, also none on
/// disk, which is why an agent needs no permission for it.
#[test]
fn undo_when_a_file_was_edited_since_should_do_what_the_answer_says() {
    for (answer, expected, enabled) in [
        ("cancel", [AFTER, "my new text", AFTER], (true, false)),
        ("this-file", [BEFORE, "my new text", AFTER], (false, false)),
        ("all-files", [BEFORE; 3], (false, true)),
    ] {
        // Arrange
        let shell = replaced(&["b.txt", "a.txt"]).expect("the shell can be set up");
        shell.type_at_start("b.txt", "my ");
        let path = shell.path("a.txt").to_string_lossy().into_owned();
        let outcome = shell.run("edit.undo", &[("path", &path)]);
        let before_the_answer = shell.texts(NAMES);

        // Act
        shell.answer(answer);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Asked { .. }), "{answer}: {outcome:?}");
        assert_eq!(before_the_answer, [AFTER, "my new text", AFTER], "{answer}");
        assert_eq!((shell.texts(NAMES), shell.global_enabled()), (expected.map(str::to_owned), enabled), "{answer}");
    }
}

/// Covers UNDOREDO-050 and OPTENV-004: when the user has switched the question off, the later steps are undone with the action, and can be made again.
#[test]
fn undo_when_the_question_is_switched_off_should_undo_the_later_steps_without_asking() {
    // Arrange
    let shell = replaced(&["a.txt", "b.txt"]).expect("the shell can be set up");
    shell.type_at_start("b.txt", "my ");
    shell.context.update(|app| SettingsRegistry::set(app, &ASKS, false));

    // Act
    let outcome = shell.run(UNDO_GLOBAL, &[]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(shell.texts(NAMES), [BEFORE; 3]);
    let path = shell.path("b.txt").to_string_lossy().into_owned();
    shell.run("edit.redo-steps", &[("path", &path), ("count", "2")]);
    assert_eq!(shell.texts(NAMES), [AFTER, "my new text", AFTER]);
}

/// Covers UNDOREDO-050: an answer holds for what the question said. When a file was edited meanwhile, the question comes again and nothing changes.
#[test]
fn undo_when_files_are_edited_while_the_question_is_open_should_ask_again() {
    // Arrange
    let shell = replaced(&["a.txt", "b.txt"]).expect("the shell can be set up");
    shell.type_at_start("b.txt", "my ");
    shell.run(UNDO_GLOBAL, &[]);
    let first = shell.question();
    shell.type_at_start("a.txt", "also ");

    // Act
    shell.answer("all-files");

    // Assert
    assert!(shell.question().is_some() && shell.question() != first);
    assert_eq!(shell.state_at("shell.question", "/items").as_array().map(Vec::len), Some(2));
    assert_eq!(shell.texts(NAMES), ["also new text", "my new text", AFTER]);
    shell.answer("all-files");
    assert_eq!(shell.texts(NAMES), [BEFORE; 3]);
}

/// Covers UNDOREDO-050: when there is no reason to ask any more by the time of the answer, nothing happens, and the status bar says so.
#[test]
fn undo_when_the_reason_to_ask_is_gone_should_change_nothing_and_say_so() {
    // Arrange
    let shell = replaced(&["a.txt", "b.txt"]).expect("the shell can be set up");
    shell.type_at_start("b.txt", "my ");
    shell.run(UNDO_GLOBAL, &[]);
    let path = shell.path("b.txt").to_string_lossy().into_owned();
    shell.run("edit.undo", &[("path", &path)]);

    // Act
    shell.answer("all-files");

    // Assert
    assert_eq!(shell.texts(NAMES), [AFTER; 3]);
    assert!(shell.status().contains("Replace"), "{}", shell.status());
}

/// Covers UNDOREDO-050: a new edit throws away what could be redone in its document, so the parts in the other ones are ordinary steps from then on.
#[test]
fn redo_when_a_document_was_edited_after_undo_should_not_be_global_any_more() {
    // Arrange
    let shell = replaced(&NAMES).expect("the shell can be set up");
    shell.run(UNDO_GLOBAL, &[]);

    // Act
    shell.type_at_start("b.txt", "my ");

    // Assert
    assert_eq!(shell.global_enabled(), (false, false));
    let path = shell.path("a.txt").to_string_lossy().into_owned();
    shell.run("edit.redo", &[("path", &path)]);
    assert_eq!(shell.texts(NAMES), [AFTER, "my old text", BEFORE]);
}

/// Covers UNDOREDO-052: a new action in a closed file does not leave one that was taken back there before.
#[test]
fn record_when_an_undone_action_has_the_same_closed_file_should_drop_that_one() {
    // Arrange
    let shell = replaced(&[]).expect("the shell can be set up");
    shell.run(UNDO_GLOBAL, &[]);

    // Act
    shell.replace(&["a.txt"], ("text", "words"), "Other").expect("the file can be changed");

    // Assert
    assert_eq!(shell.global_enabled(), (true, false));
    assert_eq!((shell.state_at(UNDO_STATE, "/globalAction"), shell.state_at("shell.redo-steps", "/globalAction")), (json!("Other"), Value::Null));
}

/// Covers UNDOREDO-053: going through several steps of a document takes back every action among them, each in all its files.
#[test]
fn undo_steps_when_two_actions_are_among_them_should_take_both_back() {
    // Arrange
    let shell = replaced(&["a.txt"]).expect("the shell can be set up");
    shell.replace(&NAMES, ("text", "words"), "Other").expect("the files can be changed");
    let path = shell.path("a.txt").to_string_lossy().into_owned();

    // Act
    shell.run("edit.undo-steps", &[("path", &path), ("count", "2")]);

    // Assert
    assert_eq!((shell.texts(NAMES), shell.global_enabled()), ([BEFORE; 3].map(str::to_owned), (false, true)));
    shell.run("edit.redo-steps", &[("path", &path), ("count", "2")]);
    assert_eq!(shell.texts(NAMES), ["new words"; 3]);
}

/// Covers UNDOREDO-057: what cannot be started changes nothing: while somebody else writes one of the files, and while another global action is under way.
#[test]
fn undo_last_global_action_when_files_are_being_written_should_be_refused() {
    // Arrange
    let shell = replaced(&[]).expect("the shell can be set up");
    let destination = PathDestination::of(&shell.path("b.txt"));
    let real_path = destination.path().expect("the file is there").to_path_buf();
    let hold = shell.context.update(|app| FilesInChange::of(app).try_hold([real_path.as_path()])).expect("nobody holds the file");

    // Act
    let while_held = shell.run(UNDO_GLOBAL, &[]);
    drop(hold);
    let texts = shell.texts(NAMES);
    let started = shell.start_for(CommandOrigin::User, UNDO_GLOBAL, &[]);
    let enabled = shell.global_enabled();
    let twice = shell.run(UNDO_GLOBAL, &[]);

    // Assert
    assert!(refusal(&while_held).is_some_and(|reason| !reason.is_empty()), "{while_held:?}");
    assert_eq!(texts, [AFTER; 3]);
    assert!(matches!(started, CommandOutcome::Started { .. }), "{started:?}");
    assert_eq!(enabled, (false, false));
    assert!(refusal(&twice).is_some_and(|reason| !reason.is_empty()), "{twice:?}");
    assert_eq!(shell.texts(NAMES), [BEFORE; 3]);
}

/// Covers UNDOREDO-057: a document that is edited while the files on disk are written prevents the rest, and these are put back.
#[test]
fn undo_last_global_action_when_a_document_is_edited_meanwhile_should_put_the_files_back() {
    // Arrange
    let shell = replaced(&["a.txt"]).expect("the shell can be set up");
    shell.start_for(CommandOrigin::User, UNDO_GLOBAL, &[]);

    // Act
    shell.type_at_start("a.txt", "my ");
    shell.context.run_until_parked();

    // Assert
    assert_eq!(shell.texts(NAMES), ["my new text", AFTER, AFTER]);
    assert_eq!(shell.state_at(UNDO_STATE, "/lastGlobalOperation/status"), "stopped");
    assert!(shell.status().contains("a.txt"), "{}", shell.status());
}

/// Covers FINDFILES-059: an agent needs the permission only where files on disk are written.
#[test]
fn undo_last_global_action_when_an_agent_runs_it_should_need_a_permission_for_closed_files() {
    for (open, is_allowed) in [(&NAMES[..], true), (&["a.txt"], false)] {
        // Arrange
        let shell = replaced(open).expect("the shell can be set up");

        // Act
        let outcome = shell.run_for(CommandOrigin::Agent(None), UNDO_GLOBAL, &[]);

        // Assert
        assert_eq!(refusal(&outcome).is_some_and(|reason| reason.contains("Change Closed Files")), !is_allowed, "open: {open:?}: {:?}", refusal(&outcome));
        if !is_allowed {
            assert_eq!(shell.texts(NAMES), [AFTER; 3], "open: {open:?}");
        }
    }
}

/// Covers FILEOP-218 and UNDOREDO-048: what the agent loses while no file on the disk is written yet stops an undo and a redo, however long the writing waits
/// for its turn, and the status bar says why.
#[test]
fn undo_and_redo_last_global_action_when_an_agent_loses_something_before_the_first_file_should_change_nothing() {
    let connection = AgentConnectionId::new(7);
    for (loss, id) in AgentLoss::ALL.into_iter().flat_map(|loss| [(loss, UNDO_GLOBAL), (loss, REDO_GLOBAL)]) {
        let mut stopped_count = 0;
        for step_count in 0..300 {
            // Arrange
            let shell = replaced(&["a.txt"]).expect("the shell can be set up");
            if id == REDO_GLOBAL {
                shell.run(UNDO_GLOBAL, &[]);
            }
            shell.context.update(|app| {
                AgentFolders::give(app, connection, vec![FolderPlace::new(shell.path("")).follow()]);
                switch_mcp(app, true);
                switch_agent_permissions_on(app, &[CHANGE_CLOSED_FILES.name]);
            });
            let before = shell.texts(NAMES);
            shell.start_for(CommandOrigin::Agent(Some(connection)), id, &[]);
            (0..step_count).all(|_| shell.context.executor().tick());
            if shell.texts(NAMES) != before {
                break;
            }

            // Act
            loss.happen(&shell, connection, &CHANGE_CLOSED_FILES);
            shell.context.run_until_parked();

            // Assert
            let (case, status) = (format!("{id}, {loss:?}, after {step_count} steps"), shell.status());
            assert_eq!(shell.texts(NAMES), before, "{case}");
            let reason = match loss {
                AgentLoss::Permission => CHANGE_CLOSED_FILES.name,
                AgentLoss::Mcp => "MCP was switched off meanwhile",
                AgentLoss::Connection => "was not",
            };
            assert!(status.contains(reason), "{case}: {status}");
            stopped_count += 1;
        }
        assert!(stopped_count > 1, "it was never stopped after the work had begun");
    }
}
