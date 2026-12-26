//! Integration tests for the save commands: what Save Selected Items and Save All save, when each is enabled, and what
//! happens to a file that cannot be written (specs/shell/file-commands.md).

use std::{env, path::Path};

use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, SavePurpose, SelectedItems, StatusMessage, save_changed_documents, save_document};
use serde_json::json;

use crate::{
    chosen_settings::choose,
    document_well::NEW_TABS_TO_THE_RIGHT,
    file_command_shell::{EXPLORER, FileCommandShell, OUTPUT, UNTOUCHED, one},
};

/// Save Selected Items, on the toolbar and in the File menu (FILECMD-005).
const SAVE: &str = "file.save";

/// Save All.
const SAVE_ALL: &str = "file.save-all";

/// Covers FILECMD-021, FILECMD-023 and the edge case of changed background documents: Save Selected Items saves the
/// active document and nothing else.
#[test]
fn save_when_the_active_document_and_another_are_changed_should_save_the_active_one_only() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let background = shell.open("save-background.txt");
    let active = shell.open("save-active.txt");
    shell.change(&background);
    shell.change(&active);
    let is_enabled = shell.is_enabled(SAVE);

    // Act
    let outcome = shell.run(SAVE, &[]);

    // Assert
    assert!(is_enabled);
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shell.changes_and_saves(&active), Some((false, 1)));
    assert_eq!(shell.changes_and_saves(&background), Some((true, 0)), "a changed document in the background does not matter to this command");
    assert_eq!(shell.tabs(), (vec![active.clone(), background], Some(active)), "saving moves no tab and activates nothing");
}

/// Covers FILECMD-023, FILECMD-024 and the edge case of changed background documents: an unchanged active document keeps
/// the command enabled, and running it writes nothing and shows no message.
#[test]
fn save_when_the_active_document_is_unchanged_should_write_nothing_and_show_no_message() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let background = shell.open("unchanged-background.txt");
    let active = shell.open("unchanged-active.txt");
    shell.change(&background);
    shell.set_status(UNTOUCHED);
    let is_enabled = shell.is_enabled(SAVE);

    // Act
    let outcome = shell.run(SAVE, &[]);

    // Assert
    assert!(is_enabled, "the captures show the button enabled with nothing edited");
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shell.changes_and_saves(&active), Some((false, 0)));
    assert_eq!(shell.changes_and_saves(&background), Some((true, 0)));
    assert_eq!(shell.status(), UNTOUCHED);
}

/// Covers FILECMD-020, FILECMD-022 and the edge case of another changed document being active: with the focus in the
/// explorer, its selected file is saved and the active document is not; nothing is opened or activated.
#[test]
fn save_when_a_changed_file_is_selected_in_the_focused_explorer_should_save_that_file_and_not_the_active_document() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let selected = shell.open("selected-file.txt");
    let active = shell.open("selected-active.txt");
    shell.change(&selected);
    shell.change(&active);
    shell.select(&one("selected-file.txt"), &[&selected]);
    shell.show(EXPLORER);
    let is_enabled = shell.is_enabled(SAVE);

    // Act
    let outcome = shell.run(SAVE, &[]);

    // Assert
    assert!(is_enabled);
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shell.changes_and_saves(&selected), Some((false, 1)));
    assert_eq!(shell.changes_and_saves(&active), Some((true, 0)));
    assert_eq!(shell.tabs(), (vec![active.clone(), selected], Some(active)));
}

/// Covers FILECMD-022 and FILECMD-023: with the focus in the explorer, the command is enabled exactly when it
/// would save a file, whatever the active document has.
#[test]
fn is_enabled_when_the_explorer_is_focused_should_follow_whether_saving_the_selection_saves_a_file() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let changed = shell.open("enabled-changed.txt");
    let unchanged = shell.open("enabled-unchanged.txt");
    let active = shell.open("enabled-active.txt");
    shell.change(&changed);
    shell.change(&active);
    shell.show(EXPLORER);
    let closed = changed.with_file_name("enabled-closed.txt");
    let cases: [(&str, SelectedItems, Vec<&Path>, bool); 8] = [
        ("nothing selected", SelectedItems::Nothing, Vec::new(), false),
        ("an item saving does nothing for, such as a folder", one("docs"), Vec::new(), false),
        ("a file that is not open", one("enabled-closed.txt"), vec![&closed], false),
        ("an open file without changes", one("enabled-unchanged.txt"), vec![&unchanged], false),
        ("an open file with changes", one("enabled-changed.txt"), vec![&changed], true),
        ("an item that contains a changed file, such as a project", one("App"), vec![&closed, &unchanged, &changed], true),
        ("several items without changes", SelectedItems::Several, vec![&unchanged, &closed], false),
        ("several items, one with changes", SelectedItems::Several, vec![&unchanged, &changed], true),
    ];

    for (case, selection, covered, expected) in cases {
        shell.select(&selection, &covered);

        // Act
        let is_enabled = shell.is_enabled(SAVE);

        // Assert
        assert_eq!(is_enabled, expected, "case: {case}");
    }
}

