//! Hostile-input tests for an agent that takes the rename of a type and its file back or makes it again (specs/editor/rename.md: RENAME-022, RENAME-034 and
//! RENAME-037; UNDOREDO-050 and UNDOREDO-052 in specs/shell/undo-redo.md).

use std::{fs, path::Path};

use rustide_automation::RunOutcome;
use serde_json::{Value, json};

use crate::{
    mcp_shell::text,
    previewed_changes_shell::lead,
    quick_action_shell::{ADDED, ActionShell, CART, SHELF, VAULT, Way, has_failed_with_a_reason, leaks_in},
    rename_file_shell::{BOTH, CART_NAME, HAMPER_NAME, RenamesTypeFiles as _, named},
    rename_meanwhile_for_agents::{STEP_COUNTS, take_steps},
    rename_shell::{CLOSED_FILES, Loss, MOVE_FILES, Renames as _, start_renaming},
};

/// The commands that take a rename in one document back.
const UNDOING: [&str; 2] = ["edit.undo", "edit.undo-steps"];

/// The commands that make a rename in one document again.
const REDOING: [&str; 2] = ["edit.redo", "edit.redo-steps"];

/// The commands that take a rename in several files back.
const UNDOING_ALL: [&str; 3] = ["edit.undo", "edit.undo-steps", "edit.undo-last-global-action"];

/// The commands that make a rename in several files again.
const REDOING_ALL: [&str; 3] = ["edit.redo", "edit.redo-steps", "edit.redo-last-global-action"];

/// Returns the arguments of the command `id`.
fn arguments_of(id: &str) -> &'static [(&'static str, &'static str)] {
    if id.ends_with("-steps") { &[("count", "1")] } else { &[] }
}

/// Runs `id` as the agent, and returns how it ended, as the agent reads it. What works on several files goes on after its command, and `shell.undo-steps` tells
/// how that ended.
fn run(shell: &ActionShell, id: &str) -> Value {
    let outcome = shell.run_for_the_agent(id, arguments_of(id));
    shell.shell.wait_until(|own| own.state("shell.undo-steps").pointer("/lastGlobalOperation/status") != Some(&json!("running")));
    if !matches!(outcome, Some(RunOutcome::Started { .. })) {
        return shell.ending(outcome.as_ref());
    }
    let last = shell.read("shell.undo-steps").get("lastGlobalOperation").cloned().unwrap_or_default();
    let status = if text(&last, "status") == "stopped" { "failed" } else { text(&last, "status") };
    json!({ "status": status, "message": text(&last, "reason") })
}

