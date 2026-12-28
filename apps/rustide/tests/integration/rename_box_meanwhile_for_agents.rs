//! Hostile-input tests for what happens to the box in which a symbol gets another name while an agent waits (specs/editor/rename.md: RENAME-018, RENAME-032,
//! RENAME-034 and RENAME-035; specs/options/mcp-page.md: MCPOPTIONS-041): the agent loses what it was allowed, texts change, documents and solutions close,
//! somebody else renames, and links lead elsewhere.

use std::{fs, slice::from_ref};

use rustide_user_interface::fixtures::switch_agent_permissions_on;
use serde_json::{Value, json};

use crate::{
    mcp_shell::text,
    previewed_changes_meanwhile::open_another_solution,
    previewed_changes_shell::lead,
    quick_action_shell::{ADDED, ActionShell, OPERATIONS, VAULT, Way, has_failed_with_a_reason, leaks_in, vault_change},
    rename_meanwhile_for_agents::{STEP_COUNTS, take_steps},
    rename_shell::{APPLY, BOX, CLOSED_FILES, Loss, RENAME, RenameBox as _, Renames as _, SHELF_NAME, changing, start_renaming},
};

/// Covers RENAME-034: what counts for Enter is what is allowed when the files are about to be changed, not when the box was opened or Enter was pressed.
#[test]
fn apply_rename_when_the_permission_changes_meanwhile_should_follow_it() {
    for is_given in [false, true] {
        for is_before_enter in [true, false] {
            // Arrange
            let shell = start_renaming(if is_given { &[] } else { &[CLOSED_FILES] }).expect("the app starts");
            shell.open_box_with(true, &[shell.shelf_change()]).expect("the box opens");
            let before = shell.now();
            let change_permission = || {
                if is_given {
                    shell.shell.context.update(|app| switch_agent_permissions_on(app, &[CLOSED_FILES]));
                } else {
                    shell.lose(Loss::Permission);
                }
            };

            // Act
            if is_before_enter {
                change_permission();
            }
            let outcome = shell.run_for(true, APPLY, &[]);
            if !is_before_enter {
                change_permission();
            }
            shell.answer_rename(changing(vec![shell.cart_rename(), shell.shelf_change()]));

            // Assert
            let case = format!("given: {is_given}, before Enter: {is_before_enter}");
            let ending = shell.ending(outcome.as_ref());
            if is_given {
                assert_eq!((text(&ending, "status"), shell.is_renamed()), ("finished", (true, true)), "{case}: {ending}");
            } else {
                assert!(text(&ending, "message").contains(CLOSED_FILES), "{case}: {ending}");
                assert_eq!(shell.now(), before, "{case}");
            }
        }
    }
}

/// Covers RENAME-034 and MCPOPTIONS-041: when MCP is switched off or the connection ends while the Enter of the agent waits, nothing changes afterwards.
#[test]
fn apply_rename_when_the_agent_is_gone_before_the_answer_should_be_given_up() {
    for loss in [Loss::Mcp, Loss::Connection] {
        for is_opened_by_the_agent in [true, false] {
            // Arrange
            let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
            shell.open_box_with(is_opened_by_the_agent, &[shell.shelf_change()]).expect("the box opens");
            let (before, steps) = (shell.now(), shell.shell.state("shell.undo-steps"));
            let outcome = shell.run_for(true, APPLY, &[]);
            shell.lose(loss);
            shell.shell.settle();

            // Act
            shell.answer_rename(changing(vec![shell.cart_rename(), shell.shelf_change()]));

            // Assert
            let case = format!("{loss:?}, opened by the agent: {is_opened_by_the_agent}");
            let ending = shell.ending_of(outcome.as_ref());
            assert_eq!((shell.now(), shell.shell.state("shell.undo-steps")), (before, steps), "{case}: {ending}");
            assert_ne!(text(&ending, "status"), "finished", "{case}: {ending}");
        }
    }
}

