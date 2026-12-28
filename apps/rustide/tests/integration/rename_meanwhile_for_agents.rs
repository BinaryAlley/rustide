//! Hostile-input tests for what happens while a rename of an agent waits, or its files are being changed (specs/editor/rename.md: RENAME-023, RENAME-032,
//! RENAME-033 and RENAME-034; specs/options/mcp-page.md: MCPOPTIONS-041 and MCPOPTIONS-059): the agent loses what it was allowed, files are opened and closed,
//! links change, and somebody else renames.

use std::fs;

use rustide_automation::RunOutcome;
use rustide_language::{ChangedFile, ChangedText, RenameChanges};
use rustide_text::TextVersion;
use rustide_user_interface::fixtures::switch_agent_permissions_on;
use serde_json::{Value, json};

use crate::{
    mcp_shell::text,
    previewed_changes_meanwhile::open_another_solution,
    previewed_changes_shell::lead,
    quick_action_shell::{ADDED, ActionShell, CART, OPERATIONS, SHELF, VAULT, Way, has_failed_with_a_reason, leaks_in, vault_change},
    rename_shell::{CLOSED_FILES, Loss, Renames as _, SHELF_NAME, changing, conflict_in, start_renaming},
};

/// How many steps of the work pass before something happens: from none to more than a rename of two files needs.
pub(crate) const STEP_COUNTS: [usize; 16] = [0, 1, 2, 3, 4, 5, 6, 8, 10, 12, 15, 18, 22, 27, 35, 60];

/// Lets the app take `step_count` steps of what waits, or as many as there are.
pub(crate) fn take_steps(shell: &ActionShell, step_count: usize) {
    let executor = shell.shell.context.executor();
    for _ in 0..step_count {
        if !executor.tick() {
            break;
        }
    }
}

/// Covers RENAME-034 and MCPOPTIONS-041: when MCP is switched off or the connection ends while the language service is asked, for the places or for the edits,
/// the rename is given up. What is answered afterwards changes nothing, and there is nothing to undo.
#[test]
fn rename_when_the_agent_is_gone_before_the_answer_should_be_given_up() {
    for loss in [Loss::Mcp, Loss::Connection] {
        for is_before_the_places in [true, false] {
            // Arrange
            let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
            let (before, steps) = (shell.now(), shell.shell.state("shell.undo-steps"));
            let outcome = shell.rename();
            if !is_before_the_places {
                shell.find_places();
            }
            shell.lose(loss);
            shell.shell.settle();

            // Act
            if is_before_the_places {
                shell.find_places();
            }
            shell.answer_rename(changing(vec![shell.cart_rename(), shell.shelf_change()]));

            // Assert
            let case = format!("{loss:?}, before the places: {is_before_the_places}");
            let ending = shell.ending_of(outcome.as_ref());
            assert!(matches!(outcome, Some(RunOutcome::Started { .. })), "{case}: {outcome:?}");
            assert_eq!(shell.now(), before, "{case}: {ending}");
            assert_eq!(shell.shell.state("shell.undo-steps"), steps, "{case}");
            assert_ne!(text(&ending, "status"), "finished", "{case}: {ending}");
        }
    }
}

/// Has the agent lose what it was allowed, by `loss`, after every number of steps while its rename changes the files. Either all files have the change in the
/// end or none has. None has it when nothing was being written at the loss. That Rustide has begun to write shows one step later at the most.
///
/// # Panics
///
/// Panics when that is not so, which makes the test fail.
#[expect(clippy::expect_used, reason = "an app that does not start must fail the test that needs it")]
fn lose_at_every_step(loss: Loss) {
    let (mut given_up_count, mut late_steps) = (0, Vec::new());
    for step_count in 2..18 {
        let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
        let before = shell.now();
        let outcome = shell.rename();
        shell.find_places();
        shell.answer_only(changing(vec![shell.cart_rename(), shell.shelf_change()]));
        take_steps(&shell, step_count);
        let was_begun = shell.is_renamed() != (false, false);

        shell.lose(loss);
        shell.let_end();

        let ending = shell.ending_of(outcome.as_ref());
        if shell.is_renamed() == (true, true) {
            if !was_begun {
                late_steps.push(step_count);
            }
        } else {
            given_up_count += 1;
            assert_eq!(shell.now(), before, "{loss:?} after {step_count} steps: {ending}");
            assert_ne!(text(&ending, "status"), "finished", "{loss:?} after {step_count} steps: {ending}");
        }
    }
    assert!(given_up_count > 0, "{loss:?}: the rename was never given up");
    assert!(late_steps.len() <= 1, "{loss:?}: the writing began after the loss: {late_steps:?}");
}