/// Covers FILECMD-022: every changed file the selection stands for is saved, once, and nothing else is: the files of several
/// selected items, or of one that contains them, such as a project.
#[test]
fn save_when_the_selection_in_the_focused_explorer_stands_for_several_files_should_save_each_changed_one_once() {
    // Arrange
    let cases = [("several selected items", SelectedItems::Several), ("one item that contains the files", one("App"))];

    for (case, selection) in cases {
        let shell = FileCommandShell::new().expect("the shell can be set up");
        let first = shell.open("several-first.txt");
        let unchanged = shell.open("several-unchanged.txt");
        let second = shell.open("several-second.txt");
        let active = shell.open("several-active.txt");
        for path in [&first, &second, &active] {
            shell.change(path);
        }
        shell.select(&selection, &[&first, &first, &unchanged, &second]);
        shell.show(EXPLORER);

        // Act
        let outcome = shell.run(SAVE, &[]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "case: {case}");
        assert_eq!(shell.changes_and_saves(&first), Some((false, 1)), "case: {case}");
        assert_eq!(shell.changes_and_saves(&second), Some((false, 1)), "case: {case}");
        assert_eq!(shell.changes_and_saves(&unchanged), Some((false, 0)), "case: {case}");
        assert_eq!(shell.changes_and_saves(&active), Some((true, 0)), "case: {case}: the active document is not selected");
    }
}

/// Covers FILECMD-020: in the editor, or in any tool window that is not the explorer, the command applies to the active
/// document, whatever is still selected in the explorer.
#[test]
fn save_when_the_user_left_the_explorer_should_save_the_active_document_again() {
    // Arrange
    let cases = [
        ("another tool window is shown", "window.show-tool-window", Some(("toolWindow", OUTPUT.as_str().to_owned()))),
        ("the explorer is closed", "window.close-tool-window", Some(("toolWindow", EXPLORER.as_str().to_owned()))),
        ("the next document is activated", "window.next-document", None),
    ];

    for (case, leaving_command, argument) in cases {
        let shell = FileCommandShell::new().expect("the shell can be set up");
        choose(&shell.context, NEW_TABS_TO_THE_RIGHT, json!(true));
        let selected = shell.open("left-selected.txt");
        let first = shell.open("left-first.txt");
        let second = shell.open("left-second.txt");
        for path in [&selected, &first, &second] {
            shell.change(path);
        }
        shell.run("window.activate-document", &[("path", &first.to_string_lossy())]);
        shell.select(&one("left-selected.txt"), &[&selected]);
        shell.show(EXPLORER);
        let pairs: Vec<(&str, &str)> = argument.iter().map(|(name, value)| (*name, value.as_str())).collect();
        let left = shell.run(leaving_command, &pairs);
        let active = shell.tabs().1.expect("documents are open");

        // Act
        let outcome = shell.run(SAVE, &[]);

        // Assert
        assert_eq!(left, CommandOutcome::Completed, "case: {case}");
        assert_eq!(outcome, CommandOutcome::Completed, "case: {case}");
        assert_eq!(shell.changes_and_saves(&active), Some((false, 1)), "case: {case}");
        assert_eq!(shell.changes_and_saves(&selected), Some((true, 0)), "case: {case}");
    }
}