/// Has the agent lose what it was allowed, by `loss`, after various numbers of steps after its Enter. All files have the change in the end or none has.
///
/// # Panics
///
/// Panics when that is not so, which makes the test fail.
#[expect(clippy::expect_used, reason = "an app that does not start must fail the test that needs it")]
fn lose_at_many_steps(loss: Loss) {
    let mut given_up_count = 0;
    for step_count in STEP_COUNTS {
        let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
        shell.open_box_with(true, &[shell.shelf_change()]).expect("the box opens");
        let before = shell.now();
        let outcome = shell.run_for(true, APPLY, &[]);
        shell.answer_only(changing(vec![shell.cart_rename(), shell.shelf_change()]));
        take_steps(&shell, step_count);

        shell.lose(loss);
        shell.let_end();

        let ending = shell.ending_of(outcome.as_ref());
        if shell.is_renamed() != (true, true) {
            given_up_count += 1;
            assert_eq!(shell.now(), before, "{loss:?} after {step_count} steps: {ending}");
            assert_ne!(text(&ending, "status"), "finished", "{loss:?} after {step_count} steps: {ending}");
        }
    }
    assert!(given_up_count > 0, "{loss:?}: the rename was never given up");
}

/// Covers RENAME-032 and RENAME-034: whenever MCP is switched off after the Enter of the agent, all files have the change or none has.
#[test]
fn apply_rename_when_mcp_is_switched_off_while_files_are_changed_should_change_all_or_none() {
    lose_at_many_steps(Loss::Mcp);
}

/// Covers RENAME-032 and RENAME-034: whenever the permission goes after the Enter of the agent, all files have the change or none has.
#[test]
fn apply_rename_when_the_permission_goes_while_files_are_changed_should_change_all_or_none() {
    lose_at_many_steps(Loss::Permission);
}

/// Covers RENAME-032 and RENAME-034: whenever the connection ends after the Enter of the agent, all files have the change or none has.
#[test]
fn apply_rename_when_the_connection_ends_while_files_are_changed_should_change_all_or_none() {
    lose_at_many_steps(Loss::Connection);
}

/// Ends the open rename in one way, as a person.
type Ends = fn(&ActionShell);

/// Covers RENAME-018 and RENAME-035: when a person edits the text, closes the document or goes to another one while the Enter of the agent waits, the rename is
/// given up. The late answer changes nothing, and the agent reads that its command has failed.
#[test]
fn apply_rename_when_a_person_ends_the_rename_should_change_nothing_afterwards() {
    let cases: [(&str, Ends); 4] = [
        ("an edit", |shell| drop(shell.shell.run("editor.insert-text", &[("text", "x")]))),
        ("closed", |shell| drop(shell.shell.run("window.close-document", &[("path", &shell.cart().to_string_lossy())]))),
        ("another document", |shell| drop(shell.shell.run("file.open-file", &[("path", &shell.shelf().to_string_lossy())]))),
        ("undo", |shell| drop(shell.shell.run("edit.undo", &[]))),
    ];
    for (case, end) in cases {
        // Arrange
        let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
        if case == "undo" {
            // There is something to take back, which Undo must leave alone.
            shell.shell.run("editor.insert-text", &[("text", "x")]);
        }
        shell.open_box_with(true, &[shell.shelf_change()]).expect("the box opens");
        let answer = changing(vec![shell.cart_rename(), shell.shelf_change()]);
        let outcome = shell.run_for(true, APPLY, &[]);
        end(&shell);
        let is_given_up = shell.shell.wait_until(|_| shell.open_rename().is_null());
        let before = shell.now();

        // Act
        shell.answer_rename(answer);

        // Assert
        let ending = shell.ending(outcome.as_ref());
        assert!(is_given_up, "{case}");
        assert_eq!(shell.now(), before, "{case}: {ending}");
        assert!(has_failed_with_a_reason(&ending), "{case}: {ending}");
        assert!(has_failed_with_a_reason(&shell.ending(shell.run_for(true, APPLY, &[]).as_ref())), "{case}: no rename is open");
    }
}

/// Covers RENAME-018 and RENAME-035, "The first Undo in the editor only gives up the rename": so it does also in a document that has nothing to take back.
///
/// This fails on purpose (2026-12-28): Undo is disabled there, so that the rename and the drawn name stay.
#[test]
fn undo_when_the_document_has_nothing_to_take_back_should_give_up_the_rename() {
    // Arrange
    let shell = start_renaming(&[]).expect("the app starts");
    shell.open_box_with(true, &[]).expect("the box opens");
    let before = shell.now();

    // Act
    shell.press("ctrl-z");

    // Assert
    assert_eq!((shell.open_rename(), shell.now()), (Value::Null, before));
}