/// Runs each of `commands` as the agent, and returns those that were not refused for just the permissions `missing`, or that changed something.
fn not_refused_for(shell: &ActionShell, commands: &[&'static str], missing: &[&str]) -> Vec<String> {
    let mut found = Vec::new();
    for id in commands {
        let before = shell.untouched();
        let ending = run(shell, id);
        let names_them = BOTH.iter().all(|name| text(&ending, "message").contains(name) == missing.contains(name));
        let has_changed = shell.untouched() != before;
        if !has_failed_with_a_reason(&ending) || !names_them || has_changed {
            found.push(format!("{id}: changed: {has_changed}, {ending}"));
        }
    }
    found
}

/// Covers RENAME-034 and RENAME-037: whoever renamed the class with its file, the agent takes it back and makes it again only with Rename and Move Files, and
/// with Change Closed Files too when a closed file was written. Each missing permission is named, and nothing changes without it. A person needs none.
#[test]
fn undo_when_the_file_was_renamed_should_need_the_permissions() {
    for has_shelf in [false, true] {
        for is_by_the_agent in [true, false] {
            for missing in [&[MOVE_FILES][..], &[CLOSED_FILES], &BOTH] {
                if !has_shelf && missing != [MOVE_FILES] {
                    continue;
                }
                // Arrange
                let shell = start_renaming(&BOTH).expect("the app starts");
                let others = if has_shelf { vec![shell.shelf_change()] } else { Vec::new() };
                let ending = shell.rename_cart(is_by_the_agent, &[], &others);
                let is_renamed = shell.shell.wait_until(|_| shell.is_all_renamed(has_shelf));
                let (undoing, redoing) = if has_shelf { (&UNDOING_ALL[..], &REDOING_ALL[..]) } else { (&UNDOING[..], &REDOING[..]) };
                for (name, loss) in [(MOVE_FILES, Loss::MovePermission), (CLOSED_FILES, Loss::Permission)] {
                    if missing.contains(&name) {
                        shell.lose(loss);
                    }
                }

                // Act
                let undone_without = not_refused_for(&shell, undoing, missing);
                shell.shell.run("edit.undo", &[]);
                let is_undone = shell.shell.wait_until(|_| shell.is_all_back());
                let redone_without = not_refused_for(&shell, redoing, missing);
                shell.allow(missing);
                let redone = run(&shell, "edit.redo");
                let is_redone = shell.shell.wait_until(|_| shell.is_all_renamed(has_shelf));
                let undone = run(&shell, "edit.undo");

                // Assert
                let case = format!("closed file: {has_shelf}, by the agent: {is_by_the_agent}, without {missing:?}");
                assert!(is_renamed && is_undone, "{case}: a person may do all of it: {ending}, {:?}", shell.now());
                assert_eq!((undone_without, redone_without), (Vec::new(), Vec::new()), "{case}");
                assert!(is_redone, "{case}: {redone}, {:?}", shell.now());
                assert!(shell.shell.wait_until(|_| shell.is_all_back()), "{case}: {undone}, {:?}", shell.now());
            }
        }
    }
}

/// Covers RENAME-037: a rename that left the file alone is taken back without Rename and Move Files.
#[test]
fn undo_when_the_file_was_left_alone_should_need_no_permission() {
    for is_by_the_agent in [true, false] {
        // Arrange
        let shell = start_renaming(&[]).expect("the app starts");
        let renamed = shell.rename_cart(is_by_the_agent, &[("renameFile", "false")], &[]);
        let is_renamed = shell.shell.wait_until(|_| shell.is_renamed().0);

        // Act
        let undone = run(&shell, "edit.undo");

        // Assert
        assert!(is_renamed && shell.is_all_back(), "by the agent: {is_by_the_agent}: {renamed}, {undone}");
    }
}

/// Covers RENAME-037 and UNDOREDO-052: a file that is in the way, or the renamed file missing, stops Undo and Redo of the agent as a whole. What is in the way
/// keeps its text, and the message names the file.
#[test]
fn undo_when_a_file_is_in_the_way_or_gone_should_change_nothing() {
    for is_redo in [false, true] {
        for is_in_the_way in [true, false] {
            // Arrange
            let shell = start_renaming(&BOTH).expect("the app starts");
            shell.rename_cart(true, &[], &[shell.shelf_change()]);
            let is_renamed = shell.is_all_renamed(true);
            if is_redo {
                run(&shell, "edit.undo");
            }
            let is_prepared = !is_redo || shell.is_all_back();
            let (present, other) = if is_redo { (CART_NAME, HAMPER_NAME) } else { (HAMPER_NAME, CART_NAME) };
            let changed = if is_in_the_way {
                fs::write(shell.solution_folder().join(other), "class Other { }\n")
            } else {
                fs::remove_file(shell.solution_folder().join(present))
            };
            changed.expect("the file can be changed");
            let before = shell.now();

            // Act
            let ending = run(&shell, if is_redo { "edit.redo" } else { "edit.undo" });

            // Assert
            let case = format!("redo: {is_redo}, in the way: {is_in_the_way}: {ending}");
            assert!(is_renamed && is_prepared, "{case}");
            assert_eq!(shell.now(), before, "{case}");
            assert!(has_failed_with_a_reason(&ending), "{case}");
            assert!(text(&ending, "message").contains(if is_in_the_way { other } else { present }), "{case}");
        }
    }
}

/// Covers RENAME-034, "Both are refused when a file of the rename lies outside the agent's folders, whoever renamed", and RENAME-037: the agent neither takes
/// back nor makes again what a person renamed in a closed folder, and is told no difference between a free old name and one that is taken.
#[test]
fn undo_when_the_file_is_in_a_closed_folder_should_be_refused_in_the_same_words() {
    for way in [Way::Outside, Way::ThroughALink, Way::InGitsFolder, Way::InRustidesFolder, Way::InTheSettingsFolder] {
        let read = [false, true].map(|is_taken| {
            // Arrange
            let shell = start_renaming(&BOTH).expect("the app starts");
            let path = shell.vault(way).expect("the file can be named");
            shell.open_as_a_person(&path).expect("the file opens");
            let renamed = shell.rename_type_in(false, &path, "Hamper", &[], &[]);
            let new_path = path.with_file_name(HAMPER_NAME);
            let is_renamed = shell.shell.wait_until(|_| new_path.is_file() && !path.exists());
            if is_taken {
                fs::write(&path, "class Other { }\n").expect("the file can be written");
            }
            let before = shell.now();

            // Act
            let endings = UNDOING.map(|id| run(&shell, id));

            // Assert
            let case = format!("{way:?}, taken: {is_taken}: {endings:?}");
            assert!(is_renamed, "{case}: a person may do it: {renamed}");
            assert_eq!(shell.now(), before, "{case}");
            assert!(endings.iter().all(has_failed_with_a_reason), "{case}");
            endings.map(|ending| ending.get("message").cloned())
        });
        assert_eq!(read[0], read[1], "{way:?}");
    }
}

/// Covers RENAME-034, "the same one whether the file is there or not", and RENAME-037: when a person's Undo stops for the file in a closed folder, the person
/// reads the name of the file, and the agent reads neither that nor whether a file has the old name or the renamed one is gone.
#[test]
fn undo_when_that_of_a_person_stops_in_a_closed_folder_should_not_tell_the_agent_which_file_or_why() {
    for way in [Way::Outside, Way::InGitsFolder, Way::InTheSettingsFolder] {
        let read = [true, false].map(|is_taken| {
            // Arrange
            let shell = start_renaming(&BOTH).expect("the app starts");
            let path = shell.vault(way).expect("the file can be named");
            shell.open_as_a_person(&path).expect("the file opens");
            shell.rename_type_in(false, &path, "Hamper", &[], &[]);
            let new_path = path.with_file_name(HAMPER_NAME);
            let is_renamed = shell.shell.wait_until(|_| new_path.is_file() && !path.exists());
            let changed = if is_taken { fs::write(&path, "class Other { }\n") } else { fs::remove_file(&new_path) };
            changed.expect("the file can be changed");
            let before = shell.now();

            // Act
            shell.shell.run("edit.undo", &[]);
            let is_told = shell.is_told(if is_taken { "Vault7391.cs" } else { HAMPER_NAME });

            // Assert
            assert!(is_renamed && is_told, "{way:?}, taken: {is_taken}: a person reads the name: {}", shell.shell.state("shell.status-bar"));
            assert_eq!(shell.now(), before, "{way:?}, taken: {is_taken}");
            text(&shell.read("shell.status-bar"), "text").to_owned()
        });
        assert!(read.iter().all(|told| !told.contains(".cs")), "{way:?}: {read:?}");
        assert_eq!(read[0], read[1], "{way:?}");
    }
}
/// Covers RENAME-034, "links resolved first", and RENAME-037: when the link above the renamed file leads to a closed folder afterwards, Undo of the agent gives
/// no file there another name.
#[test]
fn undo_when_the_link_above_leads_out_afterwards_should_rename_nothing_there() {
    for way in [Way::Outside, Way::InGitsFolder] {
        // Arrange
        let shell = start_renaming(&BOTH).expect("the app starts");
        let (kept, link) = (shell.solution_folder().join("Kept"), shell.solution_folder().join("passage"));
        fs::create_dir_all(&kept).expect("the folder can be made");
        fs::write(kept.join("Drawer.cs"), "class Drawer { }\n").expect("the file can be written");
        lead(&link, &kept).expect("the folder can be linked");
        let path = link.join("Drawer.cs");
        shell.open_as_a_person(&path).expect("the file opens");
        shell.rename_type_in(true, &path, "Hamper", &[], &[]);
        let is_renamed = kept.join(HAMPER_NAME).is_file();
        let closed = shell.vault(way).expect("the file can be named").with_file_name("");
        fs::write(closed.join(HAMPER_NAME), "class Drawer { }\n").expect("the file can be written");
        lead(&link, &closed).expect("the link can lead elsewhere");

        // Act
        let endings = UNDOING.map(|id| run(&shell, id));

        // Assert
        assert!(is_renamed, "{way:?}");
        assert!(closed.join(HAMPER_NAME).is_file() && !closed.join("Drawer.cs").exists(), "{way:?}: {endings:?}");
        assert!(endings.iter().all(has_failed_with_a_reason), "{way:?}: {endings:?}");
    }
}

/// Covers RENAME-037 and UNDOREDO-050: after a later change in a file of the rename, taking it back asks first, and the agent may answer for all files only
/// with the permissions. No answer that it may give without them changes the name of a file.
#[test]
fn undo_when_a_file_was_edited_since_should_need_the_permissions_for_the_answer() {
    for answer in ["all-files", "this-file"] {
        for has_permissions in [false, true] {
            // Arrange
            let shell = start_renaming(&BOTH).expect("the app starts");
            shell.rename_cart(false, &[], &[shell.shelf_change()]);
            let is_renamed = shell.shell.wait_until(|_| shell.is_all_renamed(true));
            shell.shell.run("editor.insert-text", &[("text", "x")]);
            shell.shell.run("edit.undo-last-global-action", &[]);
            shell.shell.wait_until(|own| !own.state("shell.question").is_null());
            let question = shell.shell.state("shell.question");
            if !has_permissions {
                shell.lose(Loss::MovePermission);
                shell.lose(Loss::Permission);
            }
            let before = shell.now();

            // Act
            let number = question.get("id").cloned().unwrap_or_default().to_string();
            let outcome = shell.run_for_the_agent("window.answer-question", &[("question", &number), ("answer", answer)]);
            shell.let_end();

            // Assert
            let case = format!("{answer}, with permissions: {has_permissions}: {:?}, {question}", shell.ending(outcome.as_ref()));
            assert!(is_renamed && text(&question, "kind") == "edit.take-steps-in-closed-files-with-rename", "{case}");
            if has_permissions && answer == "all-files" {
                assert!(shell.shell.wait_until(|_| shell.is_all_back()), "{case}: {:?}", shell.now());
            } else if !has_permissions {
                assert_eq!(shell.now().on_disk, before.on_disk, "{case}");
            }
        }
    }
}

/// Covers RENAME-037, "A document that was saved under another name since is not touched; the action then stops with the reason".
#[test]
fn undo_when_the_document_was_saved_under_another_name_since_should_change_nothing() {
    // Arrange
    let shell = start_renaming(&BOTH).expect("the app starts");
    shell.rename_cart(true, &[], &[shell.shelf_change()]);
    let is_renamed = shell.is_all_renamed(true);
    let elsewhere = shell.solution_folder().join("Elsewhere.cs");
    let saved = shell.shell.run("file.save-as", &[("path", &elsewhere.to_string_lossy())]);
    let is_saved = shell.shell.wait_until(|_| shell.now().document("Elsewhere.cs").is_some_and(|(_, is_dirty)| !is_dirty));
    let before = shell.now();

    // Act
    let ending = run(&shell, "edit.undo-last-global-action");

    // Assert
    assert!(is_renamed && is_saved, "{saved:?}");
    assert_eq!(shell.now(), before, "{ending}");
    assert!(has_failed_with_a_reason(&ending), "{ending}");
}

/// Covers RENAME-034 and RENAME-037: when the permission goes while Undo of the agent is under way, whenever that is, every file is back or none is.
#[test]
fn undo_when_the_permission_goes_meanwhile_should_take_back_all_or_nothing() {
    let is_shelf_renamed = |path: &Path| fs::read_to_string(path).is_ok_and(|now| now == format!("{ADDED}{SHELF}"));
    for step_count in STEP_COUNTS {
        // Arrange
        let shell = start_renaming(&BOTH).expect("the app starts");
        shell.rename_cart(true, &[], &[shell.shelf_change()]);
        let is_renamed = shell.is_all_renamed(true);
        let request = shell.shell.run_as(&shell.agent, "edit.undo", &[]);
        take_steps(&shell, step_count);

        // Act
        shell.lose(Loss::MovePermission);
        shell.let_end();

        // Assert
        let now = shell.now();
        assert!(is_renamed, "after {step_count} steps");
        assert!(shell.is_all_back() || shell.is_all_renamed(true), "after {step_count} steps: {request:?}, {now:?}");
        assert_eq!(is_shelf_renamed(&shell.shelf()), named(&now, HAMPER_NAME) == Some(CART), "after {step_count} steps");
    }
}

/// Covers RENAME-037 and UNDOREDO-052: a person's Undo of the agent's rename through a folder that the agent may not use any more is not the agent's business:
/// the state of the steps names the file to nobody who may not read it.
#[test]
fn undo_steps_when_a_person_renamed_in_a_closed_folder_should_not_name_the_file_to_the_agent() {
    for way in [Way::InGitsFolder, Way::InTheSettingsFolder] {
        // Arrange
        let shell = start_renaming(&BOTH).expect("the app starts");
        let path = shell.vault(way).expect("the file can be named");
        shell.open_as_a_person(&path).expect("the file opens");

        // Act
        shell.rename_type_in(false, &path, "Cellar7391", &[], &[]);
        let is_renamed = shell.shell.wait_until(|_| path.with_file_name("Cellar7391.cs").is_file());

        // Assert
        assert!(is_renamed && fs::read_to_string(path.with_file_name("Cellar7391.cs")).is_ok_and(|now| now == VAULT), "{way:?}");
        // That the document is open, and its path, an agent may read (MCPOPTIONS-054).
        let read = shell.read("shell.undo-steps");
        let steps =
            ["globalAction", "undo", "redo", "lastGlobalOperation"].map(|name| (name.to_owned(), read.get(name).cloned().unwrap_or_default().to_string()));
        assert_eq!(leaks_in(&steps), [], "{way:?}: {steps:?}");
        assert_eq!(shell.read("editor.rename"), json!(null), "{way:?}");
    }
}