/// Covers FILECMD-024, FILECMD-031, FILECMD-040 and the edge cases of nothing open and nothing selected: a disabled save
/// command saves nothing and shows no message; only its outcome says that it did not run. Save All, which is always enabled, runs and does the same.
#[test]
fn save_when_there_is_nothing_it_applies_to_should_do_nothing_and_leave_the_status_bar_alone() {
    // Arrange
    let cases = [
        ("Save Selected Items with no document open", SAVE, None),
        ("Save Selected Items with nothing selected in the focused explorer", SAVE, Some(SelectedItems::Nothing)),
        ("Save Selected Items with a folder selected in the focused explorer", SAVE, Some(one("docs"))),
        ("Save All with no solution and no document open", SAVE_ALL, None),
    ];

    for (case, command, selection) in cases {
        let shell = FileCommandShell::new().expect("the shell can be set up");
        let changed = selection.map(|selection| {
            let path = shell.open("disabled-active.txt");
            shell.change(&path);
            shell.select(&selection, &[]);
            shell.show(EXPLORER);
            path
        });
        shell.set_status(UNTOUCHED);

        // Act
        let outcome = shell.run(command, &[]);

        // Assert
        if command == SAVE_ALL {
            assert_eq!(outcome, CommandOutcome::Completed, "case: {case}: it is always enabled");
        } else {
            assert!(matches!(outcome, CommandOutcome::Failed { .. }), "case: {case}: automation is told it did not run: {outcome:?}");
        }
        assert_eq!(shell.status(), UNTOUCHED, "case: {case}");
        assert_eq!(changed.and_then(|path| shell.changes_and_saves(&path)).unwrap_or((true, 0)), (true, 0), "case: {case}");
    }
}

/// Covers FILECMD-023, FILECMD-031 and the edge case of nothing open: Save Selected Items needs a document, changed or not, and Save All nothing at all.
#[test]
fn is_enabled_when_documents_and_solutions_are_opened_and_closed_should_follow_what_is_open() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let both = |current: &FileCommandShell| (current.is_enabled(SAVE), current.is_enabled(SAVE_ALL));

    // Act
    let nothing_open = both(&shell);
    let path = shell.open("enablement.txt");
    let document_open = both(&shell);
    shell.run("window.close-document", &[("path", &path.to_string_lossy())]);
    let last_document_closed = both(&shell);
    shell.open_solution().expect("the solution file can be written");
    let solution_open = both(&shell);
    shell.run("file.close-solution", &[]);
    let solution_closed = both(&shell);

    // Assert
    assert_eq!(nothing_open, (false, true));
    assert_eq!(document_open, (true, true), "an unchanged document is enough for both");
    assert_eq!(last_document_closed, (false, true));
    assert_eq!(solution_open, (false, true), "a solution alone is not enough for Save Selected Items");
    assert_eq!(solution_closed, (false, true));
}

/// Covers FILECMD-030: Save All saves every changed document, active or not, whatever is focused and selected, and writes
/// no unchanged one.
#[test]
fn save_all_when_documents_are_changed_should_save_each_of_them_and_no_other_whatever_is_focused() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let background = shell.open("all-background.txt");
    let unchanged = shell.open("all-unchanged.txt");
    let active = shell.open("all-active.txt");
    shell.change(&background);
    shell.change(&active);
    shell.select(&one("all-unchanged.txt"), &[&unchanged]);
    shell.show(EXPLORER);

    // Act
    let outcome = shell.run(SAVE_ALL, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shell.changes_and_saves(&background), Some((false, 1)));
    assert_eq!(shell.changes_and_saves(&active), Some((false, 1)));
    assert_eq!(shell.changes_and_saves(&unchanged), Some((false, 0)), "an unchanged file is not written");
    assert_eq!(shell.tabs().1, Some(active));
}

/// Covers FILECMD-031: with nothing to save, Save All writes nothing and shows no message.
#[test]
fn save_all_when_no_document_is_changed_should_write_nothing_and_show_no_message() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let path = shell.open("all-nothing.txt");
    shell.set_status(UNTOUCHED);

    // Act
    let outcome = shell.run(SAVE_ALL, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shell.changes_and_saves(&path), Some((false, 0)));
    assert_eq!(shell.status(), UNTOUCHED);
}