/// Covers RENAME-032: a file that another program changes after the places were found stops the Enter of the agent. The message names it, the box stays with
/// the new name, and the places are asked for again.
#[test]
fn apply_rename_when_a_file_has_changed_on_disk_should_change_nothing_and_say_which() {
    for is_opened_by_the_agent in [true, false] {
        // Arrange
        let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
        shell.open_answered_box(is_opened_by_the_agent, &[shell.shelf_change()], Vec::new()).expect("the box opens");
        fs::write(shell.shelf(), "class Other { }\n").expect("the file can be written");
        let (before, names, calls) = (shell.now(), shell.names_in_box(), shell.service.rename_places_calls().len());

        // Act
        let outcome = shell.apply_box(true);

        // Assert
        let ending = shell.ending(outcome.as_ref());
        assert!(has_failed_with_a_reason(&ending) && text(&ending, "message").contains(SHELF_NAME), "{ending}");
        assert_eq!((shell.now(), shell.names_in_box()), (before, names), "opened by the agent: {is_opened_by_the_agent}");
        assert!(shell.service.rename_places_calls().len() > calls, "the places are asked for again");
    }
}

/// Covers RENAME-034, RENAME-035 and MCPOPTIONS-059: when a person opens another solution, the open rename is given up, and the agent reads no file of the old
/// one.
#[test]
fn apply_rename_when_a_person_opened_another_solution_should_change_nothing_of_the_old_one() {
    for is_before_enter in [true, false] {
        // Arrange
        let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
        let next = tempfile::tempdir().expect("a folder can be made");
        shell.open_box_with(true, &[shell.shelf_change()]).expect("the box opens");
        let answer = changing(vec![shell.cart_rename(), shell.shelf_change()]);
        let early = if is_before_enter { None } else { shell.run_for(true, APPLY, &[]) };
        let has_changed = open_another_solution(&shell, next.path());
        let before = shell.now();

        // Act
        let outcome = if is_before_enter { shell.run_for(true, APPLY, &[]) } else { early };
        shell.answer_rename(answer);

        // Assert
        let ending = shell.ending(outcome.as_ref());
        assert!(has_changed, "the agent may use the folder of the other solution");
        assert_eq!((shell.now(), shell.open_rename()), (before, Value::Null), "before Enter: {is_before_enter}: {ending}");
        assert_ne!(text(&ending, "status"), "finished", "before Enter: {is_before_enter}: {ending}");
        assert!(!shell.read(BOX).to_string().contains("Shelf5524"));
    }
}

/// Covers RENAME-018, RENAME-023 and RENAME-034: an agent that starts another rename gives up the one that waits, whoever's that is. The late answer to the
/// first one changes nothing, and the second one has the limits of its own agent.
#[test]
fn rename_when_another_one_is_started_should_give_up_the_first_and_keep_its_own_limits() {
    for is_the_first_by_a_person in [true, false] {
        for has_a_box in [true, false] {
            // Arrange
            let shell = start_renaming(&[]).expect("the app starts");
            let other = shell.shell.attach().expect("another agent is attached");
            shell.open_box_with(!is_the_first_by_a_person, &[shell.shelf_change()]).expect("the box opens");
            let first = shell.run_for(!is_the_first_by_a_person, APPLY, &[]);
            let of_the_first = changing(vec![shell.cart_rename(), shell.shelf_change()]);
            let before = shell.now();
            let path = shell.cart().to_string_lossy().into_owned();

            // Act
            if has_a_box {
                shell.shell.run_as(&other, RENAME, &[("path", &path)]);
                shell.shell.settle();
                shell.find_places_in(&[shell.shelf_change()]);
                shell.shell.run_as(&other, "edit.set-new-name", &[("name", "Crate")]);
                shell.shell.settle();
                shell.shell.run_as(&other, APPLY, &[]);
            } else {
                shell.shell.run_as(&other, RENAME, &[("path", &path), ("newName", "Crate")]);
                shell.shell.settle();
                shell.find_places();
            }
            shell.shell.settle();
            shell.service.answer_rename_with(0, Ok(of_the_first));
            shell.shell.settle();
            let after_the_first = shell.now();
            shell.answer_rename(changing(vec![shell.cart_rename(), shell.shelf_change()]));

            // Assert
            let case = format!("the first by a person: {is_the_first_by_a_person}, the second in a box: {has_a_box}");
            assert_eq!(after_the_first, before, "{case}: the first one was given up");
            assert_eq!(shell.now(), before, "{case}: the second one has no permission");
            assert!(shell.read_as(&other, OPERATIONS).to_string().contains(CLOSED_FILES), "{case}: {}", shell.read_as(&other, OPERATIONS));
            assert!(is_the_first_by_a_person || has_failed_with_a_reason(&shell.ending(first.as_ref())), "{case}: {first:?}");
        }
    }
}