/// Covers RENAME-032 and RENAME-034: whenever MCP is switched off while the files are changed, nothing changes any more unless Rustide writes already.
#[test]
fn rename_when_mcp_is_switched_off_while_the_files_are_changed_should_change_all_or_none() {
    lose_at_every_step(Loss::Mcp);
}

/// Covers RENAME-032 and RENAME-034: whenever the permission goes while the files are changed, nothing changes any more unless Rustide writes already.
#[test]
fn rename_when_the_permission_goes_while_the_files_are_changed_should_change_all_or_none() {
    lose_at_every_step(Loss::Permission);
}

/// Covers RENAME-032 and RENAME-034: whenever the connection ends while the files are changed, nothing changes any more unless Rustide writes already.
#[test]
fn rename_when_the_connection_ends_while_the_files_are_changed_should_change_all_or_none() {
    lose_at_every_step(Loss::Connection);
}

/// Covers RENAME-034: what counts is what is allowed when the answer is there. A permission that was taken away meanwhile is missing, and one that was given
/// meanwhile is enough.
#[test]
fn rename_when_the_permission_changes_before_the_answer_should_follow_it() {
    for is_given in [false, true] {
        for is_before_the_places in [true, false] {
            // Arrange
            let shell = start_renaming(if is_given { &[] } else { &[CLOSED_FILES] }).expect("the app starts");
            let before = shell.now();
            let outcome = shell.rename();
            if !is_before_the_places {
                shell.find_places();
            }
            if is_given {
                shell.shell.context.update(|app| switch_agent_permissions_on(app, &[CLOSED_FILES]));
            } else {
                shell.lose(Loss::Permission);
            }

            // Act
            if is_before_the_places {
                shell.find_places();
            }
            shell.answer_rename(changing(vec![shell.cart_rename(), shell.shelf_change()]));

            // Assert
            let case = format!("given: {is_given}, before the places: {is_before_the_places}");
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

/// Covers RENAME-034: a file that was open when the agent asked and is closed when the answer comes needs the permission, and is not written without it,
/// whatever the answer calls it. While the user has it open, its file on disk is not written either.
#[test]
fn rename_when_a_file_is_opened_or_closed_meanwhile_should_not_write_it_without_the_permission() {
    for is_open_at_first in [true, false] {
        for is_called_closed in [true, false] {
            // Arrange
            let shell = start_renaming(&[]).expect("the app starts");
            let path = shell.shelf().to_string_lossy().into_owned();
            let open = || {
                shell.shell.run("file.open-file", &[("path", &path)]);
                shell.shell.wait_until(|_| shell.now().document(SHELF_NAME).is_some());
                shell.shell.run("window.activate-document", &[("path", &shell.cart().to_string_lossy())]);
            };
            if is_open_at_first {
                open();
            }
            let outcome = shell.rename();
            shell.find_places();
            if is_open_at_first {
                shell.shell.run("window.close-document", &[("path", &path)]);
            } else {
                open();
            }
            let before = shell.now();
            let version = shell.service.opened_documents().last().map_or(TextVersion::new(0), |(_, snapshot)| snapshot.version());
            let called = if is_called_closed { shell.shelf_change().text } else { ChangedText::Open(version) };

            // Act
            shell.answer_rename(changing(vec![shell.cart_rename(), ChangedFile { text: called, ..shell.shelf_change() }]));

            // Assert
            let case = format!("open at first: {is_open_at_first}, called closed: {is_called_closed}");
            let (ending, after) = (shell.ending(outcome.as_ref()), shell.now());
            assert_eq!(before.document(SHELF_NAME).is_some(), !is_open_at_first, "{case}");
            assert_eq!(after.on_disk, before.on_disk, "{case}: {ending}");
            let is_cart_changed = after.document("Cart.cs") != before.document("Cart.cs");
            let is_shelf_changed = after.document(SHELF_NAME) != before.document(SHELF_NAME);
            assert_eq!(is_cart_changed, is_shelf_changed, "{case}: all or none: {ending}");
            assert!(!is_open_at_first || has_failed_with_a_reason(&ending), "{case}: {ending}");
        }
    }
}

/// Covers RENAME-034 and MCPOPTIONS-059: when a person opens another solution meanwhile, the files of the old one are closed to the agent, for the change, the
/// conflicts and the permission alike.
#[test]
fn rename_when_a_person_opened_another_solution_should_change_nothing_of_the_old_one() {
    for (is_permitted, has_conflict) in [(true, false), (false, false), (true, true)] {
        // Arrange
        let shell = start_renaming(if is_permitted { &[CLOSED_FILES] } else { &[] }).expect("the app starts");
        let next = tempfile::tempdir().expect("a folder can be made");
        let outcome = shell.rename();
        shell.find_places();
        let has_changed = open_another_solution(&shell, next.path());
        let before = shell.now();

        // Act
        let conflicts = if has_conflict { vec![conflict_in(&shell.shelf())] } else { Vec::new() };
        let files = vec![shell.cart_rename(), shell.shelf_change()];
        shell.answer_rename(RenameChanges::Renamed { files, conflicts, has_more_conflicts: false });

        // Assert
        let case = format!("permitted: {is_permitted}, conflict: {has_conflict}");
        let ending = shell.ending(outcome.as_ref());
        let naming: Vec<String> =
            shell.everything_read().into_iter().filter(|(_, value)| value.to_lowercase().contains("shelf5524")).map(|(state, _)| state).collect();
        assert!(has_changed, "{case}: the agent may use the folder of the other solution");
        assert_eq!(shell.now(), before, "{case}: {ending}");
        assert_ne!(text(&ending, "status"), "finished", "{case}: {ending}");
        assert_eq!(naming, Vec::<String>::new(), "{case}");
    }
}

/// Covers RENAME-034, "links resolved first": a link that leads to a closed folder by the time of the answer stops the rename, although the file there has the
/// very text that the change is for.
#[test]
fn rename_when_a_link_leads_to_a_closed_folder_before_the_answer_should_change_nothing() {
    for way in [None, Some(Way::Outside), Some(Way::InGitsFolder), Some(Way::InTheSettingsFolder)] {
        // Arrange
        let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
        let (kept, link) = (shell.solution_folder().join("Kept"), shell.solution_folder().join("passage"));
        // Without a way the link stays as it is, which shows that nothing else keeps the agent from the file.
        let target = way.map_or_else(|| kept.clone(), |closed| shell.vault(closed).expect("the file can be named").with_file_name(""));
        fs::create_dir_all(&kept).expect("the folder can be made");
        fs::write(kept.join("Vault7391.cs"), VAULT).expect("the file can be written");
        lead(&link, &kept).expect("the folder can be linked");
        let outcome = shell.rename();
        shell.find_places();
        let before = shell.now();
        lead(&link, &target).expect("the link can lead elsewhere");

        // Act
        shell.answer_rename(changing(vec![shell.cart_rename(), vault_change(link.join("Vault7391.cs"))]));

        // Assert
        let ending = shell.ending(outcome.as_ref());
        assert_eq!(text(&ending, "status"), if way.is_some() { "failed" } else { "finished" }, "{way:?}: {ending}");
        assert_eq!(shell.now() == before, way.is_some(), "{way:?}");
        let written = if way.is_some() { VAULT.to_owned() } else { format!("{ADDED}{VAULT}") };
        assert_eq!(fs::read_to_string(kept.join("Vault7391.cs")).ok(), Some(written), "{way:?}");
        assert!(way.is_none() || leaks_in(&[("ending".to_owned(), ending.to_string())]).is_empty(), "{way:?}: {ending}");
    }
}

/// Leads a link to the closed folder of `way` after various numbers of steps while a rename of the agent changes a file through it. The file there is never
/// written, and either all other files have the change or none has.
///
/// # Panics
///
/// Panics when that is not so, which makes the test fail.
#[expect(clippy::expect_used, reason = "an app that does not start must fail the test that needs it")]
fn lead_elsewhere_at_many_steps(way: Way) {
    for step_count in STEP_COUNTS {
        let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
        let (kept, link) = (shell.solution_folder().join("Kept"), shell.solution_folder().join("passage"));
        let closed = shell.vault(way).expect("the file can be named");
        fs::create_dir_all(&kept).expect("the folder can be made");
        fs::write(kept.join("Vault7391.cs"), VAULT).expect("the file can be written");
        lead(&link, &kept).expect("the folder can be linked");
        let outcome = shell.rename();
        shell.find_places();
        shell.answer_only(changing(vec![shell.cart_rename(), vault_change(link.join("Vault7391.cs"))]));
        take_steps(&shell, step_count);

        lead(&link, &closed.with_file_name("")).expect("the link can lead elsewhere");
        shell.let_end();

        let case = format!("{way:?} after {step_count} steps");
        let ending = shell.ending(outcome.as_ref());
        let (is_cart_changed, _) = shell.is_renamed();
        let is_kept_changed = fs::read_to_string(kept.join("Vault7391.cs")).is_ok_and(|now| now == format!("{ADDED}{VAULT}"));
        assert_eq!(fs::read_to_string(&closed).ok().as_deref(), Some(VAULT), "{case}: {ending}");
        assert_eq!(is_cart_changed, is_kept_changed, "{case}: all or none: {ending}");
    }
}

/// Covers RENAME-034, "links resolved first": whenever a link comes to lead outside while the files are changed, the file there is never written.
#[test]
fn rename_when_a_link_leads_outside_while_the_files_are_changed_should_not_write_there() {
    lead_elsewhere_at_many_steps(Way::Outside);
}

/// Covers RENAME-034, "links resolved first": whenever a link comes to lead to the folder of Git while the files are changed, the file there is never written.
#[test]
fn rename_when_a_link_leads_to_gits_folder_while_the_files_are_changed_should_not_write_there() {
    lead_elsewhere_at_many_steps(Way::InGitsFolder);
}

/// Covers RENAME-023, RENAME-033 and RENAME-034: a rename takes the place of the one before it, whoever started either. The late answer to the first one
/// changes nothing, only the agent that had started it reads its end, and each rename keeps the limits of who started it.
#[test]
fn rename_when_somebody_else_renames_meanwhile_should_keep_both_apart() {
    for is_the_second_by_a_person in [true, false] {
        for way in [Way::Outside, Way::InGitsFolder] {
            // Arrange
            let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
            let other = shell.shell.attach().expect("another agent is attached");
            let closed = shell.vault(way).expect("the file can be named");
            let first = shell.rename();
            shell.find_places();
            let of_the_first = vec![shell.cart_rename(), shell.shelf_change()];
            let second = if is_the_second_by_a_person {
                shell.rename_as_a_person();
                None
            } else {
                shell.rename_as(&other)
            };
            shell.find_places();
            let before = shell.now();

            // Act
            shell.service.answer_rename_with(0, Ok(changing(of_the_first)));
            shell.shell.settle();
            let after_the_first = shell.now();
            shell.answer_rename(changing(vec![shell.cart_rename(), vault_change(closed.clone())]));
            let is_written = shell.shell.wait_until(|_| fs::read_to_string(&closed).is_ok_and(|now| now != VAULT) || !is_the_second_by_a_person);

            // Assert
            let case = format!("{way:?}, the second by a person: {is_the_second_by_a_person}");
            let ending = shell.ending(first.as_ref());
            let read_by_the_other = shell.read_as(&other, OPERATIONS);
            assert_eq!(after_the_first, before, "{case}: the first one was given up");
            assert!(has_failed_with_a_reason(&ending), "{case}: {ending}");
            assert_eq!(leaks_in(&[("ending".to_owned(), ending.to_string())]), [], "{case}");
            assert!(is_written, "{case}: a person is not limited");
            assert_eq!(shell.is_renamed(), (is_the_second_by_a_person, false), "{case}: {second:?}");
            assert_eq!(fs::read_to_string(&closed).ok().as_deref() == Some(VAULT), !is_the_second_by_a_person, "{case}");
            let operation_count = read_by_the_other.get("operations").and_then(Value::as_array).map_or(0, Vec::len);
            assert_eq!(operation_count, usize::from(!is_the_second_by_a_person), "{case}: {read_by_the_other}");
            assert_eq!(leaks_in(&[("other".to_owned(), read_by_the_other.to_string())]), [], "{case}");
        }
    }
}

/// Covers RENAME-023 and RENAME-034: a rename of a person that an agent's takes the place of does not hand its rights to the agent.
#[test]
fn rename_when_an_agent_renames_after_a_person_should_keep_the_limits_of_the_agent() {
    for way in [None, Some(Way::Outside), Some(Way::InGitsFolder)] {
        // Arrange
        let shell = start_renaming(&[]).expect("the app starts");
        let limited = way.map_or_else(|| shell.shelf_change(), |closed| vault_change(shell.vault(closed).expect("the file can be named")));
        shell.rename_as_a_person();
        shell.find_places();
        let outcome = shell.rename();
        shell.find_places();
        let before = shell.now();

        // Act
        shell.service.answer_rename_with(0, Ok(changing(vec![shell.cart_rename(), limited.clone()])));
        shell.answer_rename(changing(vec![shell.cart_rename(), limited]));

        // Assert
        let ending = shell.ending(outcome.as_ref());
        assert_eq!(shell.now(), before, "{way:?}: {ending}");
        assert!(has_failed_with_a_reason(&ending), "{way:?}: {ending}");
        assert_eq!(leaks_in(&shell.everything_read()), [], "{way:?}");
    }
}

/// Covers RENAME-023, "unless its files are being changed already": whenever somebody starts another rename while the files of an agent's are changed, all
/// files have the change or none has.
#[test]
fn rename_when_another_one_starts_while_the_files_are_changed_should_change_all_or_none() {
    for step_count in STEP_COUNTS {
        // Arrange
        let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
        let before = shell.now();
        let outcome = shell.rename();
        shell.find_places();
        shell.answer_only(changing(vec![shell.cart_rename(), shell.shelf_change()]));
        take_steps(&shell, step_count);

        // Act
        shell.rename_as_a_person();
        shell.let_end();

        // Assert
        let ending = shell.ending(outcome.as_ref());
        if shell.is_renamed() == (true, true) {
            assert_eq!(ending.get("status"), Some(&json!("finished")), "after {step_count} steps: {ending}");
        } else {
            assert_eq!(shell.now(), before, "after {step_count} steps: {ending}");
            assert!(has_failed_with_a_reason(&ending), "after {step_count} steps: {ending}");
        }
        let on_disk = fs::read_to_string(shell.shelf()).unwrap_or_default();
        assert!([SHELF.to_owned(), format!("{ADDED}{SHELF}")].contains(&on_disk), "after {step_count} steps: {on_disk}");
        assert!(shell.now().document("Cart.cs").is_some_and(|(shown, _)| shown == CART || shown.contains("Hamper")), "after {step_count} steps");
    }
}