/// Covers FILECMD-035 and FILECMD-040: a file that cannot be written keeps its changes, the status bar names it and says
/// why, and the other files of the same command are still saved.
#[test]
fn save_when_one_of_several_files_cannot_be_written_should_keep_its_changes_name_it_and_save_the_others() {
    // Arrange
    let cases = [("Save Selected Items", SAVE), ("Save All", SAVE_ALL)];

    for (case, command) in cases {
        let shell = FileCommandShell::new().expect("the shell can be set up");
        let before = shell.open("failing-before.txt");
        let locked = shell.open("failing-locked.txt");
        let after = shell.open("failing-after.txt");
        for path in [&before, &locked, &after] {
            shell.change(path);
        }
        shell.fail_saving(&locked, "the disk is full");
        shell.select(&SelectedItems::Several, &[&before, &locked, &after]);
        shell.show(EXPLORER);

        // Act
        let outcome = shell.run(command, &[]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "case: {case}: the outcome of saving is read as state");
        assert_eq!(shell.changes_and_saves(&before), Some((false, 1)), "case: {case}");
        assert_eq!(shell.changes_and_saves(&locked), Some((true, 1)), "case: {case}: it was tried, and keeps its changes");
        assert_eq!(shell.changes_and_saves(&after), Some((false, 1)), "case: {case}");
        let status = shell.status();
        assert!(status.contains("failing-locked.txt") && status.contains("the disk is full"), "case: {case}: {status}");
        assert!(!status.contains("failing-before.txt") && !status.contains("failing-after.txt"), "case: {case}: only the failed file is named: {status}");
    }
}

/// Covers BUILD-020 and BUILD-021 for what a build needs to know: a feature that saves first learns when the files are written, or which could not be.
#[test]
fn save_changed_documents_when_awaited_should_say_whether_every_file_was_written() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let changed = shell.open("awaited-changed.txt");
    let unchanged = shell.open("awaited-unchanged.txt");
    let save = || {
        let saving = shell.context.update(|app| save_changed_documents(&shell.documents, SavePurpose::SAVING, app));
        shell.context.foreground_executor().block_test(saving)
    };
    let nothing_to_save = save();
    shell.change(&changed);

    // Act
    let saved = save();
    let written = (shell.changes_and_saves(&changed), shell.changes_and_saves(&unchanged));
    shell.change(&changed);
    shell.fail_saving(&changed, "the disk is full");
    let failed = save();

    // Assert
    assert_eq!((nothing_to_save, saved), (Ok(()), Ok(())));
    assert_eq!(written, (Some((false, 1)), Some((false, 0))), "only the changed file is written");
    assert_eq!(failed, Err(shell.status()), "the caller is told what the status bar says");
    assert!(shell.status().contains("awaited-changed.txt") && shell.status().contains("the disk is full"), "unexpected message: {}", shell.status());
}

/// Covers PEEK-028: a feature that names a document saves that one alone, writes nothing when it has no changes, and learns that none is open.
#[test]
fn save_document_when_a_document_is_named_should_save_that_one_alone() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let named = shell.open("named.txt");
    let active = shell.open("active.txt");
    shell.change(&named);
    shell.change(&active);
    let save = |path: &Path| {
        let outcome = shell.context.update(|app| save_document(path, app));
        shell.context.run_until_parked();
        outcome
    };

    // Act
    let outcomes = [save(&named), save(&named)];
    let missing = save(&named.with_file_name("missing.txt"));

    // Assert
    assert_eq!(outcomes, [Ok(None), Ok(None)], "a person is given no number (FILECMD-045)");
    assert_eq!(shell.changes_and_saves(&named), Some((false, 1)), "the second time there was nothing to write (FILECMD-024)");
    assert_eq!(shell.changes_and_saves(&active), Some((true, 0)), "the active document is another one");
    assert!(missing.is_err_and(|message| message.contains("missing.txt")));
}

/// Covers FILECMD-053: a person opens a file outside of the agent's folders that no editor can show, with the command or with the dialog. The status bar names
/// it to the person, and an agent reads that a file could not be opened.
#[test]
fn open_file_when_a_person_cannot_open_a_file_outside_should_not_name_it_to_an_agent() {
    for is_chosen in [false, true] {
        // Arrange
        let shell = FileCommandShell::new().expect("the shell can be set up");
        let path = env::temp_dir().join("Zanzibar.unknown");

        // Act
        if is_chosen {
            shell.run("file.open-file", &[]);
            shell.context.simulate_path_prompt_response(|_| Some(vec![path]));
            shell.context.run_until_parked();
        } else {
            shell.run("file.open-file", &[("path", &path.to_string_lossy())]);
        }

        // Assert
        let told =
            shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| StatusMessage::text_for_reader(agent_app)));
        assert!(shell.status().contains("Zanzibar"), "chosen in the dialog: {is_chosen}, {}", shell.status());
        assert_eq!(told, "The file could not be opened.", "chosen in the dialog: {is_chosen}");
    }
}