/// Covers RENAME-034, "links resolved first": when a link of the solution's folder comes to lead to a closed folder while the box is open, the state leaves its
/// places out from then on, and the Enter of the agent changes nothing, although the file there has the very text that the change is for.
#[test]
fn apply_rename_when_a_link_leads_to_a_closed_folder_meanwhile_should_change_nothing() {
    for way in [None, Some(Way::Outside), Some(Way::InGitsFolder), Some(Way::InTheSettingsFolder)] {
        // Arrange
        let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
        let (kept, link) = (shell.solution_folder().join("Kept"), shell.solution_folder().join("passage"));
        // Without a way the link stays as it is, which shows that nothing else keeps the agent from the file.
        let target = way.map_or_else(|| kept.clone(), |closed| shell.vault(closed).expect("the file can be named").with_file_name(""));
        fs::create_dir_all(&kept).expect("the folder can be made");
        fs::write(kept.join("Vault7391.cs"), VAULT).expect("the file can be written");
        lead(&link, &kept).expect("the folder can be linked");
        shell.open_answered_box(true, &[vault_change(link.join("Vault7391.cs"))], Vec::new()).expect("the box opens");
        let before = shell.now();
        lead(&link, &target).expect("the link can lead elsewhere");

        // Act
        let omits = shell.read(BOX).get("hasOmittedPlaces").cloned();
        let leaks = leaks_in(&[(BOX.to_owned(), shell.read(BOX).to_string())]).len();
        let outcome = shell.apply_box(true);

        // Assert
        let ending = shell.ending(outcome.as_ref());
        assert_eq!((omits, leaks > 0), (Some(json!(way.is_some())), way.is_none()), "{way:?}");
        assert_eq!(text(&ending, "status"), if way.is_some() { "failed" } else { "finished" }, "{way:?}: {ending}");
        assert_eq!(shell.now() == before, way.is_some(), "{way:?}");
        let written = if way.is_some() { VAULT.to_owned() } else { format!("{ADDED}{VAULT}") };
        assert_eq!(fs::read_to_string(kept.join("Vault7391.cs")).ok(), Some(written), "{way:?}");
        assert!(way.is_none() || leaks_in(&[("ending".to_owned(), ending.to_string())]).is_empty(), "{way:?}: {ending}");
    }
}

/// Covers RENAME-032 and RENAME-034, "links resolved first": whenever a link comes to lead to a closed folder after the Enter of the agent, the file there is
/// never written, and all other files have the change or none has.
#[test]
fn apply_rename_when_a_link_leads_elsewhere_while_files_are_changed_should_not_write_there() {
    for way in [Way::Outside, Way::InGitsFolder] {
        for step_count in STEP_COUNTS {
            // Arrange
            let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
            let (kept, link) = (shell.solution_folder().join("Kept"), shell.solution_folder().join("passage"));
            let closed = shell.vault(way).expect("the file can be named");
            fs::create_dir_all(&kept).expect("the folder can be made");
            fs::write(kept.join("Vault7391.cs"), VAULT).expect("the file can be written");
            lead(&link, &kept).expect("the folder can be linked");
            let change = vault_change(link.join("Vault7391.cs"));
            shell.open_box_with(true, from_ref(&change)).expect("the box opens");
            let outcome = shell.run_for(true, APPLY, &[]);
            shell.answer_only(changing(vec![shell.cart_rename(), change]));
            take_steps(&shell, step_count);

            // Act
            lead(&link, &closed.with_file_name("")).expect("the link can lead elsewhere");
            shell.let_end();

            // Assert
            let case = format!("{way:?} after {step_count} steps: {}", shell.ending(outcome.as_ref()));
            let is_kept_changed = fs::read_to_string(kept.join("Vault7391.cs")).is_ok_and(|now| now == format!("{ADDED}{VAULT}"));
            assert_eq!(fs::read_to_string(&closed).ok().as_deref(), Some(VAULT), "{case}");
            assert_eq!(shell.is_renamed().0, is_kept_changed, "{case}: all or none");
        }
    }
}
