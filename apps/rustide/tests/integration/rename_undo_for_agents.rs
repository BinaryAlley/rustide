//! Hostile-input tests for an agent that takes a rename back or makes it again (specs/editor/rename.md: RENAME-022 and RENAME-034; FINDFILES-059): its own and
//! a person's, without the permission or the folder for one of the files.

use std::{
    fs,
    path::{Path, PathBuf},
};

use rustide_automation::RunOutcome;
use rustide_user_interface::fixtures::switch_agent_permissions_on;

use crate::{
    mcp_shell::text,
    previewed_changes_meanwhile::open_another_solution,
    previewed_changes_shell::lead,
    quick_action_shell::{ADDED, ActionShell, CART, SHELF, VAULT, Way, leaks_in, vault_change},
    rename_shell::{CLOSED_FILES, Loss, Renames as _, SHELF_NAME, changing, start_renaming},
};

/// The commands that take a rename back, with their arguments.
const UNDOING: [(&str, &[(&str, &str)]); 3] = [("edit.undo", &[]), ("edit.undo-steps", &[("count", "1")]), ("edit.undo-last-global-action", &[])];

/// The commands that make a rename again, with their arguments.
const REDOING: [(&str, &[(&str, &str)]); 3] = [("edit.redo", &[]), ("edit.redo-steps", &[("count", "1")]), ("edit.redo-last-global-action", &[])];

/// Runs each command of `commands` as the agent, and returns what each ended with that did not say why it was refused, or that changed something.
fn not_refused(shell: &ActionShell, commands: [(&'static str, &[(&str, &str)]); 3]) -> Vec<(&'static str, String)> {
    let before = shell.now();
    let mut found = Vec::new();
    for (id, arguments) in commands {
        let outcome = shell.run_for_the_agent(id, arguments);
        shell.let_end();
        let is_refused = matches!(&outcome, Some(RunOutcome::Failed { message }) if !message.is_empty());
        let leaks = leaks_in(&[(id.to_owned(), format!("{outcome:?}"))]).len();
        if !is_refused || leaks > 0 || shell.now() != before {
            found.push((id, format!("{outcome:?}, changed: {}", shell.now() != before)));
        }
    }
    found
}

/// Runs `id` as a person, and returns whether `Cart.cs` has the change in the end, or not, as `is_renamed` says, with the file at `other` following it.
fn has_come(shell: &ActionShell, id: &'static str, other: &Path, is_renamed: bool) -> bool {
    shell.shell.run(id, &[]);
    shell.shell.wait_until(|_| {
        let is_other_changed = fs::read_to_string(other).is_ok_and(|now| now.starts_with(ADDED));
        shell.is_renamed().0 == is_renamed && is_other_changed == is_renamed
    })
}

/// Covers RENAME-034 and FINDFILES-059: without the permission an agent neither takes a rename back nor makes it again that wrote a closed file, its own or a
/// person's, by any of the commands. With the permission it does, in all files.
#[test]
fn undo_when_a_rename_wrote_a_closed_file_should_need_the_permission() {
    for is_by_the_agent in [true, false] {
        // Arrange
        let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
        let before = shell.now();
        let is_renamed = shell.rename_both(is_by_the_agent);
        shell.lose(Loss::Permission);

        // Act
        let undone_without = not_refused(&shell, UNDOING);
        let is_undone = has_come(&shell, "edit.undo-last-global-action", &shell.shelf(), false);
        let redone_without = not_refused(&shell, REDOING);
        let is_redone = has_come(&shell, "edit.redo-last-global-action", &shell.shelf(), true);
        shell.shell.context.update(|app| switch_agent_permissions_on(app, &[CLOSED_FILES]));
        let with = shell.run_for_the_agent("edit.undo-last-global-action", &[]);
        let is_undone_with = shell.shell.wait_until(|_| shell.now() == before);

        // Assert
        assert!(is_renamed && is_undone && is_redone, "by the agent: {is_by_the_agent}: a person may do all of it");
        assert_eq!((undone_without, redone_without), (Vec::new(), Vec::new()), "by the agent: {is_by_the_agent}");
        assert!(is_undone_with, "by the agent: {is_by_the_agent}: {with:?}, {:?}", shell.now());
    }
}

/// Covers RENAME-034: a refusal for want of the permission names it, for every command that takes a rename back.
#[test]
fn undo_when_the_permission_is_missing_should_name_it() {
    // Arrange
    let shell = start_renaming(&[]).expect("the app starts");
    let is_renamed = shell.rename_both(false);

    for (id, arguments) in UNDOING {
        // Act
        let outcome = shell.run_for_the_agent(id, arguments);

        // Assert
        assert!(is_renamed && format!("{outcome:?}").contains(CLOSED_FILES), "{id}: {outcome:?}");
    }
}

/// Covers RENAME-034 and FINDFILES-059, "is refused if a file lies outside the agent's folders": the agent cannot take back or make again a person's rename
/// that changed a file it may not use, also with the permission, and reads nothing of that file.
#[test]
fn undo_when_the_rename_of_a_person_changed_a_file_closed_to_the_agent_should_be_refused() {
    for way in [Way::Outside, Way::ThroughALink, Way::InGitsFolder, Way::InRustidesFolder, Way::InTheSettingsFolder] {
        // Arrange
        let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
        let closed = shell.vault(way).expect("the file can be named");
        shell.rename_as_a_person();
        shell.find_places();
        shell.answer_rename(changing(vec![shell.cart_rename(), vault_change(closed.clone())]));
        let is_renamed = shell.shell.wait_until(|_| fs::read_to_string(&closed).is_ok_and(|now| now.starts_with(ADDED)) && shell.is_renamed().0);

        // Act
        let undone = not_refused(&shell, UNDOING);
        let told_after_undoing = shell.everything_read();
        let is_undone = has_come(&shell, "edit.undo-last-global-action", &closed, false);
        let redone = not_refused(&shell, REDOING);

        // Assert
        assert!(is_renamed && is_undone, "{way:?}: a person may do it: {:?}", shell.now());
        assert_eq!((undone, redone), (Vec::new(), Vec::new()), "{way:?}");
        assert_eq!(leaks_in(&told_after_undoing), [], "{way:?}");
        assert_eq!(leaks_in(&shell.everything_read()), [], "{way:?}");
    }
}

/// Covers RENAME-034 and MCPOPTIONS-059: once a person has opened another solution, the agent cannot take its own rename in the old one back or make it again.
#[test]
fn undo_when_a_person_opened_another_solution_should_be_refused() {
    // Arrange
    let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
    let is_renamed = shell.rename_both(true);
    // Unsaved changes would keep the other solution from being opened before a person has answered.
    shell.shell.run("file.save-all", &[]);
    let is_saved = shell.shell.wait_until(|_| shell.now().document("Cart.cs").is_some_and(|(_, is_dirty)| !is_dirty));
    let next = tempfile::tempdir().expect("a folder can be made");
    let has_changed = open_another_solution(&shell, next.path());

    // Act
    let undone = not_refused(&shell, UNDOING);

    // Assert
    assert!(is_renamed && is_saved && has_changed, "{is_renamed}, {is_saved}, {has_changed}");
    assert_eq!(undone, Vec::new());
    assert_eq!(fs::read_to_string(shell.shelf()).ok(), Some(format!("{ADDED}{SHELF}")));
}

/// Covers RENAME-034, "links resolved first": when the link through which a file was renamed leads to a closed folder afterwards, undo and redo of the agent do
/// not write the file there, although it has the very text that they would replace.
#[test]
fn undo_when_a_link_leads_to_a_closed_folder_afterwards_should_not_write_there() {
    for way in [Way::Outside, Way::InGitsFolder] {
        // Arrange
        let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
        let (kept, link) = (shell.solution_folder().join("Kept"), shell.solution_folder().join("passage"));
        let closed = shell.vault(way).expect("the file can be named");
        let through_the_link: PathBuf = link.join("Vault7391.cs");
        fs::create_dir_all(&kept).expect("the folder can be made");
        fs::write(kept.join("Vault7391.cs"), VAULT).expect("the file can be written");
        lead(&link, &kept).expect("the folder can be linked");
        shell.rename();
        shell.find_places();
        shell.answer_rename(changing(vec![shell.cart_rename(), vault_change(through_the_link.clone())]));
        let is_renamed = fs::read_to_string(&through_the_link).is_ok_and(|now| now.starts_with(ADDED));
        let renamed = format!("{ADDED}{VAULT}");
        fs::write(&closed, &renamed).expect("the file can be written");
        lead(&link, &closed.with_file_name("")).expect("the link can lead elsewhere");

        // Act
        let outcomes = UNDOING.map(|(id, arguments)| {
            let outcome = shell.run_for_the_agent(id, arguments);
            shell.let_end();
            outcome
        });

        // Assert
        assert!(is_renamed, "{way:?}");
        assert_eq!(fs::read_to_string(&closed).ok(), Some(renamed), "{way:?}: {outcomes:?}");
    }
}

/// Covers RENAME-034 and UNDOREDO-051: once a person has opened every file of the rename, undo changes documents alone, which needs no permission, and writes
/// nothing on disk.
#[test]
fn undo_when_every_file_is_open_by_then_should_need_no_permission() {
    // Arrange
    let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
    let is_renamed = shell.rename_both(true);
    shell.shell.run("file.open-file", &[("path", &shell.shelf().to_string_lossy())]);
    let is_open = shell.shell.wait_until(|_| shell.now().document(SHELF_NAME).is_some_and(|(shown, _)| shown.starts_with(ADDED)));
    shell.lose(Loss::Permission);
    let on_disk = shell.now().on_disk;

    // Act
    let outcome = shell.run_for_the_agent("edit.undo-last-global-action", &[]);

    // Assert
    let after = shell.now();
    assert!(is_renamed && is_open);
    assert_eq!((after.document("Cart.cs"), after.document(SHELF_NAME)), (Some((CART, false)), Some((SHELF, true))), "{outcome:?}");
    assert_eq!(after.on_disk, on_disk);
}

/// Covers RENAME-034 and FILECMD-053: when a person's undo fails for a file that the agent may not use, the agent reads nowhere which one it was.
///
/// It fails on purpose until it is repaired: the status bar and `lastGlobalOperation` of `shell.undo-steps` and `shell.redo-steps` name the file to the agent.
#[test]
fn undo_when_that_of_a_person_fails_for_a_closed_file_should_not_name_it_to_the_agent() {
    for way in [Way::Outside, Way::InGitsFolder] {
        // Arrange
        let shell = start_renaming(&[]).expect("the app starts");
        let closed = shell.vault(way).expect("the file can be named");
        shell.rename_as_a_person();
        shell.find_places();
        shell.answer_rename(changing(vec![shell.cart_rename(), vault_change(closed.clone())]));
        let is_renamed = shell.shell.wait_until(|_| fs::read_to_string(&closed).is_ok_and(|now| now.starts_with(ADDED)) && shell.is_renamed().0);
        fs::write(&closed, "class Other { }\n").expect("the file can be written");
        let before = shell.now();

        // Act
        shell.shell.run("edit.undo-last-global-action", &[]);
        let is_told = shell.shell.wait_until(|own| text(&own.state("shell.status-bar"), "text").contains("Vault7391.cs"));

        // Assert
        assert!(is_renamed && is_told, "{way:?}: a person reads the name: {}", shell.shell.state("shell.status-bar"));
        assert_eq!(shell.now(), before, "{way:?}");
        assert_eq!(leaks_in(&shell.everything_read()), [], "{way:?}");
    }
}
